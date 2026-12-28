use axum::routing::{get, patch, post};
use axum::Router;

use crate::voice::handlers;
use crate::AppState;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/channels/{channel_id}/join", post(handlers::join_voice))
        .route("/channels/{channel_id}/leave", post(handlers::leave_voice))
        .route("/channels/{channel_id}/state", patch(handlers::update_state))
        .route(
            "/channels/{channel_id}/participants",
            get(handlers::list_participants),
        )
}
