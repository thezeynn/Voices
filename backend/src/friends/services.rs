use sqlx::PgPool;
use uuid::Uuid;
use voices_shared::{FriendListResponse, FriendRequestDto, SendFriendRequestDto, WsEvent};

use crate::error::{AppError, AppResult};
use crate::friends::repositories;
use crate::notifications::services as notif_service;
use crate::users::repositories as user_repo;
use crate::AppState;

pub async fn get_friend_list(db: &PgPool, user_id: Uuid) -> AppResult<FriendListResponse> {
    let friends = repositories::list_friends(db, user_id).await?;
    let incoming_requests = repositories::list_incoming_requests(db, user_id).await?;
    let outgoing_requests = repositories::list_outgoing_requests(db, user_id).await?;
    let blocked_users = repositories::list_blocked_users(db, user_id).await?;

    Ok(FriendListResponse {
        friends,
        incoming_requests,
        outgoing_requests,
        blocked_users,
    })
}

pub async fn send_friend_request(
    state: &AppState,
    sender_id: Uuid,
    req: SendFriendRequestDto,
) -> AppResult<FriendRequestDto> {
    let target_id = if let Some(id) = req.target_user_id {
        id
    } else if let Some(username) = req.target_username.as_deref() {
        repositories::find_user_id_by_username(&state.db, username.trim())
            .await?
            .ok_or_else(|| AppError::NotFound("User not found".into()))?
    } else {
        return Err(AppError::BadRequest(
            "Provide target_user_id or target_username".into(),
        ));
    };

    if target_id == sender_id {
        return Err(AppError::BadRequest(
            "You cannot send a friend request to yourself".into(),
        ));
    }

    if repositories::is_blocked_either_way(&state.db, sender_id, target_id).await? {
        return Err(AppError::Forbidden(
            "Cannot send friend request due to block status".into(),
        ));
    }

    let settings = user_repo::get_user_settings(&state.db, target_id).await?;
    if settings.allow_friend_requests_from == "none" {
        return Err(AppError::Forbidden(
            "This user is not accepting friend requests".into(),
        ));
    }

    if repositories::are_friends(&state.db, sender_id, target_id).await? {
        return Err(AppError::Conflict("You are already friends".into()));
    }

    if repositories::has_pending_request(&state.db, sender_id, target_id).await? {
        return Err(AppError::Conflict(
            "A pending friend request already exists".into(),
        ));
    }

    let req_id = repositories::create_friend_request(&state.db, sender_id, target_id).await?;
    let dto = repositories::get_friend_request_dto(&state.db, req_id).await?;

    state
        .ws_hub
        .send_to_user(target_id, &WsEvent::FriendRequested(dto.clone()));

    if settings.notify_friend_requests {
        let _ = notif_service::create_and_push(
            state,
            target_id,
            "friend_request",
            "Yeni Arkadaşlık İsteği",
            &format!("{} (@{}) sana arkadaşlık isteği gönderdi", dto.sender.display_name, dto.sender.username),
            Some(req_id),
        )
        .await;
    }

    Ok(dto)
}

pub async fn accept_friend_request(
    state: &AppState,
    user_id: Uuid,
    request_id: Uuid,
) -> AppResult<()> {
    let (sender_id, receiver_id, status) = repositories::get_request_participants(&state.db, request_id).await?;
    if receiver_id != user_id {
        return Err(AppError::Forbidden(
            "Only the recipient can accept a friend request".into(),
        ));
    }
    if status != "pending" {
        return Err(AppError::BadRequest("Friend request is no longer pending".into()));
    }

    repositories::accept_request_tx(&state.db, request_id, sender_id, receiver_id).await?;

    let accepter = user_repo::get_user_summary(&state.db, receiver_id, false).await?;
    let sender = user_repo::get_user_summary(&state.db, sender_id, false).await?;

    state.ws_hub.send_to_user(
        sender_id,
        &WsEvent::FriendAccepted {
            request_id,
            friend: accepter.clone(),
        },
    );
    state.ws_hub.send_to_user(
        receiver_id,
        &WsEvent::FriendAccepted {
            request_id,
            friend: sender,
        },
    );

    let _ = notif_service::create_and_push(
        state,
        sender_id,
        "friend_accepted",
        "Arkadaşlık İsteği Kabul Edildi",
        &format!("{} (@{}) arkadaşlık isteğini kabul etti", accepter.display_name, accepter.username),
        Some(receiver_id),
    )
    .await;

    Ok(())
}

pub async fn reject_friend_request(
    state: &AppState,
    user_id: Uuid,
    request_id: Uuid,
) -> AppResult<()> {
    let (sender_id, receiver_id, status) = repositories::get_request_participants(&state.db, request_id).await?;
    if receiver_id != user_id {
        return Err(AppError::Forbidden(
            "Only the recipient can reject a friend request".into(),
        ));
    }
    if status != "pending" {
        return Err(AppError::BadRequest("Friend request is no longer pending".into()));
    }
    repositories::update_request_status(&state.db, request_id, "rejected").await?;
    let ev = WsEvent::FriendRequestRemoved { request_id };
    state.ws_hub.send_to_user(sender_id, &ev);
    state.ws_hub.send_to_user(receiver_id, &ev);
    Ok(())
}

pub async fn cancel_friend_request(
    state: &AppState,
    user_id: Uuid,
    request_id: Uuid,
) -> AppResult<()> {
    let (sender_id, receiver_id, status) = repositories::get_request_participants(&state.db, request_id).await?;
    if sender_id != user_id {
        return Err(AppError::Forbidden(
            "Only the sender can cancel a friend request".into(),
        ));
    }
    if status != "pending" {
        return Err(AppError::BadRequest("Friend request is no longer pending".into()));
    }
    repositories::update_request_status(&state.db, request_id, "cancelled").await?;
    let ev = WsEvent::FriendRequestRemoved { request_id };
    state.ws_hub.send_to_user(sender_id, &ev);
    state.ws_hub.send_to_user(receiver_id, &ev);
    Ok(())
}

pub async fn remove_friend(state: &AppState, user_id: Uuid, target_id: Uuid) -> AppResult<()> {
    let (a, b) = if user_id < target_id {
        (user_id, target_id)
    } else {
        (target_id, user_id)
    };
    sqlx::query("DELETE FROM friendships WHERE user_a_id = $1 AND user_b_id = $2")
        .bind(a)
        .bind(b)
        .execute(&state.db)
        .await?;
    state
        .ws_hub
        .send_to_user(user_id, &WsEvent::FriendRemoved { user_id: target_id });
    state
        .ws_hub
        .send_to_user(target_id, &WsEvent::FriendRemoved { user_id });
    Ok(())
}

pub async fn block_user(state: &AppState, blocker_id: Uuid, target_id: Uuid) -> AppResult<()> {
    if blocker_id == target_id {
        return Err(AppError::BadRequest("Cannot block yourself".into()));
    }
    let (a, b) = if blocker_id < target_id {
        (blocker_id, target_id)
    } else {
        (target_id, blocker_id)
    };
    let mut tx = state.db.begin().await?;
    sqlx::query("DELETE FROM friendships WHERE user_a_id = $1 AND user_b_id = $2")
        .bind(a)
        .bind(b)
        .execute(&mut *tx)
        .await?;
    sqlx::query(
        "UPDATE friend_requests SET status = 'cancelled', updated_at = NOW() WHERE ((sender_id = $1 AND receiver_id = $2) OR (sender_id = $2 AND receiver_id = $1)) AND status = 'pending'",
    )
    .bind(blocker_id)
    .bind(target_id)
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "INSERT INTO blocked_users (blocker_id, blocked_id) VALUES ($1, $2) ON CONFLICT DO NOTHING",
    )
    .bind(blocker_id)
    .bind(target_id)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    state
        .ws_hub
        .send_to_user(blocker_id, &WsEvent::FriendRemoved { user_id: target_id });
    state
        .ws_hub
        .send_to_user(target_id, &WsEvent::FriendRemoved { user_id: blocker_id });
    Ok(())
}

pub async fn unblock_user(db: &PgPool, blocker_id: Uuid, target_id: Uuid) -> AppResult<()> {
    sqlx::query("DELETE FROM blocked_users WHERE blocker_id = $1 AND blocked_id = $2")
        .bind(blocker_id)
        .bind(target_id)
        .execute(db)
        .await?;
    Ok(())
}
