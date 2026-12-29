use std::net::SocketAddr;
use std::sync::Arc;

use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};
use voices_backend::configuration::AppConfig;
use voices_backend::database;
use voices_backend::websocket::WsHub;
use voices_backend::{build_router, AppState};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    dotenvy::dotenv().ok();

    tracing_subscriber::registry()
        .with(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "info,voices_backend=debug,sqlx=warn".into()),
        )
        .with(tracing_subscriber::fmt::layer())
        .init();

    let config = AppConfig::from_env()?;
    config.validate_for_env()?;
    tokio::fs::create_dir_all(&config.local_storage_path).await?;

    let pool = database::connect_and_migrate(&config.database_url).await?;
    // Close any orphaned voice sessions left over from a previous server run
    let _ = sqlx::query("UPDATE voice_sessions SET left_at = NOW() WHERE left_at IS NULL")
        .execute(&pool)
        .await;
    let ws_hub = Arc::new(WsHub::new());

    let state = AppState::new(config.clone(), pool, ws_hub);
    voices_backend::spawn_cleanup_task(state.clone());
    let app = build_router(state);

    let addr: SocketAddr = format!("{}:{}", config.app_host, config.app_port).parse()?;
    tracing::info!("Voices backend listening on http://{}", addr);

    let listener = tokio::net::TcpListener::bind(addr).await?;
    axum::serve(
        listener,
        app.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .await?;

    Ok(())
}
