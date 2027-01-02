use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::dto::{
    ChannelDto, FriendRequestDto, GroupDto, GroupInvitationDto, MessageDto, NotificationDto,
    UserSummary, VoiceParticipantDto,
};
use crate::types::PresenceStatus;

/// Real-time WebSocket event envelope.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", content = "payload")]
pub enum WsEvent {
    // Heartbeat
    #[serde(rename = "ping")]
    Ping,
    #[serde(rename = "pong")]
    Pong,

    // Client -> Server
    #[serde(rename = "typing.start")]
    TypingStart {
        conversation_id: Option<Uuid>,
        channel_id: Option<Uuid>,
    },
    #[serde(rename = "voice.speaking_update")]
    VoiceSpeakingUpdate {
        channel_id: Uuid,
        is_speaking: bool,
    },
    #[serde(rename = "user.poke")]
    UserPoke {
        target_user_id: Uuid,
        message: Option<String>,
    },
    #[serde(rename = "screenshare.start")]
    ScreenShareStart {
        channel_id: Option<Uuid>,
        conversation_id: Option<Uuid>,
        mode: String,
    },
    #[serde(rename = "screenshare.stop")]
    ScreenShareStop {
        channel_id: Option<Uuid>,
        conversation_id: Option<Uuid>,
    },
    #[serde(rename = "screenshare.watch")]
    ScreenShareWatch {
        channel_id: Option<Uuid>,
        conversation_id: Option<Uuid>,
        target_user_id: Uuid,
    },
    #[serde(rename = "screenshare.unwatch")]
    ScreenShareUnwatch {
        channel_id: Option<Uuid>,
        conversation_id: Option<Uuid>,
        target_user_id: Uuid,
    },

    // Server -> Client: Messaging
    #[serde(rename = "message.created")]
    MessageCreated(MessageDto),
    #[serde(rename = "message.updated")]
    MessageUpdated(MessageDto),
    #[serde(rename = "message.deleted")]
    MessageDeleted {
        message_id: Uuid,
        conversation_id: Option<Uuid>,
        channel_id: Option<Uuid>,
    },
    #[serde(rename = "message.read")]
    MessageRead {
        user_id: Uuid,
        conversation_id: Option<Uuid>,
        channel_id: Option<Uuid>,
        message_id: Uuid,
    },

    // Server -> Client: Presence & Typing
    #[serde(rename = "user.online")]
    UserOnline {
        user_id: Uuid,
        status: PresenceStatus,
        custom_status: String,
    },
    #[serde(rename = "user.offline")]
    UserOffline { user_id: Uuid },
    #[serde(rename = "user.typing")]
    UserTyping {
        user_id: Uuid,
        username: String,
        conversation_id: Option<Uuid>,
        channel_id: Option<Uuid>,
    },

    // Server -> Client: Friends
    #[serde(rename = "friend.requested")]
    FriendRequested(FriendRequestDto),
    #[serde(rename = "friend.accepted")]
    FriendAccepted {
        request_id: Uuid,
        friend: UserSummary,
    },
    #[serde(rename = "friend.request_removed")]
    FriendRequestRemoved { request_id: Uuid },
    #[serde(rename = "friend.removed")]
    FriendRemoved { user_id: Uuid },

    // Server -> Client: Groups & Channels
    #[serde(rename = "group.created")]
    GroupCreated(GroupDto),
    #[serde(rename = "group.invited")]
    GroupInvited(GroupInvitationDto),
    #[serde(rename = "group.deleted")]
    GroupDeleted { group_id: Uuid },
    #[serde(rename = "group.member_added")]
    GroupMemberAdded {
        group_id: Uuid,
        user: UserSummary,
    },
    #[serde(rename = "group.member_removed")]
    GroupMemberRemoved { group_id: Uuid, user_id: Uuid },
    #[serde(rename = "channel.created")]
    ChannelCreated(ChannelDto),
    #[serde(rename = "channel.updated")]
    ChannelUpdated(ChannelDto),

    // Server -> Client: Notifications
    #[serde(rename = "notification.created")]
    NotificationCreated(NotificationDto),

    // Server -> Client: Voice
    #[serde(rename = "voice.user_joined")]
    VoiceUserJoined {
        channel_id: Uuid,
        participant: VoiceParticipantDto,
    },
    #[serde(rename = "voice.user_left")]
    VoiceUserLeft { channel_id: Uuid, user_id: Uuid },
    #[serde(rename = "voice.speaking")]
    VoiceSpeaking {
        channel_id: Uuid,
        user_id: Uuid,
        is_muted: bool,
        is_deafened: bool,
        is_speaking: bool,
    },
    #[serde(rename = "voice.incoming_call")]
    IncomingCall {
        conversation_id: Uuid,
        caller: UserSummary,
    },
    #[serde(rename = "voice.call_accepted")]
    CallAccepted {
        conversation_id: Uuid,
        user_id: Uuid,
    },
    #[serde(rename = "voice.call_ended")]
    CallEnded {
        conversation_id: Uuid,
        user_id: Uuid,
    },
    #[serde(rename = "voice.provider_changed")]
    VoiceProviderChanged {
        channel_id: Option<Uuid>,
        conversation_id: Option<Uuid>,
        previous_provider: String,
        active_provider: String,
    },

    // Server -> Client: Social / Poke
    #[serde(rename = "user.poked")]
    UserPoked {
        from_user: UserSummary,
        message: Option<String>,
    },

    // Server -> Client: Screen Share
    #[serde(rename = "screenshare.started")]
    ScreenShareStarted {
        channel_id: Option<Uuid>,
        conversation_id: Option<Uuid>,
        user: UserSummary,
        mode: String,
    },
    #[serde(rename = "screenshare.stopped")]
    ScreenShareStopped {
        channel_id: Option<Uuid>,
        conversation_id: Option<Uuid>,
        user_id: Uuid,
    },
    #[serde(rename = "screenshare.viewers")]
    ScreenShareViewers {
        channel_id: Option<Uuid>,
        conversation_id: Option<Uuid>,
        target_user_id: Uuid,
        viewers: Vec<UserSummary>,
    },
}
