use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::Json;
use uuid::Uuid;
use validator::Validate;
use voices_shared::{
    AddGroupMemberRequest, ChannelDto, CreateChannelRequest, CreateGroupRequest, GroupDetailDto,
    GroupDto, GroupInvitationDto, TransferOwnershipRequest, UpdateGroupRequest,
    UpdateMemberRoleRequest,
};

use crate::error::{AppError, AppResult};
use crate::groups::services;
use crate::middleware::AuthUser;
use crate::AppState;

pub async fn list_groups(
    State(state): State<AppState>,
    auth: AuthUser,
) -> AppResult<Json<Vec<GroupDto>>> {
    let groups = services::list_groups(&state.db, auth.user_id).await?;
    Ok(Json(groups))
}

pub async fn list_group_details(
    State(state): State<AppState>,
    auth: AuthUser,
) -> AppResult<Json<Vec<GroupDetailDto>>> {
    let details = services::list_group_details(&state.db, auth.user_id).await?;
    Ok(Json(details))
}

pub async fn create_group(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(req): Json<CreateGroupRequest>,
) -> AppResult<(StatusCode, Json<GroupDetailDto>)> {
    req.validate()
        .map_err(|e| AppError::BadRequest(e.to_string()))?;
    let detail = services::create_group(&state, auth.user_id, req).await?;
    Ok((StatusCode::CREATED, Json(detail)))
}

pub async fn get_group(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(group_id): Path<Uuid>,
) -> AppResult<Json<GroupDetailDto>> {
    let detail = services::get_group_detail(&state.db, auth.user_id, group_id).await?;
    Ok(Json(detail))
}

pub async fn update_group(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(group_id): Path<Uuid>,
    Json(req): Json<UpdateGroupRequest>,
) -> AppResult<Json<GroupDto>> {
    req.validate()
        .map_err(|e| AppError::BadRequest(e.to_string()))?;
    let group = services::update_group(&state.db, auth.user_id, group_id, req).await?;
    Ok(Json(group))
}

pub async fn delete_group(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(group_id): Path<Uuid>,
) -> AppResult<StatusCode> {
    services::delete_group(&state, auth.user_id, group_id).await?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn add_member(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(group_id): Path<Uuid>,
    Json(req): Json<AddGroupMemberRequest>,
) -> AppResult<StatusCode> {
    services::add_member(&state, auth.user_id, group_id, req.user_id).await?;
    Ok(StatusCode::CREATED)
}

pub async fn invite_member(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(group_id): Path<Uuid>,
    Json(req): Json<AddGroupMemberRequest>,
) -> AppResult<(StatusCode, Json<GroupInvitationDto>)> {
    let inv = services::invite_member(&state, auth.user_id, group_id, req.user_id).await?;
    Ok((StatusCode::CREATED, Json(inv)))
}

pub async fn list_invitations(
    State(state): State<AppState>,
    auth: AuthUser,
) -> AppResult<Json<Vec<GroupInvitationDto>>> {
    let list = services::list_invitations(&state.db, auth.user_id).await?;
    Ok(Json(list))
}

pub async fn accept_invitation(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(invitation_id): Path<Uuid>,
) -> AppResult<Json<GroupDto>> {
    let group = services::accept_invitation(&state, auth.user_id, invitation_id).await?;
    Ok(Json(group))
}

pub async fn reject_invitation(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(invitation_id): Path<Uuid>,
) -> AppResult<StatusCode> {
    services::reject_invitation(&state.db, auth.user_id, invitation_id).await?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn update_member_role(
    State(state): State<AppState>,
    auth: AuthUser,
    Path((group_id, target_user_id)): Path<(Uuid, Uuid)>,
    Json(req): Json<UpdateMemberRoleRequest>,
) -> AppResult<StatusCode> {
    services::update_member_role(&state.db, auth.user_id, group_id, target_user_id, req).await?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn remove_member(
    State(state): State<AppState>,
    auth: AuthUser,
    Path((group_id, target_user_id)): Path<(Uuid, Uuid)>,
) -> AppResult<StatusCode> {
    services::remove_member(&state, auth.user_id, group_id, target_user_id).await?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn transfer_ownership(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(group_id): Path<Uuid>,
    Json(req): Json<TransferOwnershipRequest>,
) -> AppResult<StatusCode> {
    services::transfer_ownership(&state.db, auth.user_id, group_id, req.new_owner_id).await?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn create_channel(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(group_id): Path<Uuid>,
    Json(req): Json<CreateChannelRequest>,
) -> AppResult<(StatusCode, Json<ChannelDto>)> {
    req.validate()
        .map_err(|e| AppError::BadRequest(e.to_string()))?;
    let channel = services::create_channel(&state, auth.user_id, group_id, req).await?;
    Ok((StatusCode::CREATED, Json(channel)))
}
