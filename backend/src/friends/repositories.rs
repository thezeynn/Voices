use chrono::{DateTime, Utc};
use sqlx::{FromRow, PgPool};
use uuid::Uuid;
use voices_shared::{FriendRequestDto, UserSummary};

use crate::error::{AppError, AppResult};
use crate::users::repositories::{get_user_summary, UserSummaryRow};

#[derive(Debug, FromRow)]
struct FriendReqRow {
    id: Uuid,
    sender_id: Uuid,
    receiver_id: Uuid,
    status: String,
    created_at: DateTime<Utc>,
}

pub async fn find_user_id_by_username(db: &PgPool, username: &str) -> AppResult<Option<Uuid>> {
    let id = sqlx::query_scalar(
        "SELECT id FROM users WHERE LOWER(username) = LOWER($1) AND is_active = TRUE LIMIT 1",
    )
    .bind(username)
    .fetch_optional(db)
    .await?;
    Ok(id)
}

pub async fn is_blocked_either_way(db: &PgPool, a: Uuid, b: Uuid) -> AppResult<bool> {
    let row: Option<(Uuid,)> = sqlx::query_as(
        "SELECT blocker_id FROM blocked_users WHERE (blocker_id = $1 AND blocked_id = $2) OR (blocker_id = $2 AND blocked_id = $1) LIMIT 1",
    )
    .bind(a)
    .bind(b)
    .fetch_optional(db)
    .await?;
    Ok(row.is_some())
}

pub async fn are_friends(db: &PgPool, u1: Uuid, u2: Uuid) -> AppResult<bool> {
    let (a, b) = if u1 < u2 { (u1, u2) } else { (u2, u1) };
    let row: Option<(Uuid,)> =
        sqlx::query_as("SELECT id FROM friendships WHERE user_a_id = $1 AND user_b_id = $2")
            .bind(a)
            .bind(b)
            .fetch_optional(db)
            .await?;
    Ok(row.is_some())
}

pub async fn has_pending_request(db: &PgPool, u1: Uuid, u2: Uuid) -> AppResult<bool> {
    let row: Option<(Uuid,)> = sqlx::query_as(
        "SELECT id FROM friend_requests WHERE ((sender_id = $1 AND receiver_id = $2) OR (sender_id = $2 AND receiver_id = $1)) AND status = 'pending' LIMIT 1",
    )
    .bind(u1)
    .bind(u2)
    .fetch_optional(db)
    .await?;
    Ok(row.is_some())
}

pub async fn create_friend_request(db: &PgPool, sender_id: Uuid, receiver_id: Uuid) -> AppResult<Uuid> {
    let id = sqlx::query_scalar(
        "INSERT INTO friend_requests (sender_id, receiver_id, status) VALUES ($1, $2, 'pending') RETURNING id",
    )
    .bind(sender_id)
    .bind(receiver_id)
    .fetch_one(db)
    .await?;
    Ok(id)
}

pub async fn get_request_participants(
    db: &PgPool,
    request_id: Uuid,
) -> AppResult<(Uuid, Uuid, String)> {
    let row: Option<(Uuid, Uuid, String)> = sqlx::query_as(
        "SELECT sender_id, receiver_id, status FROM friend_requests WHERE id = $1",
    )
    .bind(request_id)
    .fetch_optional(db)
    .await?;
    row.ok_or_else(|| AppError::NotFound("Friend request not found".into()))
}

pub async fn accept_request_tx(
    db: &PgPool,
    request_id: Uuid,
    sender_id: Uuid,
    receiver_id: Uuid,
) -> AppResult<()> {
    let (a, b) = if sender_id < receiver_id {
        (sender_id, receiver_id)
    } else {
        (receiver_id, sender_id)
    };
    let mut tx = db.begin().await?;
    sqlx::query("UPDATE friend_requests SET status = 'accepted', updated_at = NOW() WHERE id = $1")
        .bind(request_id)
        .execute(&mut *tx)
        .await?;
    sqlx::query(
        "INSERT INTO friendships (user_a_id, user_b_id) VALUES ($1, $2) ON CONFLICT DO NOTHING",
    )
    .bind(a)
    .bind(b)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(())
}

pub async fn update_request_status(db: &PgPool, request_id: Uuid, status: &str) -> AppResult<()> {
    sqlx::query("UPDATE friend_requests SET status = $2, updated_at = NOW() WHERE id = $1")
        .bind(request_id)
        .bind(status)
        .execute(db)
        .await?;
    Ok(())
}

pub async fn get_friend_request_dto(db: &PgPool, request_id: Uuid) -> AppResult<FriendRequestDto> {
    let row = sqlx::query_as::<_, FriendReqRow>(
        "SELECT id, sender_id, receiver_id, status, created_at FROM friend_requests WHERE id = $1",
    )
    .bind(request_id)
    .fetch_optional(db)
    .await?
    .ok_or_else(|| AppError::NotFound("Friend request not found".into()))?;

    let sender = get_user_summary(db, row.sender_id, false).await?;
    let receiver = get_user_summary(db, row.receiver_id, false).await?;
    Ok(FriendRequestDto {
        id: row.id,
        sender,
        receiver,
        status: row.status,
        created_at: row.created_at,
    })
}

pub async fn list_friends(db: &PgPool, user_id: Uuid) -> AppResult<Vec<UserSummary>> {
    let rows = sqlx::query_as::<_, UserSummaryRow>(
        r#"
        SELECT u.id, u.username, u.email, p.display_name, p.bio, p.avatar_url,
               pr.status, pr.custom_status, pr.last_seen_at, us.show_online_status
        FROM friendships f
        JOIN users u ON u.id = CASE WHEN f.user_a_id = $1 THEN f.user_b_id ELSE f.user_a_id END
        JOIN user_profiles p ON p.user_id = u.id
        JOIN user_presence pr ON pr.user_id = u.id
        JOIN user_settings us ON us.user_id = u.id
        WHERE (f.user_a_id = $1 OR f.user_b_id = $1) AND u.is_active = TRUE
        ORDER BY p.display_name ASC
        "#,
    )
    .bind(user_id)
    .fetch_all(db)
    .await?;

    Ok(rows.into_iter().map(|r| r.into_summary(false)).collect())
}

pub async fn list_incoming_requests(
    db: &PgPool,
    user_id: Uuid,
) -> AppResult<Vec<FriendRequestDto>> {
    let rows = sqlx::query_as::<_, FriendReqRow>(
        "SELECT id, sender_id, receiver_id, status, created_at FROM friend_requests WHERE receiver_id = $1 AND status = 'pending' ORDER BY created_at DESC",
    )
    .bind(user_id)
    .fetch_all(db)
    .await?;

    let mut out = Vec::with_capacity(rows.len());
    for row in rows {
        let sender = get_user_summary(db, row.sender_id, false).await?;
        let receiver = get_user_summary(db, row.receiver_id, false).await?;
        out.push(FriendRequestDto {
            id: row.id,
            sender,
            receiver,
            status: row.status,
            created_at: row.created_at,
        });
    }
    Ok(out)
}

pub async fn list_outgoing_requests(
    db: &PgPool,
    user_id: Uuid,
) -> AppResult<Vec<FriendRequestDto>> {
    let rows = sqlx::query_as::<_, FriendReqRow>(
        "SELECT id, sender_id, receiver_id, status, created_at FROM friend_requests WHERE sender_id = $1 AND status = 'pending' ORDER BY created_at DESC",
    )
    .bind(user_id)
    .fetch_all(db)
    .await?;

    let mut out = Vec::with_capacity(rows.len());
    for row in rows {
        let sender = get_user_summary(db, row.sender_id, false).await?;
        let receiver = get_user_summary(db, row.receiver_id, false).await?;
        out.push(FriendRequestDto {
            id: row.id,
            sender,
            receiver,
            status: row.status,
            created_at: row.created_at,
        });
    }
    Ok(out)
}

pub async fn list_blocked_users(db: &PgPool, user_id: Uuid) -> AppResult<Vec<UserSummary>> {
    let rows = sqlx::query_as::<_, UserSummaryRow>(
        r#"
        SELECT u.id, u.username, u.email, p.display_name, p.bio, p.avatar_url,
               pr.status, pr.custom_status, pr.last_seen_at, us.show_online_status
        FROM blocked_users b
        JOIN users u ON u.id = b.blocked_id
        JOIN user_profiles p ON p.user_id = u.id
        JOIN user_presence pr ON pr.user_id = u.id
        JOIN user_settings us ON us.user_id = u.id
        WHERE b.blocker_id = $1
        ORDER BY b.created_at DESC
        "#,
    )
    .bind(user_id)
    .fetch_all(db)
    .await?;

    Ok(rows.into_iter().map(|r| r.into_summary(false)).collect())
}
