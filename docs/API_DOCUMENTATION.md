# REST API Documentation

Base URL (local development): `http://127.0.0.1:8088`

All JSON endpoints accept and return `application/json` unless otherwise noted (multipart uploads and binary image/CSV downloads).

---

## Global Conventions

### Error Envelope

Errors return a structured JSON payload via `AppError`:

```json
{
  "error": {
    "code": "VALIDATION_ERROR",
    "message": "Validation error: No analyzed images available to arrange; upload photos first"
  }
}
```

| HTTP Status | `error.code` | Cause |
|---|---|---|
| `400` | `BAD_REQUEST` | Malformed multipart body, empty upload, unsafe path |
| `404` | `NOT_FOUND` | Unknown image, job, session, or preset UUID |
| `413` | `PAYLOAD_TOO_LARGE` | Batch exceeds `MAX_UPLOAD_FILES` or body limit |
| `415` | `UNSUPPORTED_MEDIA_TYPE` | File header does not match JPEG/PNG/WEBP/GIF/BMP/TIFF |
| `422` | `VALIDATION_ERROR` / `IMAGE_PROCESSING_ERROR` | Corrupted image bytes, invalid JSON schema, invalid dimensions |
| `429` | `RATE_LIMITED` | Exceeded `RATE_LIMIT_REQUESTS_PER_MINUTE` |
| `502` | `AI_PROVIDER_ERROR` | External LLM request failed (handled internally by fallback in `/api/ai/*`) |

### Rate Limiting & Body Size

- **Rate limit**: Per-client IP (via `x-forwarded-for` fallback `"local"`) 60-second window configured by `RATE_LIMIT_REQUESTS_PER_MINUTE` (default `300`).
- **Max upload body**: `max(MAX_FILE_SIZE_MB * 25, 64 MB)`.

---

## 1. Health

### `GET /api/health`

Returns service readiness, active storage/database adapters, and total image count.

**Response `200 OK`**
```json
{
  "status": "ok",
  "service": "ai-photo-shuffle-backend",
  "version": "0.1.0",
  "storage_backend": "local",
  "database_backend": "local_file",
  "llm_configured": false,
  "total_images": 12
}
```

---

## 2. Image Management & Analysis

### `POST /api/images/upload`

Upload one or more photographs via `multipart/form-data`. Files are validated by magic bytes, hashed with SHA-256 for duplicate detection, converted into JPEG thumbnails, and analyzed.

**Query Parameters**
- `collection_id` (optional `UUID`): Associate uploaded images with a collection.
- `auto_analyze` (optional `bool`, default `true`): When `true`, analyzes each valid upload immediately; when `false`, queues an asynchronous `AnalysisJob` and returns `analysis_job_id`.

**Multipart Fields**
- Field name must be `files`, `file`, or `images`.

**Response `201 Created`**
```json
{
  "uploaded": [
    {
      "id": "550e8400-e29b-41d4-a716-446655440000",
      "original_filename": "ocean.jpg",
      "mime_type": "image/jpeg",
      "storage_path": "originals/550e8400-e29b-41d4-a716-446655440000.jpg",
      "thumbnail_path": "thumbnails/550e8400-e29b-41d4-a716-446655440000.jpg",
      "file_hash": "9f86d081...",
      "width": 1920,
      "height": 1280,
      "aspect_ratio": 1.5,
      "file_size": 421590,
      "collection_id": null,
      "uploaded_at": "2026-11-26T09:15:00Z",
      "color_profile": { "...": "..." },
      "thumbnail_url": "/api/images/550e8400-e29b-41d4-a716-446655440000/thumbnail",
      "file_url": "/api/images/550e8400-e29b-41d4-a716-446655440000/file"
    }
  ],
  "duplicates": [
    {
      "filename": "ocean_copy.jpg",
      "existing_image_id": "550e8400-e29b-41d4-a716-446655440000",
      "file_hash": "9f86d081..."
    }
  ],
  "failures": [
    {
      "filename": "corrupt.png",
      "reason": "Unsupported media type: ..."
    }
  ],
  "analysis_job_id": null,
  "total_images": 1
}
```

### `GET /api/images`

List uploaded images with optional filtering and pagination.

**Query Parameters**
- `collection_id` (`UUID`)
- `category` (`red | orange | yellow | green | cyan | blue | purple | pink | brown | black | white | grey`)
- `temperature` (`warm | cool | neutral`)
- `q` (`string`): Case-insensitive filename substring filter
- `offset` (`usize`, default `0`)
- `limit` (`usize`, default `500`, max `2000`)

**Response `200 OK`**
```json
{
  "total": 1,
  "offset": 0,
  "limit": 500,
  "images": [ "..." ]
}
```

### `GET /api/images/{id}`

Returns a single `ImageWithProfile` object (`200 OK` or `404 Not Found`).

### `GET /api/images/{id}/thumbnail`

Streams the JPEG thumbnail (`Content-Type: image/jpeg`, `Cache-Control: public, max-age=86400`).

### `GET /api/images/{id}/file`

Streams the original uploaded file with its detected `mime_type`.

### `DELETE /api/images/{id}`

Deletes the image record, cached color profile, original file, and thumbnail.

**Response `200 OK`**: `{"deleted": "<uuid>"}`

### `POST /api/images/batch-delete`

**Request Body**
```json
{
  "image_ids": ["550e8400-e29b-41d4-a716-446655440000"]
}
```

**Response `200 OK`**: `{"deleted_count": 1, "deleted_ids": ["..."]}`

### `POST /api/images/analyze`

Queues an asynchronous background analysis job. Already-analyzed images are skipped from cache unless `force: true`.

**Request Body (optional)**
```json
{
  "image_ids": ["550e8400-e29b-41d4-a716-446655440000"],
  "force": false
}
```

**Response `202 Accepted`**
```json
{
  "id": "b1a7e2c0-...",
  "status": "queued",
  "total": 100,
  "processed": 0,
  "skipped_cached": 0,
  "failed": 0,
  "message": "Queued for color analysis",
  "created_at": "2026-11-26T09:20:00Z",
  "updated_at": "2026-11-26T09:20:00Z"
}
```

### `GET /api/jobs/{id}`

Polls progress of an `AnalysisJob` (`status`: `queued | running | completed | cancelled | failed`).

### `POST /api/jobs/{id}/cancel`

Signals cancellation for an active analysis job.

---

## 3. Colour Analytics

### `GET /api/colors/palette`

Aggregates global collection colour statistics across all analyzed photographs.

**Response `200 OK`**
```json
{
  "total_analyzed": 24,
  "palette_colors": [
    {
      "hex": "#1976D2",
      "rgb": { "r": 25, "g": 118, "b": 210 },
      "lab": { "l": 49.4, "a": 4.2, "b": -56.1 },
      "hsv": { "h": 210.0, "s": 0.88, "v": 0.82 },
      "percentage": 31.4,
      "category": "blue"
    }
  ],
  "category_counts": [
    { "category": "blue", "count": 9, "percentage": 37.5 }
  ],
  "temperature_counts": { "warm": 7, "cool": 13, "neutral": 4 },
  "brightness_histogram": [1, 2, 3, 4, 5, 4, 2, 2, 1, 0],
  "saturation_histogram": [2, 3, 4, 5, 4, 3, 2, 1, 0, 0]
}
```

---

## 4. Intelligent Photo Shuffle & AI Endpoints

### `ShuffleConfiguration` Schema

Used across `/api/shuffle`, `/api/shuffle/ai`, `/api/ai/interpret`, and `/api/presets`:

```json
{
  "shuffle_mode": "gradient",
  "color_sequence": ["dark_blue", "blue", "cyan", "green"],
  "start_color": "dark_blue",
  "end_color": "green",
  "mood": "calm",
  "brightness": {
    "minimum": 0.1,
    "maximum": 0.85,
    "direction": "dark_to_light"
  },
  "saturation": "medium",
  "saturation_min": null,
  "saturation_max": null,
  "transition": "smooth",
  "exclude_colors": ["bright_red"],
  "include_colors": [],
  "optimization": "balanced",
  "warm_first": true,
  "weights": {
    "dominant_color": 0.38,
    "histogram": 0.22,
    "brightness": 0.12,
    "saturation": 0.10,
    "hue": 0.10,
    "embedding": 0.08
  },
  "num_arrangements": 2,
  "seed": null
}
```

Enum values:
- `shuffle_mode`: `similar | gradient | complementary | monochromatic | warm_cool | brightness | mood | randomized_intelligent`
- `mood`: `calm | cinematic | minimalist | vintage | vibrant | pastel | dark_aesthetic | natural | luxury | warm_aesthetic | cool_aesthetic`
- `brightness.direction`: `dark_to_light | light_to_dark | low_to_high_saturation | high_to_low_saturation`
- `saturation`: `low | medium | high | any`
- `transition`: `smooth | dynamic | clustered`
- `optimization`: `fast | balanced | thorough`

### `POST /api/shuffle`

Executes the Rust arrangement optimizer and persists a `ShuffleSession` with `1..=6` result variants.

**Request Body**
```json
{
  "collection_id": null,
  "image_ids": null,
  "configuration": { "shuffle_mode": "gradient" },
  "name": "Blue to Cyan Flow"
}
```

**Response `201 Created`**
```json
{
  "session": {
    "id": "...",
    "collection_id": null,
    "shuffle_mode": "gradient",
    "prompt": null,
    "configuration": { "..." : "..." },
    "optimization_score": 91.2,
    "created_at": "2026-11-26T09:30:00Z"
  },
  "results": [
    {
      "id": "...",
      "session_id": "...",
      "image_order": ["uuid-1", "uuid-2", "uuid-3"],
      "result_metadata": {
        "variant_index": 0,
        "optimization_score": 91.2,
        "average_delta_e": 7.45,
        "smoothness_score": 89.8,
        "constraint_satisfaction": 100.0,
        "strategy_used": "nn_full_2opt_simulated_annealing",
        "duration_ms": 14,
        "filtered_out_count": 0,
        "transitions": [
          {
            "from_image_id": "uuid-1",
            "to_image_id": "uuid-2",
            "delta_e2000": 6.12,
            "brightness_delta": 0.045,
            "similarity": 0.872
          }
        ],
        "color_ribbon": ["#122A69", "#1976D2", "#1EC3CD"]
      },
      "created_at": "2026-11-26T09:30:00Z"
    }
  ]
}
```

### `GET /api/shuffle`

Lists saved shuffle sessions (newest first).

### `GET /api/shuffle/{id}`

Retrieves a specific `ShuffleSession` and all associated `ShuffleResult` variants.

### `POST /api/ai/interpret`

Translates a natural-language prompt into a validated `ShuffleConfiguration` without running the shuffle yet (used by the AI Prompt Workspace preview editor).

**Request Body**
```json
{
  "prompt": "Create a calm aesthetic photo arrangement using pastel colours."
}
```

**Response `200 OK`**
```json
{
  "prompt": "Create a calm aesthetic photo arrangement using pastel colours.",
  "configuration": { "..." : "..." },
  "provider_used": "rule_based_nlp",
  "used_fallback": true,
  "explanation": "Applied mood preset matching visual tone",
  "warnings": []
}
```

### `POST /api/shuffle/ai`

Interprets a prompt (or applies `override_configuration` if supplied) and executes the Rust shuffle engine.

**Request Body**
```json
{
  "prompt": "Arrange all photos from dark blue to light blue.",
  "collection_id": null,
  "image_ids": null,
  "override_configuration": null
}
```

**Response `201 Created`**: `{ "interpretation": { ... }, "shuffle": { "session": ..., "results": [...] } }`

### `POST /api/shuffle/regenerate`

Generates `count` (`1..=5`) additional arrangement variants for an existing session with fresh random seeds.

**Request Body**: `{ "session_id": "<uuid>", "count": 2 }`

### `POST /api/shuffle/optimize`

Runs the shuffle optimizer on an explicit `image_order` subset with a given `configuration`.

**Request Body**: `{ "image_order": ["<uuid>", ...], "configuration": { ... } }`

### `POST /api/shuffle/manual`

Evaluates a manually reordered `image_order` (computing actual CIEDE2000 transitions, optimization score, and colour ribbon) and appends/saves it.

**Request Body**: `{ "session_id": "<optional-uuid>", "image_order": ["<uuid>", ...], "configuration": { ... } }`

### `GET /api/shuffle/{id}/export`

Exports the latest arrangement of session `{id}`.
- `?format=json` (default): Formatted JSON manifest including photo positions, filenames, dimensions, average colour, category, brightness, and saturation.
- `?format=csv`: Downloadable CSV (`shuffle-export.csv`).

---

## 5. Presets & Collections

| Method | Path | Body | Description |
|---|---|---|---|
| `GET` | `/api/presets` | — | List saved `ShuffleConfiguration` presets |
| `POST` | `/api/presets` | `{ "name": "...", "description": "...", "configuration": {...} }` | Save a reusable preset |
| `DELETE` | `/api/presets/{id}` | — | Delete a preset |
| `GET` | `/api/collections` | — | List collections |
| `POST` | `/api/collections` | `{ "name": "...", "description": "..." }` | Create a collection |
