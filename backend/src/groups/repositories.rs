use std::collections::{HashMap, HashSet};

use chrono::{DateTime, Utc};
use sqlx::{FromRow, PgPool};
use uuid::Uuid;
use voices_shared::{
    ChannelDto, ChannelType, GroupDetailDto, GroupDto, GroupInvitationDto, GroupMemberDto,
    GroupRole, VoiceParticipantDto,
};

use crate::error::{AppError, AppResult};
use crate::users::repositories::{get_user_summaries, get_user_summary};

pub struct MemberPerms {
    pub role: GroupRole,
    pub can_manage_channels: bool,
    pub can_invite_members: bool,
    pub can_remove_members: bool,
}

#[derive(Debug, FromRow)]
struct GroupRow {
    id: Uuid,
    name: String,
    description: String,
    icon_url: Option<String>,
    owner_id: Uuid,
    my_role: String,
    member_count: i64,
    created_at: DateTime<Utc>,
}

#[derive(Debug, FromRow)]
struct MemberRow {
    user_id: Uuid,
    role: String,
    can_manage_channels: bool,
    can_invite_members: bool,
    can_remove_members: bool,
    joined_at: DateTime<Utc>,
}

#[derive(Debug, FromRow)]
struct ChannelRow {
    id: Uuid,
    group_id: Uuid,
    name: String,
    topic: String,
    channel_type: String,
    position: i32,
    is_private: bool,
    created_at: DateTime<Utc>,
}

#[derive(Debug, FromRow)]
struct VoiceSessionRow {
    user_id: Uuid,
    is_muted: bool,
    is_deafened: bool,
    is_speaking: bool,
    joined_at: DateTime<Utc>,
}

pub async fn ensure_group_member(db: &PgPool, group_id: Uuid, user_id: Uuid) -> AppResult<()> {
    let exists: Option<(Uuid,)> = sqlx::query_as(
        "SELECT user_id FROM group_members WHERE group_id = $1 AND user_id = $2",
    )
    .bind(group_id)
    .bind(user_id)
    .fetch_optional(db)
    .await?;
    if exists.is_none() {
        return Err(AppError::Forbidden("You are not a member of this group".into()));
    }
    Ok(())
}

pub async fn get_member_role(db: &PgPool, group_id: Uuid, user_id: Uuid) -> AppResult<GroupRole> {
    let role: Option<String> = sqlx::query_scalar(
        "SELECT role FROM group_members WHERE group_id = $1 AND user_id = $2",
    )
    .bind(group_id)
    .bind(user_id)
    .fetch_optional(db)
    .await?;
    role.map(|r| GroupRole::from_str_lossy(&r))
        .ok_or_else(|| AppError::Forbidden("You are not a member of this group".into()))
}

pub async fn get_member_perms(
    db: &PgPool,
    group_id: Uuid,
    user_id: Uuid,
) -> AppResult<MemberPerms> {
    let row: Option<(String, bool, bool, bool)> = sqlx::query_as(
        "SELECT role, can_manage_channels, can_invite_members, can_remove_members FROM group_members WHERE group_id = $1 AND user_id = $2",
    )
    .bind(group_id)
    .bind(user_id)
    .fetch_optional(db)
    .await?;

    let (role, can_manage_channels, can_invite_members, can_remove_members) =
        row.ok_or_else(|| AppError::Forbidden("You are not a member of this group".into()))?;

    Ok(MemberPerms {
        role: GroupRole::from_str_lossy(&role),
        can_manage_channels,
        can_invite_members,
        can_remove_members,
    })
}

pub async fn list_group_member_ids(db: &PgPool, group_id: Uuid) -> AppResult<Vec<Uuid>> {
    let ids = sqlx::query_scalar("SELECT user_id FROM group_members WHERE group_id = $1")
        .bind(group_id)
        .fetch_all(db)
        .await?;
    Ok(ids)
}

pub async fn create_group_tx(
    db: &PgPool,
    owner_id: Uuid,
    name: &str,
    description: &str,
    _member_ids: &[Uuid],
) -> AppResult<Uuid> {
    let mut tx = db.begin().await?;
    let group_id: Uuid = sqlx::query_scalar(
        "INSERT INTO groups (name, description, owner_id) VALUES ($1, $2, $3) RETURNING id",
    )
    .bind(name)
    .bind(description)
    .bind(owner_id)
    .fetch_one(&mut *tx)
    .await?;

    sqlx::query(
        "INSERT INTO group_members (group_id, user_id, role, can_manage_channels, can_invite_members, can_remove_members) VALUES ($1, $2, 'owner', TRUE, TRUE, TRUE)",
    )
    .bind(group_id)
    .bind(owner_id)
    .execute(&mut *tx)
    .await?;

    // Create default #sohbet text channel and Sesli Sohbet voice channel
    sqlx::query(
        "INSERT INTO channels (group_id, name, topic, channel_type, position) VALUES ($1, 'sohbet', 'Genel sohbet', 'text', 0), ($1, 'Sesli Sohbet', 'Sesli sohbet', 'voice', 1)",
    )
    .bind(group_id)
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(group_id)
}

pub async fn insert_group_member(db: &PgPool, group_id: Uuid, user_id: Uuid) -> AppResult<()> {
    sqlx::query(
        "INSERT INTO group_members (group_id, user_id, role) VALUES ($1, $2, 'member') ON CONFLICT DO NOTHING",
    )
    .bind(group_id)
    .bind(user_id)
    .execute(db)
    .await?;
    Ok(())
}

pub async fn list_user_groups(db: &PgPool, user_id: Uuid) -> AppResult<Vec<GroupDto>> {
    let rows = sqlx::query_as::<_, GroupRow>(
        r#"
        SELECT g.id, g.name, g.description, g.icon_url, g.owner_id, gm.role AS my_role,
               (SELECT COUNT(*)::BIGINT FROM group_members gm2 WHERE gm2.group_id = g.id) AS member_count,
               g.created_at
        FROM groups g
        JOIN group_members gm ON gm.group_id = g.id AND gm.user_id = $1
        ORDER BY g.created_at ASC
        "#,
    )
    .bind(user_id)
    .fetch_all(db)
    .await?;

    Ok(rows
        .into_iter()
        .map(|r| GroupDto {
            id: r.id,
            name: r.name,
            description: r.description,
            icon_url: r.icon_url,
            owner_id: r.owner_id,
            my_role: GroupRole::from_str_lossy(&r.my_role),
            member_count: r.member_count,
            created_at: r.created_at,
        })
        .collect())
}

pub async fn get_group_dto(db: &PgPool, user_id: Uuid, group_id: Uuid) -> AppResult<GroupDto> {
    let r = sqlx::query_as::<_, GroupRow>(
        r#"
        SELECT g.id, g.name, g.description, g.icon_url, g.owner_id, gm.role AS my_role,
               (SELECT COUNT(*)::BIGINT FROM group_members gm2 WHERE gm2.group_id = g.id) AS member_count,
               g.created_at
        FROM groups g
        JOIN group_members gm ON gm.group_id = g.id AND gm.user_id = $2
        WHERE g.id = $1
        "#,
    )
    .bind(group_id)
    .bind(user_id)
    .fetch_optional(db)
    .await?
    .ok_or_else(|| AppError::NotFound("Group not found".into()))?;

    Ok(GroupDto {
        id: r.id,
        name: r.name,
        description: r.description,
        icon_url: r.icon_url,
        owner_id: r.owner_id,
        my_role: GroupRole::from_str_lossy(&r.my_role),
        member_count: r.member_count,
        created_at: r.created_at,
    })
}

#[derive(Debug, FromRow)]
struct GroupMemberBatchRow {
    group_id: Uuid,
    user_id: Uuid,
    role: String,
    can_manage_channels: bool,
    can_invite_members: bool,
    can_remove_members: bool,
    joined_at: DateTime<Utc>,
}

#[derive(Debug, FromRow)]
struct ChannelMemberMetaRow {
    channel_id: Uuid,
    is_muted: bool,
}

#[derive(Debug, FromRow)]
struct ChannelUnreadRow {
    channel_id: Uuid,
    unread_count: i64,
}

#[derive(Debug, FromRow)]
struct VoiceSessionBatchRow {
    channel_id: Uuid,
    user_id: Uuid,
    is_muted: bool,
    is_deafened: bool,
    is_speaking: bool,
    joined_at: DateTime<Utc>,
}

pub async fn list_group_details(db: &PgPool, user_id: Uuid) -> AppResult<Vec<GroupDetailDto>> {
    let groups = list_user_groups(db, user_id).await?;
    if groups.is_empty() {
        return Ok(Vec::new());
    }

    let group_ids: Vec<Uuid> = groups.iter().map(|g| g.id).collect();
    let (member_rows, chan_rows) = tokio::try_join!(
        async {
            sqlx::query_as::<_, GroupMemberBatchRow>(
                "SELECT group_id, user_id, role, can_manage_channels, can_invite_members, can_remove_members, joined_at FROM group_members WHERE group_id = ANY($1) ORDER BY joined_at ASC",
            )
            .bind(&group_ids)
            .fetch_all(db)
            .await
            .map_err(AppError::from)
        },
        async {
            sqlx::query_as::<_, ChannelRow>(
                "SELECT id, group_id, name, topic, channel_type, position, is_private, created_at FROM channels WHERE group_id = ANY($1) ORDER BY position ASC, created_at ASC",
            )
            .bind(&group_ids)
            .fetch_all(db)
            .await
            .map_err(AppError::from)
        },
    )?;

    let chan_ids: Vec<Uuid> = chan_rows.iter().map(|c| c.id).collect();
    let voice_chan_ids: Vec<Uuid> = chan_rows
        .iter()
        .filter(|c| c.channel_type == "voice")
        .map(|c| c.id)
        .collect();

    let (cm_rows, unread_rows, voice_rows) = if chan_ids.is_empty() {
        (Vec::new(), Vec::new(), Vec::new())
    } else {
        tokio::try_join!(
            async {
                sqlx::query_as::<_, ChannelMemberMetaRow>(
                    "SELECT channel_id, is_muted FROM channel_members WHERE channel_id = ANY($1) AND user_id = $2",
                )
                .bind(&chan_ids)
                .bind(user_id)
                .fetch_all(db)
                .await
                .map_err(AppError::from)
            },
            async {
                sqlx::query_as::<_, ChannelUnreadRow>(
                    r#"
                    SELECT m.channel_id, COUNT(*)::BIGINT AS unread_count
                    FROM messages m
                    LEFT JOIN channel_members cm
                      ON cm.channel_id = m.channel_id AND cm.user_id = $2
                    WHERE m.channel_id = ANY($1)
                      AND m.sender_id <> $2
                      AND m.deleted_at IS NULL
                      AND (cm.last_read_at IS NULL OR m.created_at > cm.last_read_at)
                    GROUP BY m.channel_id
                    "#,
                )
                .bind(&chan_ids)
                .bind(user_id)
                .fetch_all(db)
                .await
                .map_err(AppError::from)
            },
            async {
                if voice_chan_ids.is_empty() {
                    Ok(Vec::new())
                } else {
                    sqlx::query_as::<_, VoiceSessionBatchRow>(
                        "SELECT channel_id, user_id, is_muted, is_deafened, is_speaking, joined_at FROM voice_sessions WHERE channel_id = ANY($1) AND left_at IS NULL ORDER BY joined_at ASC",
                    )
                    .bind(&voice_chan_ids)
                    .fetch_all(db)
                    .await
                    .map_err(AppError::from)
                }
            },
        )?
    };

    let mut seen_users = HashSet::new();
    let mut all_user_ids = Vec::new();
    for m in &member_rows {
        if seen_users.insert(m.user_id) {
            all_user_ids.push(m.user_id);
        }
    }
    for v in &voice_rows {
        if seen_users.insert(v.user_id) {
            all_user_ids.push(v.user_id);
        }
    }
    let user_map = get_user_summaries(db, &all_user_ids).await?;

    let mut members_by_group: HashMap<Uuid, Vec<GroupMemberDto>> = HashMap::new();
    for m in member_rows {
        if let Some(user) = user_map.get(&m.user_id).cloned() {
            members_by_group.entry(m.group_id).or_default().push(GroupMemberDto {
                user,
                role: GroupRole::from_str_lossy(&m.role),
                can_manage_channels: m.can_manage_channels,
                can_invite_members: m.can_invite_members,
                can_remove_members: m.can_remove_members,
                joined_at: m.joined_at,
            });
        }
    }

    let muted_map: HashMap<Uuid, bool> = cm_rows
        .into_iter()
        .map(|r| (r.channel_id, r.is_muted))
        .collect();
    let unread_map: HashMap<Uuid, i64> = unread_rows
        .into_iter()
        .map(|r| (r.channel_id, r.unread_count))
        .collect();

    let mut voice_by_chan: HashMap<Uuid, Vec<VoiceParticipantDto>> = HashMap::new();
    for v in voice_rows {
        if let Some(user) = user_map.get(&v.user_id).cloned() {
            voice_by_chan.entry(v.channel_id).or_default().push(VoiceParticipantDto {
                user,
                is_muted: v.is_muted,
                is_deafened: v.is_deafened,
                is_speaking: v.is_speaking,
                joined_at: v.joined_at,
            });
        }
    }

    let mut chans_by_group: HashMap<Uuid, Vec<ChannelDto>> = HashMap::new();
    for c in chan_rows {
        let unread_count = unread_map.get(&c.id).copied().unwrap_or(0);
        let is_muted = muted_map.get(&c.id).copied().unwrap_or(false);
        let voice_participants = voice_by_chan.remove(&c.id).unwrap_or_default();
        chans_by_group.entry(c.group_id).or_default().push(ChannelDto {
            id: c.id,
            group_id: c.group_id,
            name: c.name,
            topic: c.topic,
            channel_type: ChannelType::from_str_lossy(&c.channel_type),
            position: c.position,
            is_private: c.is_private,
            unread_count,
            is_muted,
            voice_participants,
            created_at: c.created_at,
        });
    }

    let mut out = Vec::with_capacity(groups.len());
    for g in groups {
        let members = members_by_group.remove(&g.id).unwrap_or_default();
        let channels = chans_by_group.remove(&g.id).unwrap_or_default();
        out.push(GroupDetailDto {
            group: g,
            members,
            channels,
        });
    }
    Ok(out)
}

pub async fn get_group_detail(
    db: &PgPool,
    user_id: Uuid,
    group_id: Uuid,
) -> AppResult<GroupDetailDto> {
    let group = get_group_dto(db, user_id, group_id).await?;

    let member_rows = sqlx::query_as::<_, MemberRow>(
        "SELECT user_id, role, can_manage_channels, can_invite_members, can_remove_members, joined_at FROM group_members WHERE group_id = $1 ORDER BY joined_at ASC",
    )
    .bind(group_id)
    .fetch_all(db)
    .await?;

    let mut members = Vec::with_capacity(member_rows.len());
    for m in member_rows {
        let user = get_user_summary(db, m.user_id, false).await?;
        members.push(GroupMemberDto {
            user,
            role: GroupRole::from_str_lossy(&m.role),
            can_manage_channels: m.can_manage_channels,
            can_invite_members: m.can_invite_members,
            can_remove_members: m.can_remove_members,
            joined_at: m.joined_at,
        });
    }

    let chan_rows = sqlx::query_as::<_, ChannelRow>(
        "SELECT id, group_id, name, topic, channel_type, position, is_private, created_at FROM channels WHERE group_id = $1 ORDER BY position ASC, created_at ASC",
    )
    .bind(group_id)
    .fetch_all(db)
    .await?;

    let mut channels = Vec::with_capacity(chan_rows.len());
    for c in chan_rows {
        channels.push(hydrate_channel(db, c, user_id).await?);
    }

    Ok(GroupDetailDto {
        group,
        members,
        channels,
    })
}

pub async fn insert_channel(
    db: &PgPool,
    group_id: Uuid,
    name: &str,
    topic: &str,
    channel_type: &str,
    is_private: bool,
) -> AppResult<Uuid> {
    let next_pos: i32 = sqlx::query_scalar(
        "SELECT COALESCE(MAX(position) + 1, 0) FROM channels WHERE group_id = $1",
    )
    .bind(group_id)
    .fetch_one(db)
    .await?;

    let id = sqlx::query_scalar(
        "INSERT INTO channels (group_id, name, topic, channel_type, position, is_private) VALUES ($1, $2, $3, $4, $5, $6) RETURNING id",
    )
    .bind(group_id)
    .bind(name)
    .bind(topic)
    .bind(channel_type)
    .bind(next_pos)
    .bind(is_private)
    .fetch_one(db)
    .await
    .map_err(|e| AppError::Conflict(format!("Channel name already exists or invalid: {e}")))?;

    Ok(id)
}

pub async fn get_channel_dto(
    db: &PgPool,
    channel_id: Uuid,
    user_id: Uuid,
) -> AppResult<ChannelDto> {
    let row = sqlx::query_as::<_, ChannelRow>(
        "SELECT id, group_id, name, topic, channel_type, position, is_private, created_at FROM channels WHERE id = $1",
    )
    .bind(channel_id)
    .fetch_optional(db)
    .await?
    .ok_or_else(|| AppError::NotFound("Channel not found".into()))?;

    hydrate_channel(db, row, user_id).await
}

async fn hydrate_channel(
    db: &PgPool,
    c: ChannelRow,
    user_id: Uuid,
) -> AppResult<ChannelDto> {
    let cm: Option<(Option<DateTime<Utc>>, bool)> = sqlx::query_as(
        "SELECT last_read_at, is_muted FROM channel_members WHERE channel_id = $1 AND user_id = $2",
    )
    .bind(c.id)
    .bind(user_id)
    .fetch_optional(db)
    .await?;

    let (last_read_at, is_muted) = cm.unwrap_or((None, false));

    let unread_count: i64 = sqlx::query_scalar(
        r#"
        SELECT COUNT(*)::BIGINT
        FROM messages
        WHERE channel_id = $1
          AND sender_id <> $2
          AND deleted_at IS NULL
          AND ($3::timestamptz IS NULL OR created_at > $3)
        "#,
    )
    .bind(c.id)
    .bind(user_id)
    .bind(last_read_at)
    .fetch_one(db)
    .await?;

    let voice_participants = if c.channel_type == "voice" {
        let vrows = sqlx::query_as::<_, VoiceSessionRow>(
            "SELECT user_id, is_muted, is_deafened, is_speaking, joined_at FROM voice_sessions WHERE channel_id = $1 AND left_at IS NULL ORDER BY joined_at ASC",
        )
        .bind(c.id)
        .fetch_all(db)
        .await?;
        let mut vp = Vec::with_capacity(vrows.len());
        for v in vrows {
            let user = get_user_summary(db, v.user_id, false).await?;
            vp.push(VoiceParticipantDto {
                user,
                is_muted: v.is_muted,
                is_deafened: v.is_deafened,
                is_speaking: v.is_speaking,
                joined_at: v.joined_at,
            });
        }
        vp
    } else {
        Vec::new()
    };

    Ok(ChannelDto {
        id: c.id,
        group_id: c.group_id,
        name: c.name,
        topic: c.topic,
        channel_type: ChannelType::from_str_lossy(&c.channel_type),
        position: c.position,
        is_private: c.is_private,
        unread_count,
        is_muted,
        voice_participants,
        created_at: c.created_at,
    })
}

#[derive(Debug, FromRow)]
struct GroupInvitationRow {
    id: Uuid,
    group_id: Uuid,
    group_name: String,
    inviter_id: Uuid,
    status: String,
    created_at: DateTime<Utc>,
}

pub async fn is_group_member(db: &PgPool, group_id: Uuid, user_id: Uuid) -> AppResult<bool> {
    let exists: Option<(Uuid,)> = sqlx::query_as(
        "SELECT user_id FROM group_members WHERE group_id = $1 AND user_id = $2",
    )
    .bind(group_id)
    .bind(user_id)
    .fetch_optional(db)
    .await?;
    Ok(exists.is_some())
}

pub async fn has_pending_invitation(db: &PgPool, group_id: Uuid, invitee_id: Uuid) -> AppResult<bool> {
    let exists: Option<(Uuid,)> = sqlx::query_as(
        "SELECT id FROM group_invitations WHERE group_id = $1 AND invitee_id = $2 AND status = 'pending'",
    )
    .bind(group_id)
    .bind(invitee_id)
    .fetch_optional(db)
    .await?;
    Ok(exists.is_some())
}

pub async fn create_group_invitation(
    db: &PgPool,
    group_id: Uuid,
    inviter_id: Uuid,
    invitee_id: Uuid,
) -> AppResult<Uuid> {
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO group_invitations (group_id, inviter_id, invitee_id) VALUES ($1, $2, $3) RETURNING id",
    )
    .bind(group_id)
    .bind(inviter_id)
    .bind(invitee_id)
    .fetch_one(db)
    .await?;
    Ok(id)
}

pub async fn get_group_invitation_dto(db: &PgPool, invitation_id: Uuid) -> AppResult<GroupInvitationDto> {
    let row = sqlx::query_as::<_, GroupInvitationRow>(
        r#"
        SELECT gi.id, gi.group_id, g.name AS group_name, gi.inviter_id, gi.status, gi.created_at
        FROM group_invitations gi
        JOIN groups g ON g.id = gi.group_id
        WHERE gi.id = $1
        "#,
    )
    .bind(invitation_id)
    .fetch_optional(db)
    .await?
    .ok_or_else(|| AppError::NotFound("Grup daveti bulunamadı".into()))?;

    let inviter = get_user_summary(db, row.inviter_id, false).await?;
    Ok(GroupInvitationDto {
        id: row.id,
        group_id: row.group_id,
        group_name: row.group_name,
        inviter,
        status: row.status,
        created_at: row.created_at,
    })
}

pub async fn list_incoming_invitations(db: &PgPool, user_id: Uuid) -> AppResult<Vec<GroupInvitationDto>> {
    let rows = sqlx::query_as::<_, GroupInvitationRow>(
        r#"
        SELECT gi.id, gi.group_id, g.name AS group_name, gi.inviter_id, gi.status, gi.created_at
        FROM group_invitations gi
        JOIN groups g ON g.id = gi.group_id
        WHERE gi.invitee_id = $1 AND gi.status = 'pending'
        ORDER BY gi.created_at DESC
        "#,
    )
    .bind(user_id)
    .fetch_all(db)
    .await?;

    let mut out = Vec::with_capacity(rows.len());
    for r in rows {
        let inviter = get_user_summary(db, r.inviter_id, false).await?;
        out.push(GroupInvitationDto {
            id: r.id,
            group_id: r.group_id,
            group_name: r.group_name,
            inviter,
            status: r.status,
            created_at: r.created_at,
        });
    }
    Ok(out)
}

pub async fn get_invitation_details(
    db: &PgPool,
    invitation_id: Uuid,
) -> AppResult<(Uuid, Uuid, String)> {
    sqlx::query_as::<_, (Uuid, Uuid, String)>(
        "SELECT group_id, invitee_id, status FROM group_invitations WHERE id = $1",
    )
    .bind(invitation_id)
    .fetch_optional(db)
    .await?
    .ok_or_else(|| AppError::NotFound("Grup daveti bulunamadı".into()))
}

pub async fn accept_invitation_tx(
    db: &PgPool,
    invitation_id: Uuid,
    group_id: Uuid,
    invitee_id: Uuid,
) -> AppResult<()> {
    let mut tx = db.begin().await?;
    sqlx::query("UPDATE group_invitations SET status = 'accepted', updated_at = NOW() WHERE id = $1")
        .bind(invitation_id)
        .execute(&mut *tx)
        .await?;

    sqlx::query(
        "INSERT INTO group_members (group_id, user_id, role) VALUES ($1, $2, 'member') ON CONFLICT DO NOTHING",
    )
    .bind(group_id)
    .bind(invitee_id)
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(())
}

pub async fn reject_invitation(db: &PgPool, invitation_id: Uuid) -> AppResult<()> {
    sqlx::query("UPDATE group_invitations SET status = 'rejected', updated_at = NOW() WHERE id = $1")
        .bind(invitation_id)
        .execute(db)
        .await?;
    Ok(())
}
