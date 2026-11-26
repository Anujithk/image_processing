use std::time::Instant;

use chrono::Utc;
use rand::{Rng, SeedableRng, rngs::StdRng, seq::SliceRandom};
use uuid::Uuid;

use crate::{
    color_engine::{
        ciede2000, compare_profiles, complementary_hue, hue_distance_deg, resolve_named_color,
    },
    models::{
        color::{
            ColorCategory, ColorTemperature, ComparisonWeights, ImageColorProfile, LabColor,
        },
        shuffle::{
            BrightnessDirection, MoodPreset, OptimizationLevel, SaturationLevel,
            ShuffleConfiguration, ShuffleMode, ShuffleResult, ShuffleResultMetadata,
            TransitionStep, TransitionStyle,
        },
    },
};

/// K-means clustering over image embeddings / Lab profiles used both for
/// Similar-Color grouping and scalable O(N*K) two-level arrangement of 1,000+ image collections.
pub fn kmeans_cluster_profiles(
    profiles: &[&ImageColorProfile],
    k: usize,
    seed: u64,
) -> Vec<Vec<usize>> {
    let n = profiles.len();
    if n == 0 {
        return Vec::new();
    }
    let k = k.clamp(1, n);
    let mut rng = StdRng::seed_from_u64(seed);

    let feat = |p: &ImageColorProfile| -> [f64; 5] {
        [
            p.average_lab.l / 100.0,
            p.average_lab.a / 128.0,
            p.average_lab.b / 128.0,
            p.saturation,
            p.brightness,
        ]
    };

    let features: Vec<[f64; 5]> = profiles.iter().map(|p| feat(p)).collect();
    let mut centroids: Vec<[f64; 5]> = Vec::with_capacity(k);
    centroids.push(features[rng.random_range(0..n)]);

    for _ in 1..k {
        let mut best_i = 0;
        let mut best_d = -1.0;
        for (i, f) in features.iter().enumerate() {
            let d = centroids
                .iter()
                .map(|c| sq_dist_5(f, c))
                .fold(f64::INFINITY, f64::min);
            if d > best_d {
                best_d = d;
                best_i = i;
            }
        }
        centroids.push(features[best_i]);
    }

    let mut assign = vec![0usize; n];
    for _ in 0..16 {
        let mut changed = false;
        for (i, f) in features.iter().enumerate() {
            let mut best_c = 0;
            let mut best_d = f64::INFINITY;
            for (c_idx, c) in centroids.iter().enumerate() {
                let d = sq_dist_5(f, c);
                if d < best_d {
                    best_d = d;
                    best_c = c_idx;
                }
            }
            if assign[i] != best_c {
                assign[i] = best_c;
                changed = true;
            }
        }
        let mut sums = vec![[0.0_f64; 5]; k];
        let mut cnts = vec![0usize; k];
        for (i, f) in features.iter().enumerate() {
            let c = assign[i];
            for d in 0..5 {
                sums[c][d] += f[d];
            }
            cnts[c] += 1;
        }
        for c in 0..k {
            if cnts[c] > 0 {
                let inv = 1.0 / cnts[c] as f64;
                for d in 0..5 {
                    centroids[c][d] = sums[c][d] * inv;
                }
            }
        }
        if !changed {
            break;
        }
    }

    let mut groups = vec![Vec::new(); k];
    for (i, &c) in assign.iter().enumerate() {
        groups[c].push(i);
    }
    groups.retain(|g| !g.is_empty());
    groups
}

fn sq_dist_5(a: &[f64; 5], b: &[f64; 5]) -> f64 {
    let mut s = 0.0;
    for i in 0..5 {
        let d = a[i] - b[i];
        s += d * d;
    }
    s
}

/// Agglomerative average-linkage hierarchical clustering for medium/small sets (up to ~300 items).
pub fn hierarchical_cluster_indices(
    profiles: &[&ImageColorProfile],
    target_clusters: usize,
    weights: &ComparisonWeights,
) -> Vec<Vec<usize>> {
    let n = profiles.len();
    if n == 0 {
        return Vec::new();
    }
    let target = target_clusters.clamp(1, n);
    let mut clusters: Vec<Vec<usize>> = (0..n).map(|i| vec![i]).collect();

    // Use centroid Lab representation for fast O(C^2) linkage updates
    let mut centroids: Vec<LabColor> = profiles.iter().map(|p| p.average_lab).collect();

    while clusters.len() > target {
        let m = clusters.len();
        let mut best_i = 0;
        let mut best_j = 1;
        let mut best_d = f64::INFINITY;

        for i in 0..m {
            for j in (i + 1)..m {
                let lab_d = ciede2000(centroids[i], centroids[j]);
                let d = if clusters[i].len() == 1 && clusters[j].len() == 1 {
                    0.5 * lab_d
                        + 50.0
                            * compare_profiles(profiles[clusters[i][0]], profiles[clusters[j][0]], weights)
                                .distance
                } else {
                    lab_d
                };
                if d < best_d {
                    best_d = d;
                    best_i = i;
                    best_j = j;
                }
            }
        }

        let len_i = clusters[best_i].len() as f64;
        let len_j = clusters[best_j].len() as f64;
        let total = len_i + len_j;
        centroids[best_i] = LabColor {
            l: (centroids[best_i].l * len_i + centroids[best_j].l * len_j) / total,
            a: (centroids[best_i].a * len_i + centroids[best_j].a * len_j) / total,
            b: (centroids[best_i].b * len_i + centroids[best_j].b * len_j) / total,
        };

        let merged = clusters.remove(best_j);
        centroids.remove(best_j);
        clusters[best_i].extend(merged);
    }

    clusters
}

pub fn mood_fit_score(p: &ImageColorProfile, mood: MoodPreset) -> f64 {
    match mood {
        MoodPreset::Calm => {
            let cool_or_neutral = p.proportions.cool_ratio + 0.6 * p.proportions.neutral_ratio;
            let soft_sat = 1.0 - (p.saturation - 0.30).abs().min(1.0);
            let gentle_contrast = 1.0 - p.visual_hints.contrast_score;
            0.45 * cool_or_neutral + 0.35 * soft_sat + 0.20 * gentle_contrast
        }
        MoodPreset::Cinematic => {
            let moody_bright = 1.0 - (p.brightness - 0.32).abs().min(1.0);
            let contrast = p.visual_hints.contrast_score;
            let teal_orange_bias = if matches!(p.color_category, ColorCategory::Cyan | ColorCategory::Blue | ColorCategory::Orange | ColorCategory::Brown) {
                1.0
            } else {
                0.5
            };
            0.40 * moody_bright + 0.35 * contrast + 0.25 * teal_orange_bias
        }
        MoodPreset::Minimalist => {
            let low_div = 1.0 - p.visual_hints.color_diversity;
            let neutral = p.proportions.neutral_ratio;
            let muted = 1.0 - p.saturation;
            0.45 * low_div + 0.30 * neutral + 0.25 * muted
        }
        MoodPreset::Vintage => {
            let warm_bias = p.proportions.warm_ratio + 0.4 * p.proportions.neutral_ratio;
            let muted_sat = 1.0 - (p.saturation - 0.38).abs().min(1.0);
            let mid_luma = 1.0 - (p.brightness - 0.50).abs().min(1.0);
            0.45 * warm_bias + 0.35 * muted_sat + 0.20 * mid_luma
        }
        MoodPreset::Vibrant => 0.65 * p.saturation + 0.35 * p.visual_hints.color_diversity,
        MoodPreset::Pastel => {
            let high_bright = p.brightness.clamp(0.0, 1.0);
            let soft_sat = 1.0 - (p.saturation - 0.30).abs() * 1.8;
            (0.55 * high_bright + 0.45 * soft_sat.max(0.0)).clamp(0.0, 1.0)
        }
        MoodPreset::DarkAesthetic => {
            let dark = 1.0 - p.brightness;
            0.70 * dark + 0.30 * p.proportions.dark_ratio
        }
        MoodPreset::Natural => {
            let nature_cues = p.visual_hints.foliage_green_ratio
                + 0.6 * p.visual_hints.sky_blue_ratio
                + 0.4 * p.visual_hints.warm_skin_earth_ratio;
            let moderate_sat = 1.0 - (p.saturation - 0.48).abs();
            (0.65 * nature_cues.min(1.0) + 0.35 * moderate_sat.max(0.0)).clamp(0.0, 1.0)
        }
        MoodPreset::Luxury => {
            let rich_contrast = p.visual_hints.contrast_score;
            let dark_or_gold = p.proportions.dark_ratio
                + if matches!(p.color_category, ColorCategory::Yellow | ColorCategory::Black | ColorCategory::Purple | ColorCategory::Brown) {
                    0.4
                } else {
                    0.0
                };
            (0.50 * rich_contrast + 0.50 * dark_or_gold.min(1.0)).clamp(0.0, 1.0)
        }
        MoodPreset::WarmAesthetic => p.proportions.warm_ratio,
        MoodPreset::CoolAesthetic => p.proportions.cool_ratio,
    }
}

fn passes_filters(p: &ImageColorProfile, cfg: &ShuffleConfiguration) -> bool {
    if let Some(min_b) = cfg.brightness.minimum
        && p.brightness < min_b
    {
        return false;
    }
    if let Some(max_b) = cfg.brightness.maximum
        && p.brightness > max_b
    {
        return false;
    }
    if let Some(min_s) = cfg.saturation_min
        && p.saturation < min_s
    {
        return false;
    }
    if let Some(max_s) = cfg.saturation_max
        && p.saturation > max_s
    {
        return false;
    }
    if let Some(sat) = cfg.saturation {
        match sat {
            SaturationLevel::Low if p.saturation > 0.45 => return false,
            SaturationLevel::Medium if p.saturation < 0.15 || p.saturation > 0.78 => return false,
            SaturationLevel::High if p.saturation < 0.42 => return false,
            _ => {}
        }
    }

    for ex in &cfg.exclude_colors {
        if let Some(cat) = ColorCategory::from_name(ex)
            && p.color_category == cat
        {
            return false;
        }
        if let Some(target_lab) = resolve_named_color(ex)
            && ciede2000(p.average_lab, target_lab) < 18.0
        {
            return false;
        }
    }

    if !cfg.include_colors.is_empty() {
        let mut matched = false;
        for inc in &cfg.include_colors {
            if let Some(cat) = ColorCategory::from_name(inc)
                && (p.color_category == cat || p.dominant_colors.iter().any(|d| d.category == cat))
            {
                matched = true;
                break;
            }
            if let Some(target_lab) = resolve_named_color(inc)
                && ciede2000(p.average_lab, target_lab) < 28.0
            {
                matched = true;
                break;
            }
        }
        if !matched {
            return false;
        }
    }

    true
}

#[derive(Debug, Clone)]
pub struct ArrangementOutcome {
    pub results: Vec<ShuffleResult>,
}

pub fn generate_arrangements(
    session_id: Uuid,
    all_profiles: &[ImageColorProfile],
    cfg: &ShuffleConfiguration,
) -> ArrangementOutcome {
    let variants = cfg.num_arrangements.unwrap_or(1).clamp(1, 6);
    let base_seed = cfg.seed.unwrap_or_else(|| rand::random::<u64>());

    let mut filtered_indices: Vec<usize> = (0..all_profiles.len())
        .filter(|&i| passes_filters(&all_profiles[i], cfg))
        .collect();
    let filtered_out_count = all_profiles.len().saturating_sub(filtered_indices.len());

    // Graceful fallback if strict filters exclude every single photo: relax to all photos
    let used_fallback_unfiltered = filtered_indices.is_empty() && !all_profiles.is_empty();
    if used_fallback_unfiltered {
        filtered_indices = (0..all_profiles.len()).collect();
    }

    let working: Vec<&ImageColorProfile> =
        filtered_indices.iter().map(|&i| &all_profiles[i]).collect();

    let mut results = Vec::with_capacity(variants);
    let mut seen_orders: Vec<Vec<Uuid>> = Vec::new();

    for v_idx in 0..variants {
        let start_time = Instant::now();
        let variant_seed = base_seed.wrapping_add((v_idx as u64 + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15));
        let (ordered_local, strategy_used) =
            solve_single_arrangement(&working, cfg, v_idx, variant_seed);

        let mut image_order: Vec<Uuid> = ordered_local.iter().map(|&i| working[i].image_id).collect();

        // Ensure RandomizedIntelligent or multi-variant calls do not repeat identical sequences
        if seen_orders.contains(&image_order) && working.len() > 2 {
            let mut rng = StdRng::seed_from_u64(variant_seed ^ 0x5555_AAAA_5555_AAAA);
            let id_to_local: std::collections::HashMap<Uuid, usize> = working
                .iter()
                .enumerate()
                .map(|(i, p)| (p.image_id, i))
                .collect();
            let mut local_seq: Vec<usize> = image_order.iter().map(|id| id_to_local[id]).collect();
            let weights = cfg.weights.clone().unwrap_or_default();

            for attempt in 0..8 {
                let mut candidate = local_seq.clone();
                if attempt == 0 && working.len() > 3 {
                    // Reverse sequence (equally smooth reverse gradient) if unseen
                    candidate.reverse();
                } else {
                    let swaps = (working.len() / 4).max(2);
                    for _ in 0..swaps {
                        let a = rng.random_range(0..candidate.len());
                        let b = rng.random_range(0..candidate.len());
                        candidate.swap(a, b);
                    }
                    if attempt < 4 {
                        two_opt_windowed(&working, &mut candidate, cfg, &weights, 4);
                    }
                }
                let cand_ids: Vec<Uuid> = candidate.iter().map(|&i| working[i].image_id).collect();
                if !seen_orders.contains(&cand_ids) {
                    image_order = cand_ids;
                    break;
                }
                local_seq = candidate;
            }
            if seen_orders.contains(&image_order) {
                let len = image_order.len();
                image_order.rotate_left((v_idx + 1) % len);
            }
        }
        seen_orders.push(image_order.clone());

        let profile_map: std::collections::HashMap<Uuid, &ImageColorProfile> =
            working.iter().map(|p| (p.image_id, *p)).collect();
        let ordered_refs: Vec<&ImageColorProfile> =
            image_order.iter().map(|id| profile_map[id]).collect();

        let meta = evaluate_arrangement(
            &ordered_refs,
            cfg,
            v_idx,
            strategy_used,
            start_time.elapsed().as_millis() as u64,
            if used_fallback_unfiltered {
                0
            } else {
                filtered_out_count
            },
        );

        results.push(ShuffleResult {
            id: Uuid::new_v4(),
            session_id,
            image_order,
            result_metadata: meta,
            created_at: Utc::now(),
        });
    }

    ArrangementOutcome { results }
}

pub fn evaluate_existing_order(
    session_id: Uuid,
    ordered_profiles: &[&ImageColorProfile],
    cfg: &ShuffleConfiguration,
) -> ShuffleResult {
    let meta = evaluate_arrangement(
        ordered_profiles,
        cfg,
        0,
        "manual_evaluation".to_string(),
        0,
        0,
    );
    ShuffleResult {
        id: Uuid::new_v4(),
        session_id,
        image_order: ordered_profiles.iter().map(|p| p.image_id).collect(),
        result_metadata: meta,
        created_at: Utc::now(),
    }
}

fn solve_single_arrangement(
    profiles: &[&ImageColorProfile],
    cfg: &ShuffleConfiguration,
    variant_idx: usize,
    seed: u64,
) -> (Vec<usize>, String) {
    let n = profiles.len();
    if n <= 1 {
        return ((0..n).collect(), "trivial".to_string());
    }
    let weights = cfg.weights.clone().unwrap_or_default();
    let opt_level = cfg.optimization.unwrap_or(OptimizationLevel::Balanced);

    // Strategy selection scaled by collection size
    if n > 300 {
        let seq = solve_large_hierarchical(profiles, cfg, &weights, opt_level, variant_idx, seed);
        return (seq, "large_kmeans_hierarchical_2opt".to_string());
    }

    let mut order = build_initial_order(profiles, cfg, &weights, variant_idx, seed);

    match cfg.shuffle_mode {
        ShuffleMode::Brightness => {
            // Preserve primary brightness/saturation monotonic order, refine ties softly
            return (order, "brightness_monotonic_tiebreak".to_string());
        }
        ShuffleMode::Complementary => {
            // Complementary pairing has deliberate alternating ~180 deg jumps; avoid smoothing them away!
            return (order, "complementary_pairing".to_string());
        }
        _ => {}
    }

    match opt_level {
        OptimizationLevel::Fast => {
            two_opt_windowed(profiles, &mut order, cfg, &weights, 12);
            (order, "greedy_nn_windowed_2opt".to_string())
        }
        OptimizationLevel::Balanced => {
            if n <= 45 {
                two_opt_full(profiles, &mut order, cfg, &weights);
                simulated_annealing(profiles, &mut order, cfg, &weights, 1200, seed);
                (order, "nn_full_2opt_simulated_annealing".to_string())
            } else {
                two_opt_windowed(profiles, &mut order, cfg, &weights, 28);
                simulated_annealing(profiles, &mut order, cfg, &weights, 1800, seed);
                (order, "cluster_nn_windowed_2opt_sa".to_string())
            }
        }
        OptimizationLevel::Thorough => {
            if n <= 60 {
                two_opt_full(profiles, &mut order, cfg, &weights);
                simulated_annealing(profiles, &mut order, cfg, &weights, 3500, seed);
                two_opt_full(profiles, &mut order, cfg, &weights);
                (order, "thorough_2opt_sa_polish".to_string())
            } else {
                two_opt_windowed(profiles, &mut order, cfg, &weights, 40);
                simulated_annealing(profiles, &mut order, cfg, &weights, 3500, seed);
                (order, "thorough_windowed_2opt_sa".to_string())
            }
        }
    }
}

fn solve_large_hierarchical(
    profiles: &[&ImageColorProfile],
    cfg: &ShuffleConfiguration,
    weights: &ComparisonWeights,
    opt_level: OptimizationLevel,
    variant_idx: usize,
    seed: u64,
) -> Vec<usize> {
    let n = profiles.len();
    let k = ((n as f64).sqrt().ceil() as usize).clamp(8, 48);
    let mut clusters = kmeans_cluster_profiles(profiles, k, seed);

    // Order clusters by centroid trajectory (using average Lab + color sequence anchors)
    let cluster_centroids: Vec<LabColor> = clusters
        .iter()
        .map(|grp| {
            let m = grp.len() as f64;
            LabColor {
                l: grp.iter().map(|&i| profiles[i].average_lab.l).sum::<f64>() / m,
                a: grp.iter().map(|&i| profiles[i].average_lab.a).sum::<f64>() / m,
                b: grp.iter().map(|&i| profiles[i].average_lab.b).sum::<f64>() / m,
            }
        })
        .collect();

    let mut cluster_order = order_centroids(&cluster_centroids, cfg, variant_idx, seed);
    if cluster_order.len() != clusters.len() {
        cluster_order = (0..clusters.len()).collect();
    }

    let mut final_seq = Vec::with_capacity(n);
    let mut prev_tail: Option<usize> = None;

    for &c_idx in &cluster_order {
        let grp = &mut clusters[c_idx];
        if grp.len() <= 1 {
            final_seq.extend(grp.iter().copied());
            prev_tail = grp.last().copied();
            continue;
        }
        // Pick entry point closest to previous cluster's tail
        let start_pos = if let Some(tail) = prev_tail {
            grp.iter()
                .enumerate()
                .min_by(|&(_, &a), &(_, &b)| {
                    ciede2000(profiles[tail].average_lab, profiles[a].average_lab)
                        .partial_cmp(&ciede2000(profiles[tail].average_lab, profiles[b].average_lab))
                        .unwrap_or(std::cmp::Ordering::Equal)
                })
                .map(|(idx, _)| idx)
                .unwrap_or(0)
        } else {
            variant_idx % grp.len()
        };

        let mut local = greedy_nn_subset(profiles, grp, start_pos, cfg, weights);
        let window = match opt_level {
            OptimizationLevel::Fast => 8,
            OptimizationLevel::Balanced => 14,
            OptimizationLevel::Thorough => 24,
        };
        two_opt_windowed(profiles, &mut local, cfg, weights, window);
        prev_tail = local.last().copied();
        final_seq.extend(local);
    }

    final_seq
}

fn order_centroids(
    centroids: &[LabColor],
    cfg: &ShuffleConfiguration,
    variant_idx: usize,
    seed: u64,
) -> Vec<usize> {
    let m = centroids.len();
    if m <= 1 {
        return (0..m).collect();
    }

    let start_lab = cfg
        .start_color
        .as_deref()
        .and_then(resolve_named_color)
        .or_else(|| cfg.color_sequence.first().and_then(|s| resolve_named_color(s)));

    let start_idx = if let Some(target) = start_lab {
        (0..m)
            .min_by(|&a, &b| {
                ciede2000(centroids[a], target)
                    .partial_cmp(&ciede2000(centroids[b], target))
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
            .unwrap_or(0)
    } else if matches!(cfg.shuffle_mode, ShuffleMode::RandomizedIntelligent) {
        let mut rng = StdRng::seed_from_u64(seed);
        rng.random_range(0..m)
    } else {
        variant_idx % m
    };

    let mut used = vec![false; m];
    let mut order = Vec::with_capacity(m);
    let mut curr = start_idx;
    used[curr] = true;
    order.push(curr);

    for _ in 1..m {
        let mut best_next = None;
        let mut best_d = f64::INFINITY;
        for cand in 0..m {
            if !used[cand] {
                let d = ciede2000(centroids[curr], centroids[cand]);
                if d < best_d {
                    best_d = d;
                    best_next = Some(cand);
                }
            }
        }
        if let Some(nxt) = best_next {
            used[nxt] = true;
            order.push(nxt);
            curr = nxt;
        }
    }
    order
}

fn build_initial_order(
    profiles: &[&ImageColorProfile],
    cfg: &ShuffleConfiguration,
    weights: &ComparisonWeights,
    variant_idx: usize,
    seed: u64,
) -> Vec<usize> {
    let n = profiles.len();
    match cfg.shuffle_mode {
        ShuffleMode::Similar => {
            let target_k = ((n as f64).sqrt().round() as usize).clamp(2, n.min(10));
            let mut clusters = hierarchical_cluster_indices(profiles, target_k, weights);
            clusters.sort_by(|a, b| b.len().cmp(&a.len()));
            let mut out = Vec::with_capacity(n);
            for grp in &clusters {
                let start = variant_idx % grp.len();
                let ordered_grp = greedy_nn_subset(profiles, grp, start, cfg, weights);
                out.extend(ordered_grp);
            }
            out
        }
        ShuffleMode::Gradient => {
            if !cfg.color_sequence.is_empty() {
                sequence_guided_order(profiles, cfg, weights)
            } else {
                let start_idx = pick_anchor_start(profiles, cfg, variant_idx);
                let all: Vec<usize> = (0..n).collect();
                greedy_nn_subset(profiles, &all, start_idx, cfg, weights)
            }
        }
        ShuffleMode::Complementary => complementary_order(profiles, variant_idx),
        ShuffleMode::Monochromatic => monochromatic_order(profiles, cfg),
        ShuffleMode::WarmCool => warm_cool_order(profiles, cfg, weights),
        ShuffleMode::Brightness => brightness_order(profiles, cfg),
        ShuffleMode::Mood => mood_order(profiles, cfg, weights, variant_idx),
        ShuffleMode::RandomizedIntelligent => {
            let mut rng = StdRng::seed_from_u64(seed);
            let all: Vec<usize> = (0..n).collect();
            let start = rng.random_range(0..n);
            // Randomized greedy (GRASP): sample from top-3 nearest neighbors at each step
            let mut used = vec![false; n];
            let mut order = Vec::with_capacity(n);
            let mut curr = start;
            used[curr] = true;
            order.push(curr);
            for _ in 1..all.len() {
                let mut candidates: Vec<(usize, f64)> = (0..n)
                    .filter(|&j| !used[j])
                    .map(|j| (j, transition_cost(profiles[curr], profiles[j], cfg, weights)))
                    .collect();
                candidates.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal));
                let rcl = candidates.len().min(3);
                let pick = candidates[rng.random_range(0..rcl)].0;
                used[pick] = true;
                order.push(pick);
                curr = pick;
            }
            order
        }
    }
}

fn pick_anchor_start(
    profiles: &[&ImageColorProfile],
    cfg: &ShuffleConfiguration,
    variant_idx: usize,
) -> usize {
    if let Some(ref s) = cfg.start_color
        && let Some(target_lab) = resolve_named_color(s)
    {
        return (0..profiles.len())
            .min_by(|&a, &b| {
                ciede2000(profiles[a].average_lab, target_lab)
                    .partial_cmp(&ciede2000(profiles[b].average_lab, target_lab))
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
            .unwrap_or(0);
    }

    // Default: start at darkest or most extreme chromatic image to create a dramatic gradient
    let mut ranked: Vec<usize> = (0..profiles.len()).collect();
    ranked.sort_by(|&a, &b| {
        profiles[a]
            .brightness
            .partial_cmp(&profiles[b].brightness)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    ranked[variant_idx % ranked.len()]
}

fn sequence_guided_order(
    profiles: &[&ImageColorProfile],
    cfg: &ShuffleConfiguration,
    weights: &ComparisonWeights,
) -> Vec<usize> {
    let anchors: Vec<LabColor> = cfg
        .color_sequence
        .iter()
        .filter_map(|s| resolve_named_color(s))
        .collect();
    if anchors.is_empty() {
        let all: Vec<usize> = (0..profiles.len()).collect();
        return greedy_nn_subset(profiles, &all, 0, cfg, weights);
    }

    let mut buckets: Vec<Vec<usize>> = vec![Vec::new(); anchors.len()];
    for (i, p) in profiles.iter().enumerate() {
        let best_anchor = anchors
            .iter()
            .enumerate()
            .min_by(|(_, a), (_, b)| {
                ciede2000(p.average_lab, **a)
                    .partial_cmp(&ciede2000(p.average_lab, **b))
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
            .map(|(idx, _)| idx)
            .unwrap_or(0);
        buckets[best_anchor].push(i);
    }

    let mut out = Vec::with_capacity(profiles.len());
    for (b_idx, bucket) in buckets.iter().enumerate() {
        if bucket.is_empty() {
            continue;
        }
        let anchor = anchors[b_idx];
        let start_pos = bucket
            .iter()
            .enumerate()
            .min_by(|&(_, &a), &(_, &b)| {
                ciede2000(profiles[a].average_lab, anchor)
                    .partial_cmp(&ciede2000(profiles[b].average_lab, anchor))
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
            .map(|(idx, _)| idx)
            .unwrap_or(0);
        out.extend(greedy_nn_subset(profiles, bucket, start_pos, cfg, weights));
    }
    out
}

fn complementary_order(profiles: &[&ImageColorProfile], variant_idx: usize) -> Vec<usize> {
    let n = profiles.len();
    let mut used = vec![false; n];
    let mut order = Vec::with_capacity(n);

    // Start from most saturated image (offset by variant_idx)
    let mut sat_ranked: Vec<usize> = (0..n).collect();
    sat_ranked.sort_by(|&a, &b| {
        profiles[b]
            .saturation
            .partial_cmp(&profiles[a].saturation)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let mut curr = sat_ranked[variant_idx % n];
    used[curr] = true;
    order.push(curr);

    let mut seek_complement = true;
    while order.len() < n {
        let target_hue = if seek_complement {
            complementary_hue(profiles[curr].hue)
        } else {
            profiles[curr].hue
        };
        let next = (0..n)
            .filter(|&j| !used[j])
            .min_by(|&a, &b| {
                let da = hue_distance_deg(profiles[a].hue, target_hue)
                    + (profiles[a].brightness - profiles[curr].brightness).abs() * 35.0;
                let db = hue_distance_deg(profiles[b].hue, target_hue)
                    + (profiles[b].brightness - profiles[curr].brightness).abs() * 35.0;
                da.partial_cmp(&db).unwrap_or(std::cmp::Ordering::Equal)
            });
        if let Some(nxt) = next {
            used[nxt] = true;
            order.push(nxt);
            curr = nxt;
            seek_complement = !seek_complement;
        } else {
            break;
        }
    }
    order
}

fn monochromatic_order(profiles: &[&ImageColorProfile], cfg: &ShuffleConfiguration) -> Vec<usize> {
    let target_lab = cfg
        .start_color
        .as_deref()
        .and_then(resolve_named_color)
        .or_else(|| cfg.include_colors.first().and_then(|s| resolve_named_color(s)));

    // Find dominant category if no explicit target
    let dominant_cat = if target_lab.is_none() {
        let mut counts = std::collections::HashMap::new();
        for p in profiles {
            *counts.entry(p.color_category).or_insert(0usize) += 1;
        }
        counts
            .into_iter()
            .max_by_key(|&(_, c)| c)
            .map(|(cat, _)| cat)
    } else {
        None
    };

    let mut ranked: Vec<usize> = (0..profiles.len()).collect();
    ranked.sort_by(|&a, &b| {
        let score = |p: &ImageColorProfile| -> f64 {
            if let Some(t) = target_lab {
                hue_distance_deg(p.hue, crate::color_engine::rgb_to_hsv(crate::color_engine::lab_to_rgb(t)).h)
                    + 0.25 * ciede2000(p.average_lab, t)
            } else if Some(p.color_category) == dominant_cat {
                p.brightness * 10.0
            } else {
                100.0 + p.brightness * 10.0
            }
        };
        score(profiles[a])
            .partial_cmp(&score(profiles[b]))
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    // Order primary family members smoothly from dark to light
    let primary_end = ranked
        .iter()
        .position(|&idx| {
            if let Some(t) = target_lab {
                ciede2000(profiles[idx].average_lab, t) > 45.0
            } else if let Some(cat) = dominant_cat {
                profiles[idx].color_category != cat
            } else {
                false
            }
        })
        .unwrap_or(ranked.len());

    ranked[..primary_end].sort_by(|&a, &b| {
        profiles[a]
            .brightness
            .partial_cmp(&profiles[b].brightness)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    ranked
}

fn warm_cool_order(
    profiles: &[&ImageColorProfile],
    cfg: &ShuffleConfiguration,
    weights: &ComparisonWeights,
) -> Vec<usize> {
    let warm_first = cfg.warm_first.unwrap_or(true);
    let mut warm = Vec::new();
    let mut neutral = Vec::new();
    let mut cool = Vec::new();

    for (i, p) in profiles.iter().enumerate() {
        match p.color_temperature {
            ColorTemperature::Warm => warm.push(i),
            ColorTemperature::Neutral => neutral.push(i),
            ColorTemperature::Cool => cool.push(i),
        }
    }

    let order_group = |grp: &[usize]| -> Vec<usize> {
        if grp.len() <= 1 {
            grp.to_vec()
        } else {
            greedy_nn_subset(profiles, grp, 0, cfg, weights)
        }
    };

    let w_ord = order_group(&warm);
    let n_ord = order_group(&neutral);
    let c_ord = order_group(&cool);

    let mut out = Vec::with_capacity(profiles.len());
    if warm_first {
        out.extend(w_ord);
        out.extend(n_ord);
        out.extend(c_ord);
    } else {
        out.extend(c_ord);
        out.extend(n_ord);
        out.extend(w_ord);
    }
    out
}

fn brightness_order(profiles: &[&ImageColorProfile], cfg: &ShuffleConfiguration) -> Vec<usize> {
    let dir = cfg
        .brightness
        .direction
        .unwrap_or(BrightnessDirection::DarkToLight);
    let mut indices: Vec<usize> = (0..profiles.len()).collect();
    indices.sort_by(|&a, &b| {
        let pa = profiles[a];
        let pb = profiles[b];
        match dir {
            BrightnessDirection::DarkToLight => pa
                .brightness
                .partial_cmp(&pb.brightness)
                .unwrap_or(std::cmp::Ordering::Equal),
            BrightnessDirection::LightToDark => pb
                .brightness
                .partial_cmp(&pa.brightness)
                .unwrap_or(std::cmp::Ordering::Equal),
            BrightnessDirection::LowToHighSaturation => pa
                .saturation
                .partial_cmp(&pb.saturation)
                .unwrap_or(std::cmp::Ordering::Equal),
            BrightnessDirection::HighToLowSaturation => pb
                .saturation
                .partial_cmp(&pa.saturation)
                .unwrap_or(std::cmp::Ordering::Equal),
        }
    });
    indices
}

fn mood_order(
    profiles: &[&ImageColorProfile],
    cfg: &ShuffleConfiguration,
    weights: &ComparisonWeights,
    variant_idx: usize,
) -> Vec<usize> {
    let mood = cfg.mood.unwrap_or(MoodPreset::Calm);
    let mut scored: Vec<(usize, f64)> = profiles
        .iter()
        .enumerate()
        .map(|(i, p)| (i, mood_fit_score(p, mood)))
        .collect();
    scored.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));

    // Keep best-fitting mood photos in the foreground and smoothly sequence them
    let top_cut = ((scored.len() as f64) * 0.75).ceil() as usize;
    let top_group: Vec<usize> = scored[..top_cut.max(1)].iter().map(|x| x.0).collect();
    let rest_group: Vec<usize> = scored[top_cut.max(1)..].iter().map(|x| x.0).collect();

    let mut out = if top_group.len() <= 1 {
        top_group
    } else {
        let s = variant_idx % top_group.len();
        greedy_nn_subset(profiles, &top_group, s, cfg, weights)
    };
    if !rest_group.is_empty() {
        let tail = if rest_group.len() <= 1 {
            rest_group
        } else {
            greedy_nn_subset(profiles, &rest_group, 0, cfg, weights)
        };
        out.extend(tail);
    }
    out
}

fn greedy_nn_subset(
    profiles: &[&ImageColorProfile],
    subset: &[usize],
    start_pos_in_subset: usize,
    cfg: &ShuffleConfiguration,
    weights: &ComparisonWeights,
) -> Vec<usize> {
    let m = subset.len();
    if m <= 1 {
        return subset.to_vec();
    }
    let mut used = vec![false; m];
    let mut out = Vec::with_capacity(m);
    let mut curr_pos = start_pos_in_subset.min(m - 1);
    used[curr_pos] = true;
    out.push(subset[curr_pos]);

    for _ in 1..m {
        let curr_p = profiles[subset[curr_pos]];
        let mut best_pos = 0;
        let mut best_cost = f64::INFINITY;
        for j in 0..m {
            if !used[j] {
                let c = transition_cost(curr_p, profiles[subset[j]], cfg, weights);
                if c < best_cost {
                    best_cost = c;
                    best_pos = j;
                }
            }
        }
        used[best_pos] = true;
        out.push(subset[best_pos]);
        curr_pos = best_pos;
    }
    out
}

fn transition_cost(
    a: &ImageColorProfile,
    b: &ImageColorProfile,
    cfg: &ShuffleConfiguration,
    weights: &ComparisonWeights,
) -> f64 {
    let cmp = compare_profiles(a, b, weights);
    let de_norm = (cmp.dominant_delta_e / 100.0).clamp(0.0, 1.5);
    let bright_d = (a.brightness - b.brightness).abs();
    let sat_d = (a.saturation - b.saturation).abs();

    let style_factor = match cfg.transition.unwrap_or(TransitionStyle::Smooth) {
        TransitionStyle::Smooth => 1.0,
        TransitionStyle::Dynamic => 0.7,
        TransitionStyle::Clustered => 1.15,
    };

    style_factor * (0.55 * cmp.distance + 0.25 * de_norm + 0.12 * bright_d + 0.08 * sat_d)
}

fn total_path_cost(
    profiles: &[&ImageColorProfile],
    order: &[usize],
    cfg: &ShuffleConfiguration,
    weights: &ComparisonWeights,
) -> f64 {
    let mut cost = 0.0;
    for w in order.windows(2) {
        cost += transition_cost(profiles[w[0]], profiles[w[1]], cfg, weights);
    }
    // Optional end-color anchor penalty
    if let Some(ref end_c) = cfg.end_color
        && let (Some(end_lab), Some(&last)) = (resolve_named_color(end_c), order.last())
    {
        cost += ciede2000(profiles[last].average_lab, end_lab) / 80.0;
    }
    if let Some(ref start_c) = cfg.start_color
        && let (Some(start_lab), Some(&first)) = (resolve_named_color(start_c), order.first())
    {
        cost += ciede2000(profiles[first].average_lab, start_lab) / 80.0;
    }
    cost
}

fn two_opt_full(
    profiles: &[&ImageColorProfile],
    order: &mut [usize],
    cfg: &ShuffleConfiguration,
    weights: &ComparisonWeights,
) {
    let n = order.len();
    if n < 4 {
        return;
    }
    let mut improved = true;
    let mut passes = 0;
    while improved && passes < 12 {
        improved = false;
        passes += 1;
        for i in 0..(n - 2) {
            for j in (i + 2)..n {
                let delta = two_opt_delta(profiles, order, i, j, cfg, weights);
                if delta < -1e-6 {
                    order[i + 1..=j].reverse();
                    improved = true;
                }
            }
        }
    }
}

fn two_opt_windowed(
    profiles: &[&ImageColorProfile],
    order: &mut [usize],
    cfg: &ShuffleConfiguration,
    weights: &ComparisonWeights,
    window: usize,
) {
    let n = order.len();
    if n < 4 {
        return;
    }
    for _pass in 0..4 {
        let mut changed = false;
        for i in 0..(n - 2) {
            let j_max = (i + 2 + window).min(n - 1);
            for j in (i + 2)..=j_max {
                if two_opt_delta(profiles, order, i, j, cfg, weights) < -1e-6 {
                    order[i + 1..=j].reverse();
                    changed = true;
                }
            }
        }
        if !changed {
            break;
        }
    }
}

fn two_opt_delta(
    profiles: &[&ImageColorProfile],
    order: &[usize],
    i: usize,
    j: usize,
    cfg: &ShuffleConfiguration,
    weights: &ComparisonWeights,
) -> f64 {
    let n = order.len();
    let old_a = transition_cost(profiles[order[i]], profiles[order[i + 1]], cfg, weights);
    let new_a = transition_cost(profiles[order[i]], profiles[order[j]], cfg, weights);

    let (old_b, new_b) = if j + 1 < n {
        (
            transition_cost(profiles[order[j]], profiles[order[j + 1]], cfg, weights),
            transition_cost(profiles[order[i + 1]], profiles[order[j + 1]], cfg, weights),
        )
    } else {
        (0.0, 0.0)
    };
    (new_a + new_b) - (old_a + old_b)
}

fn simulated_annealing(
    profiles: &[&ImageColorProfile],
    order: &mut Vec<usize>,
    cfg: &ShuffleConfiguration,
    weights: &ComparisonWeights,
    iterations: usize,
    seed: u64,
) {
    let n = order.len();
    if n < 4 {
        return;
    }
    let mut rng = StdRng::seed_from_u64(seed);
    let mut current_cost = total_path_cost(profiles, order, cfg, weights);
    let mut best_order = order.clone();
    let mut best_cost = current_cost;

    let mut temp = 0.25_f64;
    let cooling = (0.002_f64 / temp).powf(1.0 / iterations.max(1) as f64);

    for _ in 0..iterations {
        let mut a = rng.random_range(0..n);
        let mut b = rng.random_range(0..n);
        if a == b {
            continue;
        }
        if a > b {
            std::mem::swap(&mut a, &mut b);
        }

        // Mix 2-opt segment reversal & point swap
        let do_reverse = b - a >= 2 && rng.random_bool(0.6);
        if do_reverse {
            order[a..=b].reverse();
        } else {
            order.swap(a, b);
        }

        let new_cost = total_path_cost(profiles, order, cfg, weights);
        let delta = new_cost - current_cost;
        if delta < 0.0 || rng.random::<f64>() < (-delta / temp.max(1e-6)).exp() {
            current_cost = new_cost;
            if current_cost < best_cost {
                best_cost = current_cost;
                best_order = order.clone();
            }
        } else if do_reverse {
            order[a..=b].reverse();
        } else {
            order.swap(a, b);
        }
        temp *= cooling;
    }

    *order = best_order;
}

fn evaluate_arrangement(
    ordered: &[&ImageColorProfile],
    cfg: &ShuffleConfiguration,
    variant_index: usize,
    strategy_used: String,
    duration_ms: u64,
    filtered_out_count: usize,
) -> ShuffleResultMetadata {
    let weights = cfg.weights.clone().unwrap_or_default();
    let mut transitions = Vec::new();
    let mut sum_de = 0.0;
    let mut sum_sim = 0.0;
    let mut sum_bd = 0.0;

    for w in ordered.windows(2) {
        let cmp = compare_profiles(w[0], w[1], &weights);
        let de = ciede2000(w[0].average_lab, w[1].average_lab);
        let bd = (w[0].brightness - w[1].brightness).abs();
        sum_de += de;
        sum_sim += cmp.similarity;
        sum_bd += bd;
        transitions.push(TransitionStep {
            from_image_id: w[0].image_id,
            to_image_id: w[1].image_id,
            delta_e2000: (de * 100.0).round() / 100.0,
            brightness_delta: (bd * 1000.0).round() / 1000.0,
            similarity: (cmp.similarity * 1000.0).round() / 1000.0,
        });
    }

    let steps = transitions.len().max(1) as f64;
    let average_delta_e = if transitions.is_empty() {
        0.0
    } else {
        sum_de / steps
    };
    let avg_sim = if transitions.is_empty() {
        1.0
    } else {
        sum_sim / steps
    };
    let avg_bd = if transitions.is_empty() {
        0.0
    } else {
        sum_bd / steps
    };

    let smoothness_score = ((1.0 - (average_delta_e / 55.0).min(1.0)) * 60.0
        + avg_sim * 30.0
        + (1.0 - avg_bd) * 10.0)
        .clamp(0.0, 100.0);

    let constraint_satisfaction = if ordered.is_empty() {
        0.0
    } else {
        let satisfied = ordered.iter().filter(|p| passes_filters(p, cfg)).count();
        (satisfied as f64 / ordered.len() as f64) * 100.0
    };

    let optimization_score = (0.78 * smoothness_score + 0.22 * constraint_satisfaction).clamp(0.0, 100.0);

    let color_ribbon = ordered
        .iter()
        .map(|p| {
            p.dominant_colors
                .first()
                .map(|d| d.hex.clone())
                .unwrap_or_else(|| p.average_color.clone())
        })
        .collect();

    ShuffleResultMetadata {
        variant_index,
        optimization_score: (optimization_score * 10.0).round() / 10.0,
        average_delta_e: (average_delta_e * 100.0).round() / 100.0,
        smoothness_score: (smoothness_score * 10.0).round() / 10.0,
        constraint_satisfaction: (constraint_satisfaction * 10.0).round() / 10.0,
        strategy_used,
        duration_ms,
        filtered_out_count,
        transitions,
        color_ribbon,
    }
}

/// Ensures RandomizedIntelligent shuffles produce varied results even on small sets.
#[allow(dead_code)]
pub fn shuffle_slice_with_seed<T>(items: &mut [T], seed: u64) {
    let mut rng = StdRng::seed_from_u64(seed);
    items.shuffle(&mut rng);
}
