use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::Json;
use uuid::Uuid;
use voices_shared::{FriendListResponse, FriendRequestDto, SendFriendRequestDto};

use crate::error::AppResult;
use crate::friends::services;
use crate::middleware::AuthUser;
use crate::AppState;

pub async fn list_friends(
    State(state): State<AppState>,
    auth: AuthUser,
) -> AppResult<Json<FriendListResponse>> {
    let res = services::get_friend_list(&state.db, auth.user_id).await?;
    Ok(Json(res))
}

pub async fn send_request(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(req): Json<SendFriendRequestDto>,
) -> AppResult<(StatusCode, Json<FriendRequestDto>)> {
    let res = services::send_friend_request(&state, auth.user_id, req).await?;
    Ok((StatusCode::CREATED, Json(res)))
}

pub async fn accept_request(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(request_id): Path<Uuid>,
) -> AppResult<StatusCode> {
    services::accept_friend_request(&state, auth.user_id, request_id).await?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn reject_request(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(request_id): Path<Uuid>,
) -> AppResult<StatusCode> {
    services::reject_friend_request(&state.db, auth.user_id, request_id).await?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn cancel_request(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(request_id): Path<Uuid>,
) -> AppResult<StatusCode> {
    services::cancel_friend_request(&state.db, auth.user_id, request_id).await?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn remove_friend(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(user_id): Path<Uuid>,
) -> AppResult<StatusCode> {
    services::remove_friend(&state.db, auth.user_id, user_id).await?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn block_user(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(user_id): Path<Uuid>,
) -> AppResult<StatusCode> {
    services::block_user(&state.db, auth.user_id, user_id).await?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn unblock_user(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(user_id): Path<Uuid>,
) -> AppResult<StatusCode> {
    services::unblock_user(&state.db, auth.user_id, user_id).await?;
    Ok(StatusCode::NO_CONTENT)
}
