use std::path::Path;

use sqlx::PgPool;
use uuid::Uuid;
use voices_shared::{
    ChangeEmailRequest, ChangePasswordRequest, ChangeUsernameRequest, UpdateProfileRequest,
    UserSearchResult, UserSettingsDto, UserSummary,
};

use crate::auth::services::{
    hash_password, validate_password_strength, validate_username, verify_password,
};
use crate::error::{AppError, AppResult};
use crate::users::repositories;
use crate::AppState;

pub async fn update_profile(
    db: &PgPool,
    user_id: Uuid,
    req: UpdateProfileRequest,
) -> AppResult<UserSummary> {
    let trimmed_dn = req.display_name.as_deref().map(str::trim);
    if let Some(dn) = trimmed_dn {
        if dn.chars().count() > 24 {
            return Err(AppError::BadRequest(
                "Görünen ad en fazla 24 karakter olabilir".into(),
            ));
        }
    }
    repositories::update_profile(
        db,
        user_id,
        trimmed_dn,
        req.bio.as_deref().map(str::trim),
    )
    .await?;
    repositories::get_user_summary(db, user_id, true).await
}

pub async fn change_username(
    db: &PgPool,
    user_id: Uuid,
    req: ChangeUsernameRequest,
) -> AppResult<UserSummary> {
    let username = req.username.trim();
    validate_username(username)?;
    verify_current_password(db, user_id, &req.current_password).await?;

    if repositories::username_taken(db, username, user_id).await? {
        return Err(AppError::Conflict("Username is already taken".into()));
    }

    sqlx::query("UPDATE users SET username = $2, updated_at = NOW() WHERE id = $1")
        .bind(user_id)
        .bind(username)
        .execute(db)
        .await?;

    repositories::get_user_summary(db, user_id, true).await
}

pub async fn change_email(
    db: &PgPool,
    user_id: Uuid,
    req: ChangeEmailRequest,
) -> AppResult<UserSummary> {
    let email = req.email.trim().to_lowercase();
    verify_current_password(db, user_id, &req.current_password).await?;

    if repositories::email_taken(db, &email, user_id).await? {
        return Err(AppError::Conflict("Email is already registered".into()));
    }

    sqlx::query("UPDATE users SET email = $2, updated_at = NOW() WHERE id = $1")
        .bind(user_id)
        .bind(&email)
        .execute(db)
        .await?;

    repositories::get_user_summary(db, user_id, true).await
}

pub async fn change_password(
    db: &PgPool,
    user_id: Uuid,
    req: ChangePasswordRequest,
) -> AppResult<()> {
    verify_current_password(db, user_id, &req.current_password).await?;
    validate_password_strength(&req.new_password)?;
    if req.new_password != req.new_password_confirm {
        return Err(AppError::BadRequest("Passwords do not match".into()));
    }

    let new_hash = hash_password(&req.new_password)?;
    sqlx::query("UPDATE users SET password_hash = $2, updated_at = NOW() WHERE id = $1")
        .bind(user_id)
        .bind(new_hash)
        .execute(db)
        .await?;
    Ok(())
}

pub async fn save_avatar(
    state: &AppState,
    user_id: Uuid,
    file_name: &str,
    bytes: &[u8],
) -> AppResult<UserSummary> {
    let ext = Path::new(file_name)
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_lowercase())
        .unwrap_or_else(|| "png".into());

    if !matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "webp" | "gif") {
        return Err(AppError::BadRequest(
            "Avatar must be PNG, JPG, JPEG, WEBP, or GIF".into(),
        ));
    }

    let mime_type = match ext.as_str() {
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "gif" => "image/gif",
        _ => "image/png",
    };

    let key = format!("{}_{}.{}", user_id, Uuid::new_v4(), ext);

    // Store avatar persistently in PostgreSQL so it survives ephemeral container restarts
    sqlx::query("DELETE FROM user_avatars WHERE user_id = $1")
        .bind(user_id)
        .execute(&state.db)
        .await?;
    sqlx::query(
        "INSERT INTO user_avatars (avatar_key, user_id, mime_type, data) VALUES ($1, $2, $3, $4)",
    )
    .bind(&key)
    .bind(user_id)
    .bind(mime_type)
    .bind(bytes)
    .execute(&state.db)
    .await?;

    // Best-effort local disk write as well
    let avatars_dir = Path::new(&state.config.local_storage_path).join("avatars");
    if tokio::fs::create_dir_all(&avatars_dir).await.is_ok() {
        let _ = tokio::fs::write(avatars_dir.join(&key), bytes).await;
    }

    let avatar_url = format!("/api/v1/files/avatars/{key}");
    sqlx::query("UPDATE user_profiles SET avatar_url = $2, updated_at = NOW() WHERE user_id = $1")
        .bind(user_id)
        .bind(&avatar_url)
        .execute(&state.db)
        .await?;

    repositories::get_user_summary(&state.db, user_id, true).await
}

pub async fn delete_account(
    db: &PgPool,
    user_id: Uuid,
    current_password: &str,
) -> AppResult<()> {
    verify_current_password(db, user_id, current_password).await?;
    sqlx::query("DELETE FROM users WHERE id = $1")
        .bind(user_id)
        .execute(db)
        .await?;
    Ok(())
}

pub async fn update_settings(
    db: &PgPool,
    user_id: Uuid,
    req: UserSettingsDto,
) -> AppResult<UserSettingsDto> {
    if !matches!(req.theme.as_str(), "dark" | "light") {
        return Err(AppError::BadRequest("Theme must be 'dark' or 'light'".into()));
    }
    if !matches!(req.allow_friend_requests_from.as_str(), "everyone" | "none") {
        return Err(AppError::BadRequest(
            "allow_friend_requests_from must be 'everyone' or 'none'".into(),
        ));
    }

    repositories::update_user_settings(db, user_id, &req).await?;
    repositories::get_user_settings(db, user_id).await
}

pub async fn search_users(
    db: &PgPool,
    requester_id: Uuid,
    query: &str,
    limit: i64,
) -> AppResult<Vec<UserSearchResult>> {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return Ok(Vec::new());
    }
    let clamped_limit = limit.clamp(1, 50);
    repositories::search_users(db, requester_id, trimmed, clamped_limit).await
}

async fn verify_current_password(db: &PgPool, user_id: Uuid, password: &str) -> AppResult<()> {
    let hash: String = sqlx::query_scalar("SELECT password_hash FROM users WHERE id = $1")
        .bind(user_id)
        .fetch_optional(db)
        .await?
        .ok_or_else(|| AppError::NotFound("User not found".into()))?;

    if !verify_password(password, &hash) {
        return Err(AppError::Unauthorized("Current password is incorrect".into()));
    }
    Ok(())
}
