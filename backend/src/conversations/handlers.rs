use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::Json;
use chrono::{DateTime, Utc};
use serde::Deserialize;
use uuid::Uuid;
use validator::Validate;
use voices_shared::{
    ConversationDto, CreateConversationRequest, MarkReadRequest, MessageDto, SendMessageRequest,
};

use crate::conversations::services;
use crate::error::{AppError, AppResult};
use crate::middleware::AuthUser;
use crate::AppState;

#[derive(Debug, Deserialize)]
pub struct PaginationQuery {
    pub before: Option<DateTime<Utc>>,
    pub limit: Option<i64>,
}

pub async fn list_conversations(
    State(state): State<AppState>,
    auth: AuthUser,
) -> AppResult<Json<Vec<ConversationDto>>> {
    let convs = services::list_conversations(&state.db, auth.user_id).await?;
    Ok(Json(convs))
}

pub async fn create_or_get_conversation(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(req): Json<CreateConversationRequest>,
) -> AppResult<Json<ConversationDto>> {
    let conv = services::create_or_get_dm(&state.db, auth.user_id, req.peer_user_id).await?;
    Ok(Json(conv))
}

pub async fn list_messages(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(conversation_id): Path<Uuid>,
    Query(q): Query<PaginationQuery>,
) -> AppResult<Json<Vec<MessageDto>>> {
    let msgs = services::list_messages(
        &state.db,
        auth.user_id,
        conversation_id,
        q.before,
        q.limit.unwrap_or(50),
    )
    .await?;
    Ok(Json(msgs))
}

pub async fn send_message(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(conversation_id): Path<Uuid>,
    Json(req): Json<SendMessageRequest>,
) -> AppResult<(StatusCode, Json<MessageDto>)> {
    req.validate()
        .map_err(|e| AppError::BadRequest(e.to_string()))?;
    let msg = services::send_message(&state, auth.user_id, conversation_id, req).await?;
    Ok((StatusCode::CREATED, Json(msg)))
}

pub async fn mark_read(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(conversation_id): Path<Uuid>,
    Json(req): Json<MarkReadRequest>,
) -> AppResult<StatusCode> {
    services::mark_read(&state, auth.user_id, conversation_id, req.message_id).await?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn toggle_mute(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(conversation_id): Path<Uuid>,
) -> AppResult<Json<serde_json::Value>> {
    let muted = services::toggle_mute(&state.db, auth.user_id, conversation_id).await?;
    Ok(Json(serde_json::json!({ "is_muted": muted })))
}
