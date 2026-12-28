use chrono::{DateTime, Utc};
use sqlx::{FromRow, PgPool};
use uuid::Uuid;

use crate::auth::services::SessionRow;
use crate::error::AppResult;

#[derive(Debug, FromRow)]
pub struct UserAuthRow {
    pub id: Uuid,
    pub username: String,
    pub password_hash: String,
    pub is_active: bool,
}

#[derive(Debug, FromRow)]
pub struct ActiveSessionRow {
    pub session_id: Uuid,
    pub user_id: Uuid,
    pub username: String,
}

#[derive(Debug, FromRow)]
struct SessionDbRow {
    id: Uuid,
    device_name: String,
    ip_address: Option<String>,
    created_at: DateTime<Utc>,
    last_used_at: DateTime<Utc>,
    expires_at: DateTime<Utc>,
}

pub async fn find_user_by_username_or_email(
    db: &PgPool,
    identifier: &str,
) -> AppResult<Option<UserAuthRow>> {
    let row = sqlx::query_as::<_, UserAuthRow>(
        r#"
        SELECT id, username, password_hash, is_active
        FROM users
        WHERE LOWER(username) = LOWER($1) OR LOWER(email) = LOWER($1)
        LIMIT 1
        "#,
    )
    .bind(identifier)
    .fetch_optional(db)
    .await?;
    Ok(row)
}

pub async fn create_user_tx(
    db: &PgPool,
    username: &str,
    email: &str,
    password_hash: &str,
    display_name: &str,
) -> AppResult<Uuid> {
    let mut tx = db.begin().await?;
    let user_id: Uuid = sqlx::query_scalar(
        "INSERT INTO users (username, email, password_hash) VALUES ($1, $2, $3) RETURNING id",
    )
    .bind(username)
    .bind(email)
    .bind(password_hash)
    .fetch_one(&mut *tx)
    .await?;

    sqlx::query("INSERT INTO user_profiles (user_id, display_name) VALUES ($1, $2)")
        .bind(user_id)
        .bind(display_name)
        .execute(&mut *tx)
        .await?;

    sqlx::query("INSERT INTO user_presence (user_id, status) VALUES ($1, 'offline')")
        .bind(user_id)
        .execute(&mut *tx)
        .await?;

    sqlx::query("INSERT INTO user_settings (user_id) VALUES ($1)")
        .bind(user_id)
        .execute(&mut *tx)
        .await?;

    tx.commit().await?;
    Ok(user_id)
}

pub async fn insert_session(
    db: &PgPool,
    user_id: Uuid,
    refresh_hash: &str,
    device_name: &str,
    ip_address: Option<&str>,
    user_agent: Option<&str>,
    expires_at: DateTime<Utc>,
) -> AppResult<Uuid> {
    let id = sqlx::query_scalar(
        r#"
        INSERT INTO user_sessions (user_id, refresh_token_hash, device_name, ip_address, user_agent, expires_at)
        VALUES ($1, $2, $3, $4, $5, $6)
        RETURNING id
        "#,
    )
    .bind(user_id)
    .bind(refresh_hash)
    .bind(device_name)
    .bind(ip_address)
    .bind(user_agent)
    .bind(expires_at)
    .fetch_one(db)
    .await?;
    Ok(id)
}

pub async fn find_active_session_by_hash(
    db: &PgPool,
    token_hash: &str,
) -> AppResult<Option<ActiveSessionRow>> {
    let row = sqlx::query_as::<_, ActiveSessionRow>(
        r#"
        SELECT s.id AS session_id, s.user_id, u.username
        FROM user_sessions s
        JOIN users u ON u.id = s.user_id
        WHERE s.refresh_token_hash = $1
          AND s.revoked_at IS NULL
          AND s.expires_at > NOW()
          AND u.is_active = TRUE
        LIMIT 1
        "#,
    )
    .bind(token_hash)
    .fetch_optional(db)
    .await?;
    Ok(row)
}

pub async fn rotate_session_token(
    db: &PgPool,
    session_id: Uuid,
    new_hash: &str,
    new_expires_at: DateTime<Utc>,
) -> AppResult<()> {
    sqlx::query(
        "UPDATE user_sessions SET refresh_token_hash = $2, expires_at = $3, last_used_at = NOW() WHERE id = $1",
    )
    .bind(session_id)
    .bind(new_hash)
    .bind(new_expires_at)
    .execute(db)
    .await?;
    Ok(())
}

pub async fn revoke_session(db: &PgPool, user_id: Uuid, session_id: Uuid) -> AppResult<()> {
    sqlx::query("UPDATE user_sessions SET revoked_at = NOW() WHERE id = $1 AND user_id = $2")
        .bind(session_id)
        .bind(user_id)
        .execute(db)
        .await?;
    Ok(())
}

pub async fn list_user_sessions(db: &PgPool, user_id: Uuid) -> AppResult<Vec<SessionRow>> {
    let rows = sqlx::query_as::<_, SessionDbRow>(
        r#"
        SELECT id, device_name, ip_address, created_at, last_used_at, expires_at
        FROM user_sessions
        WHERE user_id = $1 AND revoked_at IS NULL AND expires_at > NOW()
        ORDER BY last_used_at DESC
        "#,
    )
    .bind(user_id)
    .fetch_all(db)
    .await?;

    Ok(rows
        .into_iter()
        .map(|r| SessionRow {
            id: r.id,
            device_name: r.device_name,
            ip_address: r.ip_address,
            created_at: r.created_at,
            last_used_at: r.last_used_at,
            expires_at: r.expires_at,
        })
        .collect())
}
