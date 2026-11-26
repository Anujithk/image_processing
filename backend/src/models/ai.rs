use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::shuffle::{ShuffleConfiguration, ShuffleSessionResponse};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AiInterpretRequest {
    pub prompt: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AiInterpretResponse {
    pub prompt: String,
    pub configuration: ShuffleConfiguration,
    pub provider_used: String,
    pub used_fallback: bool,
    pub explanation: String,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AiShuffleRequest {
    pub prompt: String,
    pub collection_id: Option<Uuid>,
    pub image_ids: Option<Vec<Uuid>>,
    pub override_configuration: Option<ShuffleConfiguration>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AiShuffleResponse {
    pub interpretation: AiInterpretResponse,
    pub shuffle: ShuffleSessionResponse,
}
