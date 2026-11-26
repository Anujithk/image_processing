use std::{collections::HashMap, path::PathBuf, sync::Arc};

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use tokio::{fs, sync::RwLock};
use tokio_postgres::{Client, NoTls};
use uuid::Uuid;

use crate::{
    error::{AppError, AppResult},
    models::{
        color::ImageColorProfile,
        image::{Collection, ImageRecord},
        shuffle::{SavedPreset, ShuffleResult, ShuffleSession},
    },
};

#[async_trait]
pub trait MetadataRepository: Send + Sync {
    fn backend_name(&self) -> &'static str;

    async fn insert_image(&self, record: ImageRecord) -> AppResult<()>;
    async fn get_image(&self, id: Uuid) -> AppResult<Option<ImageRecord>>;
    async fn find_image_by_hash(&self, hash: &str) -> AppResult<Option<ImageRecord>>;
    async fn list_images(&self, collection_id: Option<Uuid>) -> AppResult<Vec<ImageRecord>>;
    async fn delete_image(&self, id: Uuid) -> AppResult<Option<ImageRecord>>;
    async fn count_images(&self) -> AppResult<usize>;

    async fn upsert_color_profile(&self, profile: ImageColorProfile) -> AppResult<()>;
    async fn get_color_profile(&self, image_id: Uuid) -> AppResult<Option<ImageColorProfile>>;
    async fn list_color_profiles(&self) -> AppResult<Vec<ImageColorProfile>>;

    async fn create_collection(&self, collection: Collection) -> AppResult<()>;
    async fn list_collections(&self) -> AppResult<Vec<Collection>>;

    async fn save_shuffle_session(
        &self,
        session: ShuffleSession,
        results: Vec<ShuffleResult>,
    ) -> AppResult<()>;
    async fn get_shuffle_session(
        &self,
        session_id: Uuid,
    ) -> AppResult<Option<(ShuffleSession, Vec<ShuffleResult>)>>;
    async fn list_shuffle_sessions(&self) -> AppResult<Vec<(ShuffleSession, Vec<ShuffleResult>)>>;
    async fn append_shuffle_results(
        &self,
        session_id: Uuid,
        results: Vec<ShuffleResult>,
    ) -> AppResult<()>;

    async fn save_preset(&self, preset: SavedPreset) -> AppResult<()>;
    async fn list_presets(&self) -> AppResult<Vec<SavedPreset>>;
    async fn delete_preset(&self, id: Uuid) -> AppResult<bool>;
}

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
struct PersistedState {
    images: HashMap<Uuid, ImageRecord>,
    profiles: HashMap<Uuid, ImageColorProfile>,
    collections: HashMap<Uuid, Collection>,
    sessions: HashMap<Uuid, ShuffleSession>,
    results: HashMap<Uuid, Vec<ShuffleResult>>,
    presets: HashMap<Uuid, SavedPreset>,
}

/// Atomic JSON-backed repository for zero-dependency local persistence and testing.
pub struct LocalFileRepository {
    db_file: PathBuf,
    state: Arc<RwLock<PersistedState>>,
}

impl LocalFileRepository {
    pub async fn new(db_dir: PathBuf) -> AppResult<Self> {
        fs::create_dir_all(&db_dir)
            .await
            .map_err(|e| AppError::Database(format!("Failed to create db directory: {e}")))?;
        let db_file = db_dir.join("metadata.json");
        let state = if db_file.exists() {
            let raw = fs::read_to_string(&db_file)
                .await
                .map_err(|e| AppError::Database(format!("Failed to read local DB: {e}")))?;
            if raw.trim().is_empty() {
                PersistedState::default()
            } else {
                serde_json::from_str(&raw).map_err(|e| {
                    AppError::Database(format!("Corrupted local metadata DB JSON: {e}"))
                })?
            }
        } else {
            PersistedState::default()
        };

        Ok(Self {
            db_file,
            state: Arc::new(RwLock::new(state)),
        })
    }

    async fn flush(&self, snapshot: &PersistedState) -> AppResult<()> {
        let serialized = serde_json::to_string_pretty(snapshot)
            .map_err(|e| AppError::Database(format!("Failed to serialize metadata: {e}")))?;
        let tmp_path = self.db_file.with_extension("json.tmp");
        fs::write(&tmp_path, serialized)
            .await
            .map_err(|e| AppError::Database(format!("Failed to write temp DB file: {e}")))?;
        fs::rename(&tmp_path, &self.db_file)
            .await
            .map_err(|e| AppError::Database(format!("Failed to commit DB file: {e}")))?;
        Ok(())
    }
}

#[async_trait]
impl MetadataRepository for LocalFileRepository {
    fn backend_name(&self) -> &'static str {
        "local_file"
    }

    async fn insert_image(&self, record: ImageRecord) -> AppResult<()> {
        let mut guard = self.state.write().await;
        guard.images.insert(record.id, record);
        self.flush(&guard).await
    }

    async fn get_image(&self, id: Uuid) -> AppResult<Option<ImageRecord>> {
        let guard = self.state.read().await;
        Ok(guard.images.get(&id).cloned())
    }

    async fn find_image_by_hash(&self, hash: &str) -> AppResult<Option<ImageRecord>> {
        let guard = self.state.read().await;
        Ok(guard
            .images
            .values()
            .find(|img| img.file_hash == hash)
            .cloned())
    }

    async fn list_images(&self, collection_id: Option<Uuid>) -> AppResult<Vec<ImageRecord>> {
        let guard = self.state.read().await;
        let mut list: Vec<ImageRecord> = guard
            .images
            .values()
            .filter(|img| match collection_id {
                Some(cid) => img.collection_id == Some(cid),
                None => true,
            })
            .cloned()
            .collect();
        list.sort_by(|a, b| b.uploaded_at.cmp(&a.uploaded_at));
        Ok(list)
    }

    async fn delete_image(&self, id: Uuid) -> AppResult<Option<ImageRecord>> {
        let mut guard = self.state.write().await;
        let removed = guard.images.remove(&id);
        guard.profiles.remove(&id);
        if removed.is_some() {
            self.flush(&guard).await?;
        }
        Ok(removed)
    }

    async fn count_images(&self) -> AppResult<usize> {
        let guard = self.state.read().await;
        Ok(guard.images.len())
    }

    async fn upsert_color_profile(&self, profile: ImageColorProfile) -> AppResult<()> {
        let mut guard = self.state.write().await;
        guard.profiles.insert(profile.image_id, profile);
        self.flush(&guard).await
    }

    async fn get_color_profile(&self, image_id: Uuid) -> AppResult<Option<ImageColorProfile>> {
        let guard = self.state.read().await;
        Ok(guard.profiles.get(&image_id).cloned())
    }

    async fn list_color_profiles(&self) -> AppResult<Vec<ImageColorProfile>> {
        let guard = self.state.read().await;
        Ok(guard.profiles.values().cloned().collect())
    }

    async fn create_collection(&self, collection: Collection) -> AppResult<()> {
        let mut guard = self.state.write().await;
        guard.collections.insert(collection.id, collection);
        self.flush(&guard).await
    }

    async fn list_collections(&self) -> AppResult<Vec<Collection>> {
        let guard = self.state.read().await;
        let mut list: Vec<Collection> = guard.collections.values().cloned().collect();
        list.sort_by(|a, b| b.created_at.cmp(&a.created_at));
        Ok(list)
    }

    async fn save_shuffle_session(
        &self,
        session: ShuffleSession,
        results: Vec<ShuffleResult>,
    ) -> AppResult<()> {
        let mut guard = self.state.write().await;
        let sid = session.id;
        guard.sessions.insert(sid, session);
        guard.results.insert(sid, results);
        self.flush(&guard).await
    }

    async fn get_shuffle_session(
        &self,
        session_id: Uuid,
    ) -> AppResult<Option<(ShuffleSession, Vec<ShuffleResult>)>> {
        let guard = self.state.read().await;
        Ok(guard.sessions.get(&session_id).cloned().map(|s| {
            let r = guard.results.get(&session_id).cloned().unwrap_or_default();
            (s, r)
        }))
    }

    async fn list_shuffle_sessions(&self) -> AppResult<Vec<(ShuffleSession, Vec<ShuffleResult>)>> {
        let guard = self.state.read().await;
        let mut out: Vec<(ShuffleSession, Vec<ShuffleResult>)> = guard
            .sessions
            .values()
            .cloned()
            .map(|s| {
                let r = guard.results.get(&s.id).cloned().unwrap_or_default();
                (s, r)
            })
            .collect();
        out.sort_by(|a, b| b.0.created_at.cmp(&a.0.created_at));
        Ok(out)
    }

    async fn append_shuffle_results(
        &self,
        session_id: Uuid,
        results: Vec<ShuffleResult>,
    ) -> AppResult<()> {
        let mut guard = self.state.write().await;
        let entry = guard.results.entry(session_id).or_default();
        entry.extend(results);
        self.flush(&guard).await
    }

    async fn save_preset(&self, preset: SavedPreset) -> AppResult<()> {
        let mut guard = self.state.write().await;
        guard.presets.insert(preset.id, preset);
        self.flush(&guard).await
    }

    async fn list_presets(&self) -> AppResult<Vec<SavedPreset>> {
        let guard = self.state.read().await;
        let mut list: Vec<SavedPreset> = guard.presets.values().cloned().collect();
        list.sort_by(|a, b| b.created_at.cmp(&a.created_at));
        Ok(list)
    }

    async fn delete_preset(&self, id: Uuid) -> AppResult<bool> {
        let mut guard = self.state.write().await;
        let removed = guard.presets.remove(&id).is_some();
        if removed {
            self.flush(&guard).await?;
        }
        Ok(removed)
    }
}

/// PostgreSQL repository using tokio-postgres and JSONB structured columns.
pub struct PostgresRepository {
    client: Client,
}

impl PostgresRepository {
    pub async fn connect(database_url: &str) -> AppResult<Self> {
        let (client, connection) = tokio_postgres::connect(database_url, NoTls)
            .await
            .map_err(|e| AppError::Database(format!("Failed to connect to PostgreSQL: {e}")))?;

        tokio::spawn(async move {
            if let Err(e) = connection.await {
                tracing::error!(error = %e, "PostgreSQL connection error");
            }
        });

        let schema_sql = include_str!("../../migrations/001_init.sql");
        client
            .batch_execute(schema_sql)
            .await
            .map_err(|e| AppError::Database(format!("Failed to run PostgreSQL migrations: {e}")))?;

        Ok(Self { client })
    }
}

#[async_trait]
impl MetadataRepository for PostgresRepository {
    fn backend_name(&self) -> &'static str {
        "postgresql"
    }

    async fn insert_image(&self, record: ImageRecord) -> AppResult<()> {
        self.client
            .execute(
                "INSERT INTO images (id, original_filename, mime_type, storage_path, thumbnail_path, file_hash, width, height, aspect_ratio, file_size, collection_id, uploaded_at)
                 VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12)",
                &[
                    &record.id,
                    &record.original_filename,
                    &record.mime_type,
                    &record.storage_path,
                    &record.thumbnail_path,
                    &record.file_hash,
                    &(record.width as i32),
                    &(record.height as i32),
                    &record.aspect_ratio,
                    &(record.file_size as i64),
                    &record.collection_id,
                    &record.uploaded_at,
                ],
            )
            .await
            .map_err(|e| AppError::Database(format!("PG insert_image failed: {e}")))?;
        Ok(())
    }

    async fn get_image(&self, id: Uuid) -> AppResult<Option<ImageRecord>> {
        let row = self
            .client
            .query_opt(
                "SELECT id, original_filename, mime_type, storage_path, thumbnail_path, file_hash, width, height, aspect_ratio, file_size, collection_id, uploaded_at
                 FROM images WHERE id = $1",
                &[&id],
            )
            .await
            .map_err(|e| AppError::Database(format!("PG get_image failed: {e}")))?;
        Ok(row.map(|r| row_to_image(&r)))
    }

    async fn find_image_by_hash(&self, hash: &str) -> AppResult<Option<ImageRecord>> {
        let row = self
            .client
            .query_opt(
                "SELECT id, original_filename, mime_type, storage_path, thumbnail_path, file_hash, width, height, aspect_ratio, file_size, collection_id, uploaded_at
                 FROM images WHERE file_hash = $1",
                &[&hash],
            )
            .await
            .map_err(|e| AppError::Database(format!("PG find_image_by_hash failed: {e}")))?;
        Ok(row.map(|r| row_to_image(&r)))
    }

    async fn list_images(&self, collection_id: Option<Uuid>) -> AppResult<Vec<ImageRecord>> {
        let rows = match collection_id {
            Some(cid) => {
                self.client
                    .query(
                        "SELECT id, original_filename, mime_type, storage_path, thumbnail_path, file_hash, width, height, aspect_ratio, file_size, collection_id, uploaded_at
                         FROM images WHERE collection_id = $1 ORDER BY uploaded_at DESC",
                        &[&cid],
                    )
                    .await
            }
            None => {
                self.client
                    .query(
                        "SELECT id, original_filename, mime_type, storage_path, thumbnail_path, file_hash, width, height, aspect_ratio, file_size, collection_id, uploaded_at
                         FROM images ORDER BY uploaded_at DESC",
                        &[],
                    )
                    .await
            }
        }
        .map_err(|e| AppError::Database(format!("PG list_images failed: {e}")))?;

        Ok(rows.iter().map(row_to_image).collect())
    }

    async fn delete_image(&self, id: Uuid) -> AppResult<Option<ImageRecord>> {
        let existing = self.get_image(id).await?;
        if existing.is_some() {
            self.client
                .execute("DELETE FROM images WHERE id = $1", &[&id])
                .await
                .map_err(|e| AppError::Database(format!("PG delete_image failed: {e}")))?;
        }
        Ok(existing)
    }

    async fn count_images(&self) -> AppResult<usize> {
        let row = self
            .client
            .query_one("SELECT COUNT(*) FROM images", &[])
            .await
            .map_err(|e| AppError::Database(format!("PG count_images failed: {e}")))?;
        let cnt: i64 = row.get(0);
        Ok(cnt.max(0) as usize)
    }

    async fn upsert_color_profile(&self, p: ImageColorProfile) -> AppResult<()> {
        let dom = serde_json::to_value(&p.dominant_colors).unwrap();
        let sec = serde_json::to_value(&p.secondary_colors).unwrap();
        let avg_rgb = serde_json::to_value(&p.average_rgb).unwrap();
        let avg_hsv = serde_json::to_value(&p.average_hsv).unwrap();
        let avg_hsl = serde_json::to_value(&p.average_hsl).unwrap();
        let avg_lab = serde_json::to_value(&p.average_lab).unwrap();
        let cat = p.color_category.as_str().to_string();
        let temp = serde_json::to_string(&p.color_temperature)
            .unwrap()
            .trim_matches('"')
            .to_string();
        let chars = serde_json::to_value(&p.characteristics).unwrap();
        let hue_dist = serde_json::to_value(&p.hue_distribution).unwrap();
        let hist = serde_json::to_value(&p.color_histogram).unwrap();
        let props = serde_json::to_value(&p.proportions).unwrap();
        let emb = serde_json::to_value(&p.embedding).unwrap();
        let hints = serde_json::to_value(&p.visual_hints).unwrap();

        self.client
            .execute(
                "INSERT INTO image_color_profiles (
                    id, image_id, dominant_colors, secondary_colors, average_color,
                    average_rgb, average_hsv, average_hsl, average_lab,
                    brightness, saturation, hue, color_category, color_temperature,
                    characteristics, hue_distribution, color_histogram, proportions,
                    embedding, visual_hints, aspect_ratio, analyzed_at
                 ) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15,$16,$17,$18,$19,$20,$21,$22)
                 ON CONFLICT (image_id) DO UPDATE SET
                    dominant_colors = EXCLUDED.dominant_colors,
                    secondary_colors = EXCLUDED.secondary_colors,
                    average_color = EXCLUDED.average_color,
                    average_rgb = EXCLUDED.average_rgb,
                    average_hsv = EXCLUDED.average_hsv,
                    average_hsl = EXCLUDED.average_hsl,
                    average_lab = EXCLUDED.average_lab,
                    brightness = EXCLUDED.brightness,
                    saturation = EXCLUDED.saturation,
                    hue = EXCLUDED.hue,
                    color_category = EXCLUDED.color_category,
                    color_temperature = EXCLUDED.color_temperature,
                    characteristics = EXCLUDED.characteristics,
                    hue_distribution = EXCLUDED.hue_distribution,
                    color_histogram = EXCLUDED.color_histogram,
                    proportions = EXCLUDED.proportions,
                    embedding = EXCLUDED.embedding,
                    visual_hints = EXCLUDED.visual_hints,
                    aspect_ratio = EXCLUDED.aspect_ratio,
                    analyzed_at = EXCLUDED.analyzed_at",
                &[
                    &p.id,
                    &p.image_id,
                    &dom,
                    &sec,
                    &p.average_color,
                    &avg_rgb,
                    &avg_hsv,
                    &avg_hsl,
                    &avg_lab,
                    &p.brightness,
                    &p.saturation,
                    &p.hue,
                    &cat,
                    &temp,
                    &chars,
                    &hue_dist,
                    &hist,
                    &props,
                    &emb,
                    &hints,
                    &p.aspect_ratio,
                    &p.analyzed_at,
                ],
            )
            .await
            .map_err(|e| AppError::Database(format!("PG upsert_color_profile failed: {e}")))?;
        Ok(())
    }

    async fn get_color_profile(&self, image_id: Uuid) -> AppResult<Option<ImageColorProfile>> {
        let row = self
            .client
            .query_opt(
                "SELECT id, image_id, dominant_colors, secondary_colors, average_color,
                        average_rgb, average_hsv, average_hsl, average_lab,
                        brightness, saturation, hue, color_category, color_temperature,
                        characteristics, hue_distribution, color_histogram, proportions,
                        embedding, visual_hints, aspect_ratio, analyzed_at
                 FROM image_color_profiles WHERE image_id = $1",
                &[&image_id],
            )
            .await
            .map_err(|e| AppError::Database(format!("PG get_color_profile failed: {e}")))?;
        row.map(|r| row_to_profile(&r)).transpose()
    }

    async fn list_color_profiles(&self) -> AppResult<Vec<ImageColorProfile>> {
        let rows = self
            .client
            .query(
                "SELECT id, image_id, dominant_colors, secondary_colors, average_color,
                        average_rgb, average_hsv, average_hsl, average_lab,
                        brightness, saturation, hue, color_category, color_temperature,
                        characteristics, hue_distribution, color_histogram, proportions,
                        embedding, visual_hints, aspect_ratio, analyzed_at
                 FROM image_color_profiles",
                &[],
            )
            .await
            .map_err(|e| AppError::Database(format!("PG list_color_profiles failed: {e}")))?;
        rows.iter().map(row_to_profile).collect()
    }

    async fn create_collection(&self, collection: Collection) -> AppResult<()> {
        self.client
            .execute(
                "INSERT INTO collections (id, name, description, created_at) VALUES ($1,$2,$3,$4)",
                &[
                    &collection.id,
                    &collection.name,
                    &collection.description,
                    &collection.created_at,
                ],
            )
            .await
            .map_err(|e| AppError::Database(format!("PG create_collection failed: {e}")))?;
        Ok(())
    }

    async fn list_collections(&self) -> AppResult<Vec<Collection>> {
        let rows = self
            .client
            .query(
                "SELECT id, name, description, created_at FROM collections ORDER BY created_at DESC",
                &[],
            )
            .await
            .map_err(|e| AppError::Database(format!("PG list_collections failed: {e}")))?;
        Ok(rows
            .iter()
            .map(|r| Collection {
                id: r.get(0),
                name: r.get(1),
                description: r.get(2),
                created_at: r.get(3),
            })
            .collect())
    }

    async fn save_shuffle_session(
        &self,
        session: ShuffleSession,
        results: Vec<ShuffleResult>,
    ) -> AppResult<()> {
        let mode_str = serde_json::to_string(&session.shuffle_mode)
            .unwrap()
            .trim_matches('"')
            .to_string();
        let cfg_val = serde_json::to_value(&session.configuration).unwrap();
        self.client
            .execute(
                "INSERT INTO shuffle_sessions (id, collection_id, shuffle_mode, prompt, configuration, optimization_score, created_at)
                 VALUES ($1,$2,$3,$4,$5,$6,$7)",
                &[
                    &session.id,
                    &session.collection_id,
                    &mode_str,
                    &session.prompt,
                    &cfg_val,
                    &session.optimization_score,
                    &session.created_at,
                ],
            )
            .await
            .map_err(|e| AppError::Database(format!("PG save_shuffle_session failed: {e}")))?;

        self.append_shuffle_results(session.id, results).await
    }

    async fn get_shuffle_session(
        &self,
        session_id: Uuid,
    ) -> AppResult<Option<(ShuffleSession, Vec<ShuffleResult>)>> {
        let row = self
            .client
            .query_opt(
                "SELECT id, collection_id, shuffle_mode, prompt, configuration, optimization_score, created_at
                 FROM shuffle_sessions WHERE id = $1",
                &[&session_id],
            )
            .await
            .map_err(|e| AppError::Database(format!("PG get_shuffle_session failed: {e}")))?;

        let Some(r) = row else {
            return Ok(None);
        };
        let session = row_to_session(&r)?;
        let res_rows = self
            .client
            .query(
                "SELECT id, session_id, image_order, result_metadata, created_at
                 FROM shuffle_results WHERE session_id = $1 ORDER BY created_at ASC",
                &[&session_id],
            )
            .await
            .map_err(|e| AppError::Database(format!("PG get_shuffle_results failed: {e}")))?;
        let results = res_rows
            .iter()
            .map(row_to_result)
            .collect::<AppResult<Vec<_>>>()?;
        Ok(Some((session, results)))
    }

    async fn list_shuffle_sessions(&self) -> AppResult<Vec<(ShuffleSession, Vec<ShuffleResult>)>> {
        let rows = self
            .client
            .query(
                "SELECT id, collection_id, shuffle_mode, prompt, configuration, optimization_score, created_at
                 FROM shuffle_sessions ORDER BY created_at DESC LIMIT 50",
                &[],
            )
            .await
            .map_err(|e| AppError::Database(format!("PG list_shuffle_sessions failed: {e}")))?;
        let mut out = Vec::with_capacity(rows.len());
        for r in &rows {
            let s = row_to_session(r)?;
            if let Some(pair) = self.get_shuffle_session(s.id).await? {
                out.push(pair);
            }
        }
        Ok(out)
    }

    async fn append_shuffle_results(
        &self,
        _session_id: Uuid,
        results: Vec<ShuffleResult>,
    ) -> AppResult<()> {
        for res in results {
            let order_val = serde_json::to_value(&res.image_order).unwrap();
            let meta_val = serde_json::to_value(&res.result_metadata).unwrap();
            self.client
                .execute(
                    "INSERT INTO shuffle_results (id, session_id, image_order, result_metadata, created_at)
                     VALUES ($1,$2,$3,$4,$5)",
                    &[
                        &res.id,
                        &res.session_id,
                        &order_val,
                        &meta_val,
                        &res.created_at,
                    ],
                )
                .await
                .map_err(|e| AppError::Database(format!("PG append_shuffle_results failed: {e}")))?;
        }
        Ok(())
    }

    async fn save_preset(&self, preset: SavedPreset) -> AppResult<()> {
        let cfg_val = serde_json::to_value(&preset.configuration).unwrap();
        self.client
            .execute(
                "INSERT INTO saved_presets (id, name, description, configuration, created_at)
                 VALUES ($1,$2,$3,$4,$5)",
                &[
                    &preset.id,
                    &preset.name,
                    &preset.description,
                    &cfg_val,
                    &preset.created_at,
                ],
            )
            .await
            .map_err(|e| AppError::Database(format!("PG save_preset failed: {e}")))?;
        Ok(())
    }

    async fn list_presets(&self) -> AppResult<Vec<SavedPreset>> {
        let rows = self
            .client
            .query(
                "SELECT id, name, description, configuration, created_at FROM saved_presets ORDER BY created_at DESC",
                &[],
            )
            .await
            .map_err(|e| AppError::Database(format!("PG list_presets failed: {e}")))?;
        rows.iter()
            .map(|r| {
                let cfg_val: serde_json::Value = r.get(3);
                let configuration = serde_json::from_value(cfg_val)
                    .map_err(|e| AppError::Database(format!("Invalid preset JSON: {e}")))?;
                Ok(SavedPreset {
                    id: r.get(0),
                    name: r.get(1),
                    description: r.get(2),
                    configuration,
                    created_at: r.get(4),
                })
            })
            .collect()
    }

    async fn delete_preset(&self, id: Uuid) -> AppResult<bool> {
        let affected = self
            .client
            .execute("DELETE FROM saved_presets WHERE id = $1", &[&id])
            .await
            .map_err(|e| AppError::Database(format!("PG delete_preset failed: {e}")))?;
        Ok(affected > 0)
    }
}

fn row_to_image(r: &tokio_postgres::Row) -> ImageRecord {
    let w: i32 = r.get(6);
    let h: i32 = r.get(7);
    let sz: i64 = r.get(9);
    ImageRecord {
        id: r.get(0),
        original_filename: r.get(1),
        mime_type: r.get(2),
        storage_path: r.get(3),
        thumbnail_path: r.get(4),
        file_hash: r.get(5),
        width: w.max(0) as u32,
        height: h.max(0) as u32,
        aspect_ratio: r.get(8),
        file_size: sz.max(0) as u64,
        collection_id: r.get(10),
        uploaded_at: r.get(11),
    }
}

fn row_to_profile(r: &tokio_postgres::Row) -> AppResult<ImageColorProfile> {
    let parse = |idx: usize| -> AppResult<serde_json::Value> { Ok(r.get(idx)) };
    let cat_str: String = r.get(12);
    let temp_str: String = r.get(13);
    Ok(ImageColorProfile {
        id: r.get(0),
        image_id: r.get(1),
        dominant_colors: serde_json::from_value(parse(2)?).map_err(|e| AppError::Database(e.to_string()))?,
        secondary_colors: serde_json::from_value(parse(3)?).map_err(|e| AppError::Database(e.to_string()))?,
        average_color: r.get(4),
        average_rgb: serde_json::from_value(parse(5)?).map_err(|e| AppError::Database(e.to_string()))?,
        average_hsv: serde_json::from_value(parse(6)?).map_err(|e| AppError::Database(e.to_string()))?,
        average_hsl: serde_json::from_value(parse(7)?).map_err(|e| AppError::Database(e.to_string()))?,
        average_lab: serde_json::from_value(parse(8)?).map_err(|e| AppError::Database(e.to_string()))?,
        brightness: r.get(9),
        saturation: r.get(10),
        hue: r.get(11),
        color_category: serde_json::from_value(serde_json::Value::String(cat_str))
            .map_err(|e| AppError::Database(e.to_string()))?,
        color_temperature: serde_json::from_value(serde_json::Value::String(temp_str))
            .map_err(|e| AppError::Database(e.to_string()))?,
        characteristics: serde_json::from_value(parse(14)?).map_err(|e| AppError::Database(e.to_string()))?,
        hue_distribution: serde_json::from_value(parse(15)?).map_err(|e| AppError::Database(e.to_string()))?,
        color_histogram: serde_json::from_value(parse(16)?).map_err(|e| AppError::Database(e.to_string()))?,
        proportions: serde_json::from_value(parse(17)?).map_err(|e| AppError::Database(e.to_string()))?,
        embedding: serde_json::from_value(parse(18)?).map_err(|e| AppError::Database(e.to_string()))?,
        visual_hints: serde_json::from_value(parse(19)?).map_err(|e| AppError::Database(e.to_string()))?,
        aspect_ratio: r.get(20),
        analyzed_at: r.get(21),
    })
}

fn row_to_session(r: &tokio_postgres::Row) -> AppResult<ShuffleSession> {
    let mode_str: String = r.get(2);
    let cfg_val: serde_json::Value = r.get(4);
    Ok(ShuffleSession {
        id: r.get(0),
        collection_id: r.get(1),
        shuffle_mode: serde_json::from_value(serde_json::Value::String(mode_str))
            .map_err(|e| AppError::Database(e.to_string()))?,
        prompt: r.get(3),
        configuration: serde_json::from_value(cfg_val)
            .map_err(|e| AppError::Database(e.to_string()))?,
        optimization_score: r.get(5),
        created_at: r.get(6),
    })
}

fn row_to_result(r: &tokio_postgres::Row) -> AppResult<ShuffleResult> {
    let order_val: serde_json::Value = r.get(2);
    let meta_val: serde_json::Value = r.get(3);
    Ok(ShuffleResult {
        id: r.get(0),
        session_id: r.get(1),
        image_order: serde_json::from_value(order_val)
            .map_err(|e| AppError::Database(e.to_string()))?,
        result_metadata: serde_json::from_value(meta_val)
            .map_err(|e| AppError::Database(e.to_string()))?,
        created_at: r.get(4),
    })
}

pub async fn create_repository(database_url: &str) -> AppResult<Arc<dyn MetadataRepository>> {
    if database_url.starts_with("postgres://") || database_url.starts_with("postgresql://") {
        let pg = PostgresRepository::connect(database_url).await?;
        Ok(Arc::new(pg))
    } else {
        let path_str = database_url
            .strip_prefix("local://")
            .unwrap_or(database_url);
        let repo = LocalFileRepository::new(PathBuf::from(path_str)).await?;
        Ok(Arc::new(repo))
    }
}
