use std::collections::{HashMap, HashSet};

use chrono::{DateTime, Utc};
use sqlx::{FromRow, PgPool};
use uuid::Uuid;
use voices_shared::{AttachmentDto, MessageDto, ReactionSummary};

use crate::error::{AppError, AppResult};
use crate::users::repositories::{get_user_summaries, get_user_summary};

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
    message_id: Uuid,
    id: Uuid,
    file_name: String,
    mime_type: String,
    file_size: i64,
    created_at: DateTime<Utc>,
}

#[derive(Debug, FromRow)]
struct ReactionRow {
    message_id: Uuid,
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
    if rows.is_empty() {
        return Ok(Vec::new());
    }

    let msg_ids: Vec<Uuid> = rows.iter().map(|r| r.id).collect();
    let mut seen_senders = HashSet::with_capacity(rows.len());
    let sender_ids: Vec<Uuid> = rows
        .iter()
        .filter_map(|r| {
            if seen_senders.insert(r.sender_id) {
                Some(r.sender_id)
            } else {
                None
            }
        })
        .collect();

    let (user_map, att_rows, react_rows) = tokio::try_join!(
        get_user_summaries(db, &sender_ids),
        async {
            sqlx::query_as::<_, AttachmentRow>(
                "SELECT message_id, id, file_name, mime_type, file_size, created_at FROM attachments WHERE message_id = ANY($1) ORDER BY created_at ASC",
            )
            .bind(&msg_ids)
            .fetch_all(db)
            .await
            .map_err(AppError::from)
        },
        async {
            sqlx::query_as::<_, ReactionRow>(
                r#"
                SELECT message_id,
                       emoji,
                       COUNT(*)::BIGINT AS count,
                       BOOL_OR(user_id = $2) AS reacted_by_me
                FROM message_reactions
                WHERE message_id = ANY($1)
                GROUP BY message_id, emoji
                ORDER BY MIN(created_at) ASC
                "#,
            )
            .bind(&msg_ids)
            .bind(viewer_id)
            .fetch_all(db)
            .await
            .map_err(AppError::from)
        },
    )?;

    let mut att_map: HashMap<Uuid, Vec<AttachmentDto>> = HashMap::new();
    for a in att_rows {
        let is_image = a.mime_type.starts_with("image/");
        att_map.entry(a.message_id).or_default().push(AttachmentDto {
            id: a.id,
            file_name: a.file_name,
            mime_type: a.mime_type,
            file_size: a.file_size,
            download_url: format!("/api/v1/files/{}/download", a.id),
            is_image,
            created_at: a.created_at,
        });
    }

    let mut react_map: HashMap<Uuid, Vec<ReactionSummary>> = HashMap::new();
    for r in react_rows {
        react_map.entry(r.message_id).or_default().push(ReactionSummary {
            emoji: r.emoji,
            count: r.count,
            reacted_by_me: r.reacted_by_me,
        });
    }

    let mut out = Vec::with_capacity(rows.len());
    for row in rows {
        let sender = match user_map.get(&row.sender_id) {
            Some(s) => s.clone(),
            None => get_user_summary(db, row.sender_id, false).await?,
        };
        let attachments = att_map.remove(&row.id).unwrap_or_default();
        let reactions = react_map.remove(&row.id).unwrap_or_default();

        out.push(MessageDto {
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
        });
    }

    Ok(out)
}

async fn hydrate_message(
    db: &PgPool,
    row: MessageRow,
    viewer_id: Uuid,
) -> AppResult<MessageDto> {
    hydrate_messages(db, vec![row], viewer_id)
        .await?
        .into_iter()
        .next()
        .ok_or_else(|| AppError::NotFound("Message not found".into()))
}
