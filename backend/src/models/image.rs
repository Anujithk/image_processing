use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::color::ImageColorProfile;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImageRecord {
    pub id: Uuid,
    pub original_filename: String,
    pub mime_type: String,
    pub storage_path: String,
    pub thumbnail_path: String,
    pub file_hash: String,
    pub width: u32,
    pub height: u32,
    pub aspect_ratio: f64,
    pub file_size: u64,
    pub collection_id: Option<Uuid>,
    pub uploaded_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImageWithProfile {
    #[serde(flatten)]
    pub image: ImageRecord,
    pub color_profile: Option<ImageColorProfile>,
    pub thumbnail_url: String,
    pub file_url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UploadFailure {
    pub filename: String,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UploadResponse {
    pub uploaded: Vec<ImageWithProfile>,
    pub duplicates: Vec<DuplicateUploadInfo>,
    pub failures: Vec<UploadFailure>,
    pub analysis_job_id: Option<Uuid>,
    pub total_images: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DuplicateUploadInfo {
    pub filename: String,
    pub existing_image_id: Uuid,
    pub file_hash: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Collection {
    pub id: Uuid,
    pub name: String,
    pub description: Option<String>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum JobStatus {
    Queued,
    Running,
    Completed,
    Cancelled,
    Failed,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AnalysisJob {
    pub id: Uuid,
    pub status: JobStatus,
    pub total: usize,
    pub processed: usize,
    pub skipped_cached: usize,
    pub failed: usize,
    pub message: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}
