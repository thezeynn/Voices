use axum::routing::{delete, get, post};
use axum::Router;

use crate::friends::handlers;
use crate::AppState;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/", get(handlers::list_friends))
        .route("/requests", post(handlers::send_request))
        .route("/requests/{request_id}/accept", post(handlers::accept_request))
        .route("/requests/{request_id}/reject", post(handlers::reject_request))
        .route("/requests/{request_id}/cancel", post(handlers::cancel_request))
        .route("/{user_id}", delete(handlers::remove_friend))
        .route(
            "/{user_id}/block",
            post(handlers::block_user).delete(handlers::unblock_user),
        )
}
