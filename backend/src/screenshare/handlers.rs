use axum::extract::{Path, State};
use axum::Json;
use uuid::Uuid;
use voices_shared::{ScreenShareParticipantDto, ScreenShareTokenResponse};

use crate::error::AppResult;
use crate::middleware::AuthUser;
use crate::screenshare::services;
use crate::AppState;

pub async fn get_channel_token(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(channel_id): Path<Uuid>,
) -> AppResult<Json<ScreenShareTokenResponse>> {
    let res = services::issue_channel_screen_token(&state, auth.user_id, channel_id).await?;
    Ok(Json(res))
}

pub async fn list_channel_active(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(channel_id): Path<Uuid>,
) -> AppResult<Json<Vec<ScreenShareParticipantDto>>> {
    let list = services::list_channel_active_sharers(&state, auth.user_id, channel_id).await?;
    Ok(Json(list))
}

pub async fn get_dm_token(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(conversation_id): Path<Uuid>,
) -> AppResult<Json<ScreenShareTokenResponse>> {
    let res = services::issue_dm_screen_token(&state, auth.user_id, conversation_id).await?;
    Ok(Json(res))
}

pub async fn list_dm_active(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(conversation_id): Path<Uuid>,
) -> AppResult<Json<Vec<ScreenShareParticipantDto>>> {
    let list = services::list_dm_active_sharers(&state, auth.user_id, conversation_id).await?;
    Ok(Json(list))
}
