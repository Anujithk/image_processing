use std::io::Cursor;

use chrono::Utc;
use image::{DynamicImage, GenericImageView, ImageFormat, RgbImage, imageops::FilterType};
use rayon::prelude::*;
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::{
    color_engine::{
        ciede2000, classify_characteristics, classify_color_category, classify_temperature,
        lab_to_rgb, rgb_to_hex, rgb_to_hsl, rgb_to_hsv, rgb_to_lab,
    },
    error::{AppError, AppResult},
    models::color::{
        ColorProportions, DominantColor, ImageColorProfile, LabColor, RgbColor, SceneVisualHints,
    },
};

pub struct DecodedImageOutput {
    pub width: u32,
    pub height: u32,
    pub mime_type: String,
    pub format: ImageFormat,
    pub thumbnail_jpeg: Vec<u8>,
    pub analysis_rgb: RgbImage,
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hex::encode(hasher.finalize())
}

pub fn detect_safe_format(bytes: &[u8]) -> AppResult<(ImageFormat, &'static str)> {
    let fmt = image::guess_format(bytes).map_err(|_| {
        AppError::UnsupportedMedia(
            "Unable to recognize image format from file header; supported: JPEG, PNG, WEBP, GIF, BMP, TIFF".to_string(),
        )
    })?;

    let mime = match fmt {
        ImageFormat::Jpeg => "image/jpeg",
        ImageFormat::Png => "image/png",
        ImageFormat::WebP => "image/webp",
        ImageFormat::Gif => "image/gif",
        ImageFormat::Bmp => "image/bmp",
        ImageFormat::Tiff => "image/tiff",
        _ => {
            return Err(AppError::UnsupportedMedia(format!(
                "Image format {:?} is not enabled",
                fmt
            )));
        }
    };
    Ok((fmt, mime))
}

/// Decodes image bytes with safety guards, generates a resized JPEG thumbnail,
/// and produces a compact downsampled RGB buffer for color analysis before dropping the full-res buffer.
pub fn decode_thumbnail_and_sample(
    bytes: &[u8],
    thumbnail_max_dim: u32,
    analysis_max_dim: u32,
) -> AppResult<DecodedImageOutput> {
    let (format, mime) = detect_safe_format(bytes)?;
    let img: DynamicImage = image::load_from_memory_with_format(bytes, format)
        .map_err(|e| AppError::ImageProcessing(format!("Corrupted or invalid image data: {e}")))?;

    let (width, height) = img.dimensions();
    if width == 0 || height == 0 {
        return Err(AppError::ImageProcessing(
            "Image has zero width or height".to_string(),
        ));
    }

    // Prevent extreme decompression bombs on dimensions (> 25,000 px on a side)
    if width > 25_000 || height > 25_000 {
        return Err(AppError::Validation(format!(
            "Image dimensions {}x{} exceed safety limits",
            width, height
        )));
    }

    let thumb_img = if width > thumbnail_max_dim || height > thumbnail_max_dim {
        img.resize(thumbnail_max_dim, thumbnail_max_dim, FilterType::Triangle)
    } else {
        img.clone()
    };

    let mut thumb_buf = Cursor::new(Vec::new());
    thumb_img
        .to_rgb8()
        .write_to(&mut thumb_buf, ImageFormat::Jpeg)
        .map_err(|e| AppError::ImageProcessing(format!("Failed to encode thumbnail: {e}")))?;
    drop(thumb_img);

    let analysis_img = if width > analysis_max_dim || height > analysis_max_dim {
        img.resize(analysis_max_dim, analysis_max_dim, FilterType::Nearest)
    } else {
        img
    };

    let analysis_rgb = analysis_img.to_rgb8();

    Ok(DecodedImageOutput {
        width,
        height,
        mime_type: mime.to_string(),
        format,
        thumbnail_jpeg: thumb_buf.into_inner(),
        analysis_rgb,
    })
}

pub fn analyze_bytes(
    image_id: Uuid,
    bytes: &[u8],
    analysis_max_dim: u32,
) -> AppResult<(u32, u32, ImageColorProfile)> {
    let (format, _) = detect_safe_format(bytes)?;
    let img = image::load_from_memory_with_format(bytes, format)
        .map_err(|e| AppError::ImageProcessing(format!("Failed to decode image: {e}")))?;
    let (width, height) = img.dimensions();
    let sample = if width > analysis_max_dim || height > analysis_max_dim {
        img.resize(analysis_max_dim, analysis_max_dim, FilterType::Nearest)
    } else {
        img
    };
    let rgb = sample.to_rgb8();
    let profile = analyze_rgb_sample(image_id, &rgb, width, height);
    Ok((width, height, profile))
}

/// Parallel batch analysis using Rayon work-stealing across CPU cores.
pub fn analyze_samples_parallel(
    items: &[(Uuid, &RgbImage, u32, u32)],
) -> Vec<ImageColorProfile> {
    items
        .par_iter()
        .map(|&(id, rgb, w, h)| analyze_rgb_sample(id, rgb, w, h))
        .collect()
}

/// Computes the full structured `ImageColorProfile` from a downsampled `RgbImage`.
pub fn analyze_rgb_sample(
    image_id: Uuid,
    sample: &RgbImage,
    original_width: u32,
    original_height: u32,
) -> ImageColorProfile {
    let (sw, sh) = sample.dimensions();
    let total_pixels = (sw as usize * sh as usize).max(1);

    let mut sum_r = 0.0_f64;
    let mut sum_g = 0.0_f64;
    let mut sum_b = 0.0_f64;
    let mut sum_luma = 0.0_f64;
    let mut sum_sat = 0.0_f64;
    let mut hue_sin_sum = 0.0_f64;
    let mut hue_cos_sum = 0.0_f64;
    let mut hue_weight_sum = 0.0_f64;

    let mut hue_bins = vec![0.0_f64; 12];
    let mut hist_bins = vec![0.0_f64; 24];

    let mut warm_px = 0usize;
    let mut cool_px = 0usize;
    let mut neutral_px = 0usize;
    let mut dark_px = 0usize;
    let mut mid_px = 0usize;
    let mut light_px = 0usize;

    let mut sky_blue_px = 0usize;
    let mut upper_half_px = 0usize;
    let mut foliage_px = 0usize;
    let mut warm_earth_px = 0usize;

    // 3x3 spatial grid Lab accumulators for 36-dim perceptual embedding
    let mut grid_lab = [[0.0_f64; 3]; 9];
    let mut grid_counts = [0usize; 9];

    let mut lab_samples: Vec<LabColor> = Vec::with_capacity(total_pixels.min(4096));
    let stride = (total_pixels / 4096).max(1);

    let mut luma_values: Vec<f64> = Vec::with_capacity(total_pixels);

    for (idx, (x, y, px)) in sample.enumerate_pixels().enumerate() {
        let rgb = RgbColor {
            r: px[0],
            g: px[1],
            b: px[2],
        };
        let hsv = rgb_to_hsv(rgb);
        let lab = rgb_to_lab(rgb);

        sum_r += rgb.r as f64;
        sum_g += rgb.g as f64;
        sum_b += rgb.b as f64;

        let luma = (0.2126 * rgb.r as f64 + 0.7152 * rgb.g as f64 + 0.0722 * rgb.b as f64) / 255.0;
        sum_luma += luma;
        luma_values.push(luma);
        sum_sat += hsv.s;

        // Circular hue mean weighted by saturation & brightness
        let h_rad = hsv.h.to_radians();
        let w_h = hsv.s * (0.2 + 0.8 * hsv.v);
        hue_sin_sum += w_h * h_rad.sin();
        hue_cos_sum += w_h * h_rad.cos();
        hue_weight_sum += w_h;

        let h_bin = ((hsv.h / 30.0).floor() as usize).min(11);
        hue_bins[h_bin] += hsv.s.max(0.02);

        // 24-bin histogram:
        // bins 0..11: chromatic high/mid luminance (L* >= 50)
        // bins 12..20: chromatic dark/rich (9 collapsed hue sectors across 40 deg)
        // bins 21..23: achromatic dark / mid / light
        if hsv.s < 0.14 {
            if luma < 0.33 {
                hist_bins[21] += 1.0;
            } else if luma < 0.68 {
                hist_bins[22] += 1.0;
            } else {
                hist_bins[23] += 1.0;
            }
        } else if lab.l >= 50.0 {
            hist_bins[h_bin] += 1.0;
        } else {
            let dark_h_bin = ((hsv.h / 40.0).floor() as usize).min(8);
            hist_bins[12 + dark_h_bin] += 1.0;
        }

        match classify_temperature(hsv, lab) {
            crate::models::color::ColorTemperature::Warm => warm_px += 1,
            crate::models::color::ColorTemperature::Cool => cool_px += 1,
            crate::models::color::ColorTemperature::Neutral => neutral_px += 1,
        }

        if luma < 0.33 {
            dark_px += 1;
        } else if luma < 0.68 {
            mid_px += 1;
        } else {
            light_px += 1;
        }

        if y < sh / 2 {
            upper_half_px += 1;
            if (185.0..=245.0).contains(&hsv.h) && hsv.s > 0.18 && luma > 0.35 {
                sky_blue_px += 1;
            }
        }
        if (75.0..=155.0).contains(&hsv.h) && hsv.s > 0.20 {
            foliage_px += 1;
        }
        if (12.0..=45.0).contains(&hsv.h) && hsv.s > 0.16 && hsv.s < 0.75 {
            warm_earth_px += 1;
        }

        let gx = ((x as usize * 3) / sw.max(1) as usize).min(2);
        let gy = ((y as usize * 3) / sh.max(1) as usize).min(2);
        let cell = gy * 3 + gx;
        grid_lab[cell][0] += lab.l;
        grid_lab[cell][1] += lab.a;
        grid_lab[cell][2] += lab.b;
        grid_counts[cell] += 1;

        if idx % stride == 0 {
            lab_samples.push(lab);
        }
    }

    let n = total_pixels as f64;
    let avg_rgb = RgbColor {
        r: (sum_r / n).round().clamp(0.0, 255.0) as u8,
        g: (sum_g / n).round().clamp(0.0, 255.0) as u8,
        b: (sum_b / n).round().clamp(0.0, 255.0) as u8,
    };
    let avg_hsv = rgb_to_hsv(avg_rgb);
    let avg_hsl = rgb_to_hsl(avg_rgb);
    let avg_lab = rgb_to_lab(avg_rgb);

    let brightness = (sum_luma / n).clamp(0.0, 1.0);
    let saturation = (sum_sat / n).clamp(0.0, 1.0);
    let hue = if hue_weight_sum > 1e-4 {
        hue_sin_sum
            .atan2(hue_cos_sum)
            .to_degrees()
            .rem_euclid(360.0)
    } else {
        avg_hsv.h
    };

    // Normalize distributions
    let hue_sum: f64 = hue_bins.iter().sum();
    if hue_sum > 0.0 {
        for v in &mut hue_bins {
            *v /= hue_sum;
        }
    }
    let hist_sum: f64 = hist_bins.iter().sum();
    if hist_sum > 0.0 {
        for v in &mut hist_bins {
            *v /= hist_sum;
        }
    }

    // Dominant & secondary colors via deterministic CIELAB K-means++
    let all_clusters = extract_dominant_lab_clusters(&lab_samples, 6);
    let split_idx = all_clusters.len().min(3);
    let dominant_colors = all_clusters[..split_idx].to_vec();
    let secondary_colors = all_clusters[split_idx..].to_vec();

    let primary_dom = dominant_colors.first();
    let primary_hsv = primary_dom.map(|d| d.hsv).unwrap_or(avg_hsv);
    let primary_lab = primary_dom.map(|d| d.lab).unwrap_or(avg_lab);

    let color_category = if primary_dom.map(|d| d.percentage).unwrap_or(0.0) >= 35.0 {
        classify_color_category(primary_hsv, primary_lab)
    } else {
        classify_color_category(avg_hsv, avg_lab)
    };
    let color_temperature = classify_temperature(
        RgbColor {
            r: avg_rgb.r,
            g: avg_rgb.g,
            b: avg_rgb.b,
        }
        .pipe(rgb_to_hsv),
        avg_lab,
    );
    let characteristics = classify_characteristics(avg_hsv, avg_lab, brightness, saturation);

    let proportions = ColorProportions {
        warm_ratio: warm_px as f64 / n,
        cool_ratio: cool_px as f64 / n,
        neutral_ratio: neutral_px as f64 / n,
        dark_ratio: dark_px as f64 / n,
        mid_ratio: mid_px as f64 / n,
        light_ratio: light_px as f64 / n,
    };

    // Contrast (std dev of luminance * 2) & edge energy
    let luma_var = luma_values
        .iter()
        .map(|l| {
            let d = l - brightness;
            d * d
        })
        .sum::<f64>()
        / n;
    let contrast_score = (luma_var.sqrt() * 2.4).clamp(0.0, 1.0);

    // Shannon entropy of 24-bin histogram normalized by ln(24)
    let entropy = -hist_bins
        .iter()
        .filter(|&&p| p > 1e-6)
        .map(|&p| p * p.ln())
        .sum::<f64>();
    let color_diversity = (entropy / (24.0_f64.ln())).clamp(0.0, 1.0);

    let aspect_ratio = if original_height > 0 {
        original_width as f64 / original_height as f64
    } else {
        1.0
    };
    let orientation = if (aspect_ratio - 1.0).abs() <= 0.08 {
        "square".to_string()
    } else if aspect_ratio > 1.0 {
        "landscape".to_string()
    } else {
        "portrait".to_string()
    };

    // Build 36-dim L2-normalized perceptual spatial+color embedding
    let mut embedding = Vec::with_capacity(36);
    for cell in 0..9 {
        let cnt = grid_counts[cell].max(1) as f64;
        embedding.push(((grid_lab[cell][0] / cnt) / 100.0) as f32);
        embedding.push(((grid_lab[cell][1] / cnt) / 128.0) as f32);
        embedding.push(((grid_lab[cell][2] / cnt) / 128.0) as f32);
    }
    embedding.push(brightness as f32);
    embedding.push(saturation as f32);
    embedding.push(contrast_score as f32);
    embedding.push(color_diversity as f32);
    embedding.push((aspect_ratio / 2.5).clamp(0.0, 1.0) as f32);
    embedding.push((hue / 360.0) as f32);
    embedding.push(proportions.warm_ratio as f32);
    embedding.push(proportions.cool_ratio as f32);
    embedding.push(proportions.neutral_ratio as f32);

    let norm: f32 = embedding.iter().map(|x| x * x).sum::<f32>().sqrt();
    if norm > 1e-6 {
        for v in &mut embedding {
            *v /= norm;
        }
    }

    let visual_hints = SceneVisualHints {
        orientation,
        contrast_score,
        color_diversity,
        sky_blue_ratio: sky_blue_px as f64 / upper_half_px.max(1) as f64,
        foliage_green_ratio: foliage_px as f64 / n,
        warm_skin_earth_ratio: warm_earth_px as f64 / n,
    };

    ImageColorProfile {
        id: Uuid::new_v4(),
        image_id,
        dominant_colors,
        secondary_colors,
        average_color: rgb_to_hex(avg_rgb),
        average_rgb: avg_rgb,
        average_hsv: avg_hsv,
        average_hsl: avg_hsl,
        average_lab: avg_lab,
        brightness,
        saturation,
        hue,
        color_temperature,
        color_category,
        characteristics,
        hue_distribution: hue_bins,
        color_histogram: hist_bins,
        proportions,
        embedding,
        visual_hints,
        aspect_ratio,
        analyzed_at: Utc::now(),
    }
}

trait PipeExt: Sized {
    fn pipe<R>(self, f: impl FnOnce(Self) -> R) -> R {
        f(self)
    }
}
impl<T> PipeExt for T {}

fn lab_sq_dist(a: LabColor, b: LabColor) -> f64 {
    let dl = a.l - b.l;
    let da = a.a - b.a;
    let db = a.b - b.b;
    dl * dl + da * da + db * db
}

/// Deterministic K-means++ in CIELAB space with cluster merging for clean perceptual palettes.
fn extract_dominant_lab_clusters(samples: &[LabColor], k: usize) -> Vec<DominantColor> {
    if samples.is_empty() {
        return Vec::new();
    }
    let k = k.min(samples.len()).max(1);

    // Deterministic furthest-point seeding starting from median lightness pixel
    let mut centroids: Vec<LabColor> = Vec::with_capacity(k);
    let first = samples[samples.len() / 2];
    centroids.push(first);

    for _ in 1..k {
        let mut best_idx = 0usize;
        let mut best_dist = -1.0_f64;
        for (i, &pt) in samples.iter().enumerate() {
            let min_d = centroids
                .iter()
                .map(|&c| lab_sq_dist(pt, c))
                .fold(f64::INFINITY, f64::min);
            if min_d > best_dist {
                best_dist = min_d;
                best_idx = i;
            }
        }
        centroids.push(samples[best_idx]);
    }

    let mut assignments = vec![0usize; samples.len()];
    for _iter in 0..14 {
        let mut changed = false;
        for (i, &pt) in samples.iter().enumerate() {
            let mut best_c = 0usize;
            let mut best_d = f64::INFINITY;
            for (c_idx, &c) in centroids.iter().enumerate() {
                let d = lab_sq_dist(pt, c);
                if d < best_d {
                    best_d = d;
                    best_c = c_idx;
                }
            }
            if assignments[i] != best_c {
                assignments[i] = best_c;
                changed = true;
            }
        }

        let mut sums = vec![[0.0_f64; 3]; k];
        let mut counts = vec![0usize; k];
        for (i, &pt) in samples.iter().enumerate() {
            let c = assignments[i];
            sums[c][0] += pt.l;
            sums[c][1] += pt.a;
            sums[c][2] += pt.b;
            counts[c] += 1;
        }
        for c in 0..k {
            if counts[c] > 0 {
                let n = counts[c] as f64;
                centroids[c] = LabColor {
                    l: sums[c][0] / n,
                    a: sums[c][1] / n,
                    b: sums[c][2] / n,
                };
            }
        }
        if !changed {
            break;
        }
    }

    let mut counts = vec![0usize; k];
    for &c in &assignments {
        counts[c] += 1;
    }

    // Collect non-empty clusters and merge near-identical perceptual clusters (ΔE00 < 7.5)
    let mut raw_clusters: Vec<(LabColor, usize)> = centroids
        .into_iter()
        .zip(counts)
        .filter(|&(_, cnt)| cnt > 0)
        .collect();
    raw_clusters.sort_by(|a, b| b.1.cmp(&a.1));

    let mut merged: Vec<(LabColor, usize)> = Vec::new();
    for (lab, cnt) in raw_clusters {
        if let Some(existing) = merged.iter_mut().find(|(m_lab, _)| ciede2000(*m_lab, lab) < 7.5) {
            let total = existing.1 + cnt;
            let w1 = existing.1 as f64 / total as f64;
            let w2 = cnt as f64 / total as f64;
            existing.0 = LabColor {
                l: existing.0.l * w1 + lab.l * w2,
                a: existing.0.a * w1 + lab.a * w2,
                b: existing.0.b * w1 + lab.b * w2,
            };
            existing.1 = total;
        } else {
            merged.push((lab, cnt));
        }
    }

    merged.sort_by(|a, b| b.1.cmp(&a.1));
    let total_cnt: usize = merged.iter().map(|m| m.1).sum::<usize>().max(1);

    merged
        .into_iter()
        .map(|(lab, cnt)| {
            let rgb = lab_to_rgb(lab);
            let hsv = rgb_to_hsv(rgb);
            let pct = ((cnt as f64 / total_cnt as f64) * 1000.0).round() / 10.0;
            DominantColor {
                hex: rgb_to_hex(rgb),
                rgb,
                lab,
                hsv,
                percentage: pct,
                category: classify_color_category(hsv, lab),
            }
        })
        .collect()
}
