# Technical Reference — AI Photo Shuffle

This document describes the internal algorithms, mathematical colour science, memory management, optimization heuristics, AI integration boundaries, and measured performance characteristics of **AI Photo Shuffle**.

---

## 1. Module Responsibilities

| Crate Module | Responsibility | Key Types / Functions |
|---|---|---|
| `image_engine` | Safe decoding, magic-byte validation, SHA-256 hashing, thumbnailing, feature extraction | `decode_thumbnail_and_sample`, `analyze_rgb_sample`, `analyze_samples_parallel` |
| `color_engine` | Colour space math, exact CIEDE2000, categorization, weighted profile similarity | `ciede2000`, `compare_profiles`, `classify_color_category`, `resolve_named_color` |
| `shuffle_engine` | Clustering, 8 arrangement modes, objective scoring, 2-opt, simulated annealing | `generate_arrangements`, `kmeans_cluster_profiles`, `hierarchical_cluster_indices` |
| `ai_engine` | Provider-agnostic LLM JSON translator, schema validator, offline NLP fallback | `AiInterpreterService`, `OpenAiCompatibleProvider`, `interpret_prompt_rule_based` |
| `services` | Orchestration, in-memory profile cache, bounded async job queue & cancellation | `AppState`, `handle_upload`, `start_analysis_job`, `run_shuffle`, `run_ai_shuffle` |
| `storage` | Path-safe file persistence abstraction | `StorageBackend`, `LocalStorage`, `S3CompatibleStorage` |
| `database` | Persistent metadata abstraction | `MetadataRepository`, `LocalFileRepository`, `PostgresRepository` |
| `api` | Axum HTTP router, multipart ingestion, rate limiting, CORS, error mapping | `build_router`, `RateLimiter` |

---

## 2. Image Ingestion & Memory Management

Large photo collections cannot load all full-resolution decoded bitmaps into RAM at once. The ingestion pipeline enforces bounded memory:

1. **Magic-byte validation (`detect_safe_format`)**: Uses `image::guess_format` on raw file headers rather than trusting file extensions or client MIME strings. Dimension guard rejects images exceeding `25,000 × 25,000` px.
2. **SHA-256 deduplication (`sha256_hex`)**: Computes a cryptographic hash before decoding/storing; matching hashes are returned in `duplicates` without duplicating files.
3. **Single-image decode-resize-drop (`decode_thumbnail_and_sample`)**:
   - Decodes one image inside `tokio::task::spawn_blocking`.
   - Resizes to `THUMBNAIL_MAX_DIM` (default `480` px, Triangle filter) and encodes a JPEG thumbnail.
   - Resizes to `ANALYSIS_MAX_DIM` (default `200` px, Nearest filter) into an `RgbImage` ($\le 40{,}000$ pixels) and **drops the full-resolution `DynamicImage` immediately**.
4. **Concurrency & Caching**:
   - Background analysis jobs (`start_analysis_job`) are gated by a Tokio `Semaphore` sized to `ANALYSIS_CONCURRENCY` (default `4`).
   - Extracted `ImageColorProfile` records are cached in `AppState.profile_cache` (`RwLock<HashMap<Uuid, ImageColorProfile>>`) and persisted to the repository so unchanged images are never re-analyzed unless `force=true`.

---

## 3. Colour Science & Perceptual Feature Extraction

### 3.1 Colour Space Conversions

Using the `palette` crate (`Srgb`, `Hsv`, `Hsl`, `Lab`), pixels are transformed from sRGB into:
- **HSV / HSL**: Circular hue $H \in [0^\circ, 360^\circ)$, saturation $S \in [0, 1]$, value/lightness $V, L \in [0, 1]$.
- **CIELAB ($L^*a^*b^*$)**: Linearized sRGB $\rightarrow$ CIE $L^* \in [0, 100]$, $a^*, b^* \in [-128, 127]$.
- **Perceived Luminance**: Rec. 709 luma $Y = (0.2126 R + 0.7152 G + 0.0722 B) / 255$.

### 3.2 Exact CIEDE2000 ($\Delta E_{00}$)

`color_engine::ciede2000` implements the full **Sharma, Wu, and Dalal (2005)** CIEDE2000 formula with parametric weighting factors $k_L = k_C = k_H = 1.0$, including the chroma correction factor $G$, rotated hue difference $\Delta H'$, weighting functions $S_L, S_C, S_H$, and interactive rotation term $R_T$. Verified in `test_ciede2000_sharma_reference_pairs` against published reference pairs ($\Delta E_{00} = 2.0425$ and $2.8615$ within $< 0.001$).

### 3.3 Dominant Colour Extraction

`extract_dominant_lab_clusters` samples up to `4,096` pixels from the downsampled buffer and runs deterministic **K-means++** ($k = 6$, 14 iterations) directly in CIELAB Euclidean space, followed by perceptual cluster merging where any clusters within $\Delta E_{00} < 7.5$ are merged proportionally. The top 3 clusters become `dominant_colors` and the remainder become `secondary_colors`.

### 3.4 Histograms, Proportions & 36-Dim Embedding

Each `ImageColorProfile` stores:
- **`hue_distribution` (12 bins)**: $30^\circ$ hue sectors weighted by saturation so near-grey pixels do not skew chromatic hue histograms.
- **`color_histogram` (24 bins)**:
  - Bins `0..11`: Chromatic bright/mid pixels ($L^* \ge 50$) across $30^\circ$ hue sectors.
  - Bins `12..20`: Chromatic dark pixels ($L^* < 50$) across $40^\circ$ hue sectors.
  - Bins `21..23`: Achromatic ($S < 0.14$) dark, mid, and light tiers.
- **`proportions`**: Pixel ratios for `warm_ratio`, `cool_ratio`, `neutral_ratio`, `dark_ratio`, `mid_ratio`, and `light_ratio`.
- **`embedding` (36-dim `Vec<f32>`, L2-normalized)**:
  - `27` dims: $3 \times 3$ spatial grid of mean normalized $(L^*/100, a^*/128, b^*/128)$.
  - `9` dims: global brightness, saturation, luminance contrast score, normalized Shannon histogram entropy (`color_diversity`), normalized aspect ratio, dominant hue, and warm/cool/neutral ratios.
- **`visual_hints`**: Orientation (`landscape | portrait | square`), contrast score, colour diversity, upper-half sky-blue ratio, foliage-green ratio, and warm earth/skin-tone ratio.

### 3.5 Weighted Multi-Factor Image Comparison

`compare_profiles(a, b, weights)` computes similarity $S(A, B) \in [0, 1]$ from configurable `ComparisonWeights` (defaults in parentheses):
1. **Dominant Colour Similarity (`0.38`)**: $0.65 \cdot \Delta E_{\text{dom}}(A, B) + 0.35 \cdot \Delta E_{00}(\bar{L}_A, \bar{L}_B)$ mapped via $\exp(-\Delta E / 32.0)$, where $\Delta E_{\text{dom}}$ is the symmetric percentage-weighted minimum-distance matching across `dominant_colors`.
2. **Histogram Similarity (`0.22`)**: Cosine similarity across the 24-bin `color_histogram`.
3. **Brightness Similarity (`0.12`)**: $1 - |B_A - B_B|$.
4. **Saturation Similarity (`0.10`)**: $1 - |S_A - S_B|$.
5. **Hue Similarity (`0.10`)**: Circular angular distance attenuated when either image is low-saturation.
6. **Embedding Similarity (`0.08`)**: Rescaled cosine similarity of the 36-dim spatial+colour vector.

---

## 4. Shuffle Algorithms & Optimization Architecture

### 4.1 Objective Function

Adjacent transition cost between consecutive photos $A \rightarrow B$ is:

$$C(A, B) = \alpha_{\text{style}} \left( 0.55 \cdot (1 - S(A, B)) + 0.25 \cdot \frac{\Delta E_{\text{dom}}(A, B)}{100} + 0.12 \cdot |B_A - B_B| + 0.08 \cdot |S_A - S_B| \right)$$

Total path cost adds optional boundary penalties for `start_color` and `end_color` anchors in CIEDE2000 space.

Every generated arrangement receives a `ShuffleResultMetadata` report with:
- `smoothness_score` $\in [0, 100]$ (combines mean adjacent $\Delta E_{00}$, weighted similarity, and brightness continuity)
- `constraint_satisfaction` $\in [0, 100]$
- `optimization_score = 0.78 * smoothness_score + 0.22 * constraint_satisfaction`
- Per-step `transitions` (`delta_e2000`, `brightness_delta`, `similarity`) and `color_ribbon` hex array.

### 4.2 Scale-Adaptive Optimization Strategy

To support 100, 500, and 1,000+ images without $O(N^2)$ bottlenecks:
- **`N <= 45` (`OptimizationLevel::Balanced` / `Thorough`)**: Multi-start Nearest Neighbor + full 2-opt local search (`two_opt_full`) + Simulated Annealing (`simulated_annealing` mixing segment reversals and swaps with geometric cooling).
- **`45 < N <= 300`**: Cluster-seeded or Nearest Neighbor construction + windowed 2-opt (`two_opt_windowed`, window `28`–`40`) + Simulated Annealing.
- **`N > 300` (`solve_large_hierarchical`)**: Two-level decomposition:
  1. K-means++ partitions images into $K = \text{clamp}(\lceil \sqrt{N} \rceil, 8, 48)$ clusters in 5D Lab/brightness/saturation space.
  2. Cluster centroids are sequenced using CIEDE2000 Nearest Neighbor (`order_centroids`).
  3. Each cluster is ordered internally via Greedy NN anchored to the previous cluster's tail photo and polished with bounded-window 2-opt (window `8`–`24`).

### 4.3 Mood Scoring (`mood_fit_score`)

Each of the 11 moods scores images using real extracted metrics—e.g.:
- `Calm`: cool/neutral ratios, moderate-low saturation (~0.30), gentle luminance contrast.
- `Cinematic`: moody luminance (~0.32), high contrast score, teal/blue/orange/brown affinity.
- `Minimalist`: low colour entropy (`1 - color_diversity`), high neutral ratio, low saturation.
- `Natural`: foliage-green, sky-blue, and earth-tone spatial ratios.

---

## 5. LLM Integration & Offline Guarantees

1. **Strict Separation of Concerns**: The LLM (`OpenAiCompatibleProvider`) receives **only** the user's text prompt and outputs JSON matching `ShuffleConfiguration`. It never inspects or invents image colour data.
2. **Validation & Conflict Resolution (`parse_and_validate_llm_json`)**: Extracts JSON from fenced/raw replies, clamps brightness bounds to `[0.0, 1.0]`, swaps inverted `minimum > maximum` bounds with a warning, strips unrecognized colour tokens, and resolves contradictions (e.g., `pastel` mood + `high` saturation).
3. **Resilience & Fallback**: Retries transient failures with exponential backoff; if `LLM_API_KEY` is unset, unreachable, or returns invalid output, `AiInterpreterService` falls back automatically to `interpret_prompt_rule_based`.

---

## 6. Security Controls

- **Server-side secrets**: `LLM_API_KEY` is read exclusively in Rust (`AppConfig::from_env`) and never exposed in API responses or frontend bundles.
- **Upload safety**: Magic-byte format verification, per-file byte limit (`MAX_FILE_SIZE_MB`), batch count limit (`MAX_UPLOAD_FILES`), Axum `DefaultBodyLimit`, and filename sanitization (`sanitize_filename`).
- **Path traversal protection**: `LocalStorage::resolve_safe_path` rejects `..`, root, or prefix path components.
- **Abuse & Transport Controls**: Configurable CORS allowlist and per-IP `RateLimiter` middleware.

---

## 7. Measured Performance Benchmarks

Executed via `cargo run --release --example benchmark` on synthetic 160×120 RGB images:

| Collection Size | Parallel Analysis (`rayon`) | Shuffle Optimization | Strategy Selected | Optimization Score | Mean Adjacent $\Delta E_{00}$ |
|---:|---:|---:|---|---:|---:|
| 100 | 115 ms | 207 ms | `cluster_nn_windowed_2opt_sa` | 86.4 | 10.30 |
| 500 | 615 ms | 61 ms | `large_kmeans_hierarchical_2opt` | 91.5 | 6.38 |
| 1,000 | 1,274 ms | 200 ms | `large_kmeans_hierarchical_2opt` | 93.7 | 4.80 |
