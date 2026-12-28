use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::Json;
use uuid::Uuid;
use voices_shared::NotificationDto;

use crate::error::AppResult;
use crate::middleware::AuthUser;
use crate::notifications::services;
use crate::AppState;

pub async fn list_notifications(
    State(state): State<AppState>,
    auth: AuthUser,
) -> AppResult<Json<Vec<NotificationDto>>> {
    let items = services::list_notifications(&state.db, auth.user_id).await?;
    Ok(Json(items))
}

pub async fn mark_read(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(notification_id): Path<Uuid>,
) -> AppResult<StatusCode> {
    services::mark_read(&state.db, auth.user_id, notification_id).await?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn mark_all_read(
    State(state): State<AppState>,
    auth: AuthUser,
) -> AppResult<StatusCode> {
    services::mark_all_read(&state.db, auth.user_id).await?;
    Ok(StatusCode::NO_CONTENT)
}
