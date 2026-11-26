use std::{
    collections::HashMap,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use chrono::Utc;
use tokio::sync::{RwLock, Semaphore};
use uuid::Uuid;

use crate::{
    ai_engine::AiInterpreterService,
    color_engine::ciede2000,
    config::AppConfig,
    database::MetadataRepository,
    error::{AppError, AppResult},
    image_engine::{analyze_bytes, decode_thumbnail_and_sample, analyze_rgb_sample, sha256_hex},
    models::{
        ai::{AiInterpretResponse, AiShuffleRequest, AiShuffleResponse},
        color::{
            CategoryCount, ColorCategory, ColorTemperature, DominantColor, GlobalPaletteSummary,
            ImageColorProfile, TemperatureCounts,
        },
        image::{
            AnalysisJob, Collection, DuplicateUploadInfo, ImageRecord, ImageWithProfile, JobStatus,
            UploadFailure, UploadResponse,
        },
        shuffle::{
            CreatePresetRequest, ManualShuffleRequest, OptimizeExistingRequest, RegenerateRequest,
            SavedPreset, ShuffleRequest, ShuffleSession, ShuffleSessionResponse,
        },
    },
    shuffle_engine::{evaluate_existing_order, generate_arrangements},
    storage::StorageBackend,
};

pub struct UploadedFileInput {
    pub filename: String,
    pub bytes: Vec<u8>,
}

struct JobEntry {
    job: AnalysisJob,
    cancelled: Arc<AtomicBool>,
}

pub struct AppState {
    pub config: AppConfig,
    pub repo: Arc<dyn MetadataRepository>,
    pub storage: Arc<dyn StorageBackend>,
    pub ai_service: Arc<AiInterpreterService>,
    profile_cache: Arc<RwLock<HashMap<Uuid, ImageColorProfile>>>,
    jobs: Arc<RwLock<HashMap<Uuid, JobEntry>>>,
    analysis_semaphore: Arc<Semaphore>,
}

impl AppState {
    pub async fn new(
        config: AppConfig,
        repo: Arc<dyn MetadataRepository>,
        storage: Arc<dyn StorageBackend>,
    ) -> AppResult<Self> {
        let existing_profiles = repo.list_color_profiles().await?;
        let mut cache = HashMap::with_capacity(existing_profiles.len());
        for p in existing_profiles {
            cache.insert(p.image_id, p);
        }

        let ai_service = Arc::new(AiInterpreterService::from_config(&config));
        let concurrency = config.analysis_concurrency.max(1);

        Ok(Self {
            config,
            repo,
            storage,
            ai_service,
            profile_cache: Arc::new(RwLock::new(cache)),
            jobs: Arc::new(RwLock::new(HashMap::new())),
            analysis_semaphore: Arc::new(Semaphore::new(concurrency)),
        })
    }

    pub fn to_image_with_profile(
        &self,
        image: ImageRecord,
        profile: Option<ImageColorProfile>,
    ) -> ImageWithProfile {
        let id = image.id;
        ImageWithProfile {
            image,
            color_profile: profile,
            thumbnail_url: format!("/api/images/{id}/thumbnail"),
            file_url: format!("/api/images/{id}/file"),
        }
    }

    pub async fn handle_upload(
        &self,
        files: Vec<UploadedFileInput>,
        collection_id: Option<Uuid>,
        auto_analyze: bool,
    ) -> AppResult<UploadResponse> {
        if files.is_empty() {
            return Err(AppError::BadRequest("No files provided in upload".into()));
        }
        if files.len() > self.config.max_upload_files {
            return Err(AppError::PayloadTooLarge(format!(
                "Batch exceeds MAX_UPLOAD_FILES ({})",
                self.config.max_upload_files
            )));
        }

        let mut uploaded = Vec::new();
        let mut duplicates = Vec::new();
        let mut failures = Vec::new();
        let mut new_ids_for_analysis = Vec::new();

        for file in files {
            let safe_name = sanitize_filename(&file.filename);
            if file.bytes.is_empty() {
                failures.push(UploadFailure {
                    filename: safe_name,
                    reason: "Empty file".into(),
                });
                continue;
            }
            if file.bytes.len() > self.config.max_file_size_bytes {
                failures.push(UploadFailure {
                    filename: safe_name,
                    reason: format!(
                        "File exceeds maximum size limit of {} MB",
                        self.config.max_file_size_bytes / (1024 * 1024)
                    ),
                });
                continue;
            }

            let file_hash = sha256_hex(&file.bytes);
            if let Some(existing) = self.repo.find_image_by_hash(&file_hash).await? {
                duplicates.push(DuplicateUploadInfo {
                    filename: safe_name,
                    existing_image_id: existing.id,
                    file_hash,
                });
                continue;
            }

            let thumb_max = self.config.thumbnail_max_dim;
            let analysis_max = self.config.analysis_max_dim;
            let raw_len = file.bytes.len() as u64;
            let image_id = Uuid::new_v4();

            // Decode one image at a time in blocking pool so peak memory stays bounded
            let bytes_arc = Arc::new(file.bytes);
            let bytes_for_decode = Arc::clone(&bytes_arc);
            let decoded = match tokio::task::spawn_blocking(move || {
                decode_thumbnail_and_sample(&bytes_for_decode, thumb_max, analysis_max)
            })
            .await
            {
                Ok(Ok(d)) => d,
                Ok(Err(e)) => {
                    failures.push(UploadFailure {
                        filename: safe_name,
                        reason: e.to_string(),
                    });
                    continue;
                }
                Err(e) => {
                    failures.push(UploadFailure {
                        filename: safe_name,
                        reason: format!("Worker panic: {e}"),
                    });
                    continue;
                }
            };

            let ext = match decoded.format {
                image::ImageFormat::Jpeg => "jpg",
                image::ImageFormat::Png => "png",
                image::ImageFormat::WebP => "webp",
                image::ImageFormat::Gif => "gif",
                image::ImageFormat::Bmp => "bmp",
                image::ImageFormat::Tiff => "tiff",
                _ => "img",
            };

            let storage_path = self
                .storage
                .save_original(image_id, ext, &bytes_arc)
                .await?;
            let thumbnail_path = self
                .storage
                .save_thumbnail(image_id, &decoded.thumbnail_jpeg)
                .await?;

            // Analyze directly from the already-decoded small RGB buffer if auto_analyze & small batch,
            // or queue async job for larger batches!
            let aspect_ratio = if decoded.height > 0 {
                decoded.width as f64 / decoded.height as f64
            } else {
                1.0
            };

            let record = ImageRecord {
                id: image_id,
                original_filename: safe_name,
                mime_type: decoded.mime_type,
                storage_path,
                thumbnail_path,
                file_hash,
                width: decoded.width,
                height: decoded.height,
                aspect_ratio,
                file_size: raw_len,
                collection_id,
                uploaded_at: Utc::now(),
            };

            self.repo.insert_image(record.clone()).await?;

            let mut profile_opt = None;
            if auto_analyze {
                let sample_rgb = decoded.analysis_rgb;
                let w = decoded.width;
                let h = decoded.height;
                let prof = tokio::task::spawn_blocking(move || {
                    analyze_rgb_sample(image_id, &sample_rgb, w, h)
                })
                .await
                .map_err(|e| AppError::ImageProcessing(format!("Analysis task failed: {e}")))?;

                self.repo.upsert_color_profile(prof.clone()).await?;
                self.profile_cache.write().await.insert(image_id, prof.clone());
                profile_opt = Some(prof);
            } else {
                new_ids_for_analysis.push(image_id);
            }

            uploaded.push(self.to_image_with_profile(record, profile_opt));
        }

        let analysis_job_id = if !new_ids_for_analysis.is_empty() {
            let job = self
                .start_analysis_job(Some(new_ids_for_analysis), false)
                .await?;
            Some(job.id)
        } else {
            None
        };

        let total_images = self.repo.count_images().await?;

        Ok(UploadResponse {
            uploaded,
            duplicates,
            failures,
            analysis_job_id,
            total_images,
        })
    }

    pub async fn list_images_with_profiles(
        &self,
        collection_id: Option<Uuid>,
        category_filter: Option<ColorCategory>,
        temperature_filter: Option<ColorTemperature>,
        search_query: Option<&str>,
    ) -> AppResult<Vec<ImageWithProfile>> {
        let images = self.repo.list_images(collection_id).await?;
        let cache = self.profile_cache.read().await;
        let query_lower = search_query.map(|s| s.trim().to_lowercase()).filter(|s| !s.is_empty());

        let mut out = Vec::with_capacity(images.len());
        for img in images {
            if let Some(ref q) = query_lower
                && !img.original_filename.to_lowercase().contains(q)
            {
                continue;
            }
            let prof = cache.get(&img.id).cloned();
            if let Some(cat) = category_filter {
                match &prof {
                    Some(p) if p.color_category == cat => {}
                    _ => continue,
                }
            }
            if let Some(temp) = temperature_filter {
                match &prof {
                    Some(p) if p.color_temperature == temp => {}
                    _ => continue,
                }
            }
            out.push(self.to_image_with_profile(img, prof));
        }
        Ok(out)
    }

    pub async fn get_image_with_profile(&self, id: Uuid) -> AppResult<ImageWithProfile> {
        let img = self
            .repo
            .get_image(id)
            .await?
            .ok_or_else(|| AppError::NotFound(format!("Image {id} not found")))?;
        let prof = self.get_or_load_profile(id).await?;
        Ok(self.to_image_with_profile(img, prof))
    }

    async fn get_or_load_profile(&self, image_id: Uuid) -> AppResult<Option<ImageColorProfile>> {
        if let Some(cached) = self.profile_cache.read().await.get(&image_id).cloned() {
            return Ok(Some(cached));
        }
        if let Some(loaded) = self.repo.get_color_profile(image_id).await? {
            self.profile_cache
                .write()
                .await
                .insert(image_id, loaded.clone());
            return Ok(Some(loaded));
        }
        Ok(None)
    }

    pub async fn delete_image(&self, id: Uuid) -> AppResult<()> {
        let removed = self
            .repo
            .delete_image(id)
            .await?
            .ok_or_else(|| AppError::NotFound(format!("Image {id} not found")))?;
        self.profile_cache.write().await.remove(&id);
        let _ = self.storage.delete_file(&removed.storage_path).await;
        let _ = self.storage.delete_file(&removed.thumbnail_path).await;
        Ok(())
    }

    pub async fn start_analysis_job(
        &self,
        image_ids: Option<Vec<Uuid>>,
        force: bool,
    ) -> AppResult<AnalysisJob> {
        let target_records: Vec<ImageRecord> = match image_ids {
            Some(ids) => {
                let mut list = Vec::with_capacity(ids.len());
                for id in ids {
                    if let Some(rec) = self.repo.get_image(id).await? {
                        list.push(rec);
                    }
                }
                list
            }
            None => self.repo.list_images(None).await?,
        };

        let job_id = Uuid::new_v4();
        let now = Utc::now();
        let job = AnalysisJob {
            id: job_id,
            status: JobStatus::Queued,
            total: target_records.len(),
            processed: 0,
            skipped_cached: 0,
            failed: 0,
            message: Some("Queued for color analysis".into()),
            created_at: now,
            updated_at: now,
        };
        let cancelled = Arc::new(AtomicBool::new(false));
        self.jobs.write().await.insert(
            job_id,
            JobEntry {
                job: job.clone(),
                cancelled: Arc::clone(&cancelled),
            },
        );

        let repo = Arc::clone(&self.repo);
        let storage = Arc::clone(&self.storage);
        let cache = Arc::clone(&self.profile_cache);
        let jobs = Arc::clone(&self.jobs);
        let semaphore = Arc::clone(&self.analysis_semaphore);
        let analysis_max_dim = self.config.analysis_max_dim;

        tokio::spawn(async move {
            {
                let mut guard = jobs.write().await;
                if let Some(entry) = guard.get_mut(&job_id) {
                    entry.job.status = JobStatus::Running;
                    entry.job.message = Some("Analyzing image colors...".into());
                    entry.job.updated_at = Utc::now();
                }
            }

            let mut handles = Vec::with_capacity(target_records.len());
            for rec in target_records {
                let repo = Arc::clone(&repo);
                let storage = Arc::clone(&storage);
                let cache = Arc::clone(&cache);
                let jobs = Arc::clone(&jobs);
                let sem = Arc::clone(&semaphore);
                let cancel_flag = Arc::clone(&cancelled);

                handles.push(tokio::spawn(async move {
                    if cancel_flag.load(Ordering::Relaxed) {
                        return;
                    }

                    if !force && cache.read().await.contains_key(&rec.id) {
                        let mut guard = jobs.write().await;
                        if let Some(entry) = guard.get_mut(&job_id) {
                            entry.job.processed += 1;
                            entry.job.skipped_cached += 1;
                            entry.job.updated_at = Utc::now();
                        }
                        return;
                    }

                    let Ok(_permit) = sem.acquire().await else {
                        return;
                    };
                    if cancel_flag.load(Ordering::Relaxed) {
                        return;
                    }

                    let res = match storage.read_file(&rec.storage_path).await {
                        Ok(bytes) => {
                            let img_id = rec.id;
                            tokio::task::spawn_blocking(move || {
                                analyze_bytes(img_id, &bytes, analysis_max_dim)
                            })
                            .await
                            .map_err(|e| AppError::ImageProcessing(e.to_string()))
                            .and_then(|r| r)
                        }
                        Err(e) => Err(e),
                    };

                    match res {
                        Ok((_w, _h, profile)) => {
                            let _ = repo.upsert_color_profile(profile.clone()).await;
                            cache.write().await.insert(rec.id, profile);
                            let mut guard = jobs.write().await;
                            if let Some(entry) = guard.get_mut(&job_id) {
                                entry.job.processed += 1;
                                entry.job.updated_at = Utc::now();
                            }
                        }
                        Err(e) => {
                            tracing::warn!(image_id = %rec.id, error = %e, "Image analysis failed");
                            let mut guard = jobs.write().await;
                            if let Some(entry) = guard.get_mut(&job_id) {
                                entry.job.processed += 1;
                                entry.job.failed += 1;
                                entry.job.updated_at = Utc::now();
                            }
                        }
                    }
                }));
            }

            for h in handles {
                let _ = h.await;
            }

            let mut guard = jobs.write().await;
            if let Some(entry) = guard.get_mut(&job_id) {
                if cancelled.load(Ordering::Relaxed) {
                    entry.job.status = JobStatus::Cancelled;
                    entry.job.message = Some("Analysis job cancelled".into());
                } else {
                    entry.job.status = JobStatus::Completed;
                    entry.job.message = Some(format!(
                        "Completed {} images ({} cached, {} failed)",
                        entry.job.processed, entry.job.skipped_cached, entry.job.failed
                    ));
                }
                entry.job.updated_at = Utc::now();
            }
        });

        Ok(job)
    }

    pub async fn get_job(&self, id: Uuid) -> AppResult<AnalysisJob> {
        self.jobs
            .read()
            .await
            .get(&id)
            .map(|e| e.job.clone())
            .ok_or_else(|| AppError::NotFound(format!("Job {id} not found")))
    }

    pub async fn cancel_job(&self, id: Uuid) -> AppResult<AnalysisJob> {
        let mut guard = self.jobs.write().await;
        let entry = guard
            .get_mut(&id)
            .ok_or_else(|| AppError::NotFound(format!("Job {id} not found")))?;
        entry.cancelled.store(true, Ordering::Relaxed);
        entry.job.status = JobStatus::Cancelled;
        entry.job.message = Some("Cancellation requested".into());
        entry.job.updated_at = Utc::now();
        Ok(entry.job.clone())
    }

    pub async fn get_global_palette(&self) -> AppResult<GlobalPaletteSummary> {
        let profiles: Vec<ImageColorProfile> =
            self.profile_cache.read().await.values().cloned().collect();
        let total_analyzed = profiles.len();

        let mut cat_map: HashMap<ColorCategory, usize> = HashMap::new();
        let mut temp_counts = TemperatureCounts {
            warm: 0,
            cool: 0,
            neutral: 0,
        };
        let mut bright_hist = vec![0usize; 10];
        let mut sat_hist = vec![0usize; 10];
        let mut merged_palette: Vec<DominantColor> = Vec::new();

        for p in &profiles {
            *cat_map.entry(p.color_category).or_insert(0) += 1;
            match p.color_temperature {
                ColorTemperature::Warm => temp_counts.warm += 1,
                ColorTemperature::Cool => temp_counts.cool += 1,
                ColorTemperature::Neutral => temp_counts.neutral += 1,
            }
            let b_bin = ((p.brightness * 10.0).floor() as usize).min(9);
            let s_bin = ((p.saturation * 10.0).floor() as usize).min(9);
            bright_hist[b_bin] += 1;
            sat_hist[s_bin] += 1;

            for dom in &p.dominant_colors {
                if let Some(existing) = merged_palette
                    .iter_mut()
                    .find(|m| ciede2000(m.lab, dom.lab) < 12.0)
                {
                    existing.percentage += dom.percentage;
                } else {
                    merged_palette.push(dom.clone());
                }
            }
        }

        merged_palette.sort_by(|a, b| {
            b.percentage
                .partial_cmp(&a.percentage)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        merged_palette.truncate(16);
        let pct_sum: f64 = merged_palette.iter().map(|d| d.percentage).sum();
        if pct_sum > 0.0 {
            for d in &mut merged_palette {
                d.percentage = ((d.percentage / pct_sum) * 1000.0).round() / 10.0;
            }
        }

        let mut category_counts: Vec<CategoryCount> = cat_map
            .into_iter()
            .map(|(category, count)| CategoryCount {
                category,
                count,
                percentage: if total_analyzed > 0 {
                    ((count as f64 / total_analyzed as f64) * 1000.0).round() / 10.0
                } else {
                    0.0
                },
            })
            .collect();
        category_counts.sort_by(|a, b| b.count.cmp(&a.count));

        Ok(GlobalPaletteSummary {
            total_analyzed,
            palette_colors: merged_palette,
            category_counts,
            temperature_counts: temp_counts,
            brightness_histogram: bright_hist,
            saturation_histogram: sat_hist,
        })
    }

    async fn collect_profiles_for_shuffle(
        &self,
        collection_id: Option<Uuid>,
        image_ids: Option<Vec<Uuid>>,
    ) -> AppResult<Vec<ImageColorProfile>> {
        let target_ids: Vec<Uuid> = if let Some(ids) = image_ids {
            ids
        } else {
            self.repo
                .list_images(collection_id)
                .await?
                .into_iter()
                .map(|r| r.id)
                .collect()
        };

        let mut profiles = Vec::with_capacity(target_ids.len());
        for id in target_ids {
            if let Some(p) = self.get_or_load_profile(id).await? {
                profiles.push(p);
            } else if let Some(rec) = self.repo.get_image(id).await? {
                // Analyze on-the-fly if an uploaded image wasn't analyzed yet
                let bytes = self.storage.read_file(&rec.storage_path).await?;
                let max_dim = self.config.analysis_max_dim;
                let (_, _, prof) = tokio::task::spawn_blocking(move || {
                    analyze_bytes(id, &bytes, max_dim)
                })
                .await
                .map_err(|e| AppError::ImageProcessing(e.to_string()))??;
                self.repo.upsert_color_profile(prof.clone()).await?;
                self.profile_cache.write().await.insert(id, prof.clone());
                profiles.push(prof);
            }
        }

        if profiles.is_empty() {
            return Err(AppError::Validation(
                "No analyzed images available to arrange; upload photos first".into(),
            ));
        }

        Ok(profiles)
    }

    pub async fn run_shuffle(
        &self,
        req: ShuffleRequest,
        prompt: Option<String>,
    ) -> AppResult<ShuffleSessionResponse> {
        let profiles = self
            .collect_profiles_for_shuffle(req.collection_id, req.image_ids)
            .await?;

        let session_id = Uuid::new_v4();
        let cfg = req.configuration.clone();

        let outcome = tokio::task::spawn_blocking(move || {
            generate_arrangements(session_id, &profiles, &cfg)
        })
        .await
        .map_err(|e| AppError::Internal(format!("Shuffle computation failed: {e}")))?;

        let best_score = outcome
            .results
            .first()
            .map(|r| r.result_metadata.optimization_score)
            .unwrap_or(0.0);

        let session = ShuffleSession {
            id: session_id,
            collection_id: req.collection_id,
            shuffle_mode: req.configuration.shuffle_mode,
            prompt,
            configuration: req.configuration,
            optimization_score: best_score,
            created_at: Utc::now(),
        };

        self.repo
            .save_shuffle_session(session.clone(), outcome.results.clone())
            .await?;

        Ok(ShuffleSessionResponse {
            session,
            results: outcome.results,
        })
    }

    pub async fn interpret_ai_prompt(&self, prompt: &str) -> AiInterpretResponse {
        self.ai_service.interpret(prompt).await
    }

    pub async fn run_ai_shuffle(&self, req: AiShuffleRequest) -> AppResult<AiShuffleResponse> {
        let interpretation = self.ai_service.interpret(&req.prompt).await;
        let config = req
            .override_configuration
            .unwrap_or_else(|| interpretation.configuration.clone());

        let shuffle = self
            .run_shuffle(
                ShuffleRequest {
                    collection_id: req.collection_id,
                    image_ids: req.image_ids,
                    configuration: config,
                    name: None,
                },
                Some(req.prompt),
            )
            .await?;

        Ok(AiShuffleResponse {
            interpretation,
            shuffle,
        })
    }

    pub async fn regenerate_shuffle(
        &self,
        req: RegenerateRequest,
    ) -> AppResult<ShuffleSessionResponse> {
        let (session, _) = self
            .repo
            .get_shuffle_session(req.session_id)
            .await?
            .ok_or_else(|| AppError::NotFound(format!("Shuffle session {} not found", req.session_id)))?;

        let mut cfg = session.configuration.clone();
        cfg.num_arrangements = Some(req.count.unwrap_or(2).clamp(1, 5));
        cfg.seed = Some(rand::random::<u64>());

        let profiles = self
            .collect_profiles_for_shuffle(session.collection_id, None)
            .await?;
        let sid = session.id;
        let outcome = tokio::task::spawn_blocking(move || generate_arrangements(sid, &profiles, &cfg))
            .await
            .map_err(|e| AppError::Internal(format!("Regenerate failed: {e}")))?;

        self.repo
            .append_shuffle_results(sid, outcome.results.clone())
            .await?;

        let (_, all_results) = self
            .repo
            .get_shuffle_session(sid)
            .await?
            .ok_or_else(|| AppError::NotFound("Session disappeared".into()))?;

        Ok(ShuffleSessionResponse {
            session,
            results: all_results,
        })
    }

    pub async fn optimize_existing(
        &self,
        req: OptimizeExistingRequest,
    ) -> AppResult<ShuffleSessionResponse> {
        if req.image_order.is_empty() {
            return Err(AppError::BadRequest("image_order cannot be empty".into()));
        }
        self.run_shuffle(
            ShuffleRequest {
                collection_id: None,
                image_ids: Some(req.image_order),
                configuration: req.configuration,
                name: None,
            },
            None,
        )
        .await
    }

    pub async fn save_manual_shuffle(
        &self,
        req: ManualShuffleRequest,
    ) -> AppResult<ShuffleSessionResponse> {
        if req.image_order.is_empty() {
            return Err(AppError::BadRequest("image_order cannot be empty".into()));
        }
        let cfg = req.configuration.unwrap_or_default();
        let profiles = self
            .collect_profiles_for_shuffle(None, Some(req.image_order.clone()))
            .await?;

        let session_id = req.session_id.unwrap_or_else(Uuid::new_v4);
        let refs: Vec<&ImageColorProfile> = profiles.iter().collect();
        let result = evaluate_existing_order(session_id, &refs, &cfg);

        if let Some(existing_sid) = req.session_id
            && let Some((_session, _)) = self.repo.get_shuffle_session(existing_sid).await?
        {
            self.repo
                .append_shuffle_results(existing_sid, vec![result])
                .await?;
            let (s, r) = self
                .repo
                .get_shuffle_session(existing_sid)
                .await?
                .unwrap();
            return Ok(ShuffleSessionResponse {
                session: s,
                results: r,
            });
        }

        let session = ShuffleSession {
            id: session_id,
            collection_id: None,
            shuffle_mode: cfg.shuffle_mode,
            prompt: Some("Manual arrangement".into()),
            configuration: cfg,
            optimization_score: result.result_metadata.optimization_score,
            created_at: Utc::now(),
        };
        self.repo
            .save_shuffle_session(session.clone(), vec![result.clone()])
            .await?;
        Ok(ShuffleSessionResponse {
            session,
            results: vec![result],
        })
    }

    pub async fn create_preset(&self, req: CreatePresetRequest) -> AppResult<SavedPreset> {
        if req.name.trim().is_empty() {
            return Err(AppError::Validation("Preset name cannot be empty".into()));
        }
        let preset = SavedPreset {
            id: Uuid::new_v4(),
            name: req.name.trim().to_string(),
            description: req.description,
            configuration: req.configuration,
            created_at: Utc::now(),
        };
        self.repo.save_preset(preset.clone()).await?;
        Ok(preset)
    }

    pub async fn create_collection(
        &self,
        name: String,
        description: Option<String>,
    ) -> AppResult<Collection> {
        if name.trim().is_empty() {
            return Err(AppError::Validation("Collection name cannot be empty".into()));
        }
        let col = Collection {
            id: Uuid::new_v4(),
            name: name.trim().to_string(),
            description,
            created_at: Utc::now(),
        };
        self.repo.create_collection(col.clone()).await?;
        Ok(col)
    }

    pub async fn build_export_payload(&self, session_id: Uuid) -> AppResult<serde_json::Value> {
        let (session, results) = self
            .repo
            .get_shuffle_session(session_id)
            .await?
            .ok_or_else(|| AppError::NotFound(format!("Session {session_id} not found")))?;

        let latest = results
            .last()
            .ok_or_else(|| AppError::NotFound("No results in shuffle session".into()))?;

        let mut items = Vec::with_capacity(latest.image_order.len());
        for (position, &img_id) in latest.image_order.iter().enumerate() {
            if let Some(rec) = self.repo.get_image(img_id).await? {
                let prof = self.get_or_load_profile(img_id).await?;
                items.push(serde_json::json!({
                    "position": position + 1,
                    "image_id": rec.id,
                    "filename": rec.original_filename,
                    "width": rec.width,
                    "height": rec.height,
                    "average_color": prof.as_ref().map(|p| &p.average_color),
                    "color_category": prof.as_ref().map(|p| p.color_category),
                    "brightness": prof.as_ref().map(|p| p.brightness),
                    "saturation": prof.as_ref().map(|p| p.saturation),
                }));
            }
        }

        Ok(serde_json::json!({
            "session": session,
            "result_id": latest.id,
            "optimization_score": latest.result_metadata.optimization_score,
            "average_delta_e": latest.result_metadata.average_delta_e,
            "smoothness_score": latest.result_metadata.smoothness_score,
            "color_ribbon": latest.result_metadata.color_ribbon,
            "arranged_photos": items,
        }))
    }
}

fn sanitize_filename(raw: &str) -> String {
    let base = std::path::Path::new(raw)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("upload.img");
    let cleaned: String = base
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | ' ') {
                c
            } else {
                '_'
            }
        })
        .collect();
    if cleaned.is_empty() {
        "upload.img".to_string()
    } else {
        cleaned
    }
}
