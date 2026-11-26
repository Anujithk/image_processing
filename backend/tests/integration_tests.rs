use std::{io::Cursor, sync::Arc};

use ai_photo_shuffle_backend::{
    ai_engine::{
        interpret_prompt_rule_based, parse_and_validate_llm_json,
    },
    api::build_router,
    color_engine::{
        ciede2000, classify_color_category, classify_relationship, classify_temperature,
        compare_profiles, hue_distance_deg, lab_to_rgb, rgb_to_hsl, rgb_to_hsv, rgb_to_lab,
    },
    config::AppConfig,
    database::{LocalFileRepository, MetadataRepository},
    image_engine::{analyze_bytes, analyze_rgb_sample, decode_thumbnail_and_sample, sha256_hex},
    models::{
        color::{
            ColorCategory, ColorRelationship, ColorTemperature, ComparisonWeights,
            ImageColorProfile, LabColor, RgbColor,
        },
        shuffle::{
            BrightnessDirection, MoodPreset, OptimizationLevel, ShuffleConfiguration, ShuffleMode,
        },
    },
    services::AppState,
    shuffle_engine::{
        generate_arrangements, hierarchical_cluster_indices, kmeans_cluster_profiles,
    },
    storage::LocalStorage,
};
use axum::{
    body::Body,
    http::{Request, StatusCode},
};
use http_body_util::BodyExt;
use image::{ImageFormat, Rgb, RgbImage};
use tempfile::TempDir;
use tower::ServiceExt;
use uuid::Uuid;

fn make_solid_png(r: u8, g: u8, b: u8, w: u32, h: u32) -> Vec<u8> {
    let mut img = RgbImage::new(w, h);
    for px in img.pixels_mut() {
        *px = Rgb([r, g, b]);
    }
    let mut buf = Cursor::new(Vec::new());
    img.write_to(&mut buf, ImageFormat::Png).unwrap();
    buf.into_inner()
}

fn make_gradient_jpeg(r1: u8, g1: u8, b1: u8, r2: u8, g2: u8, b2: u8, w: u32, h: u32) -> Vec<u8> {
    let mut img = RgbImage::new(w, h);
    for (x, _y, px) in img.enumerate_pixels_mut() {
        let t = x as f32 / (w.saturating_sub(1).max(1)) as f32;
        let r = (r1 as f32 * (1.0 - t) + r2 as f32 * t).round() as u8;
        let g = (g1 as f32 * (1.0 - t) + g2 as f32 * t).round() as u8;
        let b = (b1 as f32 * (1.0 - t) + b2 as f32 * t).round() as u8;
        *px = Rgb([r, g, b]);
    }
    let mut buf = Cursor::new(Vec::new());
    img.write_to(&mut buf, ImageFormat::Jpeg).unwrap();
    buf.into_inner()
}

fn profile_from_rgb(r: u8, g: u8, b: u8) -> ImageColorProfile {
    let mut img = RgbImage::new(24, 24);
    for px in img.pixels_mut() {
        *px = Rgb([r, g, b]);
    }
    analyze_rgb_sample(Uuid::new_v4(), &img, 240, 160)
}

#[test]
fn test_color_space_conversions_roundtrip() {
    let samples = [
        RgbColor { r: 25, g: 118, b: 210 },
        RgbColor { r: 230, g: 74, b: 25 },
        RgbColor { r: 56, g: 142, b: 60 },
        RgbColor { r: 245, g: 245, b: 245 },
        RgbColor { r: 18, g: 18, b: 22 },
    ];
    for rgb in samples {
        let hsv = rgb_to_hsv(rgb);
        let hsl = rgb_to_hsl(rgb);
        let lab = rgb_to_lab(rgb);
        let back = lab_to_rgb(lab);
        assert!((rgb.r as i16 - back.r as i16).abs() <= 2);
        assert!((rgb.g as i16 - back.g as i16).abs() <= 2);
        assert!((rgb.b as i16 - back.b as i16).abs() <= 2);
        assert!((0.0..=360.0).contains(&hsv.h));
        assert!((0.0..=1.0).contains(&hsl.l));
    }
}

#[test]
fn test_ciede2000_sharma_reference_pairs() {
    // Sharma, Wu, Dalal (2005) published CIEDE2000 test pairs
    let p1 = ciede2000(
        LabColor { l: 50.0, a: 2.6772, b: -79.7751 },
        LabColor { l: 50.0, a: 0.0, b: -82.7485 },
    );
    assert!((p1 - 2.0425).abs() < 0.001, "Expected 2.0425, got {p1}");

    let p2 = ciede2000(
        LabColor { l: 50.0, a: 3.1571, b: -77.2803 },
        LabColor { l: 50.0, a: 0.0, b: -82.7485 },
    );
    assert!((p2 - 2.8615).abs() < 0.001, "Expected 2.8615, got {p2}");

    let identical = ciede2000(
        LabColor { l: 60.0, a: 15.0, b: -20.0 },
        LabColor { l: 60.0, a: 15.0, b: -20.0 },
    );
    assert!(identical.abs() < 1e-9);
}

#[test]
fn test_color_classification_and_relationships() {
    let blue = profile_from_rgb(20, 90, 210);
    let orange = profile_from_rgb(235, 125, 25);
    let red = profile_from_rgb(215, 35, 40);
    let dark_blue = profile_from_rgb(15, 45, 115);

    assert_eq!(blue.color_category, ColorCategory::Blue);
    assert_eq!(blue.color_temperature, ColorTemperature::Cool);
    assert_eq!(red.color_category, ColorCategory::Red);
    assert_eq!(red.color_temperature, ColorTemperature::Warm);
    assert_eq!(classify_temperature(blue.average_hsv, blue.average_lab), ColorTemperature::Cool);
    assert_eq!(classify_color_category(orange.average_hsv, orange.average_lab), ColorCategory::Orange);

    let rel_comp = classify_relationship(&blue, &orange);
    assert!(
        matches!(
            rel_comp,
            ColorRelationship::Complementary | ColorRelationship::SplitComplementary
        ),
        "Blue & orange should be complementary/split-complementary, got {rel_comp:?}"
    );

    let cmp_sim = compare_profiles(&blue, &dark_blue, &ComparisonWeights::default());
    let cmp_diff = compare_profiles(&blue, &orange, &ComparisonWeights::default());
    assert!(cmp_sim.similarity > cmp_diff.similarity);
}

#[test]
fn test_image_decoding_validation_and_dominant_colors() {
    let png = make_solid_png(25, 118, 210, 120, 80);
    let decoded = decode_thumbnail_and_sample(&png, 64, 64).expect("Valid PNG must decode");
    assert_eq!(decoded.width, 120);
    assert_eq!(decoded.height, 80);
    assert!(!decoded.thumbnail_jpeg.is_empty());

    let (w, h, prof) = analyze_bytes(Uuid::new_v4(), &png, 100).unwrap();
    assert_eq!((w, h), (120, 80));
    assert_eq!(prof.color_category, ColorCategory::Blue);
    assert!(!prof.dominant_colors.is_empty());
    assert!(prof.dominant_colors[0].percentage >= 90.0);
    assert_eq!(prof.embedding.len(), 36);
    assert_eq!(prof.hue_distribution.len(), 12);
    assert_eq!(prof.color_histogram.len(), 24);

    // Corrupted / unsupported bytes must fail gracefully
    let corrupted = b"NOT_AN_IMAGE_AT_ALL_12345";
    assert!(decode_thumbnail_and_sample(corrupted, 64, 64).is_err());

    // Duplicate hash check
    let h1 = sha256_hex(&png);
    let h2 = sha256_hex(&png);
    assert_eq!(h1, h2);
}

#[test]
fn test_clustering_and_shuffle_modes() {
    let profiles = vec![
        profile_from_rgb(10, 25, 90),    // dark blue
        profile_from_rgb(35, 105, 220),  // blue
        profile_from_rgb(140, 210, 245), // light blue
        profile_from_rgb(40, 185, 175),  // cyan
        profile_from_rgb(50, 160, 75),   // green
        profile_from_rgb(240, 200, 45),  // yellow
        profile_from_rgb(235, 120, 35),  // orange
        profile_from_rgb(215, 40, 45),   // red
    ];

    let refs: Vec<&ImageColorProfile> = profiles.iter().collect();
    let km = kmeans_cluster_profiles(&refs, 3, 42);
    assert_eq!(km.iter().map(|g| g.len()).sum::<usize>(), profiles.len());

    let hc = hierarchical_cluster_indices(&refs, 3, &ComparisonWeights::default());
    assert_eq!(hc.iter().map(|g| g.len()).sum::<usize>(), profiles.len());

    // 1. Gradient shuffle should produce lower adjacent delta E than arbitrary reversed order
    let sid = Uuid::new_v4();
    let grad_cfg = ShuffleConfiguration {
        shuffle_mode: ShuffleMode::Gradient,
        start_color: Some("dark_blue".into()),
        optimization: Some(OptimizationLevel::Thorough),
        ..Default::default()
    };
    let grad_res = generate_arrangements(sid, &profiles, &grad_cfg);
    assert_eq!(grad_res.results[0].image_order.len(), profiles.len());
    assert!(grad_res.results[0].result_metadata.average_delta_e < 45.0);

    // 2. Brightness DarkToLight must strictly increase brightness
    let bright_cfg = ShuffleConfiguration {
        shuffle_mode: ShuffleMode::Brightness,
        brightness: ai_photo_shuffle_backend::models::shuffle::BrightnessRange {
            direction: Some(BrightnessDirection::DarkToLight),
            ..Default::default()
        },
        ..Default::default()
    };
    let bright_res = generate_arrangements(sid, &profiles, &bright_cfg);
    let ordered_b: Vec<f64> = bright_res.results[0]
        .image_order
        .iter()
        .map(|id| profiles.iter().find(|p| p.image_id == *id).unwrap().brightness)
        .collect();
    for pair in ordered_b.windows(2) {
        assert!(pair[0] <= pair[1] + 1e-9);
    }

    // 3. Complementary shuffle should have high hue contrast on first jump
    let comp_cfg = ShuffleConfiguration {
        shuffle_mode: ShuffleMode::Complementary,
        ..Default::default()
    };
    let comp_res = generate_arrangements(sid, &profiles, &comp_cfg);
    let first_id = comp_res.results[0].image_order[0];
    let second_id = comp_res.results[0].image_order[1];
    let p_a = profiles.iter().find(|p| p.image_id == first_id).unwrap();
    let p_b = profiles.iter().find(|p| p.image_id == second_id).unwrap();
    assert!(hue_distance_deg(p_a.hue, p_b.hue) > 85.0);

    // 4. Mood shuffle
    let mood_cfg = ShuffleConfiguration {
        shuffle_mode: ShuffleMode::Mood,
        mood: Some(MoodPreset::WarmAesthetic),
        ..Default::default()
    };
    let mood_res = generate_arrangements(sid, &profiles, &mood_cfg);
    assert_eq!(mood_res.results[0].image_order.len(), profiles.len());

    // 5. Randomized intelligent shuffle generates distinct variants
    let rand_cfg = ShuffleConfiguration {
        shuffle_mode: ShuffleMode::RandomizedIntelligent,
        num_arrangements: Some(3),
        seed: Some(12345),
        ..Default::default()
    };
    let rand_res = generate_arrangements(sid, &profiles, &rand_cfg);
    assert_eq!(rand_res.results.len(), 3);
    assert_ne!(
        rand_res.results[0].image_order, rand_res.results[1].image_order,
        "Randomized variants must not be identical"
    );
}

#[test]
fn test_llm_json_validation_and_nlp_fallback() {
    let raw_llm = r#"```json
    {
      "shuffle_mode": "gradient",
      "color_sequence": ["dark_blue", "blue", "cyan", "green"],
      "brightness": { "minimum": 0.8, "maximum": 0.2 },
      "saturation": "medium",
      "transition": "smooth",
      "exclude_colors": ["bright_red"],
      "optimization": "balanced"
    }
    ```"#;
    let (cfg, warnings) = parse_and_validate_llm_json(raw_llm).unwrap();
    assert_eq!(cfg.shuffle_mode, ShuffleMode::Gradient);
    assert_eq!(cfg.brightness.minimum, Some(0.2));
    assert_eq!(cfg.brightness.maximum, Some(0.8));
    assert!(!warnings.is_empty(), "Swapped min/max should emit warning");

    assert!(parse_and_validate_llm_json("not json at all").is_err());

    let (rb_cfg, _, _) = interpret_prompt_rule_based("Create a calm aesthetic photo arrangement using pastel colours.");
    assert_eq!(rb_cfg.mood, Some(MoodPreset::Calm));

    let (rb2, _, _) = interpret_prompt_rule_based("Arrange all photos from dark blue to light blue.");
    assert_eq!(rb2.shuffle_mode, ShuffleMode::Gradient);
    assert_eq!(rb2.start_color.as_deref(), Some("dark_blue"));
    assert_eq!(rb2.end_color.as_deref(), Some("light_blue"));

    let (rb3, _, _) = interpret_prompt_rule_based("Avoid highly saturated photographs.");
    assert_eq!(rb3.saturation_max, Some(0.45));
}

#[tokio::test]
async fn test_api_end_to_end_and_database_persistence() {
    let tmp = TempDir::new().unwrap();
    let storage_dir = tmp.path().to_path_buf();

    let mut config = AppConfig::from_env();
    config.storage_dir = storage_dir.clone();
    config.database_url = format!("local://{}", storage_dir.join("db").display());
    config.llm_api_key = None;

    let storage = Arc::new(LocalStorage::new(storage_dir.clone()).await.unwrap());
    let repo = Arc::new(LocalFileRepository::new(storage_dir.join("db")).await.unwrap());
    let state = Arc::new(AppState::new(config, repo.clone(), storage).await.unwrap());
    let app = build_router(state.clone());

    // 1. Health endpoint
    let resp = app
        .clone()
        .oneshot(Request::builder().uri("/api/health").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);

    // 2. Multipart upload with 3 valid images + 1 duplicate + 1 corrupted
    let img_blue = make_solid_png(25, 118, 210, 80, 60);
    let img_green = make_solid_png(56, 158, 78, 80, 60);
    let img_orange = make_gradient_jpeg(235, 110, 30, 245, 190, 40, 80, 60);

    let boundary = "----AITESTBOUNDARY123";
    let mut body_bytes = Vec::new();
    let parts: Vec<(&str, &[u8])> = vec![
        ("blue.png", &img_blue),
        ("green.png", &img_green),
        ("orange.jpg", &img_orange),
        ("blue_dup.png", &img_blue),
        ("corrupt.png", b"corrupted-data"),
    ];
    for (fname, data) in parts {
        body_bytes.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
        body_bytes.extend_from_slice(
            format!("Content-Disposition: form-data; name=\"files\"; filename=\"{fname}\"\r\nContent-Type: application/octet-stream\r\n\r\n").as_bytes(),
        );
        body_bytes.extend_from_slice(data);
        body_bytes.extend_from_slice(b"\r\n");
    }
    body_bytes.extend_from_slice(format!("--{boundary}--\r\n").as_bytes());

    let upload_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/images/upload")
                .header("content-type", format!("multipart/form-data; boundary={boundary}"))
                .body(Body::from(body_bytes))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(upload_resp.status(), StatusCode::CREATED);
    let upload_json: serde_json::Value = serde_json::from_slice(
        &upload_resp.into_body().collect().await.unwrap().to_bytes(),
    )
    .unwrap();
    assert_eq!(upload_json["uploaded"].as_array().unwrap().len(), 3);
    assert_eq!(upload_json["duplicates"].as_array().unwrap().len(), 1);
    assert_eq!(upload_json["failures"].as_array().unwrap().len(), 1);
    assert_eq!(repo.count_images().await.unwrap(), 3);

    // 3. Global palette summary
    let pal_resp = app
        .clone()
        .oneshot(Request::builder().uri("/api/colors/palette").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(pal_resp.status(), StatusCode::OK);
    let pal_json: serde_json::Value = serde_json::from_slice(
        &pal_resp.into_body().collect().await.unwrap().to_bytes(),
    )
    .unwrap();
    assert_eq!(pal_json["total_analyzed"], 3);

    // 4. AI Shuffle endpoint (via fallback NLP)
    let ai_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/shuffle/ai")
                .header("content-type", "application/json")
                .body(Body::from(
                    serde_json::json!({
                        "prompt": "Create a rainbow colour sequence."
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(ai_resp.status(), StatusCode::CREATED);
    let ai_json: serde_json::Value = serde_json::from_slice(
        &ai_resp.into_body().collect().await.unwrap().to_bytes(),
    )
    .unwrap();
    let session_id = ai_json["shuffle"]["session"]["id"].as_str().unwrap().to_string();
    assert_eq!(
        ai_json["shuffle"]["results"][0]["image_order"].as_array().unwrap().len(),
        3
    );

    // 5. Export arrangement
    let export_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/api/shuffle/{session_id}/export?format=csv"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(export_resp.status(), StatusCode::OK);
    let csv_text = String::from_utf8(
        export_resp.into_body().collect().await.unwrap().to_bytes().to_vec(),
    )
    .unwrap();
    assert!(csv_text.contains("position,image_id,filename"));
}
