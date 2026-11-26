use std::time::Duration;

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{
    color_engine::resolve_named_color,
    config::AppConfig,
    error::{AppError, AppResult},
    models::{
        ai::AiInterpretResponse,
        color::{ColorCategory, ImageColorProfile},
        shuffle::{
            BrightnessDirection, MoodPreset, OptimizationLevel, SaturationLevel,
            ShuffleConfiguration, ShuffleMode, TransitionStyle,
        },
    },
};

#[async_trait]
pub trait LlmProvider: Send + Sync {
    fn name(&self) -> &'static str;
    async fn generate_config_json(&self, prompt: &str) -> AppResult<String>;
}

pub struct OpenAiCompatibleProvider {
    client: reqwest::Client,
    base_url: String,
    api_key: String,
    model: String,
    max_retries: usize,
}

impl OpenAiCompatibleProvider {
    pub fn new(config: &AppConfig) -> AppResult<Self> {
        let api_key = config
            .llm_api_key
            .clone()
            .ok_or_else(|| AppError::AiProvider("LLM_API_KEY is not configured".into()))?;
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(config.llm_timeout_seconds.max(3)))
            .build()
            .map_err(|e| AppError::AiProvider(format!("Failed to build HTTP client: {e}")))?;

        Ok(Self {
            client,
            base_url: config.llm_api_base_url.trim_end_matches('/').to_string(),
            api_key,
            model: config.llm_model.clone(),
            max_retries: config.llm_max_retries,
        })
    }
}

#[derive(Serialize)]
struct ChatCompletionRequest<'a> {
    model: &'a str,
    temperature: f32,
    messages: Vec<ChatMessage<'a>>,
}

#[derive(Serialize)]
struct ChatMessage<'a> {
    role: &'a str,
    content: &'a str,
}

#[derive(Deserialize)]
struct ChatCompletionResponse {
    choices: Vec<ChatChoice>,
}

#[derive(Deserialize)]
struct ChatChoice {
    message: ChatMessageContent,
}

#[derive(Deserialize)]
struct ChatMessageContent {
    content: String,
}

const SYSTEM_INSTRUCTION: &str = r#"You are a structured configuration translator for an intelligent color-based photo arrangement engine.
NEVER invent or guess image colors or analyze photos yourself.
Convert the user's natural-language arrangement request ONLY into a valid JSON object matching this schema:
{
  "shuffle_mode": "similar" | "gradient" | "complementary" | "monochromatic" | "warm_cool" | "brightness" | "mood" | "randomized_intelligent",
  "color_sequence": ["dark_blue", "blue", "cyan", "green"],
  "start_color": "string or null",
  "end_color": "string or null",
  "mood": "calm" | "cinematic" | "minimalist" | "vintage" | "vibrant" | "pastel" | "dark_aesthetic" | "natural" | "luxury" | "warm_aesthetic" | "cool_aesthetic" | null,
  "brightness": {
    "minimum": 0.0-1.0 or null,
    "maximum": 0.0-1.0 or null,
    "direction": "dark_to_light" | "light_to_dark" | "low_to_high_saturation" | "high_to_low_saturation" | null
  },
  "saturation": "low" | "medium" | "high" | "any" | null,
  "transition": "smooth" | "dynamic" | "clustered",
  "exclude_colors": ["string"],
  "include_colors": ["string"],
  "optimization": "fast" | "balanced" | "thorough",
  "warm_first": true | false | null
}
Respond ONLY with raw JSON."#;

#[async_trait]
impl LlmProvider for OpenAiCompatibleProvider {
    fn name(&self) -> &'static str {
        "openai_compatible"
    }

    async fn generate_config_json(&self, prompt: &str) -> AppResult<String> {
        let url = format!("{}/chat/completions", self.base_url);
        let payload = ChatCompletionRequest {
            model: &self.model,
            temperature: 0.1,
            messages: vec![
                ChatMessage {
                    role: "system",
                    content: SYSTEM_INSTRUCTION,
                },
                ChatMessage {
                    role: "user",
                    content: prompt,
                },
            ],
        };

        let mut last_err = String::new();
        for attempt in 0..=self.max_retries {
            if attempt > 0 {
                let backoff_ms = 250 * (1u64 << attempt.min(4));
                tokio::time::sleep(Duration::from_millis(backoff_ms)).await;
            }
            match self
                .client
                .post(&url)
                .bearer_auth(&self.api_key)
                .json(&payload)
                .send()
                .await
            {
                Ok(resp) => {
                    if !resp.status().is_success() {
                        let status = resp.status();
                        let text = resp.text().await.unwrap_or_default();
                        last_err = format!("HTTP {status}: {text}");
                        continue;
                    }
                    let parsed: ChatCompletionResponse = resp.json().await.map_err(|e| {
                        AppError::AiProvider(format!("Invalid LLM JSON envelope: {e}"))
                    })?;
                    let content = parsed
                        .choices
                        .into_iter()
                        .next()
                        .map(|c| c.message.content)
                        .ok_or_else(|| AppError::AiProvider("Empty LLM response choices".into()))?;
                    return Ok(content);
                }
                Err(e) => {
                    last_err = format!("Request error: {e}");
                }
            }
        }

        Err(AppError::AiProvider(format!(
            "LLM provider failed after retries: {last_err}"
        )))
    }
}

/// Extracts JSON from possible markdown code fences and strictly validates + normalizes it.
pub fn parse_and_validate_llm_json(raw: &str) -> AppResult<(ShuffleConfiguration, Vec<String>)> {
    let cleaned = extract_json_object(raw);
    let val: Value = serde_json::from_str(&cleaned)
        .map_err(|e| AppError::Validation(format!("Invalid AI JSON output: {e}")))?;

    if !val.is_object() {
        return Err(AppError::Validation(
            "AI output must be a JSON object".to_string(),
        ));
    }

    let mut cfg: ShuffleConfiguration = serde_json::from_value(val)
        .map_err(|e| AppError::Validation(format!("AI JSON failed schema validation: {e}")))?;
    let warnings = validate_and_sanitize_config(&mut cfg);
    Ok((cfg, warnings))
}

fn extract_json_object(raw: &str) -> String {
    let trimmed = raw.trim();
    if let Some(start) = trimmed.find('{')
        && let Some(end) = trimmed.rfind('}')
        && end >= start
    {
        return trimmed[start..=end].to_string();
    }
    trimmed.to_string()
}

pub fn validate_and_sanitize_config(cfg: &mut ShuffleConfiguration) -> Vec<String> {
    let mut warnings = Vec::new();

    if let Some(min_b) = cfg.brightness.minimum {
        let clamped = min_b.clamp(0.0, 1.0);
        if (clamped - min_b).abs() > 1e-6 {
            warnings.push("Clamped brightness.minimum into [0.0, 1.0]".to_string());
        }
        cfg.brightness.minimum = Some(clamped);
    }
    if let Some(max_b) = cfg.brightness.maximum {
        let clamped = max_b.clamp(0.0, 1.0);
        if (clamped - max_b).abs() > 1e-6 {
            warnings.push("Clamped brightness.maximum into [0.0, 1.0]".to_string());
        }
        cfg.brightness.maximum = Some(clamped);
    }
    if let (Some(min_b), Some(max_b)) = (cfg.brightness.minimum, cfg.brightness.maximum)
        && min_b > max_b
    {
        warnings.push(format!(
            "Conflicting brightness bounds ({min_b:.2} > {max_b:.2}); swapped minimum and maximum"
        ));
        cfg.brightness.minimum = Some(max_b);
        cfg.brightness.maximum = Some(min_b);
    }

    // Check unknown color tokens
    let mut valid_seq = Vec::new();
    for c in &cfg.color_sequence {
        if resolve_named_color(c).is_some() || ColorCategory::from_name(c).is_some() {
            valid_seq.push(c.clone());
        } else {
            warnings.push(format!("Ignored unrecognized color_sequence token '{c}'"));
        }
    }
    cfg.color_sequence = valid_seq;

    // Resolve conflicting mood vs saturation preferences
    if matches!(cfg.mood, Some(MoodPreset::Pastel))
        && matches!(cfg.saturation, Some(SaturationLevel::High))
    {
        warnings.push(
            "Conflicting 'pastel' mood and 'high' saturation; adjusted saturation to 'low'"
                .to_string(),
        );
        cfg.saturation = Some(SaturationLevel::Low);
    }

    if cfg.transition.is_none() {
        cfg.transition = Some(TransitionStyle::Smooth);
    }
    if cfg.optimization.is_none() {
        cfg.optimization = Some(OptimizationLevel::Balanced);
    }
    if cfg.num_arrangements.is_none() {
        cfg.num_arrangements = Some(1);
    }

    warnings
}

/// Deterministic NLP rule-based prompt interpreter so the system works accurately
/// even without an external LLM API key or when an LLM API is unreachable.
pub fn interpret_prompt_rule_based(prompt: &str) -> (ShuffleConfiguration, Vec<String>, String) {
    let lower = prompt.trim().to_lowercase();
    let mut cfg = ShuffleConfiguration::default();
    let mut reasons = Vec::new();

    if lower.is_empty() {
        return (
            cfg,
            vec!["Empty prompt received; defaulted to balanced gradient arrangement".to_string()],
            "Defaulted to smooth gradient arrangement.".to_string(),
        );
    }

    // Detect "avoid ..." / "no ..." / "exclude ..." colors or high saturation
    if lower.contains("avoid highly saturated")
        || lower.contains("avoid saturated")
        || lower.contains("not saturated")
        || lower.contains("desaturated")
        || lower.contains("low saturation")
    {
        cfg.saturation = Some(SaturationLevel::Low);
        cfg.saturation_max = Some(0.45);
        reasons.push("Restricted to low-saturation photographs");
    } else if lower.contains("highly saturated") || lower.contains("vivid") || lower.contains("vibrant") {
        cfg.saturation = Some(SaturationLevel::High);
        reasons.push("Prioritized high-saturation colors");
    } else if lower.contains("medium saturation") {
        cfg.saturation = Some(SaturationLevel::Medium);
    }

    // Detect explicit rainbow sequence
    if lower.contains("rainbow") || lower.contains("spectrum") {
        cfg.shuffle_mode = ShuffleMode::Gradient;
        cfg.color_sequence = vec![
            "red".into(),
            "orange".into(),
            "yellow".into(),
            "green".into(),
            "cyan".into(),
            "blue".into(),
            "purple".into(),
        ];
        cfg.transition = Some(TransitionStyle::Smooth);
        reasons.push("Configured full rainbow spectrum gradient");
    }

    // Detect "from X to Y" or "start with X ... transition to Y"
    let color_tokens = [
        "dark blue",
        "light blue",
        "sky blue",
        "dark green",
        "light green",
        "dark red",
        "bright red",
        "pastel pink",
        "red",
        "orange",
        "yellow",
        "gold",
        "green",
        "cyan",
        "teal",
        "blue",
        "navy",
        "purple",
        "violet",
        "pink",
        "brown",
        "black",
        "white",
        "grey",
        "gray",
        "neutral",
    ];

    let mut found_colors: Vec<(usize, String)> = Vec::new();
    for tok in color_tokens {
        if let Some(pos) = lower.find(tok) {
            // Skip overlapping shorter token if already covered
            let overlaps = found_colors
                .iter()
                .any(|(p, existing)| pos >= *p && pos < *p + existing.len());
            if !overlaps {
                found_colors.push((pos, tok.replace(' ', "_")));
            }
        }
    }
    found_colors.sort_by_key(|(pos, _)| *pos);

    if (lower.contains("from ") && lower.contains(" to "))
        || (lower.contains("start with") && lower.contains("transition"))
    {
        if lower.contains("cool") && lower.contains("warm") {
            cfg.shuffle_mode = ShuffleMode::WarmCool;
            let cool_pos = lower.find("cool").unwrap_or(0);
            let warm_pos = lower.find("warm").unwrap_or(usize::MAX);
            cfg.warm_first = Some(warm_pos < cool_pos);
            reasons.push("Configured Warm/Cool transition order");
        } else if found_colors.len() >= 2 {
            cfg.shuffle_mode = ShuffleMode::Gradient;
            cfg.start_color = Some(found_colors[0].1.clone());
            cfg.end_color = Some(found_colors.last().unwrap().1.clone());
            cfg.color_sequence = found_colors.iter().map(|c| c.1.clone()).collect();
            reasons.push("Configured color-to-color gradient sequence");
        }
    }

    // Detect warm/cool without explicit "from/to"
    if cfg.warm_first.is_none() && (lower.contains("warm") && lower.contains("cool")) {
        cfg.shuffle_mode = ShuffleMode::WarmCool;
        cfg.warm_first = Some(lower.find("warm").unwrap_or(0) < lower.find("cool").unwrap_or(usize::MAX));
        reasons.push("Separated warm and cool tones");
    }

    // Detect brightness directions
    if lower.contains("dark to light") || lower.contains("darkest to lightest") {
        cfg.shuffle_mode = ShuffleMode::Brightness;
        cfg.brightness.direction = Some(BrightnessDirection::DarkToLight);
        reasons.push("Ordered from dark to light");
    } else if lower.contains("light to dark") || lower.contains("lightest to darkest") {
        cfg.shuffle_mode = ShuffleMode::Brightness;
        cfg.brightness.direction = Some(BrightnessDirection::LightToDark);
        reasons.push("Ordered from light to dark");
    }

    // Detect moods
    let mood_match = if lower.contains("calm") || lower.contains("serene") || lower.contains("peaceful") {
        Some(MoodPreset::Calm)
    } else if lower.contains("cinematic") {
        Some(MoodPreset::Cinematic)
    } else if lower.contains("minimalist") || lower.contains("minimal") {
        Some(MoodPreset::Minimalist)
    } else if lower.contains("vintage") || lower.contains("retro") || lower.contains("film") {
        Some(MoodPreset::Vintage)
    } else if lower.contains("pastel") {
        Some(MoodPreset::Pastel)
    } else if lower.contains("dark aesthetic") || (lower.contains("dark") && lower.contains("moody")) {
        Some(MoodPreset::DarkAesthetic)
    } else if lower.contains("nature") || lower.contains("natural") || lower.contains("forest") {
        Some(MoodPreset::Natural)
    } else if lower.contains("luxury") || lower.contains("editorial") {
        Some(MoodPreset::Luxury)
    } else if lower.contains("vibrant") {
        Some(MoodPreset::Vibrant)
    } else if lower.contains("warm aesthetic") {
        Some(MoodPreset::WarmAesthetic)
    } else if lower.contains("cool aesthetic") {
        Some(MoodPreset::CoolAesthetic)
    } else {
        None
    };

    if let Some(m) = mood_match {
        cfg.mood = Some(m);
        if !matches!(cfg.shuffle_mode, ShuffleMode::WarmCool | ShuffleMode::Brightness)
            && cfg.color_sequence.is_empty()
        {
            cfg.shuffle_mode = ShuffleMode::Mood;
        }
        if matches!(m, MoodPreset::DarkAesthetic) || (lower.contains("dark") && !lower.contains("dark_blue")) {
            cfg.brightness.maximum = cfg.brightness.maximum.or(Some(0.55));
        }
        if matches!(m, MoodPreset::Pastel) {
            cfg.brightness.minimum = cfg.brightness.minimum.or(Some(0.55));
            cfg.saturation = cfg.saturation.or(Some(SaturationLevel::Low));
        }
        reasons.push("Applied mood preset matching visual tone");
    }

    // Detect group/similar/complementary/monochromatic/random
    if lower.contains("complementary") || lower.contains("contrast") {
        cfg.shuffle_mode = ShuffleMode::Complementary;
        reasons.push("Paired complementary hues");
    } else if lower.contains("monochromatic") || lower.contains("shades of") {
        cfg.shuffle_mode = ShuffleMode::Monochromatic;
        if let Some((_, c)) = found_colors.first() {
            cfg.start_color = Some(c.clone());
        }
        reasons.push("Selected monochromatic shade progression");
    } else if lower.contains("group") || lower.contains("similar") || lower.contains("cluster") {
        cfg.shuffle_mode = ShuffleMode::Similar;
        if !found_colors.is_empty() && cfg.include_colors.is_empty() {
            cfg.include_colors = found_colors.iter().map(|c| c.1.clone()).collect();
        }
        reasons.push("Grouped visually similar color clusters");
    } else if lower.contains("random") || lower.contains("surprise") || lower.contains("variety") {
        cfg.shuffle_mode = ShuffleMode::RandomizedIntelligent;
        reasons.push("Enabled stochastic intelligent arrangement");
    }

    // Handle explicit "avoid <color>" / "exclude <color>"
    for pat in ["avoid ", "exclude ", "without ", "no "] {
        if let Some(idx) = lower.find(pat) {
            let tail = &lower[idx + pat.len()..];
            for (_, cname) in &found_colors {
                let spaced = cname.replace('_', " ");
                if tail.starts_with(&spaced) || tail.starts_with(cname) {
                    cfg.exclude_colors.push(cname.clone());
                }
            }
        }
    }

    // Neutral color filter for minimal/neutral prompts
    if lower.contains("neutral") && cfg.include_colors.is_empty() {
        cfg.include_colors = vec!["grey".into(), "white".into(), "black".into(), "brown".into()];
        reasons.push("Filtered toward neutral color palette");
    }

    let warnings = validate_and_sanitize_config(&mut cfg);
    let explanation = if reasons.is_empty() {
        "Interpreted prompt into balanced smooth color arrangement.".to_string()
    } else {
        reasons.join("; ")
    };

    (cfg, warnings, explanation)
}

pub struct AiInterpreterService {
    provider: Option<Box<dyn LlmProvider>>,
}

impl AiInterpreterService {
    pub fn from_config(config: &AppConfig) -> Self {
        let provider: Option<Box<dyn LlmProvider>> =
            if config.llm_provider.eq_ignore_ascii_case("none") || config.llm_api_key.is_none() {
                None
            } else {
                match OpenAiCompatibleProvider::new(config) {
                    Ok(p) => Some(Box::new(p)),
                    Err(e) => {
                        tracing::warn!(error = %e, "LLM provider disabled; using rule-based NLP fallback");
                        None
                    }
                }
            };
        Self { provider }
    }

    pub async fn interpret(&self, prompt: &str) -> AiInterpretResponse {
        if prompt.trim().is_empty() {
            let (cfg, warnings, explanation) = interpret_prompt_rule_based(prompt);
            return AiInterpretResponse {
                prompt: prompt.to_string(),
                configuration: cfg,
                provider_used: "rule_based_nlp".to_string(),
                used_fallback: true,
                explanation,
                warnings,
            };
        }

        if let Some(ref provider) = self.provider {
            match provider.generate_config_json(prompt).await {
                Ok(raw_json) => match parse_and_validate_llm_json(&raw_json) {
                    Ok((cfg, warnings)) => {
                        return AiInterpretResponse {
                            prompt: prompt.to_string(),
                            configuration: cfg,
                            provider_used: provider.name().to_string(),
                            used_fallback: false,
                            explanation: format!(
                                "Interpreted natural-language prompt via {} LLM provider.",
                                provider.name()
                            ),
                            warnings,
                        };
                    }
                    Err(e) => {
                        tracing::warn!(error = %e, "LLM returned invalid config JSON; falling back to rule-based parser");
                        let (cfg, mut warnings, explanation) = interpret_prompt_rule_based(prompt);
                        warnings.insert(
                            0,
                            format!("LLM output validation failed ({e}); used deterministic fallback"),
                        );
                        return AiInterpretResponse {
                            prompt: prompt.to_string(),
                            configuration: cfg,
                            provider_used: "rule_based_nlp".to_string(),
                            used_fallback: true,
                            explanation,
                            warnings,
                        };
                    }
                },
                Err(e) => {
                    tracing::warn!(error = %e, "LLM provider unavailable; falling back to rule-based parser");
                    let (cfg, mut warnings, explanation) = interpret_prompt_rule_based(prompt);
                    warnings.insert(
                        0,
                        format!("LLM unavailable ({e}); used deterministic fallback"),
                    );
                    return AiInterpretResponse {
                        prompt: prompt.to_string(),
                        configuration: cfg,
                        provider_used: "rule_based_nlp".to_string(),
                        used_fallback: true,
                        explanation,
                        warnings,
                    };
                }
            }
        }

        let (cfg, warnings, explanation) = interpret_prompt_rule_based(prompt);
        AiInterpretResponse {
            prompt: prompt.to_string(),
            configuration: cfg,
            provider_used: "rule_based_nlp".to_string(),
            used_fallback: true,
            explanation,
            warnings,
        }
    }
}

/// Future-ready interface for semantic scene/object/CLIP visual intelligence plugins.
#[allow(dead_code)]
pub trait VisualIntelligenceExtension: Send + Sync {
    fn model_name(&self) -> &'static str;
    fn infer_scene_tags(&self, profile: &ImageColorProfile) -> Vec<String>;
}

#[allow(dead_code)]
pub struct HeuristicVisualIntelligence;

impl VisualIntelligenceExtension for HeuristicVisualIntelligence {
    fn model_name(&self) -> &'static str {
        "heuristic_color_spatial_v1"
    }

    fn infer_scene_tags(&self, p: &ImageColorProfile) -> Vec<String> {
        let mut tags = vec![p.visual_hints.orientation.clone()];
        if p.visual_hints.sky_blue_ratio > 0.25 && p.visual_hints.foliage_green_ratio > 0.15 {
            tags.push("outdoor_nature".to_string());
        } else if p.visual_hints.foliage_green_ratio > 0.30 {
            tags.push("foliage_landscape".to_string());
        } else if p.visual_hints.sky_blue_ratio > 0.35 {
            tags.push("sky_seascape".to_string());
        }
        if p.visual_hints.contrast_score > 0.45 && p.proportions.neutral_ratio > 0.4 {
            tags.push("architecture_editorial".to_string());
        }
        if p.brightness < 0.30 {
            tags.push("low_key_night".to_string());
        }
        tags
    }
}
