use axum::routing::{get, post};
use axum::Router;

use crate::screenshare::handlers;
use crate::AppState;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/channels/{channel_id}/token", post(handlers::get_channel_token))
        .route("/channels/{channel_id}/active", get(handlers::list_channel_active))
        .route("/dm/{conversation_id}/token", post(handlers::get_dm_token))
        .route("/dm/{conversation_id}/active", get(handlers::list_dm_active))
}
