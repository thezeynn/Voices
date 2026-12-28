use std::time::Duration;

use axum::extract::{Multipart, Path, Query, State};
use axum::http::StatusCode;
use axum::Json;
use serde::Deserialize;
use uuid::Uuid;
use validator::Validate;
use voices_shared::{
    ChangeEmailRequest, ChangePasswordRequest, ChangeUsernameRequest, DeleteAccountRequest,
    UpdateProfileRequest, UserSearchResult, UserSettingsDto, UserSummary,
};

use crate::error::{AppError, AppResult};
use crate::middleware::{check_rate_limit, AuthUser};
use crate::users::{repositories, services};
use crate::AppState;

#[derive(Debug, Deserialize)]
pub struct SearchQuery {
    pub q: String,
    pub limit: Option<i64>,
}

pub async fn get_me(State(state): State<AppState>, auth: AuthUser) -> AppResult<Json<UserSummary>> {
    let user = repositories::get_user_summary(&state.db, auth.user_id, true).await?;
    Ok(Json(user))
}

pub async fn update_profile(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(req): Json<UpdateProfileRequest>,
) -> AppResult<Json<UserSummary>> {
    req.validate()
        .map_err(|e| AppError::BadRequest(e.to_string()))?;
    let user = services::update_profile(&state.db, auth.user_id, req).await?;
    Ok(Json(user))
}

pub async fn change_username(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(req): Json<ChangeUsernameRequest>,
) -> AppResult<Json<UserSummary>> {
    req.validate()
        .map_err(|e| AppError::BadRequest(e.to_string()))?;
    let user = services::change_username(&state.db, auth.user_id, req).await?;
    Ok(Json(user))
}

pub async fn change_email(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(req): Json<ChangeEmailRequest>,
) -> AppResult<Json<UserSummary>> {
    req.validate()
        .map_err(|e| AppError::BadRequest(e.to_string()))?;
    let user = services::change_email(&state.db, auth.user_id, req).await?;
    Ok(Json(user))
}

pub async fn change_password(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(req): Json<ChangePasswordRequest>,
) -> AppResult<StatusCode> {
    req.validate()
        .map_err(|e| AppError::BadRequest(e.to_string()))?;
    services::change_password(&state.db, auth.user_id, req).await?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn upload_avatar(
    State(state): State<AppState>,
    auth: AuthUser,
    mut multipart: Multipart,
) -> AppResult<Json<UserSummary>> {
    let mut file_bytes: Option<Vec<u8>> = None;
    let mut file_name = String::from("avatar.png");

    while let Some(field) = multipart
        .next_field()
        .await
        .map_err(|e| AppError::BadRequest(format!("Invalid multipart payload: {e}")))?
    {
        if field.name() == Some("file") || field.name() == Some("avatar") {
            if let Some(name) = field.file_name() {
                file_name = name.to_string();
            }
            let bytes = field
                .bytes()
                .await
                .map_err(|e| AppError::BadRequest(format!("Failed reading upload: {e}")))?;
            if bytes.len() > 5 * 1024 * 1024 {
                return Err(AppError::PayloadTooLarge(
                    "Avatar must be 5 MB or smaller".into(),
                ));
            }
            file_bytes = Some(bytes.to_vec());
            break;
        }
    }

    let bytes = file_bytes.ok_or_else(|| AppError::BadRequest("Missing avatar file".into()))?;
    let user = services::save_avatar(&state, auth.user_id, &file_name, &bytes).await?;
    Ok(Json(user))
}

pub async fn delete_account(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(req): Json<DeleteAccountRequest>,
) -> AppResult<StatusCode> {
    services::delete_account(&state.db, auth.user_id, &req.current_password).await?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn get_settings(
    State(state): State<AppState>,
    auth: AuthUser,
) -> AppResult<Json<UserSettingsDto>> {
    let settings = repositories::get_user_settings(&state.db, auth.user_id).await?;
    Ok(Json(settings))
}

pub async fn update_settings(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(req): Json<UserSettingsDto>,
) -> AppResult<Json<UserSettingsDto>> {
    let settings = services::update_settings(&state.db, auth.user_id, req).await?;
    Ok(Json(settings))
}

pub async fn search_users(
    State(state): State<AppState>,
    auth: AuthUser,
    Query(q): Query<SearchQuery>,
) -> AppResult<Json<Vec<UserSearchResult>>> {
    check_rate_limit(
        &state,
        &format!("search:{}", auth.user_id),
        30,
        Duration::from_secs(60),
    )?;
    let results = services::search_users(&state.db, auth.user_id, &q.q, q.limit.unwrap_or(20)).await?;
    Ok(Json(results))
}

pub async fn get_user_by_id(
    State(state): State<AppState>,
    _auth: AuthUser,
    Path(user_id): Path<Uuid>,
) -> AppResult<Json<UserSummary>> {
    let user = repositories::get_user_summary(&state.db, user_id, false).await?;
    Ok(Json(user))
}
