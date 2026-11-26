# AI Photo Shuffle — Intelligent Colour-Based Photo Arrangement System

An intelligent photo arrangement platform combining a **Rust (Axum)** colour-science and optimization backend with a **React + TypeScript + Tailwind CSS** studio interface.

Rather than relying on random shuffling or LLM colour guessing, every photograph is analysed mathematically in Rust (CIELAB, HSV, HSL, CIEDE2000, K-means++ dominant palette extraction, 24-bin colour histogram, and 36-dim perceptual spatial embedding) and sequenced using Nearest-Neighbor, Hierarchical/K-means clustering, 2-opt local search, and Simulated Annealing.

---

## Project Structure

```text
image_processing/
├── backend/
│   ├── Cargo.toml
│   ├── migrations/
│   │   └── 001_init.sql          # PostgreSQL schema & indexes
│   ├── examples/
│   │   └── benchmark.rs          # 100 / 500 / 1,000+ image benchmark
│   ├── tests/
│   │   └── integration_tests.rs  # Unit + Axum API + DB integration tests
│   └── src/
│       ├── main.rs
│       ├── lib.rs
│       ├── config.rs
│       ├── error.rs
│       ├── models/               # Image, Color, Shuffle & AI schemas
│       ├── image_engine/         # Safe decoding, thumbnails, K-means++, histograms
│       ├── color_engine/         # RGB/HSV/HSL/Lab, CIEDE2000 ΔE00, similarity
│       ├── shuffle_engine/       # 8 shuffle modes, K-means/HC, 2-opt, SA
│       ├── ai_engine/            # LLM provider trait, JSON validator, NLP fallback
│       ├── database/             # MetadataRepository (Local JSON / PostgreSQL)
│       ├── storage/              # StorageBackend (Local / S3-compatible)
│       ├── services/             # Async job queue, cancellation, caching
│       └── api/                  # Axum REST endpoints, CORS, rate limiting
├── frontend/
│   ├── package.json
│   └── src/
│       ├── pages/                # Dashboard, Upload, Colour Analysis, Shuffle, AI, Results
│       ├── components/           # AppShell & UI primitives
│       ├── stores/               # Zustand application state
│       ├── services/             # Typed REST API & XHR progress client
│       └── types/                # TypeScript domain contracts
├── storage/                      # Local originals, thumbnails, embedded metadata DB
├── docs/architecture.md
├── .env.example
└── README.md
```

---

## Features Implemented

- **Upload & Deduplication**: Multi-file & drag-and-drop uploads (`JPEG`, `PNG`, `WEBP`, `GIF`, `BMP`, `TIFF`) validated via magic bytes, SHA-256 duplicate detection, bounded-memory decoding, JPEG thumbnails, batch delete, and async background analysis jobs with progress & cancellation.
- **Colour Intelligence**: RGB, HSV, HSL, CIELAB conversions; exact CIEDE2000 ($\Delta E_{00}$); 12 colour categories; warm/cool/neutral temperatures; characteristics (pastel, muted, vibrant, dark, light); colour relationships; configurable multi-factor comparison weights.
- **8 Shuffle Modes**:
  1. `similar` — Hierarchical/K-means cluster grouping
  2. `gradient` — Smooth CIEDE2000 chromatic sequence (optional start/end/sequence anchors)
  3. `complementary` — Alternating ~180° opposing hues
  4. `monochromatic` — Shades & intensities of a single hue family
  5. `warm_cool` — Warm ↔ Neutral ↔ Cool transitions
  6. `brightness` — Dark-to-light, light-to-dark, or saturation monotonicity
  7. `mood` — 11 mood presets (`calm`, `cinematic`, `minimalist`, `vintage`, `vibrant`, `pastel`, `dark_aesthetic`, `natural`, `luxury`, `warm_aesthetic`, `cool_aesthetic`)
  8. `randomized_intelligent` — Stochastic GRASP + constrained tours producing distinct variants
- **AI Natural-Language Interpreter**: Configurable OpenAI-compatible LLM provider (`LLM_API_KEY`) with strict JSON schema validation, conflict sanitization, and a built-in deterministic NLP fallback so the entire platform works with zero external API keys.
- **Frontend Studio**: Dashboard, Upload Studio, Colour Analysis Dashboard, Shuffle Engine Configurator, AI Prompt Workspace (preview/edit config before running), and Result Studio (Grid, Masonry, Sequence, Fullscreen lightbox, Colour Transition Ribbon, Drag-and-Drop manual reordering, JSON/CSV export).

---

## Setup & Execution

### 1. Environment Configuration

Copy `.env.example` to `.env` if you want to customize ports, PostgreSQL, S3, or an LLM API key:

```bash
cp .env.example .env
```

By default (`DATABASE_URL=local://../storage/db` and `LLM_API_KEY` empty), the backend persists data atomically to `storage/db/metadata.json` and uses the built-in NLP interpreter. To use PostgreSQL, set `DATABASE_URL=postgres://user:pass@localhost:5432/ai_photo_shuffle` (migrations in `backend/migrations/001_init.sql` run automatically on startup).

### 2. Run the Rust Backend

```bash
cargo run --manifest-path backend/Cargo.toml
```

Backend listens on `http://127.0.0.1:8088`.

### 3. Run the React Frontend

```bash
cd frontend
npm install
npm run dev
```

Frontend runs on `http://localhost:5173` and proxies `/api/*` to `http://127.0.0.1:8088`.

---

## Testing & Benchmarks

Run unit and API integration tests:

```bash
cargo test
```

Run the 100 / 500 / 1,000 image release benchmark:

```bash
cargo run --release --example benchmark
```

Measured release benchmark results (160×120 RGB analysis samples, synthetic dataset):

| Collection Size | Parallel Analysis | Shuffle Optimization | Strategy | Score | Mean Adjacent $\Delta E_{00}$ |
|---:|---:|---:|---|---:|---:|
| 100 | 115 ms | 207 ms | `cluster_nn_windowed_2opt_sa` | 86.4 | 10.30 |
| 500 | 615 ms | 61 ms | `large_kmeans_hierarchical_2opt` | 91.5 | 6.38 |
| 1,000 | 1,274 ms | 200 ms | `large_kmeans_hierarchical_2opt` | 93.7 | 4.80 |
