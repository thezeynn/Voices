use axum::routing::{get, patch, post};
use axum::Router;

use crate::groups::handlers;
use crate::AppState;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/", get(handlers::list_groups).post(handlers::create_group))
        .route("/details", get(handlers::list_group_details))
        .route("/invitations", get(handlers::list_invitations))
        .route(
            "/invitations/{invitation_id}/accept",
            post(handlers::accept_invitation),
        )
        .route(
            "/invitations/{invitation_id}/reject",
            post(handlers::reject_invitation),
        )
        .route(
            "/{group_id}",
            get(handlers::get_group)
                .patch(handlers::update_group)
                .delete(handlers::delete_group),
        )
        .route("/{group_id}/members", post(handlers::add_member))
        .route("/{group_id}/invitations", post(handlers::invite_member))
        .route(
            "/{group_id}/members/{user_id}",
            patch(handlers::update_member_role).delete(handlers::remove_member),
        )
        .route(
            "/{group_id}/transfer-ownership",
            post(handlers::transfer_ownership),
        )
        .route("/{group_id}/channels", post(handlers::create_channel))
}
