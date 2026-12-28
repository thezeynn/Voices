use uuid::Uuid;
use voices_shared::{MessageDto, WsEvent};

use crate::error::{AppError, AppResult};
use crate::messages::repositories;
use crate::AppState;

pub async fn edit_message(
    state: &AppState,
    user_id: Uuid,
    message_id: Uuid,
    content: &str,
) -> AppResult<MessageDto> {
    let meta = repositories::get_message_meta(&state.db, message_id).await?;
    if meta.deleted_at.is_some() {
        return Err(AppError::BadRequest("Cannot edit a deleted message".into()));
    }
    if meta.sender_id != user_id {
        return Err(AppError::Forbidden("You can only edit your own messages".into()));
    }

    sqlx::query("UPDATE messages SET content = $2, edited_at = NOW() WHERE id = $1")
        .bind(message_id)
        .bind(content.trim())
        .execute(&state.db)
        .await?;

    let dto = repositories::get_message_dto(&state.db, message_id, user_id).await?;
    broadcast_message_event(state, &meta, WsEvent::MessageUpdated(dto.clone())).await;
    Ok(dto)
}

pub async fn delete_message(state: &AppState, user_id: Uuid, message_id: Uuid) -> AppResult<()> {
    let meta = repositories::get_message_meta(&state.db, message_id).await?;
    if meta.deleted_at.is_some() {
        return Ok(());
    }

    let mut allowed = meta.sender_id == user_id;
    if !allowed {
        if let Some(channel_id) = meta.channel_id {
            let role: Option<String> = sqlx::query_scalar(
                r#"
                SELECT gm.role FROM group_members gm
                JOIN channels c ON c.group_id = gm.group_id
                WHERE c.id = $1 AND gm.user_id = $2
                "#,
            )
            .bind(channel_id)
            .bind(user_id)
            .fetch_optional(&state.db)
            .await?;
            if matches!(role.as_deref(), Some("owner") | Some("admin")) {
                allowed = true;
            }
        }
    }

    if !allowed {
        return Err(AppError::Forbidden(
            "You do not have permission to delete this message".into(),
        ));
    }

    sqlx::query("UPDATE messages SET deleted_at = NOW(), content = '' WHERE id = $1")
        .bind(message_id)
        .execute(&state.db)
        .await?;

    broadcast_message_event(
        state,
        &meta,
        WsEvent::MessageDeleted {
            message_id,
            conversation_id: meta.conversation_id,
            channel_id: meta.channel_id,
        },
    )
    .await;
    Ok(())
}

pub async fn toggle_reaction(
    state: &AppState,
    user_id: Uuid,
    message_id: Uuid,
    emoji: &str,
) -> AppResult<MessageDto> {
    let emoji = emoji.trim();
    if emoji.is_empty() || emoji.len() > 32 {
        return Err(AppError::BadRequest("Invalid emoji".into()));
    }

    let meta = repositories::get_message_meta(&state.db, message_id).await?;
    ensure_can_access_target(&state.db, user_id, meta.conversation_id, meta.channel_id).await?;

    let existing: Option<(Uuid,)> = sqlx::query_as(
        "SELECT message_id FROM message_reactions WHERE message_id = $1 AND user_id = $2 AND emoji = $3",
    )
    .bind(message_id)
    .bind(user_id)
    .bind(emoji)
    .fetch_optional(&state.db)
    .await?;

    if existing.is_some() {
        sqlx::query(
            "DELETE FROM message_reactions WHERE message_id = $1 AND user_id = $2 AND emoji = $3",
        )
        .bind(message_id)
        .bind(user_id)
        .bind(emoji)
        .execute(&state.db)
        .await?;
    } else {
        sqlx::query(
            "INSERT INTO message_reactions (message_id, user_id, emoji) VALUES ($1, $2, $3)",
        )
        .bind(message_id)
        .bind(user_id)
        .bind(emoji)
        .execute(&state.db)
        .await?;
    }

    let dto = repositories::get_message_dto(&state.db, message_id, user_id).await?;
    broadcast_message_event(state, &meta, WsEvent::MessageUpdated(dto.clone())).await;
    Ok(dto)
}

async fn ensure_can_access_target(
    db: &sqlx::PgPool,
    user_id: Uuid,
    conversation_id: Option<Uuid>,
    channel_id: Option<Uuid>,
) -> AppResult<()> {
    if let Some(conv_id) = conversation_id {
        let member: Option<(Uuid,)> = sqlx::query_as(
            "SELECT user_id FROM conversation_members WHERE conversation_id = $1 AND user_id = $2",
        )
        .bind(conv_id)
        .bind(user_id)
        .fetch_optional(db)
        .await?;
        if member.is_none() {
            return Err(AppError::Forbidden("Not a member of this conversation".into()));
        }
    } else if let Some(chan_id) = channel_id {
        let member: Option<(Uuid,)> = sqlx::query_as(
            r#"
            SELECT gm.user_id FROM group_members gm
            JOIN channels c ON c.group_id = gm.group_id
            WHERE c.id = $1 AND gm.user_id = $2
            "#,
        )
        .bind(chan_id)
        .bind(user_id)
        .fetch_optional(db)
        .await?;
        if member.is_none() {
            return Err(AppError::Forbidden("Not a member of this channel's group".into()));
        }
    }
    Ok(())
}

pub async fn broadcast_message_event(
    state: &AppState,
    meta: &repositories::MessageMeta,
    event: WsEvent,
) {
    if let Some(conv_id) = meta.conversation_id {
        if let Ok(members) = sqlx::query_scalar::<_, Uuid>(
            "SELECT user_id FROM conversation_members WHERE conversation_id = $1",
        )
        .bind(conv_id)
        .fetch_all(&state.db)
        .await
        {
            state.ws_hub.send_to_users(&members, &event);
        }
    } else if let Some(chan_id) = meta.channel_id {
        if let Ok(members) = sqlx::query_scalar::<_, Uuid>(
            r#"
            SELECT gm.user_id FROM group_members gm
            JOIN channels c ON c.group_id = gm.group_id
            WHERE c.id = $1
            "#,
        )
        .bind(chan_id)
        .fetch_all(&state.db)
        .await
        {
            state.ws_hub.send_to_users(&members, &event);
        }
    }
}
