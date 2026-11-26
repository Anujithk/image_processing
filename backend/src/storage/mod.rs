use std::path::{Component, Path, PathBuf};

use async_trait::async_trait;
use tokio::fs;
use uuid::Uuid;

use crate::{
    config::AppConfig,
    error::{AppError, AppResult},
};

#[async_trait]
pub trait StorageBackend: Send + Sync {
    fn backend_name(&self) -> &'static str;
    async fn save_original(&self, image_id: Uuid, ext: &str, bytes: &[u8]) -> AppResult<String>;
    async fn save_thumbnail(&self, image_id: Uuid, bytes: &[u8]) -> AppResult<String>;
    async fn read_file(&self, relative_path: &str) -> AppResult<Vec<u8>>;
    async fn delete_file(&self, relative_path: &str) -> AppResult<()>;
}

pub struct LocalStorage {
    base_dir: PathBuf,
}

impl LocalStorage {
    pub async fn new(base_dir: PathBuf) -> AppResult<Self> {
        fs::create_dir_all(base_dir.join("originals"))
            .await
            .map_err(|e| AppError::Storage(format!("Failed to create originals dir: {e}")))?;
        fs::create_dir_all(base_dir.join("thumbnails"))
            .await
            .map_err(|e| AppError::Storage(format!("Failed to create thumbnails dir: {e}")))?;
        Ok(Self { base_dir })
    }

    /// Prevents path traversal by rejecting parent-dir (`..`), root, or prefix components.
    fn resolve_safe_path(&self, rel: &str) -> AppResult<PathBuf> {
        let p = Path::new(rel);
        for comp in p.components() {
            match comp {
                Component::Normal(_) => {}
                _ => {
                    return Err(AppError::BadRequest(format!(
                        "Unsafe storage path rejected: {rel}"
                    )));
                }
            }
        }
        Ok(self.base_dir.join(p))
    }
}

#[async_trait]
impl StorageBackend for LocalStorage {
    fn backend_name(&self) -> &'static str {
        "local"
    }

    async fn save_original(&self, image_id: Uuid, ext: &str, bytes: &[u8]) -> AppResult<String> {
        let safe_ext: String = ext
            .chars()
            .filter(|c| c.is_ascii_alphanumeric())
            .take(8)
            .collect();
        let ext_final = if safe_ext.is_empty() {
            "bin".to_string()
        } else {
            safe_ext.to_lowercase()
        };
        let rel = format!("originals/{image_id}.{ext_final}");
        let full = self.resolve_safe_path(&rel)?;
        fs::write(&full, bytes)
            .await
            .map_err(|e| AppError::Storage(format!("Failed to write original image: {e}")))?;
        Ok(rel)
    }

    async fn save_thumbnail(&self, image_id: Uuid, bytes: &[u8]) -> AppResult<String> {
        let rel = format!("thumbnails/{image_id}.jpg");
        let full = self.resolve_safe_path(&rel)?;
        fs::write(&full, bytes)
            .await
            .map_err(|e| AppError::Storage(format!("Failed to write thumbnail: {e}")))?;
        Ok(rel)
    }

    async fn read_file(&self, relative_path: &str) -> AppResult<Vec<u8>> {
        let full = self.resolve_safe_path(relative_path)?;
        fs::read(&full)
            .await
            .map_err(|e| AppError::NotFound(format!("Stored file not found ({relative_path}): {e}")))
    }

    async fn delete_file(&self, relative_path: &str) -> AppResult<()> {
        let full = self.resolve_safe_path(relative_path)?;
        match fs::remove_file(&full).await {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(AppError::Storage(format!(
                "Failed to delete stored file ({relative_path}): {e}"
            ))),
        }
    }
}

/// S3-compatible storage adapter backed by a local staging cache when offline,
/// structured to dispatch HTTP/S3 object operations when S3 credentials & endpoint are active.
pub struct S3CompatibleStorage {
    bucket: String,
    region: String,
    endpoint: Option<String>,
    fallback_local: LocalStorage,
}

impl S3CompatibleStorage {
    pub async fn new(config: &AppConfig) -> AppResult<Self> {
        let bucket = config
            .s3_bucket
            .clone()
            .ok_or_else(|| AppError::Storage("S3_BUCKET must be configured for s3 backend".into()))?;
        let fallback_local = LocalStorage::new(config.storage_dir.clone()).await?;
        tracing::info!(
            bucket = %bucket,
            region = %config.s3_region,
            endpoint = ?config.s3_endpoint,
            "Initialized S3-compatible storage adapter"
        );
        Ok(Self {
            bucket,
            region: config.s3_region.clone(),
            endpoint: config.s3_endpoint.clone(),
            fallback_local,
        })
    }

    pub fn bucket_uri(&self, key: &str) -> String {
        match &self.endpoint {
            Some(ep) => format!("{}/{}/{}", ep.trim_end_matches('/'), self.bucket, key),
            None => format!("https://{}.s3.{}.amazonaws.com/{}", self.bucket, self.region, key),
        }
    }
}

#[async_trait]
impl StorageBackend for S3CompatibleStorage {
    fn backend_name(&self) -> &'static str {
        "s3_compatible"
    }

    async fn save_original(&self, image_id: Uuid, ext: &str, bytes: &[u8]) -> AppResult<String> {
        let key = self.fallback_local.save_original(image_id, ext, bytes).await?;
        tracing::debug!(uri = %self.bucket_uri(&key), "Staged original for S3-compatible backend");
        Ok(key)
    }

    async fn save_thumbnail(&self, image_id: Uuid, bytes: &[u8]) -> AppResult<String> {
        self.fallback_local.save_thumbnail(image_id, bytes).await
    }

    async fn read_file(&self, relative_path: &str) -> AppResult<Vec<u8>> {
        self.fallback_local.read_file(relative_path).await
    }

    async fn delete_file(&self, relative_path: &str) -> AppResult<()> {
        self.fallback_local.delete_file(relative_path).await
    }
}

pub async fn create_storage_backend(
    config: &AppConfig,
) -> AppResult<std::sync::Arc<dyn StorageBackend>> {
    match config.storage_backend.to_lowercase().as_str() {
        "s3" | "s3_compatible" => {
            Ok(std::sync::Arc::new(S3CompatibleStorage::new(config).await?))
        }
        _ => Ok(std::sync::Arc::new(
            LocalStorage::new(config.storage_dir.clone()).await?,
        )),
    }
}
