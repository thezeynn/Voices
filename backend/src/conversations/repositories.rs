use chrono::{DateTime, Utc};
use sqlx::{FromRow, PgPool};
use uuid::Uuid;
use voices_shared::ConversationDto;

use crate::error::{AppError, AppResult};
use crate::messages::repositories::{hydrate_messages, MessageRow};
use crate::users::repositories::get_user_summary;

#[derive(Debug, FromRow)]
struct ConvListRow {
    id: Uuid,
    kind: String,
    peer_id: Uuid,
    is_muted: bool,
    last_read_at: Option<DateTime<Utc>>,
    updated_at: DateTime<Utc>,
}

pub async fn ensure_member(db: &PgPool, conversation_id: Uuid, user_id: Uuid) -> AppResult<()> {
    let row: Option<(Uuid,)> = sqlx::query_as(
        "SELECT user_id FROM conversation_members WHERE conversation_id = $1 AND user_id = $2",
    )
    .bind(conversation_id)
    .bind(user_id)
    .fetch_optional(db)
    .await?;
    if row.is_none() {
        return Err(AppError::Forbidden(
            "You are not a participant in this conversation".into(),
        ));
    }
    Ok(())
}

pub async fn get_dm_peer_id(
    db: &PgPool,
    conversation_id: Uuid,
    user_id: Uuid,
) -> AppResult<Uuid> {
    sqlx::query_scalar(
        "SELECT user_id FROM conversation_members WHERE conversation_id = $1 AND user_id <> $2 LIMIT 1",
    )
    .bind(conversation_id)
    .bind(user_id)
    .fetch_optional(db)
    .await?
    .ok_or_else(|| AppError::NotFound("Peer not found in conversation".into()))
}

pub async fn is_conversation_muted(
    db: &PgPool,
    conversation_id: Uuid,
    user_id: Uuid,
) -> AppResult<bool> {
    let muted: Option<bool> = sqlx::query_scalar(
        "SELECT is_muted FROM conversation_members WHERE conversation_id = $1 AND user_id = $2",
    )
    .bind(conversation_id)
    .bind(user_id)
    .fetch_optional(db)
    .await?;
    Ok(muted.unwrap_or(false))
}

pub async fn find_dm_conversation(
    db: &PgPool,
    user_a: Uuid,
    user_b: Uuid,
) -> AppResult<Option<Uuid>> {
    let id = sqlx::query_scalar(
        r#"
        SELECT c.id
        FROM conversations c
        JOIN conversation_members m1 ON m1.conversation_id = c.id AND m1.user_id = $1
        JOIN conversation_members m2 ON m2.conversation_id = c.id AND m2.user_id = $2
        WHERE c.kind = 'direct'
        LIMIT 1
        "#,
    )
    .bind(user_a)
    .bind(user_b)
    .fetch_optional(db)
    .await?;
    Ok(id)
}

pub async fn create_dm_conversation(db: &PgPool, user_a: Uuid, user_b: Uuid) -> AppResult<Uuid> {
    let mut tx = db.begin().await?;
    let conv_id: Uuid =
        sqlx::query_scalar("INSERT INTO conversations (kind) VALUES ('direct') RETURNING id")
            .fetch_one(&mut *tx)
            .await?;

    sqlx::query("INSERT INTO conversation_members (conversation_id, user_id) VALUES ($1, $2), ($1, $3)")
        .bind(conv_id)
        .bind(user_a)
        .bind(user_b)
        .execute(&mut *tx)
        .await?;

    tx.commit().await?;
    Ok(conv_id)
}

pub async fn list_conversations(db: &PgPool, user_id: Uuid) -> AppResult<Vec<ConversationDto>> {
    let rows = sqlx::query_as::<_, ConvListRow>(
        r#"
        SELECT c.id, c.kind, peer.user_id AS peer_id, me.is_muted, me.last_read_at, c.updated_at
        FROM conversations c
        JOIN conversation_members me ON me.conversation_id = c.id AND me.user_id = $1
        JOIN conversation_members peer ON peer.conversation_id = c.id AND peer.user_id <> $1
        ORDER BY c.updated_at DESC
        "#,
    )
    .bind(user_id)
    .fetch_all(db)
    .await?;

    let mut out = Vec::with_capacity(rows.len());
    for row in rows {
        out.push(hydrate_conversation(db, row, user_id).await?);
    }
    Ok(out)
}

pub async fn get_conversation_dto(
    db: &PgPool,
    conversation_id: Uuid,
    user_id: Uuid,
) -> AppResult<ConversationDto> {
    let row = sqlx::query_as::<_, ConvListRow>(
        r#"
        SELECT c.id, c.kind, peer.user_id AS peer_id, me.is_muted, me.last_read_at, c.updated_at
        FROM conversations c
        JOIN conversation_members me ON me.conversation_id = c.id AND me.user_id = $2
        JOIN conversation_members peer ON peer.conversation_id = c.id AND peer.user_id <> $2
        WHERE c.id = $1
        "#,
    )
    .bind(conversation_id)
    .bind(user_id)
    .fetch_optional(db)
    .await?
    .ok_or_else(|| AppError::NotFound("Conversation not found".into()))?;

    hydrate_conversation(db, row, user_id).await
}

async fn hydrate_conversation(
    db: &PgPool,
    row: ConvListRow,
    user_id: Uuid,
) -> AppResult<ConversationDto> {
    let peer = get_user_summary(db, row.peer_id, false).await?;

    let last_row = sqlx::query_as::<_, MessageRow>(
        "SELECT id, conversation_id, channel_id, sender_id, reply_to_id, content, edited_at, deleted_at, created_at FROM messages WHERE conversation_id = $1 ORDER BY created_at DESC LIMIT 1",
    )
    .bind(row.id)
    .fetch_optional(db)
    .await?;

    let last_message = match last_row {
        Some(r) => hydrate_messages(db, vec![r], user_id).await?.into_iter().next(),
        None => None,
    };

    let unread_count: i64 = sqlx::query_scalar(
        r#"
        SELECT COUNT(*)::BIGINT
        FROM messages
        WHERE conversation_id = $1
          AND sender_id <> $2
          AND deleted_at IS NULL
          AND ($3::timestamptz IS NULL OR created_at > $3)
        "#,
    )
    .bind(row.id)
    .bind(user_id)
    .bind(row.last_read_at)
    .fetch_one(db)
    .await?;

    Ok(ConversationDto {
        id: row.id,
        kind: row.kind,
        peer,
        last_message,
        unread_count,
        is_muted: row.is_muted,
        updated_at: row.updated_at,
    })
}

pub async fn fetch_messages(
    db: &PgPool,
    conversation_id: Uuid,
    before: Option<DateTime<Utc>>,
    limit: i64,
) -> AppResult<Vec<MessageRow>> {
    let rows = sqlx::query_as::<_, MessageRow>(
        r#"
        SELECT id, conversation_id, channel_id, sender_id, reply_to_id, content, edited_at, deleted_at, created_at
        FROM messages
        WHERE conversation_id = $1
          AND ($2::timestamptz IS NULL OR created_at < $2)
        ORDER BY created_at DESC
        LIMIT $3
        "#,
    )
    .bind(conversation_id)
    .bind(before)
    .bind(limit)
    .fetch_all(db)
    .await?;
    Ok(rows)
}

pub async fn insert_dm_message(
    db: &PgPool,
    conversation_id: Uuid,
    sender_id: Uuid,
    reply_to_id: Option<Uuid>,
    content: &str,
    attachment_ids: &[Uuid],
) -> AppResult<Uuid> {
    let mut tx = db.begin().await?;
    let msg_id: Uuid = sqlx::query_scalar(
        "INSERT INTO messages (conversation_id, sender_id, reply_to_id, content) VALUES ($1, $2, $3, $4) RETURNING id",
    )
    .bind(conversation_id)
    .bind(sender_id)
    .bind(reply_to_id)
    .bind(content)
    .fetch_one(&mut *tx)
    .await?;

    for &att_id in attachment_ids {
        sqlx::query(
            "UPDATE attachments SET message_id = $1, conversation_id = $2 WHERE id = $3 AND uploader_id = $4",
        )
        .bind(msg_id)
        .bind(conversation_id)
        .bind(att_id)
        .bind(sender_id)
        .execute(&mut *tx)
        .await?;
    }

    sqlx::query("UPDATE conversations SET updated_at = NOW() WHERE id = $1")
        .bind(conversation_id)
        .execute(&mut *tx)
        .await?;

    tx.commit().await?;
    Ok(msg_id)
}
