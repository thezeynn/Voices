use chrono::{DateTime, Utc};
use sqlx::PgPool;
use uuid::Uuid;
use voices_shared::{ChannelDto, GroupRole, MessageDto, SendMessageRequest, UpdateChannelRequest, WsEvent};

use crate::error::{AppError, AppResult};
use crate::groups::repositories as group_repo;
use crate::messages::repositories::{self as msg_repo, MessageRow};
use crate::notifications::services as notif_service;
use crate::AppState;

async fn ensure_channel_access(
    db: &PgPool,
    channel_id: Uuid,
    user_id: Uuid,
) -> AppResult<(Uuid, String, String)> {
    let row: Option<(Uuid, String, String)> = sqlx::query_as(
        "SELECT group_id, name, channel_type FROM channels WHERE id = $1",
    )
    .bind(channel_id)
    .fetch_optional(db)
    .await?;

    let (group_id, name, channel_type) =
        row.ok_or_else(|| AppError::NotFound("Channel not found".into()))?;
    group_repo::ensure_group_member(db, group_id, user_id).await?;
    Ok((group_id, name, channel_type))
}

pub async fn list_messages(
    db: &PgPool,
    user_id: Uuid,
    channel_id: Uuid,
    before: Option<DateTime<Utc>>,
    limit: i64,
) -> AppResult<Vec<MessageDto>> {
    ensure_channel_access(db, channel_id, user_id).await?;

    let rows = sqlx::query_as::<_, MessageRow>(
        r#"
        SELECT id, conversation_id, channel_id, sender_id, reply_to_id, content, edited_at, deleted_at, created_at
        FROM messages
        WHERE channel_id = $1
          AND ($2::timestamptz IS NULL OR created_at < $2)
        ORDER BY created_at DESC
        LIMIT $3
        "#,
    )
    .bind(channel_id)
    .bind(before)
    .bind(limit.clamp(1, 100))
    .fetch_all(db)
    .await?;

    let mut dtos = msg_repo::hydrate_messages(db, rows, user_id).await?;
    dtos.reverse();
    Ok(dtos)
}

pub async fn send_message(
    state: &AppState,
    user_id: Uuid,
    channel_id: Uuid,
    req: SendMessageRequest,
) -> AppResult<MessageDto> {
    let (group_id, channel_name, channel_type) =
        ensure_channel_access(&state.db, channel_id, user_id).await?;
    if channel_type != "text" {
        return Err(AppError::BadRequest(
            "Cannot send text messages to a voice channel".into(),
        ));
    }

    let attachment_ids = req.attachment_ids.unwrap_or_default();
    if req.content.trim().is_empty() && attachment_ids.is_empty() {
        return Err(AppError::BadRequest(
            "Message must have text or attachments".into(),
        ));
    }

    let mut tx = state.db.begin().await?;
    let msg_id: Uuid = sqlx::query_scalar(
        "INSERT INTO messages (channel_id, sender_id, reply_to_id, content) VALUES ($1, $2, $3, $4) RETURNING id",
    )
    .bind(channel_id)
    .bind(user_id)
    .bind(req.reply_to_id)
    .bind(req.content.trim())
    .fetch_one(&mut *tx)
    .await?;

    for &att_id in &attachment_ids {
        sqlx::query(
            "UPDATE attachments SET message_id = $1, channel_id = $2 WHERE id = $3 AND uploader_id = $4",
        )
        .bind(msg_id)
        .bind(channel_id)
        .bind(att_id)
        .bind(user_id)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;

    let dto = msg_repo::get_message_dto(&state.db, msg_id, user_id).await?;
    let members = group_repo::list_group_member_ids(&state.db, group_id).await?;
    state
        .ws_hub
        .send_to_users(&members, &WsEvent::MessageCreated(dto.clone()));

    // Detect @username mentions
    for word in dto.content.split_whitespace() {
        if let Some(mentioned_name) = word.strip_prefix('@') {
            let clean = mentioned_name.trim_matches(|c: char| !c.is_alphanumeric() && c != '_' && c != '-' && c != '.');
            if !clean.is_empty() {
                if let Ok(Some(target_id)) = sqlx::query_scalar::<_, Uuid>(
                    "SELECT id FROM users WHERE LOWER(username) = LOWER($1) LIMIT 1",
                )
                .bind(clean)
                .fetch_optional(&state.db)
                .await
                {
                    if target_id != user_id && members.contains(&target_id) {
                        let preview: String = dto.content.chars().take(80).collect();
                        let _ = notif_service::create_and_push(
                            state,
                            target_id,
                            "mention",
                            &format!("#{} kanalında bahsedildin", channel_name),
                            &format!("{}: {}", dto.sender.display_name, preview),
                            Some(channel_id),
                        )
                        .await;
                    }
                }
            }
        }
    }

    Ok(dto)
}

pub async fn mark_read(
    state: &AppState,
    user_id: Uuid,
    channel_id: Uuid,
    message_id: Uuid,
) -> AppResult<()> {
    let (group_id, _, _) = ensure_channel_access(&state.db, channel_id, user_id).await?;
    sqlx::query(
        r#"
        INSERT INTO channel_members (channel_id, user_id, last_read_message_id, last_read_at)
        VALUES ($1, $2, $3, NOW())
        ON CONFLICT (channel_id, user_id)
        DO UPDATE SET last_read_message_id = $3, last_read_at = NOW()
        "#,
    )
    .bind(channel_id)
    .bind(user_id)
    .bind(message_id)
    .execute(&state.db)
    .await?;

    let members = group_repo::list_group_member_ids(&state.db, group_id).await?;
    state.ws_hub.send_to_users(
        &members,
        &WsEvent::MessageRead {
            user_id,
            conversation_id: None,
            channel_id: Some(channel_id),
            message_id,
        },
    );
    Ok(())
}

pub async fn toggle_mute(db: &PgPool, user_id: Uuid, channel_id: Uuid) -> AppResult<bool> {
    ensure_channel_access(db, channel_id, user_id).await?;
    let muted: bool = sqlx::query_scalar(
        r#"
        INSERT INTO channel_members (channel_id, user_id, is_muted)
        VALUES ($1, $2, TRUE)
        ON CONFLICT (channel_id, user_id)
        DO UPDATE SET is_muted = NOT channel_members.is_muted
        RETURNING is_muted
        "#,
    )
    .bind(channel_id)
    .bind(user_id)
    .fetch_one(db)
    .await?;
    Ok(muted)
}

pub async fn update_channel(
    state: &AppState,
    user_id: Uuid,
    channel_id: Uuid,
    req: UpdateChannelRequest,
) -> AppResult<ChannelDto> {
    let (group_id, current_name, _) = ensure_channel_access(&state.db, channel_id, user_id).await?;
    let perms = group_repo::get_member_perms(&state.db, group_id, user_id).await?;
    if !matches!(perms.role, GroupRole::Owner | GroupRole::Admin) && !perms.can_manage_channels {
        return Err(AppError::Forbidden(
            "You do not have permission to update channels".into(),
        ));
    }

    let next_name = req
        .name
        .map(|n| n.trim().to_string())
        .filter(|n| !n.is_empty())
        .unwrap_or(current_name);

    if next_name.chars().count() > 24 {
        return Err(AppError::BadRequest(
            "Oda adı en fazla 24 karakter olabilir".into(),
        ));
    }

    if let Some(topic) = req.topic {
        sqlx::query("UPDATE channels SET name = $1, topic = $2 WHERE id = $3")
            .bind(&next_name)
            .bind(topic.trim())
            .bind(channel_id)
            .execute(&state.db)
            .await?;
    } else {
        sqlx::query("UPDATE channels SET name = $1 WHERE id = $2")
            .bind(&next_name)
            .bind(channel_id)
            .execute(&state.db)
            .await?;
    }

    let dto = group_repo::get_channel_dto(&state.db, channel_id, user_id).await?;
    let members = group_repo::list_group_member_ids(&state.db, group_id).await?;
    state
        .ws_hub
        .send_to_users(&members, &WsEvent::ChannelUpdated(dto.clone()));
    Ok(dto)
}

pub async fn delete_channel(db: &PgPool, user_id: Uuid, channel_id: Uuid) -> AppResult<()> {
    let (group_id, _, _) = ensure_channel_access(db, channel_id, user_id).await?;
    let perms = group_repo::get_member_perms(db, group_id, user_id).await?;
    if !matches!(perms.role, GroupRole::Owner | GroupRole::Admin) && !perms.can_manage_channels {
        return Err(AppError::Forbidden(
            "You do not have permission to delete channels".into(),
        ));
    }
    sqlx::query("DELETE FROM channels WHERE id = $1")
        .bind(channel_id)
        .execute(db)
        .await?;
    Ok(())
}
