# AI Photo Shuffle — System Architecture

## 1. High-Level Modular Design

```
┌───────────────────────────┐       HTTP / JSON / Multipart        ┌──────────────────────────────────┐
│   React + TypeScript UI   │  ──────────────────────────────────► │       Rust Axum REST API         │
│ Vite • Tailwind • Zustand │  ◄────────────────────────────────── │  CORS • Rate Limit • Multipart   │
└───────────────────────────┘                                      └────────────────┬─────────────────┘
                                                                                    │
        ┌─────────────────────────┬─────────────────────────┬───────────────────────┴──────────────────────┐
        ▼                         ▼                         ▼                                              ▼
┌───────────────┐       ┌──────────────────┐      ┌───────────────────┐                          ┌───────────────────┐
│ Image Engine  │       │  Colour Engine   │      │  Shuffle Engine   │                          │     AI Engine     │
│ Decode & Hash │       │ RGB/HSV/HSL/Lab  │      │ 8 Shuffle Modes   │                          │ LLM Provider Trait│
│ K-Means++ Lab │       │ CIEDE2000 ΔE₀₀   │      │ 2-Opt & Simulated │                          │ JSON Validation   │
│ Thumbnails    │       │ Weighted Compare │      │ Annealing / KMeans│                          │ NLP Fallback      │
└───────┬───────┘       └──────────────────┘      └───────────────────┘                          └───────────────────┘
        │
        ├───────────────────────────────────────────┐
        ▼                                           ▼
┌───────────────────┐                     ┌────────────────────┐
│  Storage Backend  │                     │ MetadataRepository │
│ Local / S3-Compat │                     │ Local JSON / PGSQL │
└───────────────────┘                     └────────────────────┘
```

## 2. Colour Science & Perceptual Metrics

1. **Color Spaces**: Every uploaded photograph is decoded into a downsampled `RgbImage` (configurable `ANALYSIS_MAX_DIM`, default `200px`), dropping the full-resolution image immediately to keep peak RAM low. Pixels are converted to `HSV`, `HSL`, and `CIELAB` using the `palette` crate.
2. **CIEDE2000 ($\Delta E_{00}$)**: Full Sharma-Wu-Dalal (2005) implementation used for dominant palette clustering, cross-image dominant colour similarity (bidirectional earth-mover-style matching), colour exclusion/inclusion matching, and adjacent-photo smoothness scoring.
3. **36-Dimensional Perceptual Embedding**: Combines a 3×3 spatial grid of mean CIELAB channels (27 dims) with global brightness, saturation, contrast, Shannon colour entropy, aspect ratio, dominant hue, and warm/cool/neutral ratios (9 dims), L2-normalized.

## 3. Collection-Size Adaptive Optimization

- **Small (`N <= 45`)**: Multi-start Nearest Neighbor + full $O(N^2)$ 2-opt local search + Simulated Annealing.
- **Medium (`45 < N <= 300`)**: Agglomerative hierarchical / cluster seeding + windowed 2-opt + Simulated Annealing.
- **Large (`N > 300`, e.g., 500–1,000+)**: Two-level K-means++ clustering ($K \approx \sqrt{N}$), centroid TSP ordering, and intra-cluster greedy NN + bounded-window 2-opt — avoiding quadratic matrix bottlenecks.

## 4. LLM Security & Independence

- `LLM_API_KEY` stays strictly server-side; the frontend only calls `/api/ai/interpret` and `/api/shuffle/ai`.
- The LLM produces **only** structured `ShuffleConfiguration` JSON, validated and sanitized against bounds and colour tokens.
- When `LLM_API_KEY` is unset or an external provider fails, `interpret_prompt_rule_based` provides deterministic natural-language parsing so all features work offline.
