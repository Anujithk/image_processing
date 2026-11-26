-- PostgreSQL schema for AI Photo Shuffle

CREATE TABLE IF NOT EXISTS collections (
    id UUID PRIMARY KEY,
    name TEXT NOT NULL,
    description TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE IF NOT EXISTS images (
    id UUID PRIMARY KEY,
    original_filename TEXT NOT NULL,
    mime_type TEXT NOT NULL,
    storage_path TEXT NOT NULL,
    thumbnail_path TEXT NOT NULL,
    file_hash TEXT NOT NULL UNIQUE,
    width INTEGER NOT NULL,
    height INTEGER NOT NULL,
    aspect_ratio DOUBLE PRECISION NOT NULL,
    file_size BIGINT NOT NULL,
    collection_id UUID REFERENCES collections(id) ON DELETE SET NULL,
    uploaded_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_images_file_hash ON images (file_hash);
CREATE INDEX IF NOT EXISTS idx_images_collection_id ON images (collection_id);
CREATE INDEX IF NOT EXISTS idx_images_uploaded_at ON images (uploaded_at DESC);

CREATE TABLE IF NOT EXISTS image_color_profiles (
    id UUID PRIMARY KEY,
    image_id UUID NOT NULL UNIQUE REFERENCES images(id) ON DELETE CASCADE,
    dominant_colors JSONB NOT NULL,
    secondary_colors JSONB NOT NULL,
    average_color TEXT NOT NULL,
    average_rgb JSONB NOT NULL,
    average_hsv JSONB NOT NULL,
    average_hsl JSONB NOT NULL,
    average_lab JSONB NOT NULL,
    brightness DOUBLE PRECISION NOT NULL,
    saturation DOUBLE PRECISION NOT NULL,
    hue DOUBLE PRECISION NOT NULL,
    color_category TEXT NOT NULL,
    color_temperature TEXT NOT NULL,
    characteristics JSONB NOT NULL,
    hue_distribution JSONB NOT NULL,
    color_histogram JSONB NOT NULL,
    proportions JSONB NOT NULL,
    embedding JSONB NOT NULL,
    visual_hints JSONB NOT NULL,
    aspect_ratio DOUBLE PRECISION NOT NULL,
    analyzed_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_profiles_category ON image_color_profiles (color_category);
CREATE INDEX IF NOT EXISTS idx_profiles_temperature ON image_color_profiles (color_temperature);
CREATE INDEX IF NOT EXISTS idx_profiles_brightness ON image_color_profiles (brightness);
CREATE INDEX IF NOT EXISTS idx_profiles_saturation ON image_color_profiles (saturation);

CREATE TABLE IF NOT EXISTS shuffle_sessions (
    id UUID PRIMARY KEY,
    collection_id UUID REFERENCES collections(id) ON DELETE SET NULL,
    shuffle_mode TEXT NOT NULL,
    prompt TEXT,
    configuration JSONB NOT NULL,
    optimization_score DOUBLE PRECISION NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_shuffle_sessions_created ON shuffle_sessions (created_at DESC);

CREATE TABLE IF NOT EXISTS shuffle_results (
    id UUID PRIMARY KEY,
    session_id UUID NOT NULL REFERENCES shuffle_sessions(id) ON DELETE CASCADE,
    image_order JSONB NOT NULL,
    result_metadata JSONB NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_shuffle_results_session ON shuffle_results (session_id);

CREATE TABLE IF NOT EXISTS saved_presets (
    id UUID PRIMARY KEY,
    name TEXT NOT NULL,
    description TEXT,
    configuration JSONB NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
