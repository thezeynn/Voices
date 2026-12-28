use axum::routing::{patch, post};
use axum::Router;

use crate::messages::handlers;
use crate::AppState;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/{message_id}", patch(handlers::edit_message).delete(handlers::delete_message))
        .route("/{message_id}/reactions", post(handlers::toggle_reaction))
}
