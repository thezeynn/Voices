use sqlx::PgPool;
use uuid::Uuid;
use voices_shared::{
    ChannelDto, CreateChannelRequest, CreateGroupRequest, GroupDetailDto, GroupDto,
    GroupInvitationDto, GroupRole, TransferOwnershipRequest, UpdateGroupRequest,
    UpdateMemberRoleRequest, WsEvent,
};

use crate::error::{AppError, AppResult};
use crate::groups::repositories;
use crate::notifications::services as notif_service;
use crate::users::repositories as user_repo;
use crate::AppState;

pub async fn list_groups(db: &PgPool, user_id: Uuid) -> AppResult<Vec<GroupDto>> {
    repositories::list_user_groups(db, user_id).await
}

pub async fn list_group_details(db: &PgPool, user_id: Uuid) -> AppResult<Vec<GroupDetailDto>> {
    repositories::list_group_details(db, user_id).await
}

pub async fn create_group(
    state: &AppState,
    owner_id: Uuid,
    req: CreateGroupRequest,
) -> AppResult<GroupDetailDto> {
    let name = req.name.trim();
    let description = req.description.unwrap_or_default().trim().to_string();

    let group_id =
        repositories::create_group_tx(&state.db, owner_id, name, &description, &req.member_ids)
            .await?;

    let detail = repositories::get_group_detail(&state.db, owner_id, group_id).await?;

    for &member_id in &req.member_ids {
        if member_id != owner_id {
            let _ = invite_member(state, owner_id, group_id, member_id).await;
        }
    }

    Ok(detail)
}

pub async fn get_group_detail(
    db: &PgPool,
    user_id: Uuid,
    group_id: Uuid,
) -> AppResult<GroupDetailDto> {
    repositories::ensure_group_member(db, group_id, user_id).await?;
    repositories::get_group_detail(db, user_id, group_id).await
}

pub async fn update_group(
    db: &PgPool,
    user_id: Uuid,
    group_id: Uuid,
    req: UpdateGroupRequest,
) -> AppResult<GroupDto> {
    let role = repositories::get_member_role(db, group_id, user_id).await?;
    if !matches!(role, GroupRole::Owner | GroupRole::Admin) {
        return Err(AppError::Forbidden(
            "Only group owner or admins can edit group information".into(),
        ));
    }

    sqlx::query(
        "UPDATE groups SET name = COALESCE($2, name), description = COALESCE($3, description), updated_at = NOW() WHERE id = $1",
    )
    .bind(group_id)
    .bind(req.name.as_deref().map(str::trim))
    .bind(req.description.as_deref().map(str::trim))
    .execute(db)
    .await?;

    repositories::get_group_dto(db, user_id, group_id).await
}

pub async fn delete_group(state: &AppState, user_id: Uuid, group_id: Uuid) -> AppResult<()> {
    let role = repositories::get_member_role(&state.db, group_id, user_id).await?;
    if role != GroupRole::Owner {
        return Err(AppError::Forbidden(
            "Only the group owner can delete the group".into(),
        ));
    }
    let members = repositories::list_group_member_ids(&state.db, group_id).await?;
    sqlx::query("DELETE FROM groups WHERE id = $1")
        .bind(group_id)
        .execute(&state.db)
        .await?;
    state
        .ws_hub
        .send_to_users(&members, &WsEvent::GroupDeleted { group_id });
    Ok(())
}

pub async fn add_member(
    state: &AppState,
    actor_id: Uuid,
    group_id: Uuid,
    target_user_id: Uuid,
) -> AppResult<()> {
    invite_member(state, actor_id, group_id, target_user_id).await?;
    Ok(())
}

pub async fn invite_member(
    state: &AppState,
    actor_id: Uuid,
    group_id: Uuid,
    target_user_id: Uuid,
) -> AppResult<GroupInvitationDto> {
    if actor_id == target_user_id {
        return Err(AppError::BadRequest("Kendini gruba davet edemezsin".into()));
    }

    let perms = repositories::get_member_perms(&state.db, group_id, actor_id).await?;
    if !matches!(perms.role, GroupRole::Owner | GroupRole::Admin) && !perms.can_invite_members {
        return Err(AppError::Forbidden(
            "Üye davet etme yetkiniz yok".into(),
        ));
    }

    if repositories::is_group_member(&state.db, group_id, target_user_id).await? {
        return Err(AppError::Conflict("Kullanıcı zaten bu grubun üyesi".into()));
    }

    if repositories::has_pending_invitation(&state.db, group_id, target_user_id).await? {
        return Err(AppError::Conflict("Bu kullanıcıya zaten bekleyen bir grup daveti var".into()));
    }

    let inv_id =
        repositories::create_group_invitation(&state.db, group_id, actor_id, target_user_id)
            .await?;
    let dto = repositories::get_group_invitation_dto(&state.db, inv_id).await?;

    state
        .ws_hub
        .send_to_user(target_user_id, &WsEvent::GroupInvited(dto.clone()));

    let _ = notif_service::create_and_push(
        state,
        target_user_id,
        "group_invite",
        "Grup Daveti",
        &format!(
            "{} (@{}) seni '{}' grubuna davet etti",
            dto.inviter.display_name, dto.inviter.username, dto.group_name
        ),
        Some(inv_id),
    )
    .await;

    Ok(dto)
}

pub async fn list_invitations(db: &PgPool, user_id: Uuid) -> AppResult<Vec<GroupInvitationDto>> {
    repositories::list_incoming_invitations(db, user_id).await
}

pub async fn accept_invitation(
    state: &AppState,
    user_id: Uuid,
    invitation_id: Uuid,
) -> AppResult<GroupDto> {
    let (group_id, invitee_id, status) =
        repositories::get_invitation_details(&state.db, invitation_id).await?;
    if invitee_id != user_id {
        return Err(AppError::Forbidden(
            "Bu daveti yalnızca davet edilen kişi kabul edebilir".into(),
        ));
    }
    if status != "pending" {
        return Err(AppError::BadRequest("Grup daveti artık beklemede değil".into()));
    }

    repositories::accept_invitation_tx(&state.db, invitation_id, group_id, invitee_id).await?;

    let user = user_repo::get_user_summary(&state.db, invitee_id, false).await?;
    let members = repositories::list_group_member_ids(&state.db, group_id).await?;
    state.ws_hub.send_to_users(
        &members,
        &WsEvent::GroupMemberAdded { group_id, user },
    );

    let group_dto = repositories::get_group_dto(&state.db, invitee_id, group_id).await?;
    state
        .ws_hub
        .send_to_user(invitee_id, &WsEvent::GroupCreated(group_dto.clone()));

    Ok(group_dto)
}

pub async fn reject_invitation(
    db: &PgPool,
    user_id: Uuid,
    invitation_id: Uuid,
) -> AppResult<()> {
    let (_group_id, invitee_id, status) =
        repositories::get_invitation_details(db, invitation_id).await?;
    if invitee_id != user_id {
        return Err(AppError::Forbidden(
            "Bu daveti yalnızca davet edilen kişi reddedebilir".into(),
        ));
    }
    if status != "pending" {
        return Err(AppError::BadRequest("Grup daveti artık beklemede değil".into()));
    }
    repositories::reject_invitation(db, invitation_id).await
}

pub async fn update_member_role(
    db: &PgPool,
    actor_id: Uuid,
    group_id: Uuid,
    target_user_id: Uuid,
    req: UpdateMemberRoleRequest,
) -> AppResult<()> {
    let actor_role = repositories::get_member_role(db, group_id, actor_id).await?;
    if actor_role != GroupRole::Owner {
        return Err(AppError::Forbidden(
            "Only the group owner can change member roles".into(),
        ));
    }
    if req.role == GroupRole::Owner {
        return Err(AppError::BadRequest(
            "Use transfer-ownership to assign a new owner".into(),
        ));
    }
    if actor_id == target_user_id {
        return Err(AppError::BadRequest("Cannot change your own owner role".into()));
    }

    let is_admin = req.role == GroupRole::Admin;
    sqlx::query(
        r#"
        UPDATE group_members
        SET role = $3,
            can_manage_channels = COALESCE($4, $6),
            can_invite_members = COALESCE($5, $6),
            can_remove_members = COALESCE($7, $6)
        WHERE group_id = $1 AND user_id = $2
        "#,
    )
    .bind(group_id)
    .bind(target_user_id)
    .bind(req.role.as_str())
    .bind(req.can_manage_channels)
    .bind(req.can_invite_members)
    .bind(is_admin)
    .bind(req.can_remove_members)
    .execute(db)
    .await?;

    Ok(())
}

pub async fn remove_member(
    state: &AppState,
    actor_id: Uuid,
    group_id: Uuid,
    target_user_id: Uuid,
) -> AppResult<()> {
    let target_role = repositories::get_member_role(&state.db, group_id, target_user_id).await?;
    if target_role == GroupRole::Owner {
        return Err(AppError::BadRequest(
            "Group owner cannot leave or be removed; transfer ownership or delete the group".into(),
        ));
    }

    if actor_id != target_user_id {
        let perms = repositories::get_member_perms(&state.db, group_id, actor_id).await?;
        if !matches!(perms.role, GroupRole::Owner | GroupRole::Admin) && !perms.can_remove_members {
            return Err(AppError::Forbidden(
                "You do not have permission to remove members".into(),
            ));
        }
        if perms.role == GroupRole::Admin && target_role == GroupRole::Admin {
            return Err(AppError::Forbidden(
                "Admins cannot remove other admins".into(),
            ));
        }
    }

    let members = repositories::list_group_member_ids(&state.db, group_id).await?;
    sqlx::query("DELETE FROM group_members WHERE group_id = $1 AND user_id = $2")
        .bind(group_id)
        .bind(target_user_id)
        .execute(&state.db)
        .await?;

    state.ws_hub.send_to_users(
        &members,
        &WsEvent::GroupMemberRemoved {
            group_id,
            user_id: target_user_id,
        },
    );
    Ok(())
}

pub async fn transfer_ownership(
    db: &PgPool,
    actor_id: Uuid,
    group_id: Uuid,
    new_owner_id: Uuid,
) -> AppResult<()> {
    let actor_role = repositories::get_member_role(db, group_id, actor_id).await?;
    if actor_role != GroupRole::Owner {
        return Err(AppError::Forbidden(
            "Only the current owner can transfer ownership".into(),
        ));
    }
    repositories::ensure_group_member(db, group_id, new_owner_id).await?;

    let mut tx = db.begin().await?;
    sqlx::query("UPDATE groups SET owner_id = $2, updated_at = NOW() WHERE id = $1")
        .bind(group_id)
        .bind(new_owner_id)
        .execute(&mut *tx)
        .await?;
    sqlx::query(
        "UPDATE group_members SET role = 'admin', can_manage_channels = TRUE, can_invite_members = TRUE, can_remove_members = TRUE WHERE group_id = $1 AND user_id = $2",
    )
    .bind(group_id)
    .bind(actor_id)
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "UPDATE group_members SET role = 'owner', can_manage_channels = TRUE, can_invite_members = TRUE, can_remove_members = TRUE WHERE group_id = $1 AND user_id = $2",
    )
    .bind(group_id)
    .bind(new_owner_id)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(())
}

pub async fn create_channel(
    state: &AppState,
    actor_id: Uuid,
    group_id: Uuid,
    req: CreateChannelRequest,
) -> AppResult<ChannelDto> {
    let perms = repositories::get_member_perms(&state.db, group_id, actor_id).await?;
    if !matches!(perms.role, GroupRole::Owner | GroupRole::Admin) && !perms.can_manage_channels {
        return Err(AppError::Forbidden(
            "You do not have permission to create channels".into(),
        ));
    }

    let raw_name = req.name.trim();
    let base_name = if raw_name.is_empty() {
        match req.channel_type {
            voices_shared::ChannelType::Text => "sohbet".to_string(),
            voices_shared::ChannelType::Voice => "Sesli Sohbet".to_string(),
        }
    } else {
        if raw_name.chars().count() > 24 {
            return Err(AppError::BadRequest(
                "Oda adı en fazla 24 karakter olabilir".into(),
            ));
        }
        raw_name.to_string()
    };

    let existing_names: Vec<String> = sqlx::query_scalar(
        "SELECT LOWER(name) FROM channels WHERE group_id = $1",
    )
    .bind(group_id)
    .fetch_all(&state.db)
    .await?;

    let mut name = base_name.clone();
    if existing_names.contains(&name.to_lowercase()) {
        let mut idx = 2u32;
        loop {
            let suffix = format!(" ({idx})");
            let max_base_chars = 24usize.saturating_sub(suffix.chars().count());
            let trimmed_base: String = base_name.chars().take(max_base_chars).collect();
            let candidate = format!("{trimmed_base}{suffix}");
            if !existing_names.contains(&candidate.to_lowercase()) {
                name = candidate;
                break;
            }
            idx += 1;
        }
    }

    let topic = req.topic.unwrap_or_default().trim().to_string();
    let channel_id = repositories::insert_channel(
        &state.db,
        group_id,
        &name,
        &topic,
        req.channel_type.as_str(),
        req.is_private.unwrap_or(false),
    )
    .await?;

    let dto = repositories::get_channel_dto(&state.db, channel_id, actor_id).await?;
    let members = repositories::list_group_member_ids(&state.db, group_id).await?;
    state
        .ws_hub
        .send_to_users(&members, &WsEvent::ChannelCreated(dto.clone()));

    Ok(dto)
}

#[allow(dead_code)]
fn _unused_check(_: TransferOwnershipRequest) {}
