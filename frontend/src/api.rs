use gloo_net::http::Request;
use serde::de::DeserializeOwned;
use serde::Serialize;
use uuid::Uuid;
use voices_shared::{
    AddGroupMemberRequest, ApiErrorResponse, AttachmentDto, AuthResponse, ChangeEmailRequest,
    ChangePasswordRequest, ChangeUsernameRequest, ConversationDto, CreateChannelRequest,
    CreateConversationRequest, CreateGroupRequest, DeleteAccountRequest, EditMessageRequest,
    FriendListResponse, FriendRequestDto, GroupDetailDto, GroupDto, GroupInvitationDto,
    JoinVoiceResponse,
    LoginRequest, MarkReadRequest, MessageDto, NotificationDto, RefreshTokenRequest,
    RegisterRequest, SendFriendRequestDto, SendMessageRequest, SessionInfo,
    ToggleReactionRequest, TransferOwnershipRequest, UpdateChannelRequest, UpdateGroupRequest,
    UpdateMemberRoleRequest,
    UpdatePresenceRequest, UpdateProfileRequest, UpdateVoiceStateRequest,
    UserSearchResult, UserSettingsDto, UserSummary, UsernameAvailabilityResponse,
    VoiceParticipantDto,
};
use web_sys::FormData;

pub const API_BASE: &str = match option_env!("VOICES_API_BASE") {
    Some(url) => url,
    None => "https://voices-jhph.onrender.com/api/v1",
};
pub const WS_BASE: &str = match option_env!("VOICES_WS_BASE") {
    Some(url) => url,
    None => "wss://voices-jhph.onrender.com/ws",
};

thread_local! {
    static CLOCK_OFFSET_MS: std::cell::Cell<i64> = const { std::cell::Cell::new(0) };
    static CLOCK_CALIBRATED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static VOICE_CLOCK_OFFSET_MS: std::cell::Cell<Option<i64>> = const { std::cell::Cell::new(None) };
}

pub fn calibrate_voice_clock(server_joined_at: chrono::DateTime<chrono::Utc>) {
    let client_ms = js_sys::Date::now() as i64;
    let offset = client_ms - server_joined_at.timestamp_millis();
    VOICE_CLOCK_OFFSET_MS.with(|c| c.set(Some(offset)));
}

pub fn voice_clock_offset_ms() -> i64 {
    VOICE_CLOCK_OFFSET_MS.with(|c| c.get()).unwrap_or_else(clock_offset_ms)
}

pub fn adjust_clock_offset(server_dt: chrono::DateTime<chrono::Utc>) {
    let client_ms = js_sys::Date::now() as i64;
    let server_ms = server_dt.timestamp_millis();
    let raw_offset = client_ms - server_ms;
    // Snap offset to nearest 60s when drift > 15s so minor latency never flips minutes
    let snapped = if raw_offset.abs() < 15_000 {
        0
    } else {
        ((raw_offset as f64 / 60_000.0).round() as i64) * 60_000
    };
    CLOCK_CALIBRATED.with(|cal| {
        if !cal.get() {
            CLOCK_OFFSET_MS.with(|c| c.set(snapped));
            cal.set(true);
        } else {
            let cur = CLOCK_OFFSET_MS.with(|c| c.get());
            if (snapped - cur).abs() >= 60_000 {
                CLOCK_OFFSET_MS.with(|c| c.set(snapped));
            }
        }
    });
}

pub fn clock_offset_ms() -> i64 {
    CLOCK_OFFSET_MS.with(|c| c.get())
}

pub fn resolve_media_url(path: &str) -> String {
    if path.starts_with("http://") || path.starts_with("https://") || path.starts_with("data:") {
        path.to_string()
    } else if path.starts_with('/') {
        format!("{}{}", API_BASE.trim_end_matches("/api/v1"), path)
    } else {
        format!("{}/{}", API_BASE.trim_end_matches("/api/v1"), path)
    }
}

pub fn get_access_token() -> Option<String> {
    web_sys::window()
        .and_then(|w| w.local_storage().ok().flatten())
        .and_then(|s| s.get_item("voices_access_token").ok().flatten())
}

pub fn get_refresh_token() -> Option<String> {
    web_sys::window()
        .and_then(|w| w.local_storage().ok().flatten())
        .and_then(|s| s.get_item("voices_refresh_token").ok().flatten())
}

pub fn save_tokens(access: &str, refresh: &str) {
    if let Some(s) = web_sys::window().and_then(|w| w.local_storage().ok().flatten()) {
        let _ = s.set_item("voices_access_token", access);
        let _ = s.set_item("voices_refresh_token", refresh);
    }
}

pub fn clear_tokens() {
    if let Some(s) = web_sys::window().and_then(|w| w.local_storage().ok().flatten()) {
        let _ = s.remove_item("voices_access_token");
        let _ = s.remove_item("voices_refresh_token");
    }
}

pub fn has_saved_session() -> bool {
    get_access_token().is_some() || get_refresh_token().is_some()
}

fn translate_error(msg: &str) -> String {
    match msg.trim() {
        "Invalid credentials" => "Kullanıcı adı veya şifre hatalı.".into(),
        "Passwords do not match" => "Şifreler eşleşmiyor.".into(),
        "Username is already taken" => "Bu kullanıcı adı zaten alınmış.".into(),
        "Email is already registered" => "Bu e-posta adresi zaten kayıtlı.".into(),
        "Channel not found" => "Kanal bulunamadı.".into(),
        "Conversation not found" => "Sohbet bulunamadı.".into(),
        "Peer not found in conversation" => "Sohbet katılımcısı bulunamadı.".into(),
        "User not found" => "Kullanıcı bulunamadı.".into(),
        "Group not found" => "Grup bulunamadı.".into(),
        "Already friends" => "Zaten arkadaşsınız.".into(),
        "Friend request already sent" => "Arkadaşlık isteği zaten gönderildi.".into(),
        "Invalid or expired refresh token" => "Oturum süresi doldu, lütfen tekrar giriş yapın.".into(),
        "Unauthorized" => "Bu işlem için yetkiniz yok.".into(),
        "Forbidden" => "Bu işlem için izniniz yok.".into(),
        "Forbidden: You must be friends with this user to start a direct message"
        | "You must be friends with this user to start a direct message" => {
            "Bu kullanıcıya direkt mesaj göndermek için arkadaş olmalısınız.".into()
        }
        other => other.to_string(),
    }
}

async fn parse_response<T: DeserializeOwned>(resp: gloo_net::http::Response) -> Result<T, String> {
    if resp.ok() {
        resp.json::<T>()
            .await
            .map_err(|e| format!("Yanıt okunamadı: {e}"))
    } else if resp.status() == 401 {
        Err("Oturum süresi doldu, lütfen tekrar giriş yapın.".into())
    } else if let Ok(err) = resp.json::<ApiErrorResponse>().await {
        Err(translate_error(&err.message))
    } else {
        Err(format!("İstek başarısız (durum {})", resp.status()))
    }
}

async fn parse_empty(resp: gloo_net::http::Response) -> Result<(), String> {
    if resp.ok() {
        Ok(())
    } else if resp.status() == 401 {
        Err("Oturum süresi doldu, lütfen tekrar giriş yapın.".into())
    } else if let Ok(err) = resp.json::<ApiErrorResponse>().await {
        Err(translate_error(&err.message))
    } else {
        Err(format!("İstek başarısız (durum {})", resp.status()))
    }
}

enum RefreshOutcome {
    Refreshed,
    InvalidSession,
    TransientError,
}

async fn try_refresh_token_detailed() -> RefreshOutcome {
    let Some(rt) = get_refresh_token() else {
        return RefreshOutcome::InvalidSession;
    };
    let Ok(req) = Request::post(&format!("{API_BASE}/auth/refresh")).json(&RefreshTokenRequest {
        refresh_token: rt,
    }) else {
        return RefreshOutcome::TransientError;
    };
    let Ok(resp) = req.send().await else {
        return RefreshOutcome::TransientError;
    };
    if resp.status() == 401 || resp.status() == 403 {
        return RefreshOutcome::InvalidSession;
    }
    if !resp.ok() {
        return RefreshOutcome::TransientError;
    }
    if let Ok(res) = resp.json::<AuthResponse>().await {
        save_tokens(&res.access_token, &res.refresh_token);
        RefreshOutcome::Refreshed
    } else {
        RefreshOutcome::TransientError
    }
}

#[derive(Default)]
struct RefreshGate {
    in_flight: bool,
    last_ok: bool,
    waiters: Vec<std::task::Waker>,
}

thread_local! {
    static REFRESH_GATE: std::cell::RefCell<RefreshGate> = const {
        std::cell::RefCell::new(RefreshGate {
            in_flight: false,
            last_ok: false,
            waiters: Vec::new(),
        })
    };
}

struct WaitRefresh;

impl std::future::Future for WaitRefresh {
    type Output = bool;

    fn poll(
        self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<Self::Output> {
        REFRESH_GATE.with(|g| {
            let mut gate = g.borrow_mut();
            if !gate.in_flight {
                std::task::Poll::Ready(gate.last_ok)
            } else {
                gate.waiters.push(cx.waker().clone());
                std::task::Poll::Pending
            }
        })
    }
}

pub async fn try_refresh_token() -> bool {
    let already_running = REFRESH_GATE.with(|g| {
        let mut gate = g.borrow_mut();
        if gate.in_flight {
            true
        } else {
            gate.in_flight = true;
            false
        }
    });
    if already_running {
        return WaitRefresh.await;
    }

    let ok = matches!(try_refresh_token_detailed().await, RefreshOutcome::Refreshed);
    REFRESH_GATE.with(|g| {
        let mut gate = g.borrow_mut();
        gate.in_flight = false;
        gate.last_ok = ok;
        for w in gate.waiters.drain(..) {
            w.wake();
        }
    });
    ok
}

/// Restores an existing session on app startup.
/// Retries transient network/cold-start errors without wiping saved tokens;
/// only clears tokens when the server explicitly rejects the session (401/403).
pub async fn restore_session() -> Result<Option<UserSummary>, String> {
    if !has_saved_session() {
        return Ok(None);
    }

    for attempt in 0..4 {
        if get_access_token().is_some() {
            if let Ok(resp) = Request::get(&format!("{API_BASE}/users/me"))
                .header(
                    "Authorization",
                    &format!("Bearer {}", get_access_token().unwrap_or_default()),
                )
                .send()
                .await
            {
                if resp.ok() {
                    if let Ok(user) = resp.json::<UserSummary>().await {
                        return Ok(Some(user));
                    }
                } else if resp.status() != 401 {
                    if attempt < 3 {
                        gloo_timers::future::TimeoutFuture::new(2500).await;
                        continue;
                    }
                    return Err(format!("Sunucu yanıt vermiyor (durum {})", resp.status()));
                }
            } else if attempt < 3 {
                gloo_timers::future::TimeoutFuture::new(2500).await;
                continue;
            } else {
                return Err("Sunucuya bağlanılamadı.".into());
            }
        }

        match try_refresh_token_detailed().await {
            RefreshOutcome::Refreshed => {
                if let Ok(user) = get_me().await {
                    return Ok(Some(user));
                }
            }
            RefreshOutcome::InvalidSession => {
                clear_tokens();
                return Ok(None);
            }
            RefreshOutcome::TransientError => {
                if attempt < 3 {
                    gloo_timers::future::TimeoutFuture::new(2500).await;
                    continue;
                }
                return Err("Sunucu uyanıyor veya bağlantı kurulamadı.".into());
            }
        }
    }

    Err("Oturum doğrulanamadı.".into())
}

async fn send_with_auth_retry<F, Fut>(build_and_send: F) -> Result<gloo_net::http::Response, String>
where
    F: Fn() -> Fut,
    Fut: std::future::Future<Output = Result<gloo_net::http::Response, String>>,
{
    let resp = build_and_send().await?;
    if resp.status() == 401 && try_refresh_token().await {
        return build_and_send().await;
    }
    Ok(resp)
}

async fn get_json<T: DeserializeOwned>(path: &str) -> Result<T, String> {
    let resp = send_with_auth_retry(|| async {
        let mut req = Request::get(&format!("{API_BASE}{path}"));
        if let Some(tok) = get_access_token() {
            req = req.header("Authorization", &format!("Bearer {tok}"));
        }
        req.send().await.map_err(|e| e.to_string())
    })
    .await?;
    parse_response(resp).await
}

async fn post_json<B: Serialize, T: DeserializeOwned>(path: &str, body: &B) -> Result<T, String> {
    let resp = send_with_auth_retry(|| async {
        let mut req = Request::post(&format!("{API_BASE}{path}"));
        if let Some(tok) = get_access_token() {
            req = req.header("Authorization", &format!("Bearer {tok}"));
        }
        req.json(body)
            .map_err(|e| e.to_string())?
            .send()
            .await
            .map_err(|e| e.to_string())
    })
    .await?;
    parse_response(resp).await
}

async fn post_empty_res(path: &str) -> Result<(), String> {
    let resp = send_with_auth_retry(|| async {
        let mut req = Request::post(&format!("{API_BASE}{path}"));
        if let Some(tok) = get_access_token() {
            req = req.header("Authorization", &format!("Bearer {tok}"));
        }
        req.send().await.map_err(|e| e.to_string())
    })
    .await?;
    parse_empty(resp).await
}

async fn post_json_empty<B: Serialize>(path: &str, body: &B) -> Result<(), String> {
    let resp = send_with_auth_retry(|| async {
        let mut req = Request::post(&format!("{API_BASE}{path}"));
        if let Some(tok) = get_access_token() {
            req = req.header("Authorization", &format!("Bearer {tok}"));
        }
        req.json(body)
            .map_err(|e| e.to_string())?
            .send()
            .await
            .map_err(|e| e.to_string())
    })
    .await?;
    parse_empty(resp).await
}

async fn patch_json<B: Serialize, T: DeserializeOwned>(path: &str, body: &B) -> Result<T, String> {
    let resp = send_with_auth_retry(|| async {
        let mut req = Request::patch(&format!("{API_BASE}{path}"));
        if let Some(tok) = get_access_token() {
            req = req.header("Authorization", &format!("Bearer {tok}"));
        }
        req.json(body)
            .map_err(|e| e.to_string())?
            .send()
            .await
            .map_err(|e| e.to_string())
    })
    .await?;
    parse_response(resp).await
}

async fn patch_json_empty<B: Serialize>(path: &str, body: &B) -> Result<(), String> {
    let resp = send_with_auth_retry(|| async {
        let mut req = Request::patch(&format!("{API_BASE}{path}"));
        if let Some(tok) = get_access_token() {
            req = req.header("Authorization", &format!("Bearer {tok}"));
        }
        req.json(body)
            .map_err(|e| e.to_string())?
            .send()
            .await
            .map_err(|e| e.to_string())
    })
    .await?;
    parse_empty(resp).await
}

async fn put_json_empty<B: Serialize>(path: &str, body: &B) -> Result<(), String> {
    let resp = send_with_auth_retry(|| async {
        let mut req = Request::put(&format!("{API_BASE}{path}"));
        if let Some(tok) = get_access_token() {
            req = req.header("Authorization", &format!("Bearer {tok}"));
        }
        req.json(body)
            .map_err(|e| e.to_string())?
            .send()
            .await
            .map_err(|e| e.to_string())
    })
    .await?;
    parse_empty(resp).await
}

async fn delete_req(path: &str) -> Result<(), String> {
    let resp = send_with_auth_retry(|| async {
        let mut req = Request::delete(&format!("{API_BASE}{path}"));
        if let Some(tok) = get_access_token() {
            req = req.header("Authorization", &format!("Bearer {tok}"));
        }
        req.send().await.map_err(|e| e.to_string())
    })
    .await?;
    parse_empty(resp).await
}

// --- Auth ---
pub async fn register(req: RegisterRequest) -> Result<AuthResponse, String> {
    let res: AuthResponse = post_json("/auth/register", &req).await?;
    save_tokens(&res.access_token, &res.refresh_token);
    Ok(res)
}

pub async fn login(req: LoginRequest) -> Result<AuthResponse, String> {
    let res: AuthResponse = post_json("/auth/login", &req).await?;
    save_tokens(&res.access_token, &res.refresh_token);
    Ok(res)
}

pub async fn refresh() -> Result<AuthResponse, String> {
    let rt = get_refresh_token().ok_or_else(|| "No refresh token".to_string())?;
    let res: AuthResponse = post_json("/auth/refresh", &RefreshTokenRequest { refresh_token: rt }).await?;
    save_tokens(&res.access_token, &res.refresh_token);
    Ok(res)
}

pub async fn logout() -> Result<(), String> {
    let _ = post_empty_res("/auth/logout").await;
    clear_tokens();
    Ok(())
}

pub async fn check_username(username: &str) -> Result<UsernameAvailabilityResponse, String> {
    get_json(&format!("/auth/username-available?username={username}")).await
}

pub async fn list_sessions() -> Result<Vec<SessionInfo>, String> {
    get_json("/auth/sessions").await
}

pub async fn revoke_session(id: Uuid) -> Result<(), String> {
    delete_req(&format!("/auth/sessions/{id}")).await
}

#[derive(serde::Deserialize)]
pub struct GoogleUrlResponse {
    pub url: String,
    pub state: String,
}

#[derive(serde::Deserialize)]
pub struct GooglePollResponse {
    pub ready: bool,
    pub auth: Option<AuthResponse>,
}

pub async fn get_google_auth_url() -> Result<GoogleUrlResponse, String> {
    get_json("/auth/google/url").await
}

pub async fn poll_google_auth(state: &str) -> Result<Option<AuthResponse>, String> {
    let res: GooglePollResponse = get_json(&format!("/auth/google/poll?state={state}")).await?;
    if let Some(auth) = res.auth {
        save_tokens(&auth.access_token, &auth.refresh_token);
        return Ok(Some(auth));
    }
    Ok(None)
}

// --- Users ---
pub async fn get_me() -> Result<UserSummary, String> {
    get_json("/users/me").await
}

pub async fn update_profile(req: UpdateProfileRequest) -> Result<UserSummary, String> {
    patch_json("/users/me/profile", &req).await
}

pub async fn change_username(req: ChangeUsernameRequest) -> Result<UserSummary, String> {
    patch_json("/users/me/username", &req).await
}

pub async fn change_email(req: ChangeEmailRequest) -> Result<UserSummary, String> {
    patch_json("/users/me/email", &req).await
}

pub async fn change_password(req: ChangePasswordRequest) -> Result<(), String> {
    patch_json_empty("/users/me/password", &req).await
}

pub async fn delete_account(password: String) -> Result<(), String> {
    let mut req = Request::delete(&format!("{API_BASE}/users/me"));
    if let Some(tok) = get_access_token() {
        req = req.header("Authorization", &format!("Bearer {tok}"));
    }
    let resp = req
        .json(&DeleteAccountRequest {
            current_password: password,
        })
        .map_err(|e| e.to_string())?
        .send()
        .await
        .map_err(|e| e.to_string())?;
    parse_empty(resp).await
}

pub async fn upload_avatar(file: web_sys::File) -> Result<UserSummary, String> {
    let form = FormData::new().map_err(|e| format!("{e:?}"))?;
    let name = file.name();
    let filename = if name.is_empty() { "avatar.png".to_string() } else { name };
    form.append_with_blob_and_filename("file", &file, &filename)
        .map_err(|e| format!("{e:?}"))?;
    let mut req = Request::post(&format!("{API_BASE}/users/me/avatar"));
    if let Some(tok) = get_access_token() {
        req = req.header("Authorization", &format!("Bearer {tok}"));
    }
    let resp = req.body(form).map_err(|e| e.to_string())?.send().await.map_err(|e| e.to_string())?;
    parse_response(resp).await
}

pub async fn get_settings() -> Result<UserSettingsDto, String> {
    get_json("/users/me/settings").await
}

pub async fn update_settings(req: UserSettingsDto) -> Result<UserSettingsDto, String> {
    patch_json("/users/me/settings", &req).await
}

pub async fn search_users(q: &str) -> Result<Vec<UserSearchResult>, String> {
    let encoded: String = js_sys::encode_uri_component(q.trim()).into();
    get_json(&format!("/users/search?q={encoded}")).await
}

// --- Friends ---
pub async fn list_friends() -> Result<FriendListResponse, String> {
    get_json("/friends").await
}

pub async fn send_friend_request(req: SendFriendRequestDto) -> Result<FriendRequestDto, String> {
    post_json("/friends/requests", &req).await
}

pub async fn accept_friend_request(id: Uuid) -> Result<(), String> {
    post_empty_res(&format!("/friends/requests/{id}/accept")).await
}

pub async fn reject_friend_request(id: Uuid) -> Result<(), String> {
    post_empty_res(&format!("/friends/requests/{id}/reject")).await
}

pub async fn cancel_friend_request(id: Uuid) -> Result<(), String> {
    post_empty_res(&format!("/friends/requests/{id}/cancel")).await
}

pub async fn remove_friend(user_id: Uuid) -> Result<(), String> {
    delete_req(&format!("/friends/{user_id}")).await
}

pub async fn block_user(user_id: Uuid) -> Result<(), String> {
    post_empty_res(&format!("/friends/{user_id}/block")).await
}

pub async fn unblock_user(user_id: Uuid) -> Result<(), String> {
    delete_req(&format!("/friends/{user_id}/block")).await
}

// --- Conversations & Messages ---
pub async fn list_conversations() -> Result<Vec<ConversationDto>, String> {
    get_json("/conversations").await
}

pub async fn open_dm(peer_user_id: Uuid) -> Result<ConversationDto, String> {
    post_json("/conversations", &CreateConversationRequest { peer_user_id }).await
}

pub async fn list_dm_messages(conv_id: Uuid) -> Result<Vec<MessageDto>, String> {
    get_json(&format!("/conversations/{conv_id}/messages?limit=50")).await
}

pub async fn send_dm_message(conv_id: Uuid, req: SendMessageRequest) -> Result<MessageDto, String> {
    post_json(&format!("/conversations/{conv_id}/messages"), &req).await
}

pub async fn mark_dm_read(conv_id: Uuid, message_id: Uuid) -> Result<(), String> {
    post_json_empty(&format!("/conversations/{conv_id}/read"), &MarkReadRequest { message_id }).await
}

pub async fn edit_message(id: Uuid, content: String) -> Result<MessageDto, String> {
    patch_json(&format!("/messages/{id}"), &EditMessageRequest { content }).await
}

pub async fn delete_message(id: Uuid) -> Result<(), String> {
    delete_req(&format!("/messages/{id}")).await
}

pub async fn toggle_reaction(id: Uuid, emoji: String) -> Result<MessageDto, String> {
    post_json(&format!("/messages/{id}/reactions"), &ToggleReactionRequest { emoji }).await
}

// --- Groups & Channels ---
pub async fn list_groups() -> Result<Vec<GroupDto>, String> {
    get_json("/groups").await
}

pub async fn list_group_details() -> Result<Vec<GroupDetailDto>, String> {
    get_json("/groups/details").await
}

pub async fn create_group(req: CreateGroupRequest) -> Result<GroupDetailDto, String> {
    post_json("/groups", &req).await
}

pub async fn get_group_detail(group_id: Uuid) -> Result<GroupDetailDto, String> {
    get_json(&format!("/groups/{group_id}")).await
}

pub async fn update_group(group_id: Uuid, req: UpdateGroupRequest) -> Result<GroupDto, String> {
    patch_json(&format!("/groups/{group_id}"), &req).await
}

pub async fn delete_group(group_id: Uuid) -> Result<(), String> {
    delete_req(&format!("/groups/{group_id}")).await
}

pub async fn add_group_member(group_id: Uuid, user_id: Uuid) -> Result<(), String> {
    post_json_empty(&format!("/groups/{group_id}/members"), &AddGroupMemberRequest { user_id }).await
}

pub async fn invite_group_member(
    group_id: Uuid,
    user_id: Uuid,
) -> Result<GroupInvitationDto, String> {
    post_json(
        &format!("/groups/{group_id}/invitations"),
        &AddGroupMemberRequest { user_id },
    )
    .await
}

pub async fn list_group_invitations() -> Result<Vec<GroupInvitationDto>, String> {
    get_json("/groups/invitations").await
}

pub async fn accept_group_invitation(invitation_id: Uuid) -> Result<GroupDto, String> {
    post_json(&format!("/groups/invitations/{invitation_id}/accept"), &()).await
}

pub async fn reject_group_invitation(invitation_id: Uuid) -> Result<(), String> {
    post_json_empty(&format!("/groups/invitations/{invitation_id}/reject"), &()).await
}

pub async fn update_member_role(
    group_id: Uuid,
    user_id: Uuid,
    req: UpdateMemberRoleRequest,
) -> Result<(), String> {
    patch_json_empty(&format!("/groups/{group_id}/members/{user_id}"), &req).await
}

pub async fn remove_group_member(group_id: Uuid, user_id: Uuid) -> Result<(), String> {
    delete_req(&format!("/groups/{group_id}/members/{user_id}")).await
}

pub async fn transfer_ownership(group_id: Uuid, new_owner_id: Uuid) -> Result<(), String> {
    post_json_empty(
        &format!("/groups/{group_id}/transfer-ownership"),
        &TransferOwnershipRequest { new_owner_id },
    )
    .await
}

pub async fn create_channel(
    group_id: Uuid,
    req: CreateChannelRequest,
) -> Result<voices_shared::ChannelDto, String> {
    post_json(&format!("/groups/{group_id}/channels"), &req).await
}

pub async fn update_channel(
    channel_id: Uuid,
    req: UpdateChannelRequest,
) -> Result<voices_shared::ChannelDto, String> {
    patch_json(&format!("/channels/{channel_id}"), &req).await
}

pub async fn delete_channel(channel_id: Uuid) -> Result<(), String> {
    delete_req(&format!("/channels/{channel_id}")).await
}

pub async fn list_channel_messages(channel_id: Uuid) -> Result<Vec<MessageDto>, String> {
    get_json(&format!("/channels/{channel_id}/messages?limit=50")).await
}

pub async fn send_channel_message(
    channel_id: Uuid,
    req: SendMessageRequest,
) -> Result<MessageDto, String> {
    post_json(&format!("/channels/{channel_id}/messages"), &req).await
}

pub async fn mark_channel_read(channel_id: Uuid, message_id: Uuid) -> Result<(), String> {
    post_json_empty(&format!("/channels/{channel_id}/read"), &MarkReadRequest { message_id }).await
}

// --- Files ---
pub async fn upload_attachment(file: web_sys::File) -> Result<AttachmentDto, String> {
    let form = FormData::new().map_err(|e| format!("{e:?}"))?;
    let name = file.name();
    let filename = if name.is_empty() { "upload.bin".to_string() } else { name };
    form.append_with_blob_and_filename("file", &file, &filename)
        .map_err(|e| format!("{e:?}"))?;
    let mut req = Request::post(&format!("{API_BASE}/files/upload"));
    if let Some(tok) = get_access_token() {
        req = req.header("Authorization", &format!("Bearer {tok}"));
    }
    let resp = req.body(form).map_err(|e| e.to_string())?.send().await.map_err(|e| e.to_string())?;
    parse_response(resp).await
}

// --- Voice ---
pub async fn join_voice(channel_id: Uuid) -> Result<JoinVoiceResponse, String> {
    post_json(&format!("/voice/channels/{channel_id}/join"), &serde_json::json!({})).await
}

pub async fn leave_voice(channel_id: Uuid) -> Result<(), String> {
    post_empty_res(&format!("/voice/channels/{channel_id}/leave")).await
}

pub async fn update_voice_state(
    channel_id: Uuid,
    req: UpdateVoiceStateRequest,
) -> Result<(), String> {
    patch_json_empty(&format!("/voice/channels/{channel_id}/state"), &req).await
}

pub async fn list_voice_participants(channel_id: Uuid) -> Result<Vec<VoiceParticipantDto>, String> {
    get_json(&format!("/voice/channels/{channel_id}/participants")).await
}

pub async fn join_dm_call(conversation_id: Uuid) -> Result<JoinVoiceResponse, String> {
    post_json(&format!("/voice/dm/{conversation_id}/join"), &serde_json::json!({})).await
}

pub async fn leave_dm_call(conversation_id: Uuid) -> Result<(), String> {
    post_empty_res(&format!("/voice/dm/{conversation_id}/leave")).await
}

pub async fn report_voice_provider_failure(
    req: voices_shared::ReportVoiceProviderFailureRequest,
) -> Result<voices_shared::ReportVoiceProviderFailureResponse, String> {
    post_json("/voice/provider-failed", &req).await
}

// --- Screen Share (Separate Agora Account) ---
pub async fn get_channel_screen_token(
    channel_id: Uuid,
) -> Result<voices_shared::ScreenShareTokenResponse, String> {
    post_json(
        &format!("/screenshare/channels/{channel_id}/token"),
        &serde_json::json!({}),
    )
    .await
}

pub async fn list_channel_screen_sharers(
    channel_id: Uuid,
) -> Result<Vec<voices_shared::ScreenShareParticipantDto>, String> {
    get_json(&format!("/screenshare/channels/{channel_id}/active")).await
}

pub async fn get_dm_screen_token(
    conversation_id: Uuid,
) -> Result<voices_shared::ScreenShareTokenResponse, String> {
    post_json(
        &format!("/screenshare/dm/{conversation_id}/token"),
        &serde_json::json!({}),
    )
    .await
}

pub async fn list_dm_screen_sharers(
    conversation_id: Uuid,
) -> Result<Vec<voices_shared::ScreenShareParticipantDto>, String> {
    get_json(&format!("/screenshare/dm/{conversation_id}/active")).await
}

// --- Notifications & Presence ---
pub async fn list_notifications() -> Result<Vec<NotificationDto>, String> {
    get_json("/notifications").await
}

pub async fn mark_all_notifications_read() -> Result<(), String> {
    post_empty_res("/notifications/read-all").await
}

pub async fn update_presence(req: UpdatePresenceRequest) -> Result<(), String> {
    put_json_empty("/presence", &req).await
}
