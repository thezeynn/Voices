use axum::routing::{delete, get, patch, post};
use axum::Router;

use crate::channels::handlers;
use crate::AppState;

pub fn router() -> Router<AppState> {
    Router::new()
        .route(
            "/{channel_id}",
            patch(handlers::update_channel).delete(handlers::delete_channel),
        )
        .route(
            "/{channel_id}/messages",
            get(handlers::list_messages).post(handlers::send_message),
        )
        .route("/{channel_id}/read", post(handlers::mark_read))
        .route("/{channel_id}/mute", patch(handlers::toggle_mute))
}
