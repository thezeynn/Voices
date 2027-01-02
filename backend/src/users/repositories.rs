use chrono::{DateTime, Utc};
use sqlx::{FromRow, PgPool};
use uuid::Uuid;
use voices_shared::{FriendState, PresenceStatus, UserSearchResult, UserSettingsDto, UserSummary};

use crate::error::{AppError, AppResult};

#[derive(Debug, FromRow)]
pub struct UserSummaryRow {
    pub id: Uuid,
    pub username: String,
    pub email: String,
    pub display_name: String,
    pub bio: String,
    pub avatar_url: Option<String>,
    pub status: String,
    pub custom_status: String,
    pub last_seen_at: DateTime<Utc>,
    pub show_online_status: bool,
}

impl UserSummaryRow {
    pub fn into_summary(self, include_email: bool) -> UserSummary {
        let raw_status = PresenceStatus::from_str_lossy(&self.status);
        let visible_status = if !include_email && (!self.show_online_status || raw_status == PresenceStatus::Invisible) {
            PresenceStatus::Offline
        } else {
            raw_status
        };

        UserSummary {
            id: self.id,
            username: self.username,
            email: if include_email { Some(self.email) } else { None },
            display_name: self.display_name,
            bio: self.bio,
            avatar_url: self.avatar_url,
            status: visible_status,
            custom_status: self.custom_status,
            last_seen_at: self.last_seen_at,
        }
    }
}

#[derive(Debug, FromRow)]
struct SettingsRow {
    theme: String,
    notify_direct_messages: bool,
    notify_group_messages: bool,
    notify_friend_requests: bool,
    notify_mentions: bool,
    notify_voice_activity: bool,
    allow_friend_requests_from: String,
    allow_dm_from_non_friends: bool,
    show_online_status: bool,
}

pub async fn get_user_summary(
    db: &PgPool,
    user_id: Uuid,
    include_email: bool,
) -> AppResult<UserSummary> {
    let row = sqlx::query_as::<_, UserSummaryRow>(
        r#"
        SELECT u.id, u.username, u.email, p.display_name, p.bio, p.avatar_url,
               CASE WHEN $2 THEN COALESCE(pr.preferred_status, pr.status) ELSE pr.status END AS status,
               pr.custom_status, pr.last_seen_at, us.show_online_status
        FROM users u
        JOIN user_profiles p ON p.user_id = u.id
        JOIN user_presence pr ON pr.user_id = u.id
        JOIN user_settings us ON us.user_id = u.id
        WHERE u.id = $1 AND u.is_active = TRUE
        "#,
    )
    .bind(user_id)
    .bind(include_email)
    .fetch_optional(db)
    .await?
    .ok_or_else(|| AppError::NotFound("User not found".into()))?;

    Ok(row.into_summary(include_email))
}

/// Batch-fetches public user summaries for a slice of user IDs in a single query.
pub async fn get_user_summaries(
    db: &PgPool,
    user_ids: &[Uuid],
) -> AppResult<std::collections::HashMap<Uuid, UserSummary>> {
    if user_ids.is_empty() {
        return Ok(std::collections::HashMap::new());
    }
    let rows = sqlx::query_as::<_, UserSummaryRow>(
        r#"
        SELECT u.id, u.username, u.email, p.display_name, p.bio, p.avatar_url,
               pr.status AS status,
               pr.custom_status, pr.last_seen_at, us.show_online_status
        FROM users u
        JOIN user_profiles p ON p.user_id = u.id
        JOIN user_presence pr ON pr.user_id = u.id
        JOIN user_settings us ON us.user_id = u.id
        WHERE u.id = ANY($1)
        "#,
    )
    .bind(user_ids)
    .fetch_all(db)
    .await?;

    Ok(rows
        .into_iter()
        .map(|r| {
            let id = r.id;
            (id, r.into_summary(false))
        })
        .collect())
}

pub async fn update_profile(
    db: &PgPool,
    user_id: Uuid,
    display_name: Option<&str>,
    bio: Option<&str>,
) -> AppResult<()> {
    sqlx::query(
        r#"
        UPDATE user_profiles
        SET display_name = COALESCE($2, display_name),
            bio = COALESCE($3, bio),
            updated_at = NOW()
        WHERE user_id = $1
        "#,
    )
    .bind(user_id)
    .bind(display_name)
    .bind(bio)
    .execute(db)
    .await?;
    Ok(())
}

pub async fn username_taken(db: &PgPool, username: &str, exclude_id: Uuid) -> AppResult<bool> {
    let exists: Option<Uuid> = sqlx::query_scalar(
        "SELECT id FROM users WHERE LOWER(username) = LOWER($1) AND id <> $2 LIMIT 1",
    )
    .bind(username)
    .bind(exclude_id)
    .fetch_optional(db)
    .await?;
    Ok(exists.is_some())
}

pub async fn email_taken(db: &PgPool, email: &str, exclude_id: Uuid) -> AppResult<bool> {
    let exists: Option<Uuid> = sqlx::query_scalar(
        "SELECT id FROM users WHERE LOWER(email) = LOWER($1) AND id <> $2 LIMIT 1",
    )
    .bind(email)
    .bind(exclude_id)
    .fetch_optional(db)
    .await?;
    Ok(exists.is_some())
}

pub async fn get_user_settings(db: &PgPool, user_id: Uuid) -> AppResult<UserSettingsDto> {
    let row = sqlx::query_as::<_, SettingsRow>(
        r#"
        SELECT theme, notify_direct_messages, notify_group_messages, notify_friend_requests,
               notify_mentions, notify_voice_activity, allow_friend_requests_from,
               allow_dm_from_non_friends, show_online_status
        FROM user_settings
        WHERE user_id = $1
        "#,
    )
    .bind(user_id)
    .fetch_optional(db)
    .await?
    .ok_or_else(|| AppError::NotFound("Settings not found".into()))?;

    Ok(UserSettingsDto {
        theme: row.theme,
        notify_direct_messages: row.notify_direct_messages,
        notify_group_messages: row.notify_group_messages,
        notify_friend_requests: row.notify_friend_requests,
        notify_mentions: row.notify_mentions,
        notify_voice_activity: row.notify_voice_activity,
        allow_friend_requests_from: row.allow_friend_requests_from,
        allow_dm_from_non_friends: row.allow_dm_from_non_friends,
        show_online_status: row.show_online_status,
    })
}

pub async fn update_user_settings(
    db: &PgPool,
    user_id: Uuid,
    s: &UserSettingsDto,
) -> AppResult<()> {
    sqlx::query(
        r#"
        UPDATE user_settings
        SET theme = $2,
            notify_direct_messages = $3,
            notify_group_messages = $4,
            notify_friend_requests = $5,
            notify_mentions = $6,
            notify_voice_activity = $7,
            allow_friend_requests_from = $8,
            allow_dm_from_non_friends = $9,
            show_online_status = $10,
            updated_at = NOW()
        WHERE user_id = $1
        "#,
    )
    .bind(user_id)
    .bind(&s.theme)
    .bind(s.notify_direct_messages)
    .bind(s.notify_group_messages)
    .bind(s.notify_friend_requests)
    .bind(s.notify_mentions)
    .bind(s.notify_voice_activity)
    .bind(&s.allow_friend_requests_from)
    .bind(s.allow_dm_from_non_friends)
    .bind(s.show_online_status)
    .execute(db)
    .await?;
    Ok(())
}

pub async fn search_users(
    db: &PgPool,
    requester_id: Uuid,
    query: &str,
    limit: i64,
) -> AppResult<Vec<UserSearchResult>> {
    let pattern = format!("%{}%", query.replace('%', "\\%").replace('_', "\\_"));
    let rows = sqlx::query_as::<_, UserSummaryRow>(
        r#"
        SELECT u.id, u.username, u.email, p.display_name, p.bio, p.avatar_url,
               pr.status, pr.custom_status, pr.last_seen_at, us.show_online_status
        FROM users u
        JOIN user_profiles p ON p.user_id = u.id
        JOIN user_presence pr ON pr.user_id = u.id
        JOIN user_settings us ON us.user_id = u.id
        WHERE u.id <> $1
          AND u.is_active = TRUE
          AND (LOWER(u.username) LIKE LOWER($2) ESCAPE '\' OR LOWER(p.display_name) LIKE LOWER($2) ESCAPE '\')
          AND NOT EXISTS (
              SELECT 1 FROM blocked_users b
              WHERE (b.blocker_id = u.id AND b.blocked_id = $1)
          )
        ORDER BY CASE WHEN LOWER(u.username) = LOWER($3) THEN 0 ELSE 1 END, u.username ASC
        LIMIT $4
        "#,
    )
    .bind(requester_id)
    .bind(&pattern)
    .bind(query)
    .bind(limit)
    .fetch_all(db)
    .await?;

    let mut results = Vec::with_capacity(rows.len());
    for row in rows {
        let target_id = row.id;
        let friend_state = compute_friend_state(db, requester_id, target_id).await?;
        results.push(UserSearchResult {
            user: row.into_summary(false),
            friend_state,
        });
    }
    Ok(results)
}

pub async fn compute_friend_state(
    db: &PgPool,
    me: Uuid,
    other: Uuid,
) -> AppResult<FriendState> {
    let blocked: Option<(Uuid,)> = sqlx::query_as(
        "SELECT blocker_id FROM blocked_users WHERE blocker_id = $1 AND blocked_id = $2",
    )
    .bind(me)
    .bind(other)
    .fetch_optional(db)
    .await?;
    if blocked.is_some() {
        return Ok(FriendState::Blocked);
    }

    let (a, b) = if me < other { (me, other) } else { (other, me) };
    let is_friend: Option<(Uuid,)> = sqlx::query_as(
        "SELECT id FROM friendships WHERE user_a_id = $1 AND user_b_id = $2",
    )
    .bind(a)
    .bind(b)
    .fetch_optional(db)
    .await?;
    if is_friend.is_some() {
        return Ok(FriendState::Friends);
    }

    let pending: Option<(Uuid,)> = sqlx::query_as(
        "SELECT sender_id FROM friend_requests WHERE ((sender_id = $1 AND receiver_id = $2) OR (sender_id = $2 AND receiver_id = $1)) AND status = 'pending' LIMIT 1",
    )
    .bind(me)
    .bind(other)
    .fetch_optional(db)
    .await?;

    Ok(match pending {
        Some((sender_id,)) if sender_id == me => FriendState::PendingOutgoing,
        Some(_) => FriendState::PendingIncoming,
        None => FriendState::None,
    })
}
