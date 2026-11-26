# Run & Deployment Guide

This guide explains how to configure, run, test, benchmark, and build **AI Photo Shuffle** locally or with PostgreSQL / S3 / LLM providers.

---

## 1. Prerequisites

Verified toolchain used in this repository:
- **Rust & Cargo**: `rustc 1.100.0` / `cargo 1.100.0` (Edition 2024)
- **Node.js & npm**: `node v22.21.1` / `npm 11.7.0`
- **Optional external services** (neither is required to run locally):
  - **PostgreSQL** (`DATABASE_URL=postgres://...`) — falls back to embedded atomic JSON persistence (`local://../storage/db`) when omitted.
  - **OpenAI-compatible LLM API** (`LLM_API_KEY=...`) — falls back to the built-in deterministic NLP interpreter when unset or unreachable.

---

## 2. Environment Configuration

Copy the template environment file at the repository root:

```powershell
Copy-Item .env.example .env
```

Or on Unix shells:

```bash
cp .env.example .env
```

### Environment Variables Reference

| Variable | Default | Description |
|---|---|---|
| `SERVER_HOST` | `127.0.0.1` | Bind address for the Axum server |
| `SERVER_PORT` | `8088` | TCP port for the Axum server |
| `RUST_LOG` | `info,ai_photo_shuffle_backend=debug` | `tracing-subscriber` log filter |
| `CORS_ALLOWED_ORIGINS` | `http://localhost:5173,http://127.0.0.1:5173` | Comma-separated CORS origins (`*` for wildcard) |
| `STORAGE_BACKEND` | `local` | `local` or `s3` / `s3_compatible` |
| `STORAGE_DIR` | `../storage` (auto-detects `storage` from root) | Root directory for `originals/`, `thumbnails/`, `db/` |
| `S3_BUCKET` | *(empty)* | Bucket name when `STORAGE_BACKEND=s3` |
| `S3_REGION` | `us-east-1` | S3 region |
| `S3_ENDPOINT` | *(empty)* | Custom S3-compatible endpoint (e.g. MinIO / R2) |
| `DATABASE_URL` | `local://../storage/db` | `local://<path>` or `postgres://user:pass@host:5432/db` |
| `MAX_FILE_SIZE_MB` | `25` | Per-file upload limit in MB |
| `MAX_UPLOAD_FILES` | `200` | Max files per multipart upload request |
| `ANALYSIS_CONCURRENCY` | `4` | Max concurrent image decoding/analysis workers |
| `THUMBNAIL_MAX_DIM` | `480` | Max width/height (px) for JPEG thumbnails |
| `ANALYSIS_MAX_DIM` | `200` | Max width/height (px) for downsampled colour extraction |
| `RATE_LIMIT_REQUESTS_PER_MINUTE` | `300` | Per-IP 60-second sliding bucket limit |
| `LLM_PROVIDER` | `openai_compatible` | `openai_compatible` or `none` |
| `LLM_API_BASE_URL` | `https://api.openai.com/v1` | OpenAI-compatible chat completions base URL |
| `LLM_API_KEY` | *(empty)* | Secret key (kept strictly server-side; never sent to frontend) |
| `LLM_MODEL` | `gpt-4o-mini` | Model identifier sent to the LLM endpoint |
| `LLM_TIMEOUT_SECONDS` | `20` | HTTP timeout per LLM attempt |
| `LLM_MAX_RETRIES` | `2` | Retry count with exponential backoff on transient failures |

---

## 3. Running Locally (Development Mode)

### Step 1 — Start the Rust Backend

From the repository root:

```powershell
cargo run --manifest-path backend/Cargo.toml
```

Or inside `backend/`:

```powershell
cd backend
cargo run
```

The backend initializes storage directories (`storage/originals`, `storage/thumbnails`, `storage/db`), runs migrations if PostgreSQL is configured, and listens on `http://127.0.0.1:8088`.

> **Port conflict / `os error 10013` note**: If another service on your machine binds your chosen port (or Windows reserves it), update `SERVER_PORT` in `.env` and match the `/api` proxy target in `frontend/vite.config.ts` (or set `VITE_API_BASE_URL`).

Verify the backend is healthy:

```powershell
Invoke-RestMethod -Uri "http://127.0.0.1:8088/api/health"
```

### Step 2 — Install & Start the React Frontend

In a second terminal:

```powershell
cd frontend
npm install
npm run dev
```

Open **http://localhost:5173** in your browser. Vite proxies `/api/*` requests directly to the Rust backend.

---

## 4. Production Builds

### Backend Release Binary

```powershell
cargo build --release --bin ai_photo_shuffle_backend
```

Executable output:
- Windows: `target\release\ai_photo_shuffle_backend.exe`
- Linux/macOS: `target/release/ai_photo_shuffle_backend`

### Frontend Production Bundle

```powershell
cd frontend
npm run build
```

TypeScript (`tsc -b`) and Vite output the static production bundle to `frontend/dist/`.

---

## 5. Running Tests & Performance Benchmarks

### Unit & API Integration Tests

```powershell
cargo test
```

If dependencies are already cached locally and you want to force offline resolution:

```powershell
cargo test --offline
```

This runs the 7 tests in `backend/tests/integration_tests.rs`, covering:
- CIEDE2000 reference pair accuracy (`Sharma et al. 2005`)
- RGB / HSV / HSL / CIELAB round-trip conversions
- Colour categorization, temperature, and relationship matching
- Safe image decoding, dominant palette extraction, and corrupted-file rejection
- K-means, hierarchical clustering, and all shuffle modes
- LLM JSON extraction/validation and rule-based NLP fallback
- Full Axum multipart upload, deduplication, palette summary, AI shuffle, and CSV export

### 100 / 500 / 1,000 Image Benchmark

```powershell
cargo run --release --example benchmark
```

---

## 6. Using PostgreSQL (Optional Production Persistence)

1. Create a PostgreSQL database:
   ```sql
   CREATE DATABASE ai_photo_shuffle;
   ```
2. Set `DATABASE_URL` in `.env`:
   ```env
   DATABASE_URL=postgres://postgres:yourpassword@127.0.0.1:5432/ai_photo_shuffle
   ```
3. Start the backend (`cargo run --manifest-path backend/Cargo.toml`). `PostgresRepository::connect` automatically executes `backend/migrations/001_init.sql` to create all 6 tables (`collections`, `images`, `image_color_profiles`, `shuffle_sessions`, `shuffle_results`, `saved_presets`) and their indexes.
