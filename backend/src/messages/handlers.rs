use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::Json;
use uuid::Uuid;
use validator::Validate;
use voices_shared::{EditMessageRequest, MessageDto, ToggleReactionRequest};

use crate::error::{AppError, AppResult};
use crate::messages::services;
use crate::middleware::AuthUser;
use crate::AppState;

pub async fn edit_message(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(message_id): Path<Uuid>,
    Json(req): Json<EditMessageRequest>,
) -> AppResult<Json<MessageDto>> {
    req.validate()
        .map_err(|e| AppError::BadRequest(e.to_string()))?;
    let dto = services::edit_message(&state, auth.user_id, message_id, &req.content).await?;
    Ok(Json(dto))
}

pub async fn delete_message(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(message_id): Path<Uuid>,
) -> AppResult<StatusCode> {
    services::delete_message(&state, auth.user_id, message_id).await?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn toggle_reaction(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(message_id): Path<Uuid>,
    Json(req): Json<ToggleReactionRequest>,
) -> AppResult<Json<MessageDto>> {
    let dto = services::toggle_reaction(&state, auth.user_id, message_id, &req.emoji).await?;
    Ok(Json(dto))
}
