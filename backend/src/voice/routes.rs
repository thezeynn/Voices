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
        .route("/dm/{conversation_id}/join", post(handlers::join_dm_call))
        .route("/dm/{conversation_id}/leave", post(handlers::leave_dm_call))
        .route("/provider-failed", post(handlers::report_provider_failure))
}
