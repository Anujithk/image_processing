export type ColorCategory =
  | 'red'
  | 'orange'
  | 'yellow'
  | 'green'
  | 'cyan'
  | 'blue'
  | 'purple'
  | 'pink'
  | 'brown'
  | 'black'
  | 'white'
  | 'grey';

export type ColorTemperature = 'warm' | 'cool' | 'neutral';

export type ShuffleMode =
  | 'similar'
  | 'gradient'
  | 'complementary'
  | 'monochromatic'
  | 'warm_cool'
  | 'brightness'
  | 'mood'
  | 'randomized_intelligent';

export type MoodPreset =
  | 'calm'
  | 'cinematic'
  | 'minimalist'
  | 'vintage'
  | 'vibrant'
  | 'pastel'
  | 'dark_aesthetic'
  | 'natural'
  | 'luxury'
  | 'warm_aesthetic'
  | 'cool_aesthetic';

export type BrightnessDirection =
  | 'dark_to_light'
  | 'light_to_dark'
  | 'low_to_high_saturation'
  | 'high_to_low_saturation';

export type SaturationLevel = 'low' | 'medium' | 'high' | 'any';
export type TransitionStyle = 'smooth' | 'dynamic' | 'clustered';
export type OptimizationLevel = 'fast' | 'balanced' | 'thorough';

export interface DominantColor {
  hex: string;
  rgb: { r: number; g: number; b: number };
  lab: { l: number; a: number; b: number };
  hsv: { h: number; s: number; v: number };
  percentage: number;
  category: ColorCategory;
}

export interface ColorProportions {
  warm_ratio: number;
  cool_ratio: number;
  neutral_ratio: number;
  dark_ratio: number;
  mid_ratio: number;
  light_ratio: number;
}

export interface SceneVisualHints {
  orientation: string;
  contrast_score: number;
  color_diversity: number;
  sky_blue_ratio: number;
  foliage_green_ratio: number;
  warm_skin_earth_ratio: number;
}

export interface ImageColorProfile {
  id: string;
  image_id: string;
  dominant_colors: DominantColor[];
  secondary_colors: DominantColor[];
  average_color: string;
  average_rgb: { r: number; g: number; b: number };
  average_hsv: { h: number; s: number; v: number };
  average_hsl: { h: number; s: number; l: number };
  average_lab: { l: number; a: number; b: number };
  brightness: number;
  saturation: number;
  hue: number;
  color_temperature: ColorTemperature;
  color_category: ColorCategory;
  characteristics: string[];
  hue_distribution: number[];
  color_histogram: number[];
  proportions: ColorProportions;
  visual_hints: SceneVisualHints;
  aspect_ratio: number;
  analyzed_at: string;
}

export interface ImageItem {
  id: string;
  original_filename: string;
  mime_type: string;
  width: number;
  height: number;
  aspect_ratio: number;
  file_size: number;
  collection_id: string | null;
  uploaded_at: string;
  color_profile: ImageColorProfile | null;
  thumbnail_url: string;
  file_url: string;
}

export interface UploadResponse {
  uploaded: ImageItem[];
  duplicates: { filename: string; existing_image_id: string; file_hash: string }[];
  failures: { filename: string; reason: string }[];
  analysis_job_id: string | null;
  total_images: number;
}

export interface AnalysisJob {
  id: string;
  status: 'queued' | 'running' | 'completed' | 'cancelled' | 'failed';
  total: number;
  processed: number;
  skipped_cached: number;
  failed: number;
  message: string | null;
  created_at: string;
  updated_at: string;
}

export interface GlobalPaletteSummary {
  total_analyzed: number;
  palette_colors: DominantColor[];
  category_counts: { category: ColorCategory; count: number; percentage: number }[];
  temperature_counts: { warm: number; cool: number; neutral: number };
  brightness_histogram: number[];
  saturation_histogram: number[];
}

export interface ShuffleConfiguration {
  shuffle_mode: ShuffleMode;
  color_sequence: string[];
  start_color: string | null;
  end_color: string | null;
  mood: MoodPreset | null;
  brightness: {
    minimum: number | null;
    maximum: number | null;
    direction: BrightnessDirection | null;
  };
  saturation: SaturationLevel | null;
  saturation_min: number | null;
  saturation_max: number | null;
  transition: TransitionStyle | null;
  exclude_colors: string[];
  include_colors: string[];
  optimization: OptimizationLevel | null;
  warm_first: boolean | null;
  num_arrangements: number | null;
}

export interface TransitionStep {
  from_image_id: string;
  to_image_id: string;
  delta_e2000: number;
  brightness_delta: number;
  similarity: number;
}

export interface ShuffleResult {
  id: string;
  session_id: string;
  image_order: string[];
  result_metadata: {
    variant_index: number;
    optimization_score: number;
    average_delta_e: number;
    smoothness_score: number;
    constraint_satisfaction: number;
    strategy_used: string;
    duration_ms: number;
    filtered_out_count: number;
    transitions: TransitionStep[];
    color_ribbon: string[];
  };
  created_at: string;
}

export interface ShuffleSession {
  id: string;
  collection_id: string | null;
  shuffle_mode: ShuffleMode;
  prompt: string | null;
  configuration: ShuffleConfiguration;
  optimization_score: number;
  created_at: string;
}

export interface ShuffleSessionResponse {
  session: ShuffleSession;
  results: ShuffleResult[];
}

export interface AiInterpretResponse {
  prompt: string;
  configuration: ShuffleConfiguration;
  provider_used: string;
  used_fallback: boolean;
  explanation: string;
  warnings: string[];
}

export interface SavedPreset {
  id: string;
  name: string;
  description: string | null;
  configuration: ShuffleConfiguration;
  created_at: string;
}

export interface Collection {
  id: string;
  name: string;
  description: string | null;
  created_at: string;
}

export interface HealthStatus {
  status: string;
  service: string;
  version: string;
  storage_backend: string;
  database_backend: string;
  llm_configured: boolean;
  total_images: number;
}
