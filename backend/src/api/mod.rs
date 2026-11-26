use std::{
    collections::HashMap,
    sync::Arc,
    time::{Duration, Instant},
};

use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, Multipart, Path, Query, Request, State},
    http::{HeaderValue, Method, StatusCode, header},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{delete, get, post},
};
use serde::Deserialize;
use tokio::sync::Mutex;
use tower_http::{
    cors::{Any, CorsLayer},
    trace::TraceLayer,
};
use uuid::Uuid;

use crate::{
    error::{AppError, AppResult},
    models::{
        ai::{AiInterpretRequest, AiShuffleRequest},
        color::{ColorCategory, ColorTemperature},
        shuffle::{
            CreatePresetRequest, ManualShuffleRequest, OptimizeExistingRequest, RegenerateRequest,
            ShuffleRequest,
        },
    },
    services::{AppState, UploadedFileInput},
};

#[derive(Clone)]
pub struct RateLimiter {
    rpm: u32,
    buckets: Arc<Mutex<HashMap<String, (u32, Instant)>>>,
}

impl RateLimiter {
    pub fn new(rpm: u32) -> Self {
        Self {
            rpm: rpm.max(30),
            buckets: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    async fn allow(&self, key: String) -> bool {
        let mut guard = self.buckets.lock().await;
        let now = Instant::now();
        let entry = guard.entry(key).or_insert((0, now));
        if now.duration_since(entry.1) >= Duration::from_secs(60) {
            *entry = (1, now);
            return true;
        }
        if entry.0 >= self.rpm {
            return false;
        }
        entry.0 += 1;
        true
    }
}

async fn rate_limit_middleware(
    State(limiter): State<RateLimiter>,
    req: Request,
    next: Next,
) -> Result<Response, AppError> {
    let client_key = req
        .headers()
        .get("x-forwarded-for")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("local")
        .to_string();

    if !limiter.allow(client_key).await {
        return Err(AppError::RateLimited);
    }
    Ok(next.run(req).await)
}

pub fn build_router(state: Arc<AppState>) -> Router {
    let origins = &state.config.cors_allowed_origins;
    let cors = if origins.is_empty() || origins.iter().any(|o| o == "*") {
        CorsLayer::new()
            .allow_origin(Any)
            .allow_methods([Method::GET, Method::POST, Method::DELETE, Method::OPTIONS])
            .allow_headers(Any)
    } else {
        let header_vals: Vec<HeaderValue> = origins
            .iter()
            .filter_map(|o| HeaderValue::from_str(o).ok())
            .collect();
        CorsLayer::new()
            .allow_origin(header_vals)
            .allow_methods([Method::GET, Method::POST, Method::DELETE, Method::OPTIONS])
            .allow_headers([header::CONTENT_TYPE, header::AUTHORIZATION])
    };

    let limiter = RateLimiter::new(state.config.rate_limit_rpm);
    let max_body = state
        .config
        .max_file_size_bytes
        .saturating_mul(25)
        .max(64 * 1024 * 1024);

    Router::new()
        .route("/api/health", get(health_check))
        .route("/api/images/upload", post(upload_images))
        .route("/api/images", get(list_images))
        .route("/api/images/analyze", post(analyze_images))
        .route("/api/images/batch-delete", post(batch_delete_images))
        .route("/api/images/{id}", get(get_image).delete(delete_image))
        .route("/api/images/{id}/thumbnail", get(get_image_thumbnail))
        .route("/api/images/{id}/file", get(get_image_file))
        .route("/api/jobs/{id}", get(get_job_status))
        .route("/api/jobs/{id}/cancel", post(cancel_job))
        .route("/api/colors/palette", get(get_global_palette))
        .route("/api/shuffle", get(list_shuffles).post(create_shuffle))
        .route("/api/shuffle/ai", post(ai_shuffle))
        .route("/api/ai/interpret", post(ai_interpret))
        .route("/api/shuffle/regenerate", post(regenerate_shuffle))
        .route("/api/shuffle/optimize", post(optimize_shuffle))
        .route("/api/shuffle/manual", post(manual_shuffle))
        .route("/api/shuffle/{id}", get(get_shuffle))
        .route("/api/shuffle/{id}/export", get(export_shuffle))
        .route("/api/presets", get(list_presets).post(create_preset))
        .route("/api/presets/{id}", delete(delete_preset))
        .route("/api/collections", get(list_collections).post(create_collection))
        .layer(DefaultBodyLimit::max(max_body))
        .layer(middleware::from_fn_with_state(limiter, rate_limit_middleware))
        .layer(cors)
        .layer(TraceLayer::new_for_http())
        .with_state(state)
}

async fn health_check(State(state): State<Arc<AppState>>) -> AppResult<impl IntoResponse> {
    let total_images = state.repo.count_images().await.unwrap_or(0);
    Ok(Json(serde_json::json!({
        "status": "ok",
        "service": "ai-photo-shuffle-backend",
        "version": env!("CARGO_PKG_VERSION"),
        "storage_backend": state.storage.backend_name(),
        "database_backend": state.repo.backend_name(),
        "llm_configured": state.config.llm_api_key.is_some(),
        "total_images": total_images,
    })))
}

#[derive(Debug, Deserialize)]
struct UploadQuery {
    collection_id: Option<Uuid>,
    auto_analyze: Option<bool>,
}

async fn upload_images(
    State(state): State<Arc<AppState>>,
    Query(query): Query<UploadQuery>,
    mut multipart: Multipart,
) -> AppResult<impl IntoResponse> {
    let mut files = Vec::new();
    while let Some(field) = multipart
        .next_field()
        .await
        .map_err(|e| AppError::BadRequest(format!("Malformed multipart payload: {e}")))?
    {
        let field_name = field.name().unwrap_or("");
        if field_name != "files" && field_name != "file" && field_name != "images" {
            continue;
        }
        let filename = field
            .file_name()
            .map(|s| s.to_string())
            .unwrap_or_else(|| "upload.bin".to_string());
        let data = field
            .bytes()
            .await
            .map_err(|e| AppError::BadRequest(format!("Failed reading uploaded field: {e}")))?;
        files.push(UploadedFileInput {
            filename,
            bytes: data.to_vec(),
        });
    }

    let auto_analyze = query.auto_analyze.unwrap_or(true);
    let response = state
        .handle_upload(files, query.collection_id, auto_analyze)
        .await?;
    Ok((StatusCode::CREATED, Json(response)))
}

#[derive(Debug, Deserialize)]
struct ListImagesQuery {
    collection_id: Option<Uuid>,
    category: Option<ColorCategory>,
    temperature: Option<ColorTemperature>,
    q: Option<String>,
    offset: Option<usize>,
    limit: Option<usize>,
}

async fn list_images(
    State(state): State<Arc<AppState>>,
    Query(query): Query<ListImagesQuery>,
) -> AppResult<impl IntoResponse> {
    let all = state
        .list_images_with_profiles(
            query.collection_id,
            query.category,
            query.temperature,
            query.q.as_deref(),
        )
        .await?;
    let total = all.len();
    let offset = query.offset.unwrap_or(0).min(total);
    let limit = query.limit.unwrap_or(500).clamp(1, 2000);
    let items: Vec<_> = all.into_iter().skip(offset).take(limit).collect();

    Ok(Json(serde_json::json!({
        "total": total,
        "offset": offset,
        "limit": limit,
        "images": items,
    })))
}

async fn get_image(
    State(state): State<Arc<AppState>>,
    Path(id): Path<Uuid>,
) -> AppResult<impl IntoResponse> {
    let item = state.get_image_with_profile(id).await?;
    Ok(Json(item))
}

async fn get_image_thumbnail(
    State(state): State<Arc<AppState>>,
    Path(id): Path<Uuid>,
) -> AppResult<Response> {
    let rec = state
        .repo
        .get_image(id)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("Image {id} not found")))?;
    let bytes = state.storage.read_file(&rec.thumbnail_path).await?;
    Ok((
        [
            (header::CONTENT_TYPE, "image/jpeg"),
            (header::CACHE_CONTROL, "public, max-age=86400"),
        ],
        bytes,
    )
        .into_response())
}

async fn get_image_file(
    State(state): State<Arc<AppState>>,
    Path(id): Path<Uuid>,
) -> AppResult<Response> {
    let rec = state
        .repo
        .get_image(id)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("Image {id} not found")))?;
    let bytes = state.storage.read_file(&rec.storage_path).await?;
    Ok((
        [
            (header::CONTENT_TYPE, rec.mime_type.as_str()),
            (header::CACHE_CONTROL, "public, max-age=86400"),
        ],
        bytes,
    )
        .into_response())
}

async fn delete_image(
    State(state): State<Arc<AppState>>,
    Path(id): Path<Uuid>,
) -> AppResult<impl IntoResponse> {
    state.delete_image(id).await?;
    Ok(Json(serde_json::json!({ "deleted": id })))
}

#[derive(Debug, Deserialize)]
struct BatchDeleteRequest {
    image_ids: Vec<Uuid>,
}

async fn batch_delete_images(
    State(state): State<Arc<AppState>>,
    Json(req): Json<BatchDeleteRequest>,
) -> AppResult<impl IntoResponse> {
    let mut deleted = Vec::new();
    for id in req.image_ids {
        if state.delete_image(id).await.is_ok() {
            deleted.push(id);
        }
    }
    Ok(Json(serde_json::json!({
        "deleted_count": deleted.len(),
        "deleted_ids": deleted,
    })))
}

#[derive(Debug, Deserialize, Default)]
struct AnalyzeRequest {
    image_ids: Option<Vec<Uuid>>,
    force: Option<bool>,
}

async fn analyze_images(
    State(state): State<Arc<AppState>>,
    payload: Option<Json<AnalyzeRequest>>,
) -> AppResult<impl IntoResponse> {
    let req = payload.map(|j| j.0).unwrap_or_default();
    let job = state
        .start_analysis_job(req.image_ids, req.force.unwrap_or(false))
        .await?;
    Ok((StatusCode::ACCEPTED, Json(job)))
}

async fn get_job_status(
    State(state): State<Arc<AppState>>,
    Path(id): Path<Uuid>,
) -> AppResult<impl IntoResponse> {
    let job = state.get_job(id).await?;
    Ok(Json(job))
}

async fn cancel_job(
    State(state): State<Arc<AppState>>,
    Path(id): Path<Uuid>,
) -> AppResult<impl IntoResponse> {
    let job = state.cancel_job(id).await?;
    Ok(Json(job))
}

async fn get_global_palette(State(state): State<Arc<AppState>>) -> AppResult<impl IntoResponse> {
    let summary = state.get_global_palette().await?;
    Ok(Json(summary))
}

async fn create_shuffle(
    State(state): State<Arc<AppState>>,
    Json(req): Json<ShuffleRequest>,
) -> AppResult<impl IntoResponse> {
    let res = state.run_shuffle(req, None).await?;
    Ok((StatusCode::CREATED, Json(res)))
}

async fn list_shuffles(State(state): State<Arc<AppState>>) -> AppResult<impl IntoResponse> {
    let sessions = state.repo.list_shuffle_sessions().await?;
    let payload: Vec<_> = sessions
        .into_iter()
        .map(|(session, results)| serde_json::json!({ "session": session, "results": results }))
        .collect();
    Ok(Json(serde_json::json!({ "sessions": payload })))
}

async fn get_shuffle(
    State(state): State<Arc<AppState>>,
    Path(id): Path<Uuid>,
) -> AppResult<impl IntoResponse> {
    let (session, results) = state
        .repo
        .get_shuffle_session(id)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("Shuffle session {id} not found")))?;
    Ok(Json(serde_json::json!({
        "session": session,
        "results": results,
    })))
}

async fn ai_interpret(
    State(state): State<Arc<AppState>>,
    Json(req): Json<AiInterpretRequest>,
) -> AppResult<impl IntoResponse> {
    let res = state.interpret_ai_prompt(&req.prompt).await;
    Ok(Json(res))
}

async fn ai_shuffle(
    State(state): State<Arc<AppState>>,
    Json(req): Json<AiShuffleRequest>,
) -> AppResult<impl IntoResponse> {
    let res = state.run_ai_shuffle(req).await?;
    Ok((StatusCode::CREATED, Json(res)))
}

async fn regenerate_shuffle(
    State(state): State<Arc<AppState>>,
    Json(req): Json<RegenerateRequest>,
) -> AppResult<impl IntoResponse> {
    let res = state.regenerate_shuffle(req).await?;
    Ok(Json(res))
}

async fn optimize_shuffle(
    State(state): State<Arc<AppState>>,
    Json(req): Json<OptimizeExistingRequest>,
) -> AppResult<impl IntoResponse> {
    let res = state.optimize_existing(req).await?;
    Ok(Json(res))
}

async fn manual_shuffle(
    State(state): State<Arc<AppState>>,
    Json(req): Json<ManualShuffleRequest>,
) -> AppResult<impl IntoResponse> {
    let res = state.save_manual_shuffle(req).await?;
    Ok(Json(res))
}

#[derive(Debug, Deserialize)]
struct ExportQuery {
    format: Option<String>,
}

async fn export_shuffle(
    State(state): State<Arc<AppState>>,
    Path(id): Path<Uuid>,
    Query(query): Query<ExportQuery>,
) -> AppResult<Response> {
    let payload = state.build_export_payload(id).await?;
    if query.format.as_deref() == Some("csv") {
        let mut csv = String::from("position,image_id,filename,width,height,average_color,color_category,brightness,saturation\n");
        if let Some(arr) = payload["arranged_photos"].as_array() {
            for item in arr {
                csv.push_str(&format!(
                    "{},{},\"{}\",{},{},{},{},{},{}\n",
                    item["position"],
                    item["image_id"].as_str().unwrap_or(""),
                    item["filename"].as_str().unwrap_or("").replace('"', "\"\""),
                    item["width"],
                    item["height"],
                    item["average_color"].as_str().unwrap_or(""),
                    item["color_category"].as_str().unwrap_or(""),
                    item["brightness"],
                    item["saturation"],
                ));
            }
        }
        return Ok((
            [
                (header::CONTENT_TYPE, "text/csv; charset=utf-8"),
                (
                    header::CONTENT_DISPOSITION,
                    "attachment; filename=\"shuffle-export.csv\"",
                ),
            ],
            csv,
        )
            .into_response());
    }

    Ok((
        [(header::CONTENT_TYPE, "application/json")],
        serde_json::to_string_pretty(&payload).unwrap_or_default(),
    )
        .into_response())
}

async fn list_presets(State(state): State<Arc<AppState>>) -> AppResult<impl IntoResponse> {
    let presets = state.repo.list_presets().await?;
    Ok(Json(serde_json::json!({ "presets": presets })))
}

async fn create_preset(
    State(state): State<Arc<AppState>>,
    Json(req): Json<CreatePresetRequest>,
) -> AppResult<impl IntoResponse> {
    let preset = state.create_preset(req).await?;
    Ok((StatusCode::CREATED, Json(preset)))
}

async fn delete_preset(
    State(state): State<Arc<AppState>>,
    Path(id): Path<Uuid>,
) -> AppResult<impl IntoResponse> {
    let deleted = state.repo.delete_preset(id).await?;
    if !deleted {
        return Err(AppError::NotFound(format!("Preset {id} not found")));
    }
    Ok(Json(serde_json::json!({ "deleted": id })))
}

#[derive(Debug, Deserialize)]
struct CreateCollectionRequest {
    name: String,
    description: Option<String>,
}

async fn list_collections(State(state): State<Arc<AppState>>) -> AppResult<impl IntoResponse> {
    let collections = state.repo.list_collections().await?;
    Ok(Json(serde_json::json!({ "collections": collections })))
}

async fn create_collection(
    State(state): State<Arc<AppState>>,
    Json(req): Json<CreateCollectionRequest>,
) -> AppResult<impl IntoResponse> {
    let col = state.create_collection(req.name, req.description).await?;
    Ok((StatusCode::CREATED, Json(col)))
}
