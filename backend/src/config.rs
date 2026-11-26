use std::{env, path::PathBuf};

#[derive(Debug, Clone)]
pub struct AppConfig {
    pub server_host: String,
    pub server_port: u16,
    pub cors_allowed_origins: Vec<String>,
    pub storage_backend: String,
    pub storage_dir: PathBuf,
    pub s3_bucket: Option<String>,
    pub s3_region: String,
    pub s3_endpoint: Option<String>,
    pub database_url: String,
    pub max_file_size_bytes: usize,
    pub max_upload_files: usize,
    pub analysis_concurrency: usize,
    pub thumbnail_max_dim: u32,
    pub analysis_max_dim: u32,
    pub rate_limit_rpm: u32,
    pub llm_provider: String,
    pub llm_api_base_url: String,
    pub llm_api_key: Option<String>,
    pub llm_model: String,
    pub llm_timeout_seconds: u64,
    pub llm_max_retries: usize,
}

impl AppConfig {
    pub fn from_env() -> Self {
        let _ = dotenvy::dotenv();

        let raw_storage = env::var("STORAGE_DIR").ok();
        let storage_dir = match raw_storage {
            Some(ref s) if s == "../storage" && PathBuf::from("storage").exists() && !PathBuf::from("../storage").exists() => {
                PathBuf::from("storage")
            }
            Some(s) => PathBuf::from(s),
            None => {
                if PathBuf::from("storage").exists() {
                    PathBuf::from("storage")
                } else {
                    PathBuf::from("../storage")
                }
            }
        };

        let cors_raw = env::var("CORS_ALLOWED_ORIGINS")
            .unwrap_or_else(|_| "http://localhost:5173,http://127.0.0.1:5173".to_string());
        let cors_allowed_origins = cors_raw
            .split(',')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();

        let max_file_mb: usize = env::var("MAX_FILE_SIZE_MB")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(25);

        let database_url = match env::var("DATABASE_URL").ok() {
            Some(ref s)
                if s == "local://../storage/db"
                    && PathBuf::from("storage").exists()
                    && !PathBuf::from("../storage").exists() =>
            {
                "local://storage/db".to_string()
            }
            Some(s) if !s.trim().is_empty() => s,
            _ => format!("local://{}", storage_dir.join("db").display()),
        };

        let llm_api_key = env::var("LLM_API_KEY")
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());

        Self {
            server_host: env::var("SERVER_HOST").unwrap_or_else(|_| "127.0.0.1".to_string()),
            server_port: env::var("SERVER_PORT")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(8088),
            cors_allowed_origins,
            storage_backend: env::var("STORAGE_BACKEND").unwrap_or_else(|_| "local".to_string()),
            storage_dir,
            s3_bucket: env::var("S3_BUCKET").ok().filter(|s| !s.is_empty()),
            s3_region: env::var("S3_REGION").unwrap_or_else(|_| "us-east-1".to_string()),
            s3_endpoint: env::var("S3_ENDPOINT").ok().filter(|s| !s.is_empty()),
            database_url,
            max_file_size_bytes: max_file_mb * 1024 * 1024,
            max_upload_files: env::var("MAX_UPLOAD_FILES")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(200),
            analysis_concurrency: env::var("ANALYSIS_CONCURRENCY")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(4)
                .max(1),
            thumbnail_max_dim: env::var("THUMBNAIL_MAX_DIM")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(480),
            analysis_max_dim: env::var("ANALYSIS_MAX_DIM")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(200),
            rate_limit_rpm: env::var("RATE_LIMIT_REQUESTS_PER_MINUTE")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(300),
            llm_provider: env::var("LLM_PROVIDER")
                .unwrap_or_else(|_| "openai_compatible".to_string()),
            llm_api_base_url: env::var("LLM_API_BASE_URL")
                .unwrap_or_else(|_| "https://api.openai.com/v1".to_string()),
            llm_api_key,
            llm_model: env::var("LLM_MODEL").unwrap_or_else(|_| "gpt-4o-mini".to_string()),
            llm_timeout_seconds: env::var("LLM_TIMEOUT_SECONDS")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(20),
            llm_max_retries: env::var("LLM_MAX_RETRIES")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(2),
        }
    }
}
