use std::collections::HashMap;
use leptos::prelude::*;
use uuid::Uuid;
use voices_shared::{
    ConversationDto, FriendListResponse, GroupDetailDto, GroupDto, GroupInvitationDto,
    JoinVoiceResponse, MessageDto, NotificationDto, ScreenShareParticipantDto, UserSettingsDto,
    UserSummary, VoiceParticipantDto,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AuthScreen {
    Welcome,
    Login,
    Register,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MainScreen {
    Dashboard,
    FriendsAll,
    FriendsOnline,
    FriendsIncoming,
    FriendsOutgoing,
    UserSearch,
    DirectMessages,
    DirectMessage(Uuid),
    GroupCreate,
    GroupManage(Uuid),
    TextChannel { group_id: Uuid, channel_id: Uuid },
    VoiceChannel { group_id: Uuid, channel_id: Uuid },
    VoiceSettings { group_id: Uuid, channel_id: Uuid },
    Profile,
    SettingsApp,
    SettingsNotifications,
    SettingsPrivacy,
    Notifications,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PendingMicAction {
    VoiceChannel(Uuid),
    DmCall {
        conversation_id: Uuid,
        is_accept: bool,
    },
}

#[derive(Clone, Copy)]
pub struct AppStore {
    pub current_user: RwSignal<Option<UserSummary>>,
    pub auth_checking: RwSignal<bool>,
    pub auth_screen: RwSignal<AuthScreen>,
    pub main_screen: RwSignal<MainScreen>,
    pub right_sidebar_open: RwSignal<bool>,

    pub friends: RwSignal<FriendListResponse>,
    pub conversations: RwSignal<Vec<ConversationDto>>,
    pub groups: RwSignal<Vec<GroupDto>>,
    pub group_invitations: RwSignal<Vec<GroupInvitationDto>>,
    pub active_group: RwSignal<Option<GroupDetailDto>>,
    pub messages: RwSignal<Vec<MessageDto>>,
    pub message_cache: RwSignal<HashMap<Uuid, Vec<MessageDto>>>,
    pub group_cache: RwSignal<HashMap<Uuid, GroupDetailDto>>,
    pub notifications: RwSignal<Vec<NotificationDto>>,
    pub settings: RwSignal<Option<UserSettingsDto>>,

    pub typing_indicator: RwSignal<Option<String>>,
    pub toast: RwSignal<Option<(bool, String)>>,

    // Active Voice State
    pub active_voice_channel: RwSignal<Option<Uuid>>,
    pub active_dm_call: RwSignal<Option<Uuid>>,
    pub pending_dm_call: RwSignal<Option<JoinVoiceResponse>>,
    pub dm_call_accepted: RwSignal<Option<Uuid>>,
    pub incoming_call: RwSignal<Option<(Uuid, UserSummary)>>,
    pub incoming_poke: RwSignal<Option<(UserSummary, Option<String>)>>,
    pub voice_participants: RwSignal<Vec<VoiceParticipantDto>>,
    pub voice_channel_participants: RwSignal<HashMap<Uuid, Vec<VoiceParticipantDto>>>,
    pub voice_muted: RwSignal<bool>,
    pub voice_deafened: RwSignal<bool>,
    pub voice_status: RwSignal<String>,

    // Screen Share State (Separate Agora video-only module)
    pub screen_sharing_active: RwSignal<bool>,
    pub screen_share_mode: RwSignal<String>,
    pub active_screen_sharers: RwSignal<Vec<ScreenShareParticipantDto>>,
    pub channel_screen_sharers: RwSignal<HashMap<Uuid, Vec<ScreenShareParticipantDto>>>,
    pub screen_share_modal: RwSignal<Option<(Option<Uuid>, Option<Uuid>)>>,
    pub mic_permission_modal: RwSignal<Option<PendingMicAction>>,
    pub watching_screen_user: RwSignal<Option<Uuid>>,
    pub screen_remote_ready: RwSignal<u64>,
    pub screen_viewers: RwSignal<HashMap<Uuid, Vec<UserSummary>>>,
    pub screen_share_audio: RwSignal<bool>,
    pub overlay_enabled: RwSignal<bool>,
    pub autostart_enabled: RwSignal<Option<bool>>,
}

impl AppStore {
    pub fn new() -> Self {
        Self {
            current_user: RwSignal::new(None),
            auth_checking: RwSignal::new(false),
            auth_screen: RwSignal::new(AuthScreen::Welcome),
            main_screen: RwSignal::new(MainScreen::Dashboard),
            right_sidebar_open: RwSignal::new(true),
            friends: RwSignal::new(FriendListResponse {
                friends: vec![],
                incoming_requests: vec![],
                outgoing_requests: vec![],
                blocked_users: vec![],
            }),
            conversations: RwSignal::new(vec![]),
            groups: RwSignal::new(vec![]),
            group_invitations: RwSignal::new(vec![]),
            active_group: RwSignal::new(None),
            messages: RwSignal::new(vec![]),
            message_cache: RwSignal::new(HashMap::new()),
            group_cache: RwSignal::new(HashMap::new()),
            notifications: RwSignal::new(vec![]),
            settings: RwSignal::new(None),
            typing_indicator: RwSignal::new(None),
            toast: RwSignal::new(None),
            active_voice_channel: RwSignal::new(None),
            active_dm_call: RwSignal::new(None),
            pending_dm_call: RwSignal::new(None),
            dm_call_accepted: RwSignal::new(None),
            incoming_call: RwSignal::new(None),
            incoming_poke: RwSignal::new(None),
            voice_participants: RwSignal::new(vec![]),
            voice_channel_participants: RwSignal::new(HashMap::new()),
            voice_muted: RwSignal::new(false),
            voice_deafened: RwSignal::new(false),
            voice_status: RwSignal::new("Bağlı değil".to_string()),
            screen_sharing_active: RwSignal::new(false),
            screen_share_mode: RwSignal::new("desktop".to_string()),
            active_screen_sharers: RwSignal::new(vec![]),
            channel_screen_sharers: RwSignal::new(HashMap::new()),
            screen_share_modal: RwSignal::new(None),
            mic_permission_modal: RwSignal::new(None),
            watching_screen_user: RwSignal::new(None),
            screen_remote_ready: RwSignal::new(0),
            screen_viewers: RwSignal::new(HashMap::new()),
            screen_share_audio: RwSignal::new(false),
            overlay_enabled: RwSignal::new(
                web_sys::window()
                    .and_then(|w| w.local_storage().ok().flatten())
                    .and_then(|s| s.get_item("voices_overlay_enabled").ok().flatten())
                    .map(|v| v == "true")
                    .unwrap_or(false),
            ),
            autostart_enabled: RwSignal::new(None),
        }
    }

    pub fn show_toast(&self, is_error: bool, msg: impl Into<String>) {
        let text = msg.into();
        let toast_sig = self.toast;
        toast_sig.set(Some((is_error, text.clone())));
        leptos::task::spawn_local(async move {
            gloo_timers::future::TimeoutFuture::new(3200).await;
            if toast_sig.get_untracked().map(|(_, m)| m == text).unwrap_or(false) {
                toast_sig.set(None);
            }
        });
    }
}

pub fn apply_theme(theme: &str) {
    if let Some(doc) = web_sys::window().and_then(|w| w.document()) {
        if let Some(root) = doc.document_element() {
            let _ = root.set_attribute("data-theme", theme);
        }
    }
}
