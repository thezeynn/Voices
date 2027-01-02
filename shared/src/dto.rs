use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;
use validator::Validate;

use crate::types::{ChannelType, FriendState, GroupRole, PresenceStatus};

// --- Error ---
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApiErrorResponse {
    pub code: String,
    pub message: String,
}

// --- Auth ---
#[derive(Debug, Clone, Serialize, Deserialize, Validate)]
pub struct RegisterRequest {
    #[validate(length(min = 3, max = 32, message = "Username must be 3-32 characters"))]
    pub username: String,
    #[validate(email(message = "Invalid email address"))]
    pub email: String,
    #[validate(length(min = 8, max = 128, message = "Password must be at least 8 characters"))]
    pub password: String,
    pub password_confirm: String,
    pub display_name: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Validate)]
pub struct LoginRequest {
    #[validate(length(min = 1, message = "Username or email is required"))]
    pub identifier: String,
    #[validate(length(min = 1, message = "Password is required"))]
    pub password: String,
    pub device_name: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RefreshTokenRequest {
    pub refresh_token: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuthResponse {
    pub access_token: String,
    pub refresh_token: String,
    pub expires_in: i64,
    pub user: UserSummary,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UsernameAvailabilityResponse {
    pub username: String,
    pub available: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionInfo {
    pub id: Uuid,
    pub device_name: String,
    pub ip_address: Option<String>,
    pub created_at: DateTime<Utc>,
    pub last_used_at: DateTime<Utc>,
    pub expires_at: DateTime<Utc>,
    pub is_current: bool,
}

// --- Users & Profiles ---
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UserSummary {
    pub id: Uuid,
    pub username: String,
    pub email: Option<String>,
    pub display_name: String,
    pub bio: String,
    pub avatar_url: Option<String>,
    pub status: PresenceStatus,
    pub custom_status: String,
    pub last_seen_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UserSearchResult {
    pub user: UserSummary,
    pub friend_state: FriendState,
}

#[derive(Debug, Clone, Serialize, Deserialize, Validate)]
pub struct UpdateProfileRequest {
    #[validate(length(min = 1, max = 24))]
    pub display_name: Option<String>,
    #[validate(length(max = 500))]
    pub bio: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Validate)]
pub struct ChangeUsernameRequest {
    #[validate(length(min = 3, max = 32))]
    pub username: String,
    pub current_password: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Validate)]
pub struct ChangeEmailRequest {
    #[validate(email)]
    pub email: String,
    pub current_password: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Validate)]
pub struct ChangePasswordRequest {
    pub current_password: String,
    #[validate(length(min = 8, max = 128))]
    pub new_password: String,
    pub new_password_confirm: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeleteAccountRequest {
    pub current_password: String,
}

// --- Friends ---
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SendFriendRequestDto {
    pub target_user_id: Option<Uuid>,
    pub target_username: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FriendRequestDto {
    pub id: Uuid,
    pub sender: UserSummary,
    pub receiver: UserSummary,
    pub status: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FriendListResponse {
    pub friends: Vec<UserSummary>,
    pub incoming_requests: Vec<FriendRequestDto>,
    pub outgoing_requests: Vec<FriendRequestDto>,
    pub blocked_users: Vec<UserSummary>,
}

// --- Conversations & Messages ---
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateConversationRequest {
    pub peer_user_id: Uuid,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConversationDto {
    pub id: Uuid,
    pub kind: String,
    pub peer: UserSummary,
    pub last_message: Option<MessageDto>,
    pub unread_count: i64,
    pub is_muted: bool,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AttachmentDto {
    pub id: Uuid,
    pub file_name: String,
    pub mime_type: String,
    pub file_size: i64,
    pub download_url: String,
    pub is_image: bool,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReactionSummary {
    pub emoji: String,
    pub count: i64,
    pub reacted_by_me: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MessageDto {
    pub id: Uuid,
    pub conversation_id: Option<Uuid>,
    pub channel_id: Option<Uuid>,
    pub sender: UserSummary,
    pub reply_to_id: Option<Uuid>,
    pub content: String,
    pub attachments: Vec<AttachmentDto>,
    pub reactions: Vec<ReactionSummary>,
    pub edited_at: Option<DateTime<Utc>>,
    pub deleted_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Validate)]
pub struct SendMessageRequest {
    #[validate(length(max = 4000))]
    pub content: String,
    pub reply_to_id: Option<Uuid>,
    pub attachment_ids: Option<Vec<Uuid>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Validate)]
pub struct EditMessageRequest {
    #[validate(length(min = 1, max = 4000))]
    pub content: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToggleReactionRequest {
    pub emoji: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MarkReadRequest {
    pub message_id: Uuid,
}

// --- Groups & Channels ---
#[derive(Debug, Clone, Serialize, Deserialize, Validate)]
pub struct CreateGroupRequest {
    #[validate(length(min = 2, max = 80))]
    pub name: String,
    #[validate(length(max = 500))]
    pub description: Option<String>,
    pub member_ids: Vec<Uuid>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Validate)]
pub struct UpdateGroupRequest {
    #[validate(length(min = 2, max = 80))]
    pub name: Option<String>,
    #[validate(length(max = 500))]
    pub description: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GroupMemberDto {
    pub user: UserSummary,
    pub role: GroupRole,
    pub can_manage_channels: bool,
    pub can_invite_members: bool,
    pub can_remove_members: bool,
    pub joined_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GroupDto {
    pub id: Uuid,
    pub name: String,
    pub description: String,
    pub icon_url: Option<String>,
    pub owner_id: Uuid,
    pub my_role: GroupRole,
    pub member_count: i64,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GroupDetailDto {
    pub group: GroupDto,
    pub members: Vec<GroupMemberDto>,
    pub channels: Vec<ChannelDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AddGroupMemberRequest {
    pub user_id: Uuid,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GroupInvitationDto {
    pub id: Uuid,
    pub group_id: Uuid,
    pub group_name: String,
    pub inviter: UserSummary,
    pub status: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateMemberRoleRequest {
    pub role: GroupRole,
    pub can_manage_channels: Option<bool>,
    pub can_invite_members: Option<bool>,
    pub can_remove_members: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TransferOwnershipRequest {
    pub new_owner_id: Uuid,
}

#[derive(Debug, Clone, Serialize, Deserialize, Validate)]
pub struct CreateChannelRequest {
    #[validate(length(max = 24))]
    pub name: String,
    #[validate(length(max = 256))]
    pub topic: Option<String>,
    pub channel_type: ChannelType,
    pub is_private: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Validate)]
pub struct UpdateChannelRequest {
    #[validate(length(min = 1, max = 24))]
    pub name: Option<String>,
    #[validate(length(max = 256))]
    pub topic: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChannelDto {
    pub id: Uuid,
    pub group_id: Uuid,
    pub name: String,
    pub topic: String,
    pub channel_type: ChannelType,
    pub position: i32,
    pub is_private: bool,
    pub unread_count: i64,
    pub is_muted: bool,
    pub voice_participants: Vec<VoiceParticipantDto>,
    pub created_at: DateTime<Utc>,
}

// --- Voice ---
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VoiceParticipantDto {
    pub user: UserSummary,
    pub is_muted: bool,
    pub is_deafened: bool,
    pub is_speaking: bool,
    pub joined_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JoinVoiceResponse {
    pub channel_id: Uuid,
    pub provider: String,
    pub app_id: String,
    pub user_id: String,
    pub livekit_url: String,
    pub livekit_room: String,
    pub token: String,
    pub stun_url: String,
    pub turn_url: String,
    pub turn_username: String,
    pub turn_password: String,
    pub participants: Vec<VoiceParticipantDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateVoiceStateRequest {
    pub is_muted: Option<bool>,
    pub is_deafened: Option<bool>,
    pub is_speaking: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReportVoiceProviderFailureRequest {
    pub failed_provider: String,
    pub channel_id: Option<Uuid>,
    pub conversation_id: Option<Uuid>,
    pub reason: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReportVoiceProviderFailureResponse {
    pub previous_provider: String,
    pub active_provider: String,
    pub switched: bool,
}

// --- Screen Share ---
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScreenShareTokenResponse {
    pub app_id: String,
    pub channel_name: String,
    pub user_id: String,
    pub token: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScreenShareParticipantDto {
    pub user: UserSummary,
    pub mode: String,
}

// --- Presence & Notifications & Settings ---
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdatePresenceRequest {
    pub status: PresenceStatus,
    pub custom_status: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NotificationDto {
    pub id: Uuid,
    pub kind: String,
    pub title: String,
    pub body: String,
    pub reference_id: Option<Uuid>,
    pub is_read: bool,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UserSettingsDto {
    pub theme: String,
    pub notify_direct_messages: bool,
    pub notify_group_messages: bool,
    pub notify_friend_requests: bool,
    pub notify_mentions: bool,
    pub notify_voice_activity: bool,
    pub allow_friend_requests_from: String,
    pub allow_dm_from_non_friends: bool,
    pub show_online_status: bool,
}
