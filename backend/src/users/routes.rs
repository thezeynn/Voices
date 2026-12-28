use axum::routing::{get, patch, post};
use axum::Router;

use crate::users::handlers;
use crate::AppState;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/me", get(handlers::get_me).delete(handlers::delete_account))
        .route("/me/profile", patch(handlers::update_profile))
        .route("/me/username", patch(handlers::change_username))
        .route("/me/email", patch(handlers::change_email))
        .route("/me/password", patch(handlers::change_password))
        .route("/me/avatar", post(handlers::upload_avatar))
        .route(
            "/me/settings",
            get(handlers::get_settings).patch(handlers::update_settings),
        )
        .route("/search", get(handlers::search_users))
        .route("/{user_id}", get(handlers::get_user_by_id))
}
