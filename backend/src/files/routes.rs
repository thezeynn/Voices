use axum::routing::{delete, get, post};
use axum::Router;

use crate::files::handlers;
use crate::AppState;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/upload", post(handlers::upload_file))
        .route("/{attachment_id}/download", get(handlers::download_file))
        .route("/{attachment_id}", delete(handlers::delete_file))
        .route("/avatars/{key}", get(handlers::serve_avatar))
}
