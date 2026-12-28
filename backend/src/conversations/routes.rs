use axum::routing::{get, patch, post};
use axum::Router;

use crate::conversations::handlers;
use crate::AppState;

pub fn router() -> Router<AppState> {
    Router::new()
        .route(
            "/",
            get(handlers::list_conversations).post(handlers::create_or_get_conversation),
        )
        .route(
            "/{conversation_id}/messages",
            get(handlers::list_messages).post(handlers::send_message),
        )
        .route("/{conversation_id}/read", post(handlers::mark_read))
        .route("/{conversation_id}/mute", patch(handlers::toggle_mute))
}
