use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::color::ComparisonWeights;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShuffleMode {
    Similar,
    Gradient,
    Complementary,
    Monochromatic,
    WarmCool,
    Brightness,
    Mood,
    RandomizedIntelligent,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MoodPreset {
    Calm,
    Cinematic,
    Minimalist,
    Vintage,
    Vibrant,
    Pastel,
    DarkAesthetic,
    Natural,
    Luxury,
    WarmAesthetic,
    CoolAesthetic,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BrightnessDirection {
    DarkToLight,
    LightToDark,
    LowToHighSaturation,
    HighToLowSaturation,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SaturationLevel {
    Low,
    Medium,
    High,
    Any,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TransitionStyle {
    Smooth,
    Dynamic,
    Clustered,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OptimizationLevel {
    Fast,
    Balanced,
    Thorough,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct BrightnessRange {
    pub minimum: Option<f64>,
    pub maximum: Option<f64>,
    pub direction: Option<BrightnessDirection>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShuffleConfiguration {
    pub shuffle_mode: ShuffleMode,
    #[serde(default)]
    pub color_sequence: Vec<String>,
    pub start_color: Option<String>,
    pub end_color: Option<String>,
    pub mood: Option<MoodPreset>,
    #[serde(default)]
    pub brightness: BrightnessRange,
    pub saturation: Option<SaturationLevel>,
    pub saturation_min: Option<f64>,
    pub saturation_max: Option<f64>,
    pub transition: Option<TransitionStyle>,
    #[serde(default)]
    pub exclude_colors: Vec<String>,
    #[serde(default)]
    pub include_colors: Vec<String>,
    pub optimization: Option<OptimizationLevel>,
    pub warm_first: Option<bool>,
    pub weights: Option<ComparisonWeights>,
    pub num_arrangements: Option<usize>,
    pub seed: Option<u64>,
}

impl Default for ShuffleConfiguration {
    fn default() -> Self {
        Self {
            shuffle_mode: ShuffleMode::Gradient,
            color_sequence: Vec::new(),
            start_color: None,
            end_color: None,
            mood: None,
            brightness: BrightnessRange::default(),
            saturation: None,
            saturation_min: None,
            saturation_max: None,
            transition: Some(TransitionStyle::Smooth),
            exclude_colors: Vec::new(),
            include_colors: Vec::new(),
            optimization: Some(OptimizationLevel::Balanced),
            warm_first: None,
            weights: None,
            num_arrangements: Some(1),
            seed: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShuffleRequest {
    pub collection_id: Option<Uuid>,
    pub image_ids: Option<Vec<Uuid>>,
    pub configuration: ShuffleConfiguration,
    pub name: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TransitionStep {
    pub from_image_id: Uuid,
    pub to_image_id: Uuid,
    pub delta_e2000: f64,
    pub brightness_delta: f64,
    pub similarity: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShuffleResultMetadata {
    pub variant_index: usize,
    pub optimization_score: f64,
    pub average_delta_e: f64,
    pub smoothness_score: f64,
    pub constraint_satisfaction: f64,
    pub strategy_used: String,
    pub duration_ms: u64,
    pub filtered_out_count: usize,
    pub transitions: Vec<TransitionStep>,
    pub color_ribbon: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShuffleResult {
    pub id: Uuid,
    pub session_id: Uuid,
    pub image_order: Vec<Uuid>,
    pub result_metadata: ShuffleResultMetadata,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShuffleSession {
    pub id: Uuid,
    pub collection_id: Option<Uuid>,
    pub shuffle_mode: ShuffleMode,
    pub prompt: Option<String>,
    pub configuration: ShuffleConfiguration,
    pub optimization_score: f64,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShuffleSessionResponse {
    pub session: ShuffleSession,
    pub results: Vec<ShuffleResult>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RegenerateRequest {
    pub session_id: Uuid,
    pub count: Option<usize>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OptimizeExistingRequest {
    pub image_order: Vec<Uuid>,
    pub configuration: ShuffleConfiguration,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ManualShuffleRequest {
    pub session_id: Option<Uuid>,
    pub image_order: Vec<Uuid>,
    pub configuration: Option<ShuffleConfiguration>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SavedPreset {
    pub id: Uuid,
    pub name: String,
    pub description: Option<String>,
    pub configuration: ShuffleConfiguration,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreatePresetRequest {
    pub name: String,
    pub description: Option<String>,
    pub configuration: ShuffleConfiguration,
}
