use std::time::Instant;

use ai_photo_shuffle_backend::{
    image_engine::analyze_rgb_sample,
    models::{
        color::ImageColorProfile,
        shuffle::{OptimizationLevel, ShuffleConfiguration, ShuffleMode},
    },
    shuffle_engine::generate_arrangements,
};
use image::{Rgb, RgbImage};
use rand::{Rng, SeedableRng, rngs::StdRng};
use rayon::prelude::*;
use uuid::Uuid;

fn synthetic_image(seed: u64) -> RgbImage {
    let mut rng = StdRng::seed_from_u64(seed);
    let base = [
        rng.random_range(0..=255),
        rng.random_range(0..=255),
        rng.random_range(0..=255),
    ];
    let mut img = RgbImage::new(160, 120);
    for (x, y, px) in img.enumerate_pixels_mut() {
        let dx = ((x as i32 - 80) / 4).clamp(-30, 30);
        let dy = ((y as i32 - 60) / 4).clamp(-30, 30);
        *px = Rgb([
            (base[0] as i32 + dx).clamp(0, 255) as u8,
            (base[1] as i32 + dy).clamp(0, 255) as u8,
            (base[2] as i32 - dx / 2).clamp(0, 255) as u8,
        ]);
    }
    img
}

fn main() {
    println!("=== AI Photo Shuffle Performance Benchmark ===");
    for count in [100usize, 500, 1000] {
        let images: Vec<RgbImage> = (0..count as u64).map(synthetic_image).collect();

        let t0 = Instant::now();
        let profiles: Vec<ImageColorProfile> = images
            .par_iter()
            .map(|img| analyze_rgb_sample(Uuid::new_v4(), img, 1920, 1280))
            .collect();
        let analysis_ms = t0.elapsed().as_millis();

        let cfg = ShuffleConfiguration {
            shuffle_mode: ShuffleMode::Gradient,
            optimization: Some(OptimizationLevel::Balanced),
            ..Default::default()
        };

        let t1 = Instant::now();
        let out = generate_arrangements(Uuid::new_v4(), &profiles, &cfg);
        let shuffle_ms = t1.elapsed().as_millis();
        let meta = &out.results[0].result_metadata;

        println!(
            "N={count:>4} | parallel_analysis={analysis_ms:>5} ms | shuffle={shuffle_ms:>5} ms | strategy={} | score={:.1} | avg_ΔE00={:.2}",
            meta.strategy_used, meta.optimization_score, meta.average_delta_e
        );
    }
}
