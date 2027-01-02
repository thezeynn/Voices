use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::Json;
use uuid::Uuid;
use voices_shared::{
    JoinVoiceResponse, ReportVoiceProviderFailureRequest, ReportVoiceProviderFailureResponse,
    UpdateVoiceStateRequest, VoiceParticipantDto,
};

use crate::error::AppResult;
use crate::middleware::AuthUser;
use crate::voice::services;
use crate::AppState;

pub async fn join_voice(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(channel_id): Path<Uuid>,
) -> AppResult<Json<JoinVoiceResponse>> {
    let res = services::join_voice(&state, auth.user_id, channel_id).await?;
    Ok(Json(res))
}

pub async fn leave_voice(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(channel_id): Path<Uuid>,
) -> AppResult<StatusCode> {
    services::leave_voice(&state, auth.user_id, channel_id).await?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn update_state(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(channel_id): Path<Uuid>,
    Json(req): Json<UpdateVoiceStateRequest>,
) -> AppResult<StatusCode> {
    services::update_voice_state(&state, auth.user_id, channel_id, req).await?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn list_participants(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(channel_id): Path<Uuid>,
) -> AppResult<Json<Vec<VoiceParticipantDto>>> {
    let list = services::list_participants(&state.db, auth.user_id, channel_id).await?;
    Ok(Json(list))
}

pub async fn join_dm_call(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(conversation_id): Path<Uuid>,
) -> AppResult<Json<JoinVoiceResponse>> {
    let res = services::join_dm_call(&state, auth.user_id, conversation_id).await?;
    Ok(Json(res))
}

pub async fn leave_dm_call(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(conversation_id): Path<Uuid>,
) -> AppResult<StatusCode> {
    services::leave_dm_call(&state, auth.user_id, conversation_id).await?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn report_provider_failure(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(req): Json<ReportVoiceProviderFailureRequest>,
) -> AppResult<Json<ReportVoiceProviderFailureResponse>> {
    let res = services::report_provider_failure(&state, auth.user_id, req).await?;
    Ok(Json(res))
}
