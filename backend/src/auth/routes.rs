use axum::routing::{delete, get, post};
use axum::Router;

use crate::auth::handlers;
use crate::AppState;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/register", post(handlers::register))
        .route("/login", post(handlers::login))
        .route("/refresh", post(handlers::refresh))
        .route("/logout", post(handlers::logout))
        .route("/username-available", get(handlers::username_available))
        .route("/sessions", get(handlers::list_sessions))
        .route("/sessions/{session_id}", delete(handlers::revoke_session))
        .route("/google/url", get(handlers::google_url))
        .route("/google/callback", get(handlers::google_callback))
        .route("/google/poll", get(handlers::google_poll))
}
