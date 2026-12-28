use chrono::{DateTime, Utc};
use sqlx::{FromRow, PgPool};
use uuid::Uuid;
use voices_shared::{AttachmentDto, MessageDto, ReactionSummary};

use crate::error::{AppError, AppResult};
use crate::users::repositories::get_user_summary;

#[derive(Debug, FromRow)]
pub struct MessageRow {
    pub id: Uuid,
    pub conversation_id: Option<Uuid>,
    pub channel_id: Option<Uuid>,
    pub sender_id: Uuid,
    pub reply_to_id: Option<Uuid>,
    pub content: String,
    pub edited_at: Option<DateTime<Utc>>,
    pub deleted_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, FromRow)]
pub struct MessageMeta {
    pub sender_id: Uuid,
    pub conversation_id: Option<Uuid>,
    pub channel_id: Option<Uuid>,
    pub deleted_at: Option<DateTime<Utc>>,
}

#[derive(Debug, FromRow)]
struct AttachmentRow {
    id: Uuid,
    file_name: String,
    mime_type: String,
    file_size: i64,
    created_at: DateTime<Utc>,
}

#[derive(Debug, FromRow)]
struct ReactionRow {
    emoji: String,
    count: i64,
    reacted_by_me: bool,
}

pub async fn get_message_meta(db: &PgPool, message_id: Uuid) -> AppResult<MessageMeta> {
    sqlx::query_as::<_, MessageMeta>(
        "SELECT sender_id, conversation_id, channel_id, deleted_at FROM messages WHERE id = $1",
    )
    .bind(message_id)
    .fetch_optional(db)
    .await?
    .ok_or_else(|| AppError::NotFound("Message not found".into()))
}

pub async fn get_message_dto(
    db: &PgPool,
    message_id: Uuid,
    viewer_id: Uuid,
) -> AppResult<MessageDto> {
    let row = sqlx::query_as::<_, MessageRow>(
        "SELECT id, conversation_id, channel_id, sender_id, reply_to_id, content, edited_at, deleted_at, created_at FROM messages WHERE id = $1",
    )
    .bind(message_id)
    .fetch_optional(db)
    .await?
    .ok_or_else(|| AppError::NotFound("Message not found".into()))?;

    hydrate_message(db, row, viewer_id).await
}

pub async fn hydrate_messages(
    db: &PgPool,
    rows: Vec<MessageRow>,
    viewer_id: Uuid,
) -> AppResult<Vec<MessageDto>> {
    let mut out = Vec::with_capacity(rows.len());
    for row in rows {
        out.push(hydrate_message(db, row, viewer_id).await?);
    }
    Ok(out)
}

async fn hydrate_message(
    db: &PgPool,
    row: MessageRow,
    viewer_id: Uuid,
) -> AppResult<MessageDto> {
    let sender = get_user_summary(db, row.sender_id, false).await?;

    let att_rows = sqlx::query_as::<_, AttachmentRow>(
        "SELECT id, file_name, mime_type, file_size, created_at FROM attachments WHERE message_id = $1 ORDER BY created_at ASC",
    )
    .bind(row.id)
    .fetch_all(db)
    .await?;

    let attachments = att_rows
        .into_iter()
        .map(|a| {
            let is_image = a.mime_type.starts_with("image/");
            AttachmentDto {
                id: a.id,
                file_name: a.file_name,
                mime_type: a.mime_type,
                file_size: a.file_size,
                download_url: format!("/api/v1/files/{}/download", a.id),
                is_image,
                created_at: a.created_at,
            }
        })
        .collect();

    let react_rows = sqlx::query_as::<_, ReactionRow>(
        r#"
        SELECT emoji,
               COUNT(*)::BIGINT AS count,
               BOOL_OR(user_id = $2) AS reacted_by_me
        FROM message_reactions
        WHERE message_id = $1
        GROUP BY emoji
        ORDER BY MIN(created_at) ASC
        "#,
    )
    .bind(row.id)
    .bind(viewer_id)
    .fetch_all(db)
    .await?;

    let reactions = react_rows
        .into_iter()
        .map(|r| ReactionSummary {
            emoji: r.emoji,
            count: r.count,
            reacted_by_me: r.reacted_by_me,
        })
        .collect();

    Ok(MessageDto {
        id: row.id,
        conversation_id: row.conversation_id,
        channel_id: row.channel_id,
        sender,
        reply_to_id: row.reply_to_id,
        content: row.content,
        attachments,
        reactions,
        edited_at: row.edited_at,
        deleted_at: row.deleted_at,
        created_at: row.created_at,
    })
}
