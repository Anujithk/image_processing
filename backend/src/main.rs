use std::{net::SocketAddr, sync::Arc};

use ai_photo_shuffle_backend::{
    api::build_router,
    config::AppConfig,
    database::create_repository,
    services::AppState,
    storage::create_storage_backend,
};
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::registry()
        .with(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "info,ai_photo_shuffle_backend=debug,tower_http=info".into()),
        )
        .with(tracing_subscriber::fmt::layer())
        .init();

    let config = AppConfig::from_env();
    let addr: SocketAddr = format!("{}:{}", config.server_host, config.server_port).parse()?;

    let storage = create_storage_backend(&config).await?;
    let repo = create_repository(&config.database_url).await?;
    let state = Arc::new(AppState::new(config, repo, storage).await?);

    let app = build_router(state);
    let listener = tokio::net::TcpListener::bind(addr).await.map_err(|e| {
        anyhow::anyhow!(
            "Failed to bind {addr}: {e}. Another process may already be using this port or Windows reserved it — update SERVER_PORT in .env (and frontend/vite.config.ts)."
        )
    })?;
    tracing::info!(%addr, "AI Photo Shuffle backend listening");

    axum::serve(listener, app).await?;
    Ok(())
}
