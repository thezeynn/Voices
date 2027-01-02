pub mod auth;
pub mod channels;
pub mod configuration;
pub mod conversations;
pub mod database;
pub mod error;
pub mod files;
pub mod friends;
pub mod groups;
pub mod messages;
pub mod middleware;
pub mod notifications;
pub mod presence;
pub mod screenshare;
pub mod users;
pub mod voice;
pub mod websocket;

use std::sync::Arc;
use std::time::{Duration, Instant};

use axum::extract::State;
use axum::http::{HeaderValue, Method, StatusCode};
use axum::routing::get;
use axum::Router;
use dashmap::DashMap;
use sqlx::PgPool;
use tower_http::cors::{AllowOrigin, Any, CorsLayer};
use tower_http::limit::RequestBodyLimitLayer;
use tower_http::trace::TraceLayer;
use uuid::Uuid;

use crate::configuration::AppConfig;
use crate::websocket::WsHub;

#[derive(Clone)]
pub struct AppState {
    pub config: AppConfig,
    pub db: PgPool,
    pub ws_hub: Arc<WsHub>,
    pub rate_limits: Arc<DashMap<String, Vec<Instant>>>,
    /// Short-lived cache of valid (session_id -> (user_id, verified_at)) to avoid remote DB round-trip per request
    pub session_cache: Arc<DashMap<Uuid, (Uuid, Instant)>>,
    pub oauth_states: Arc<DashMap<String, Option<voices_shared::AuthResponse>>>,
    pub dm_calls: Arc<DashMap<Uuid, Uuid>>,
    /// scope_id (channel_id or conversation_id) -> active screen sharers (user_id, mode)
    pub screen_sharers: Arc<DashMap<Uuid, Vec<(Uuid, String)>>>,
    /// Active screen-share viewers keyed by `(scope_id, sharer_user_id) -> Vec<viewer_user_id>`.
    pub screen_viewers: Arc<DashMap<(Uuid, Uuid), Vec<Uuid>>>,
}

impl AppState {
    pub fn new(config: AppConfig, db: PgPool, ws_hub: Arc<WsHub>) -> Self {
        Self {
            config,
            db,
            ws_hub,
            rate_limits: Arc::new(DashMap::new()),
            session_cache: Arc::new(DashMap::new()),
            oauth_states: Arc::new(DashMap::new()),
            dm_calls: Arc::new(DashMap::new()),
            screen_sharers: Arc::new(DashMap::new()),
            screen_viewers: Arc::new(DashMap::new()),
        }
    }
}

/// Removes expired rate-limit timestamps and stale session cache entries.
pub fn prune_stale_state(state: &AppState) {
    let now = Instant::now();
    let rate_window = Duration::from_secs(600);
    state.rate_limits.retain(|_, timestamps| {
        timestamps.retain(|t| now.duration_since(*t) < rate_window);
        !timestamps.is_empty()
    });

    let session_ttl = Duration::from_secs(60);
    state
        .session_cache
        .retain(|_, (_, verified_at)| now.duration_since(*verified_at) < session_ttl);
}

/// Spawns a periodic background task to prevent unbounded growth of in-memory maps.
pub fn spawn_cleanup_task(state: AppState) {
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(Duration::from_secs(300));
        loop {
            interval.tick().await;
            prune_stale_state(&state);
        }
    });
}

fn build_cors_layer(allowed_origins: &[String]) -> CorsLayer {
    let base = CorsLayer::new()
        .allow_methods([
            Method::GET,
            Method::POST,
            Method::PUT,
            Method::PATCH,
            Method::DELETE,
            Method::OPTIONS,
        ])
        .allow_headers(Any);

    if allowed_origins.is_empty() || allowed_origins.iter().any(|o| o == "*") {
        return base.allow_origin(Any);
    }

    let parsed: Vec<HeaderValue> = allowed_origins
        .iter()
        .filter_map(|origin| match HeaderValue::from_str(origin) {
            Ok(val) => Some(val),
            Err(err) => {
                tracing::warn!("Ignoring invalid CORS origin '{}': {}", origin, err);
                None
            }
        })
        .collect();

    if parsed.is_empty() {
        base.allow_origin(Any)
    } else {
        base.allow_origin(AllowOrigin::list(parsed))
    }
}

pub fn build_router(state: AppState) -> Router {
    let cors = build_cors_layer(&state.config.cors_allowed_origins);

    let api_routes = Router::new()
        .nest("/auth", auth::routes::router())
        .nest("/users", users::routes::router())
        .nest("/friends", friends::routes::router())
        .nest("/conversations", conversations::routes::router())
        .nest("/messages", messages::routes::router())
        .nest("/groups", groups::routes::router())
        .nest("/channels", channels::routes::router())
        .nest("/voice", voice::routes::router())
        .nest("/screenshare", screenshare::routes::router())
        .nest("/files", files::routes::router())
        .nest("/notifications", notifications::routes::router())
        .nest("/presence", presence::routes::router());

    Router::new()
        .route("/health", get(health_check))
        .route("/ws", get(websocket::ws_handler))
        .nest("/api/v1", api_routes)
        .layer(RequestBodyLimitLayer::new(
            state.config.max_upload_size_bytes + 1024 * 1024,
        ))
        .layer(TraceLayer::new_for_http())
        .layer(cors)
        .with_state(state)
}

async fn health_check(State(state): State<AppState>) -> (StatusCode, axum::Json<serde_json::Value>) {
    match sqlx::query_scalar::<_, i32>("SELECT 1")
        .fetch_one(&state.db)
        .await
    {
        Ok(_) => (
            StatusCode::OK,
            axum::Json(serde_json::json!({
                "status": "ok",
                "database": "ok",
                "service": "voices-backend",
                "version": env!("CARGO_PKG_VERSION"),
                "server_time": chrono::Utc::now()
            })),
        ),
        Err(err) => {
            tracing::error!("Health check database query failed: {:?}", err);
            (
                StatusCode::SERVICE_UNAVAILABLE,
                axum::Json(serde_json::json!({
                    "status": "error",
                    "database": "unavailable",
                    "service": "voices-backend",
                    "version": env!("CARGO_PKG_VERSION"),
                    "server_time": chrono::Utc::now()
                })),
            )
        }
    }
}
