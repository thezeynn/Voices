use chrono::{DateTime, Utc};
use sqlx::{FromRow, PgPool};
use uuid::Uuid;
use voices_shared::{NotificationDto, WsEvent};

use crate::error::AppResult;
use crate::AppState;

#[derive(Debug, FromRow)]
struct NotifRow {
    id: Uuid,
    kind: String,
    title: String,
    body: String,
    reference_id: Option<Uuid>,
    is_read: bool,
    created_at: DateTime<Utc>,
}

pub async fn create_and_push(
    state: &AppState,
    user_id: Uuid,
    kind: &str,
    title: &str,
    body: &str,
    reference_id: Option<Uuid>,
) -> AppResult<NotificationDto> {
    let row = sqlx::query_as::<_, NotifRow>(
        r#"
        INSERT INTO notifications (user_id, kind, title, body, reference_id)
        VALUES ($1, $2, $3, $4, $5)
        RETURNING id, kind, title, body, reference_id, is_read, created_at
        "#,
    )
    .bind(user_id)
    .bind(kind)
    .bind(title)
    .bind(body)
    .bind(reference_id)
    .fetch_one(&state.db)
    .await?;

    let dto = NotificationDto {
        id: row.id,
        kind: row.kind,
        title: row.title,
        body: row.body,
        reference_id: row.reference_id,
        is_read: row.is_read,
        created_at: row.created_at,
    };

    state
        .ws_hub
        .send_to_user(user_id, &WsEvent::NotificationCreated(dto.clone()));

    Ok(dto)
}

pub async fn list_notifications(db: &PgPool, user_id: Uuid) -> AppResult<Vec<NotificationDto>> {
    let rows = sqlx::query_as::<_, NotifRow>(
        "SELECT id, kind, title, body, reference_id, is_read, created_at FROM notifications WHERE user_id = $1 ORDER BY created_at DESC LIMIT 50",
    )
    .bind(user_id)
    .fetch_all(db)
    .await?;

    Ok(rows
        .into_iter()
        .map(|r| NotificationDto {
            id: r.id,
            kind: r.kind,
            title: r.title,
            body: r.body,
            reference_id: r.reference_id,
            is_read: r.is_read,
            created_at: r.created_at,
        })
        .collect())
}

pub async fn mark_read(db: &PgPool, user_id: Uuid, notification_id: Uuid) -> AppResult<()> {
    sqlx::query("UPDATE notifications SET is_read = TRUE WHERE id = $1 AND user_id = $2")
        .bind(notification_id)
        .bind(user_id)
        .execute(db)
        .await?;
    Ok(())
}

pub async fn mark_all_read(db: &PgPool, user_id: Uuid) -> AppResult<()> {
    sqlx::query("UPDATE notifications SET is_read = TRUE WHERE user_id = $1 AND is_read = FALSE")
        .bind(user_id)
        .execute(db)
        .await?;
    Ok(())
}
