use palette::{FromColor, Hsl, Hsv, Lab, Srgb};

use crate::models::color::{
    ColorCategory, ColorCharacteristic, ColorRelationship, ColorTemperature, ComparisonWeights,
    DominantColor, HslColor, HsvColor, ImageColorProfile, LabColor, RgbColor,
};

pub fn rgb_to_hex(rgb: RgbColor) -> String {
    format!("#{:02X}{:02X}{:02X}", rgb.r, rgb.g, rgb.b)
}

pub fn hex_to_rgb(hex: &str) -> Option<RgbColor> {
    let clean = hex.trim().trim_start_matches('#');
    if clean.len() != 6 {
        return None;
    }
    let r = u8::from_str_radix(&clean[0..2], 16).ok()?;
    let g = u8::from_str_radix(&clean[2..4], 16).ok()?;
    let b = u8::from_str_radix(&clean[4..6], 16).ok()?;
    Some(RgbColor { r, g, b })
}

pub fn rgb_to_srgb_f32(rgb: RgbColor) -> Srgb<f32> {
    Srgb::new(
        rgb.r as f32 / 255.0,
        rgb.g as f32 / 255.0,
        rgb.b as f32 / 255.0,
    )
}

pub fn rgb_to_hsv(rgb: RgbColor) -> HsvColor {
    let hsv = Hsv::from_color(rgb_to_srgb_f32(rgb));
    let mut h = hsv.hue.into_positive_degrees() as f64;
    if h.is_nan() {
        h = 0.0;
    }
    HsvColor {
        h: h.rem_euclid(360.0),
        s: (hsv.saturation as f64).clamp(0.0, 1.0),
        v: (hsv.value as f64).clamp(0.0, 1.0),
    }
}

pub fn rgb_to_hsl(rgb: RgbColor) -> HslColor {
    let hsl = Hsl::from_color(rgb_to_srgb_f32(rgb));
    let mut h = hsl.hue.into_positive_degrees() as f64;
    if h.is_nan() {
        h = 0.0;
    }
    HslColor {
        h: h.rem_euclid(360.0),
        s: (hsl.saturation as f64).clamp(0.0, 1.0),
        l: (hsl.lightness as f64).clamp(0.0, 1.0),
    }
}

pub fn rgb_to_lab(rgb: RgbColor) -> LabColor {
    let srgb_linear = rgb_to_srgb_f32(rgb).into_linear();
    let lab = Lab::from_color(srgb_linear);
    LabColor {
        l: lab.l as f64,
        a: lab.a as f64,
        b: lab.b as f64,
    }
}

pub fn lab_to_rgb(lab: LabColor) -> RgbColor {
    let p_lab = Lab::new(lab.l as f32, lab.a as f32, lab.b as f32);
    let srgb: Srgb<f32> = Srgb::from_color(p_lab);
    RgbColor {
        r: (srgb.red.clamp(0.0, 1.0) * 255.0).round() as u8,
        g: (srgb.green.clamp(0.0, 1.0) * 255.0).round() as u8,
        b: (srgb.blue.clamp(0.0, 1.0) * 255.0).round() as u8,
    }
}

/// Exact CIEDE2000 perceptual color difference (ΔE00) per Sharma, Wu, Dalal (2005).
pub fn ciede2000(c1: LabColor, c2: LabColor) -> f64 {
    let k_l = 1.0_f64;
    let k_c = 1.0_f64;
    let k_h = 1.0_f64;

    let c_1 = (c1.a * c1.a + c1.b * c1.b).sqrt();
    let c_2 = (c2.a * c2.a + c2.b * c2.b).sqrt();
    let c_bar = 0.5 * (c_1 + c_2);

    let c_bar7 = c_bar.powi(7);
    let pow25_7 = 25.0_f64.powi(7);
    let g = 0.5 * (1.0 - (c_bar7 / (c_bar7 + pow25_7)).sqrt());

    let a1_prime = (1.0 + g) * c1.a;
    let a2_prime = (1.0 + g) * c2.a;

    let c1_prime = (a1_prime * a1_prime + c1.b * c1.b).sqrt();
    let c2_prime = (a2_prime * a2_prime + c2.b * c2.b).sqrt();

    let h_prime = |b: f64, a_prime: f64| -> f64 {
        if b == 0.0 && a_prime == 0.0 {
            0.0
        } else {
            b.atan2(a_prime).to_degrees().rem_euclid(360.0)
        }
    };

    let h1_prime = h_prime(c1.b, a1_prime);
    let h2_prime = h_prime(c2.b, a2_prime);

    let delta_l_prime = c2.l - c1.l;
    let delta_c_prime = c2_prime - c1_prime;

    let c_prod = c1_prime * c2_prime;
    let delta_h_prime_deg = if c_prod == 0.0 {
        0.0
    } else {
        let diff = h2_prime - h1_prime;
        if diff.abs() <= 180.0 {
            diff
        } else if diff > 180.0 {
            diff - 360.0
        } else {
            diff + 360.0
        }
    };

    let delta_big_h_prime =
        2.0 * c_prod.sqrt() * (delta_h_prime_deg.to_radians() / 2.0).sin();

    let l_bar_prime = 0.5 * (c1.l + c2.l);
    let c_bar_prime = 0.5 * (c1_prime + c2_prime);

    let h_bar_prime = if c_prod == 0.0 {
        h1_prime + h2_prime
    } else if (h1_prime - h2_prime).abs() <= 180.0 {
        0.5 * (h1_prime + h2_prime)
    } else if h1_prime + h2_prime < 360.0 {
        0.5 * (h1_prime + h2_prime + 360.0)
    } else {
        0.5 * (h1_prime + h2_prime - 360.0)
    };

    let t = 1.0
        - 0.17 * (h_bar_prime - 30.0).to_radians().cos()
        + 0.24 * (2.0 * h_bar_prime).to_radians().cos()
        + 0.32 * (3.0 * h_bar_prime + 6.0).to_radians().cos()
        - 0.20 * (4.0 * h_bar_prime - 63.0).to_radians().cos();

    let delta_theta = 30.0 * (-((h_bar_prime - 275.0) / 25.0).powi(2)).exp();
    let c_bar_prime7 = c_bar_prime.powi(7);
    let r_c = 2.0 * (c_bar_prime7 / (c_bar_prime7 + pow25_7)).sqrt();

    let l_term = (l_bar_prime - 50.0).powi(2);
    let s_l = 1.0 + (0.015 * l_term) / (20.0 + l_term).sqrt();
    let s_c = 1.0 + 0.045 * c_bar_prime;
    let s_h = 1.0 + 0.015 * c_bar_prime * t;
    let r_t = -(2.0 * delta_theta).to_radians().sin() * r_c;

    let term_l = delta_l_prime / (k_l * s_l);
    let term_c = delta_c_prime / (k_c * s_c);
    let term_h = delta_big_h_prime / (k_h * s_h);

    (term_l * term_l + term_c * term_c + term_h * term_h + r_t * term_c * term_h).sqrt()
}

pub fn hue_distance_deg(h1: f64, h2: f64) -> f64 {
    let diff = (h1 - h2).abs().rem_euclid(360.0);
    if diff > 180.0 { 360.0 - diff } else { diff }
}

pub fn complementary_hue(h: f64) -> f64 {
    (h + 180.0).rem_euclid(360.0)
}

pub fn split_complementary_hues(h: f64) -> (f64, f64) {
    ((h + 150.0).rem_euclid(360.0), (h + 210.0).rem_euclid(360.0))
}

pub fn triadic_hues(h: f64) -> (f64, f64) {
    ((h + 120.0).rem_euclid(360.0), (h + 240.0).rem_euclid(360.0))
}

pub fn analogous_hues(h: f64) -> (f64, f64) {
    ((h + 30.0).rem_euclid(360.0), (h - 30.0).rem_euclid(360.0))
}

pub fn classify_color_category(hsv: HsvColor, lab: LabColor) -> ColorCategory {
    let chroma = (lab.a * lab.a + lab.b * lab.b).sqrt();

    if hsv.v < 0.14 || lab.l < 13.0 {
        return ColorCategory::Black;
    }
    if hsv.s < 0.12 && chroma < 10.0 {
        if lab.l > 84.0 || hsv.v > 0.86 {
            return ColorCategory::White;
        }
        return ColorCategory::Grey;
    }

    let h = hsv.h.rem_euclid(360.0);
    // Detect brown: warm orange/red/yellow hue with low-to-medium lightness and moderate saturation
    if (12.0..=48.0).contains(&h) && hsv.v < 0.58 && lab.l < 54.0 && hsv.s > 0.22 {
        return ColorCategory::Brown;
    }

    // Detect pink: red/magenta hue with high lightness or pastel warmth
    if ((315.0..=360.0).contains(&h) || (0.0..=14.0).contains(&h))
        && (lab.l > 64.0 || (hsv.v > 0.72 && hsv.s < 0.65))
    {
        return ColorCategory::Pink;
    }

    if (0.0..15.0).contains(&h) || (340.0..=360.0).contains(&h) {
        ColorCategory::Red
    } else if (15.0..42.0).contains(&h) {
        ColorCategory::Orange
    } else if (42.0..68.0).contains(&h) {
        ColorCategory::Yellow
    } else if (68.0..158.0).contains(&h) {
        ColorCategory::Green
    } else if (158.0..195.0).contains(&h) {
        ColorCategory::Cyan
    } else if (195.0..255.0).contains(&h) {
        ColorCategory::Blue
    } else if (255.0..305.0).contains(&h) {
        ColorCategory::Purple
    } else {
        ColorCategory::Pink
    }
}

pub fn classify_temperature(hsv: HsvColor, lab: LabColor) -> ColorTemperature {
    let chroma = (lab.a * lab.a + lab.b * lab.b).sqrt();
    if hsv.s < 0.14 || chroma < 11.0 {
        return ColorTemperature::Neutral;
    }
    let h = hsv.h.rem_euclid(360.0);
    // Warm hues: red, orange, yellow, magenta-pink (0..75 or 305..360)
    // Cool hues: green-cyan, cyan, blue, indigo-violet (140..285)
    // Transition zones (75..140 yellow-green, 285..305 purple) use Lab b* / a* warmth cue
    if (0.0..75.0).contains(&h) || (305.0..=360.0).contains(&h) {
        ColorTemperature::Warm
    } else if (140.0..285.0).contains(&h) {
        ColorTemperature::Cool
    } else if lab.b > 10.0 {
        ColorTemperature::Warm
    } else {
        ColorTemperature::Cool
    }
}

pub fn classify_characteristics(
    hsv: HsvColor,
    lab: LabColor,
    brightness: f64,
    saturation: f64,
) -> Vec<ColorCharacteristic> {
    let mut tags = Vec::new();
    match classify_temperature(hsv, lab) {
        ColorTemperature::Warm => tags.push(ColorCharacteristic::Warm),
        ColorTemperature::Cool => tags.push(ColorCharacteristic::Cool),
        ColorTemperature::Neutral => tags.push(ColorCharacteristic::Neutral),
    }

    if brightness < 0.34 {
        tags.push(ColorCharacteristic::Dark);
    } else if brightness > 0.72 {
        tags.push(ColorCharacteristic::Light);
    }

    if saturation >= 0.62 && brightness >= 0.25 {
        tags.push(ColorCharacteristic::Vibrant);
    } else if brightness >= 0.68 && saturation >= 0.16 && saturation <= 0.48 {
        tags.push(ColorCharacteristic::Pastel);
    } else if saturation < 0.32 {
        tags.push(ColorCharacteristic::Muted);
    }

    tags
}

pub fn classify_relationship(
    p1: &ImageColorProfile,
    p2: &ImageColorProfile,
) -> ColorRelationship {
    let de = ciede2000(p1.average_lab, p2.average_lab);
    let dh = hue_distance_deg(p1.hue, p2.hue);
    if de < 14.0 {
        ColorRelationship::Similar
    } else if p1.color_category == p2.color_category && dh < 22.0 {
        ColorRelationship::Monochromatic
    } else if dh <= 40.0 {
        ColorRelationship::Analogous
    } else if (155.0..=180.0).contains(&dh) {
        ColorRelationship::Complementary
    } else if (135.0..155.0).contains(&dh) {
        ColorRelationship::SplitComplementary
    } else if (105.0..135.0).contains(&dh) {
        ColorRelationship::Triadic
    } else {
        ColorRelationship::Analogous
    }
}

pub fn resolve_named_color(spec: &str) -> Option<LabColor> {
    let trimmed = spec.trim();
    if let Some(rgb) = hex_to_rgb(trimmed) {
        return Some(rgb_to_lab(rgb));
    }
    let key = trimmed.to_lowercase().replace([' ', '-'], "_");
    let rgb = match key.as_str() {
        "red" => RgbColor { r: 215, g: 45, b: 45 },
        "dark_red" | "crimson" | "maroon" => RgbColor { r: 128, g: 18, b: 28 },
        "bright_red" | "scarlet" => RgbColor { r: 245, g: 32, b: 32 },
        "orange" => RgbColor { r: 238, g: 125, b: 35 },
        "dark_orange" | "rust" | "terracotta" => RgbColor { r: 175, g: 72, b: 32 },
        "yellow" | "gold" | "golden" => RgbColor { r: 240, g: 200, b: 40 },
        "light_yellow" | "cream" => RgbColor { r: 248, g: 240, b: 185 },
        "green" => RgbColor { r: 52, g: 158, b: 78 },
        "dark_green" | "forest_green" => RgbColor { r: 24, g: 88, b: 42 },
        "light_green" | "mint" | "sage" => RgbColor { r: 156, g: 216, b: 168 },
        "cyan" | "aqua" | "turquoise" => RgbColor { r: 30, g: 195, b: 205 },
        "teal" => RgbColor { r: 20, g: 128, b: 132 },
        "blue" => RgbColor { r: 35, g: 110, b: 210 },
        "dark_blue" | "navy" | "indigo" | "midnight" => RgbColor { r: 18, g: 42, b: 105 },
        "light_blue" | "sky_blue" | "baby_blue" | "pastel_blue" => RgbColor { r: 145, g: 200, b: 242 },
        "purple" | "violet" => RgbColor { r: 135, g: 62, b: 195 },
        "lavender" | "pastel_purple" => RgbColor { r: 195, g: 170, b: 232 },
        "pink" | "rose" => RgbColor { r: 235, g: 105, b: 155 },
        "pastel_pink" | "blush" => RgbColor { r: 246, g: 192, b: 210 },
        "brown" | "sepia" | "earth" => RgbColor { r: 132, g: 84, b: 48 },
        "beige" | "tan" | "sand" => RgbColor { r: 214, g: 192, b: 158 },
        "black" | "dark" | "charcoal" => RgbColor { r: 18, g: 18, b: 22 },
        "white" | "light" | "ivory" => RgbColor { r: 246, g: 246, b: 244 },
        "grey" | "gray" | "silver" | "neutral" | "slate" => RgbColor { r: 130, g: 132, b: 136 },
        _ => return None,
    };
    Some(rgb_to_lab(rgb))
}

#[derive(Debug, Clone, Copy)]
pub struct ProfileComparison {
    pub similarity: f64,
    pub distance: f64,
    pub dominant_delta_e: f64,
}

/// Weighted perceptual distance between two dominant-color palettes using bidirectional best match.
pub fn dominant_palette_delta_e(a: &[DominantColor], b: &[DominantColor]) -> f64 {
    if a.is_empty() || b.is_empty() {
        return 50.0;
    }

    let one_way = |src: &[DominantColor], dst: &[DominantColor]| -> f64 {
        let mut total_w = 0.0;
        let mut acc = 0.0;
        for c in src {
            let w = (c.percentage / 100.0).max(0.05);
            let min_de = dst
                .iter()
                .map(|d| ciede2000(c.lab, d.lab))
                .fold(f64::INFINITY, f64::min);
            acc += w * min_de;
            total_w += w;
        }
        if total_w > 0.0 { acc / total_w } else { 50.0 }
    };

    0.5 * (one_way(a, b) + one_way(b, a))
}

pub fn cosine_similarity_f64(a: &[f64], b: &[f64]) -> f64 {
    if a.len() != b.len() || a.is_empty() {
        return 0.0;
    }
    let mut dot = 0.0;
    let mut na = 0.0;
    let mut nb = 0.0;
    for (x, y) in a.iter().zip(b.iter()) {
        dot += x * y;
        na += x * x;
        nb += y * y;
    }
    let denom = na.sqrt() * nb.sqrt();
    if denom > 1e-12 {
        (dot / denom).clamp(0.0, 1.0)
    } else {
        0.0
    }
}

pub fn cosine_similarity_f32(a: &[f32], b: &[f32]) -> f64 {
    if a.len() != b.len() || a.is_empty() {
        return 0.0;
    }
    let mut dot = 0.0_f64;
    let mut na = 0.0_f64;
    let mut nb = 0.0_f64;
    for (x, y) in a.iter().zip(b.iter()) {
        let xf = *x as f64;
        let yf = *y as f64;
        dot += xf * yf;
        na += xf * xf;
        nb += yf * yf;
    }
    let denom = na.sqrt() * nb.sqrt();
    if denom > 1e-12 {
        ((dot / denom) + 1.0) * 0.5
    } else {
        0.5
    }
}

pub fn compare_profiles(
    a: &ImageColorProfile,
    b: &ImageColorProfile,
    weights: &ComparisonWeights,
) -> ProfileComparison {
    let dom_de = dominant_palette_delta_e(&a.dominant_colors, &b.dominant_colors);
    let avg_de = ciede2000(a.average_lab, b.average_lab);
    let combined_de = 0.65 * dom_de + 0.35 * avg_de;
    // Normalize perceptual delta E (~0..85 range for typical images) into [0, 1] similarity
    let dom_sim = (-combined_de / 32.0).exp();

    let hist_sim = cosine_similarity_f64(&a.color_histogram, &b.color_histogram);
    let bright_sim = 1.0 - (a.brightness - b.brightness).abs().clamp(0.0, 1.0);
    let sat_sim = 1.0 - (a.saturation - b.saturation).abs().clamp(0.0, 1.0);
    // Reduce hue weight impact when both images are near-neutral
    let chromaticity = (a.saturation.min(b.saturation) * 2.5).clamp(0.15, 1.0);
    let raw_hue_sim = 1.0 - (hue_distance_deg(a.hue, b.hue) / 180.0);
    let hue_sim = 1.0 - chromaticity * (1.0 - raw_hue_sim);
    let emb_sim = cosine_similarity_f32(&a.embedding, &b.embedding);

    let total_w = (weights.dominant_color
        + weights.histogram
        + weights.brightness
        + weights.saturation
        + weights.hue
        + weights.embedding)
        .max(1e-6);

    let similarity = (weights.dominant_color * dom_sim
        + weights.histogram * hist_sim
        + weights.brightness * bright_sim
        + weights.saturation * sat_sim
        + weights.hue * hue_sim
        + weights.embedding * emb_sim)
        / total_w;

    ProfileComparison {
        similarity: similarity.clamp(0.0, 1.0),
        distance: (1.0 - similarity).clamp(0.0, 1.0),
        dominant_delta_e: combined_de,
    }
}
