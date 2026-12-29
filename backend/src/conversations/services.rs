use chrono::{DateTime, Utc};
use sqlx::PgPool;
use uuid::Uuid;
use voices_shared::{ConversationDto, MessageDto, SendMessageRequest, WsEvent};

use crate::conversations::repositories;
use crate::error::{AppError, AppResult};
use crate::friends::repositories as friend_repo;
use crate::messages::repositories as msg_repo;
use crate::notifications::services as notif_service;
use crate::users::repositories as user_repo;
use crate::AppState;

pub async fn list_conversations(db: &PgPool, user_id: Uuid) -> AppResult<Vec<ConversationDto>> {
    repositories::list_conversations(db, user_id).await
}

pub async fn create_or_get_dm(
    db: &PgPool,
    user_id: Uuid,
    peer_id: Uuid,
) -> AppResult<ConversationDto> {
    if user_id == peer_id {
        return Err(AppError::BadRequest(
            "Cannot create a DM conversation with yourself".into(),
        ));
    }

    if friend_repo::is_blocked_either_way(db, user_id, peer_id).await? {
        return Err(AppError::Forbidden(
            "Cannot message this user due to block status".into(),
        ));
    }

    if let Some(existing_id) = repositories::find_dm_conversation(db, user_id, peer_id).await? {
        return repositories::get_conversation_dto(db, existing_id, user_id).await;
    }

    let are_friends = friend_repo::are_friends(db, user_id, peer_id).await?;
    if !are_friends {
        let peer_settings = user_repo::get_user_settings(db, peer_id).await?;
        if !peer_settings.allow_dm_from_non_friends {
            return Err(AppError::Forbidden(
                "You must be friends with this user to start a direct message".into(),
            ));
        }
    }

    let conv_id = repositories::create_dm_conversation(db, user_id, peer_id).await?;
    repositories::get_conversation_dto(db, conv_id, user_id).await
}

pub async fn list_messages(
    db: &PgPool,
    user_id: Uuid,
    conversation_id: Uuid,
    before: Option<DateTime<Utc>>,
    limit: i64,
) -> AppResult<Vec<MessageDto>> {
    repositories::ensure_member(db, conversation_id, user_id).await?;
    let rows =
        repositories::fetch_messages(db, conversation_id, before, limit.clamp(1, 100)).await?;
    let mut dtos = msg_repo::hydrate_messages(db, rows, user_id).await?;
    dtos.reverse(); // chronological order for display
    Ok(dtos)
}

pub async fn send_message(
    state: &AppState,
    user_id: Uuid,
    conversation_id: Uuid,
    req: SendMessageRequest,
) -> AppResult<MessageDto> {
    repositories::ensure_member(&state.db, conversation_id, user_id).await?;

    let attachment_ids = req.attachment_ids.unwrap_or_default();
    if req.content.trim().is_empty() && attachment_ids.is_empty() {
        return Err(AppError::BadRequest(
            "Message must have text or attachments".into(),
        ));
    }

    let peer_id = repositories::get_dm_peer_id(&state.db, conversation_id, user_id).await?;
    if friend_repo::is_blocked_either_way(&state.db, user_id, peer_id).await? {
        return Err(AppError::Forbidden(
            "Cannot send messages due to block status".into(),
        ));
    }

    let msg_id = repositories::insert_dm_message(
        &state.db,
        conversation_id,
        user_id,
        req.reply_to_id,
        req.content.trim(),
        &attachment_ids,
    )
    .await?;

    let dto = msg_repo::get_message_dto(&state.db, msg_id, user_id).await?;
    let event = WsEvent::MessageCreated(dto.clone());
    state.ws_hub.send_to_users(&[user_id, peer_id], &event);

    let peer_muted = repositories::is_conversation_muted(&state.db, conversation_id, peer_id).await?;
    let peer_settings = user_repo::get_user_settings(&state.db, peer_id).await?;
    if !peer_muted && peer_settings.notify_direct_messages {
        let preview: String = dto.content.chars().take(80).collect();
        let _ = notif_service::create_and_push(
            state,
            peer_id,
            "direct_message",
            &format!("{} sana mesaj gönderdi", dto.sender.display_name),
            if preview.is_empty() { "Bir ek gönderdi" } else { &preview },
            Some(conversation_id),
        )
        .await;
    }

    Ok(dto)
}

pub async fn mark_read(
    state: &AppState,
    user_id: Uuid,
    conversation_id: Uuid,
    message_id: Uuid,
) -> AppResult<()> {
    repositories::ensure_member(&state.db, conversation_id, user_id).await?;
    sqlx::query(
        "UPDATE conversation_members SET last_read_message_id = $3, last_read_at = NOW() WHERE conversation_id = $1 AND user_id = $2",
    )
    .bind(conversation_id)
    .bind(user_id)
    .bind(message_id)
    .execute(&state.db)
    .await?;

    if let Ok(peer_id) = repositories::get_dm_peer_id(&state.db, conversation_id, user_id).await {
        state.ws_hub.send_to_user(
            peer_id,
            &WsEvent::MessageRead {
                user_id,
                conversation_id: Some(conversation_id),
                channel_id: None,
                message_id,
            },
        );
    }
    Ok(())
}

pub async fn toggle_mute(
    db: &PgPool,
    user_id: Uuid,
    conversation_id: Uuid,
) -> AppResult<bool> {
    repositories::ensure_member(db, conversation_id, user_id).await?;
    let new_val: bool = sqlx::query_scalar(
        "UPDATE conversation_members SET is_muted = NOT is_muted WHERE conversation_id = $1 AND user_id = $2 RETURNING is_muted",
    )
    .bind(conversation_id)
    .bind(user_id)
    .fetch_one(db)
    .await?;
    Ok(new_val)
}
