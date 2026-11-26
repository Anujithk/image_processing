use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ColorCategory {
    Red,
    Orange,
    Yellow,
    Green,
    Cyan,
    Blue,
    Purple,
    Pink,
    Brown,
    Black,
    White,
    Grey,
}

impl ColorCategory {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Red => "red",
            Self::Orange => "orange",
            Self::Yellow => "yellow",
            Self::Green => "green",
            Self::Cyan => "cyan",
            Self::Blue => "blue",
            Self::Purple => "purple",
            Self::Pink => "pink",
            Self::Brown => "brown",
            Self::Black => "black",
            Self::White => "white",
            Self::Grey => "grey",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        let normalized = name.trim().to_lowercase().replace([' ', '-'], "_");
        match normalized.as_str() {
            "red" | "crimson" | "scarlet" | "ruby" | "dark_red" | "bright_red" => Some(Self::Red),
            "orange" | "amber" | "coral" | "terracotta" | "peach" => Some(Self::Orange),
            "yellow" | "gold" | "golden" | "lemon" | "mustard" => Some(Self::Yellow),
            "green" | "emerald" | "forest_green" | "olive" | "sage" | "mint" | "lime" | "nature" => {
                Some(Self::Green)
            }
            "cyan" | "teal" | "turquoise" | "aqua" => Some(Self::Cyan),
            "blue" | "dark_blue" | "light_blue" | "navy" | "sky_blue" | "cobalt" | "azure"
            | "indigo" => Some(Self::Blue),
            "purple" | "violet" | "lavender" | "plum" | "magenta" => Some(Self::Purple),
            "pink" | "rose" | "blush" | "salmon" | "fuchsia" => Some(Self::Pink),
            "brown" | "tan" | "beige" | "ochre" | "sepia" | "earth" | "taupe" => Some(Self::Brown),
            "black" | "charcoal" | "obsidian" => Some(Self::Black),
            "white" | "ivory" | "cream" | "snow" => Some(Self::White),
            "grey" | "gray" | "silver" | "slate" | "neutral" => Some(Self::Grey),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ColorTemperature {
    Warm,
    Cool,
    Neutral,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ColorCharacteristic {
    Warm,
    Cool,
    Neutral,
    Pastel,
    Muted,
    Vibrant,
    Dark,
    Light,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ColorRelationship {
    Similar,
    Analogous,
    Complementary,
    SplitComplementary,
    Triadic,
    Monochromatic,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct RgbColor {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct HsvColor {
    pub h: f64, // 0..360
    pub s: f64, // 0..1
    pub v: f64, // 0..1
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct HslColor {
    pub h: f64, // 0..360
    pub s: f64, // 0..1
    pub l: f64, // 0..1
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct LabColor {
    pub l: f64, // 0..100
    pub a: f64, // ~ -128..127
    pub b: f64, // ~ -128..127
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DominantColor {
    pub hex: String,
    pub rgb: RgbColor,
    pub lab: LabColor,
    pub hsv: HsvColor,
    pub percentage: f64,
    pub category: ColorCategory,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ColorProportions {
    pub warm_ratio: f64,
    pub cool_ratio: f64,
    pub neutral_ratio: f64,
    pub dark_ratio: f64,
    pub mid_ratio: f64,
    pub light_ratio: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SceneVisualHints {
    pub orientation: String, // landscape | portrait | square
    pub contrast_score: f64,
    pub color_diversity: f64,
    pub sky_blue_ratio: f64,
    pub foliage_green_ratio: f64,
    pub warm_skin_earth_ratio: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImageColorProfile {
    pub id: Uuid,
    pub image_id: Uuid,
    pub dominant_colors: Vec<DominantColor>,
    pub secondary_colors: Vec<DominantColor>,
    pub average_color: String,
    pub average_rgb: RgbColor,
    pub average_hsv: HsvColor,
    pub average_hsl: HslColor,
    pub average_lab: LabColor,
    pub brightness: f64,
    pub saturation: f64,
    pub hue: f64,
    pub color_temperature: ColorTemperature,
    pub color_category: ColorCategory,
    pub characteristics: Vec<ColorCharacteristic>,
    pub hue_distribution: Vec<f64>,   // 12 bins (30 deg each), normalized to sum 1.0
    pub color_histogram: Vec<f64>,    // 24-bin quantized Lab/color histogram, normalized
    pub proportions: ColorProportions,
    pub embedding: Vec<f32>,          // 36-dim perceptual spatial+color feature vector
    pub visual_hints: SceneVisualHints,
    pub aspect_ratio: f64,
    pub analyzed_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ComparisonWeights {
    pub dominant_color: f64,
    pub histogram: f64,
    pub brightness: f64,
    pub saturation: f64,
    pub hue: f64,
    pub embedding: f64,
}

impl Default for ComparisonWeights {
    fn default() -> Self {
        Self {
            dominant_color: 0.38,
            histogram: 0.22,
            brightness: 0.12,
            saturation: 0.10,
            hue: 0.10,
            embedding: 0.08,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GlobalPaletteSummary {
    pub total_analyzed: usize,
    pub palette_colors: Vec<DominantColor>,
    pub category_counts: Vec<CategoryCount>,
    pub temperature_counts: TemperatureCounts,
    pub brightness_histogram: Vec<usize>, // 10 bins 0.0..1.0
    pub saturation_histogram: Vec<usize>, // 10 bins 0.0..1.0
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CategoryCount {
    pub category: ColorCategory,
    pub count: usize,
    pub percentage: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TemperatureCounts {
    pub warm: usize,
    pub cool: usize,
    pub neutral: usize,
}
