use leptos::prelude::*;
use leptos::task::spawn_local;
use uuid::Uuid;
use voices_shared::{ChannelType, GroupRole, UpdateChannelRequest, UpdateVoiceStateRequest};

use crate::api;
use crate::screens::auth_screens::AuthScreens;
use crate::screens::chat_view::ChatView;
use crate::screens::friends_screens::{FriendsView, UserSearchView};
use crate::screens::groups_screens::{
    accept_dm_call, join_voice_channel, leave_dm_call, leave_voice_channel,
    start_dm_call_inner, start_native_screen_share, stop_screen_share, watch_screen_share,
    GroupCreateView, GroupManageView, VoiceChannelView, VoiceSettingsView,
};
use crate::screens::settings_screens::{NotificationsView, ProfileView, SettingsView};
use crate::state::{apply_theme, AppStore, MainScreen};
use crate::voice_bridge;
use crate::ws;

#[component]
fn TitleBar() -> impl IntoView {
    view! {
        <header class="titlebar">
            <div
                class="titlebar-drag"
                data-tauri-drag-region=""
                on:dblclick=move |_| voice_bridge::toggleMaximize()
            ></div>
            <div class="titlebar-brand">
                <div class="brand-dot" style="width:20px; height:20px; border-radius:6px; font-size:11px; pointer-events:none;">"V"</div>
                <span class="titlebar-brand-text">"Voices"</span>
            </div>
            <div class="titlebar-controls">
                <button class="titlebar-btn" title="Küçült" on:click=move |_| voice_bridge::minimize()>
                    <svg viewBox="0 0 12 12" fill="none" stroke="currentColor" stroke-width="1.3">
                        <line x1="1.5" y1="6" x2="10.5" y2="6" />
                    </svg>
                </button>
                <button class="titlebar-btn" title="Ekranı Kapla" on:click=move |_| voice_bridge::toggleMaximize()>
                    <svg viewBox="0 0 12 12" fill="none" stroke="currentColor" stroke-width="1.3">
                        <rect x="2" y="2" width="8" height="8" rx="0.5" />
                    </svg>
                </button>
                <button class="titlebar-btn close" title="Kapat" on:click=move |_| voice_bridge::close()>
                    <svg viewBox="0 0 12 12" fill="none" stroke="currentColor" stroke-width="1.3">
                        <line x1="2" y1="2" x2="10" y2="10" />
                        <line x1="10" y1="2" x2="2" y2="10" />
                    </svg>
                </button>
            </div>
        </header>
    }
}

#[component]
fn ResizeHandles() -> impl IntoView {
    view! {
        <div class="resize-handle resize-n"  on:mousedown=move |_| voice_bridge::startResize("n")></div>
        <div class="resize-handle resize-s"  on:mousedown=move |_| voice_bridge::startResize("s")></div>
        <div class="resize-handle resize-w"  on:mousedown=move |_| voice_bridge::startResize("w")></div>
        <div class="resize-handle resize-e"  on:mousedown=move |_| voice_bridge::startResize("e")></div>
        <div class="resize-handle resize-nw" on:mousedown=move |_| voice_bridge::startResize("nw")></div>
        <div class="resize-handle resize-ne" on:mousedown=move |_| voice_bridge::startResize("ne")></div>
        <div class="resize-handle resize-sw" on:mousedown=move |_| voice_bridge::startResize("sw")></div>
        <div class="resize-handle resize-se" on:mousedown=move |_| voice_bridge::startResize("se")></div>
    }
}

fn merge_message_lists(
    existing: &[voices_shared::MessageDto],
    fetched: Vec<voices_shared::MessageDto>,
) -> Vec<voices_shared::MessageDto> {
    let newest_fetched = fetched.last().map(|m| m.created_at);
    let mut merged = fetched;
    for m in existing {
        if merged.iter().any(|f| f.id == m.id) {
            continue;
        }
        let optimistic_confirmed = merged.iter().any(|f| {
            f.sender.id == m.sender.id
                && f.content.trim() == m.content.trim()
                && (f.created_at - m.created_at).num_seconds().abs() < 120
        });
        if optimistic_confirmed {
            continue;
        }
        if newest_fetched
            .map(|dt| m.created_at >= dt - chrono::Duration::seconds(5))
            .unwrap_or(true)
        {
            merged.push(m.clone());
        }
    }
    merged.sort_by_key(|m| (m.created_at, m.id));
    merged
}

fn apply_fetched_messages(
    store: AppStore,
    key: Uuid,
    fetched: Vec<voices_shared::MessageDto>,
    is_active: bool,
) {
    store.message_cache.update(|cache| {
        let merged = match cache.get(&key) {
            Some(existing) => merge_message_lists(existing, fetched.clone()),
            None => fetched.clone(),
        };
        cache.insert(key, merged);
    });
    if is_active {
        store.messages.update(|current| {
            let merged = merge_message_lists(current, fetched);
            let unchanged = current.len() == merged.len()
                && current.iter().zip(merged.iter()).all(|(a, b)| {
                    a.id == b.id
                        && a.edited_at == b.edited_at
                        && a.deleted_at == b.deleted_at
                        && a.content == b.content
                        && a.reactions.len() == b.reactions.len()
                });
            if !unchanged {
                *current = merged;
            }
        });
    }
}

#[component]
pub fn App() -> impl IntoView {
    let store = AppStore::new();
    let startup_error = RwSignal::new(Option::<String>::None);
    if api::has_saved_session() {
        store.auth_checking.set(true);
    }

    let hydrate_all = move || {
        ws::start_ws_loop(store);
        spawn_local(async move {
            if let Ok(f) = api::list_friends().await {
                store.friends.set(f);
            }
        });
        spawn_local(async move {
            if let Ok(convs) = api::list_conversations().await {
                let active_dm = match store.main_screen.get_untracked() {
                    MainScreen::DirectMessage(cid) => Some(cid),
                    _ => None,
                };
                if let Some(cid) = active_dm {
                    if convs.iter().any(|c| c.id == cid) {
                        spawn_local(async move {
                            if let Ok(msgs) = api::list_dm_messages(cid).await {
                                let active = store.main_screen.get_untracked() == MainScreen::DirectMessage(cid);
                                apply_fetched_messages(store, cid, msgs, active);
                            }
                        });
                    }
                }
                store.conversations.set(convs);
            }
        });
        spawn_local(async move {
            if let Ok(details) = api::list_group_details().await {
                let active_chan = match store.main_screen.get_untracked() {
                    MainScreen::TextChannel { channel_id, .. } => Some(channel_id),
                    _ => None,
                };
                let groups: Vec<voices_shared::GroupDto> =
                    details.iter().map(|d| d.group.clone()).collect();

                store.group_cache.update(|cache| {
                    for d in &details {
                        cache.insert(d.group.id, d.clone());
                    }
                });
                store.voice_channel_participants.update(|map| {
                    for d in &details {
                        for ch in &d.channels {
                            if ch.channel_type == ChannelType::Voice {
                                if ch.voice_participants.is_empty() {
                                    map.remove(&ch.id);
                                } else {
                                    map.insert(ch.id, ch.voice_participants.clone());
                                }
                            }
                        }
                    }
                });

                if let Some(chid) = active_chan {
                    if details.iter().any(|d| {
                        d.channels
                            .iter()
                            .any(|c| c.id == chid && c.channel_type == ChannelType::Text)
                    }) {
                        spawn_local(async move {
                            if let Ok(msgs) = api::list_channel_messages(chid).await {
                                let active = matches!(
                                    store.main_screen.get_untracked(),
                                    MainScreen::TextChannel { channel_id, .. } if channel_id == chid
                                );
                                apply_fetched_messages(store, chid, msgs, active);
                            }
                        });
                    }
                }
                store.groups.set(groups);
            }
        });
        spawn_local(async move {
            if let Ok(n) = api::list_notifications().await {
                store.notifications.set(n);
            }
        });
        spawn_local(async move {
            if let Ok(invs) = api::list_group_invitations().await {
                store.group_invitations.set(invs);
            }
        });
        spawn_local(async move {
            if let Ok(s) = api::get_settings().await {
                apply_theme(&s.theme);
                store.settings.set(Some(s));
            }
        });
    };

    let attempt_restore = move || {
        store.auth_checking.set(true);
        startup_error.set(None);
        spawn_local(async move {
            match api::restore_session().await {
                Ok(Some(user)) => {
                    store.current_user.set(Some(user));
                    hydrate_all();
                }
                Ok(None) => {
                    // No saved session or explicitly expired/revoked
                }
                Err(err) => {
                    startup_error.set(Some(err));
                }
            }
            store.auth_checking.set(false);
        });
    };

    let is_logged_in = Memo::new(move |_| store.current_user.get().is_some());

    // Attempt auto-login from persisted session on startup
    Effect::new(move |_| {
        if api::has_saved_session() {
            attempt_restore();
        }
    });

    // Play startup sound once the app has finished loading its initial screen
    let startup_sound_played = StoredValue::new(false);
    Effect::new(move |_| {
        if !store.auth_checking.get()
            && startup_error.get().is_none()
            && !startup_sound_played.get_value()
        {
            startup_sound_played.set_value(true);
            voice_bridge::playStartup();
        }
    });

    view! {
        <div on:contextmenu=move |ev: web_sys::MouseEvent| ev.prevent_default()>
            <ResizeHandles />
            <TitleBar />
            {move || {
                if store.auth_checking.get() {
                    view! {
                        <div class="auth-shell">
                            <div class="auth-card" style="text-align:center; align-items:center;">
                                <div class="brand-mark" style="justify-content:center;">
                                    <div class="brand-dot">"V"</div>
                                    <span>"Voices"</span>
                                </div>
                                <p class="auth-sub" style="margin-bottom:0;">"Oturum doğrulanıyor..."</p>
                            </div>
                        </div>
                    }.into_any()
                } else if let Some(err) = startup_error.get() {
                    view! {
                        <div class="auth-shell">
                            <div class="auth-card" style="text-align:center; align-items:center;">
                                <div class="brand-mark" style="justify-content:center;">
                                    <div class="brand-dot">"V"</div>
                                    <span>"Voices"</span>
                                </div>
                                <h1 class="auth-title">"Bağlantı Kurulamadı"</h1>
                                <p class="auth-sub">{err}</p>
                                <div style="display:flex; flex-direction:column; gap:10px; width:100%;">
                                    <button class="btn btn-primary" on:click=move |_| attempt_restore()>
                                        "Tekrar Dene"
                                    </button>
                                    <button class="btn btn-surface" on:click=move |_| startup_error.set(None)>
                                        "Giriş Ekranına Git"
                                    </button>
                                </div>
                            </div>
                        </div>
                    }.into_any()
                } else {
                    if is_logged_in.get() {
                        view! { <MainShell store=store /> }.into_any()
                    } else {
                        view! { <AuthScreens store=store on_authenticated=hydrate_all /> }.into_any()
                    }
                }
            }}
            {move || store.toast.get().map(|(is_err, msg)| view! {
                <div class=if is_err { "toast-banner error" } else { "toast-banner" }>{msg}</div>
            })}
        </div>
    }
}

#[derive(Clone)]
enum ContextMenuTarget {
    Group {
        group_id: Uuid,
        is_owner: bool,
        x: i32,
        y: i32,
    },
    Channel {
        channel_id: Uuid,
        current_name: String,
        x: i32,
        y: i32,
    },
    Member {
        user: voices_shared::UserSummary,
        x: i32,
        y: i32,
    },
}

fn format_voice_duration(total_secs: i64) -> String {
    let s = total_secs.max(0);
    let h = s / 3600;
    let m = (s % 3600) / 60;
    let sec = s % 60;
    if h > 0 {
        format!("{:02}:{:02}:{:02}", h, m, sec)
    } else {
        format!("{:02}:{:02}", m, sec)
    }
}

#[component]
fn MainShell(store: AppStore) -> impl IntoView {
    let ctx_menu = RwSignal::new(Option::<ContextMenuTarget>::None);
    let rename_channel = RwSignal::new(Option::<(Uuid, String)>::None);
    let rename_input = RwSignal::new(String::new());
    let rename_error = RwSignal::new(Option::<String>::None);
    let selected_member = RwSignal::new(Option::<voices_shared::UserSummary>::None);
    let member_action_msg = RwSignal::new(Option::<String>::None);
    let now_ms = RwSignal::new(js_sys::Date::now() as i64);
    spawn_local(async move {
        loop {
            gloo_timers::future::TimeoutFuture::new(1000).await;
            if now_ms.try_set(js_sys::Date::now() as i64).is_some() {
                break;
            }
        }
    });
    let open_dm = move |conv_id: Uuid| {
        store.active_group.set(None);
        store.main_screen.set(MainScreen::DirectMessage(conv_id));
        store.conversations.update(|convs| {
            if let Some(c) = convs.iter_mut().find(|c| c.id == conv_id) {
                c.unread_count = 0;
            }
        });
        let cached = store
            .message_cache
            .get_untracked()
            .get(&conv_id)
            .cloned()
            .unwrap_or_default();
        store.messages.set(cached);
        spawn_local(async move {
            if let Ok(msgs) = api::list_dm_messages(conv_id).await {
                if let Some(last) = msgs.last() {
                    let last_id = last.id;
                    spawn_local(async move {
                        let _ = api::mark_dm_read(conv_id, last_id).await;
                    });
                }
                let active = store.main_screen.get_untracked() == MainScreen::DirectMessage(conv_id);
                apply_fetched_messages(store, conv_id, msgs, active);
            }
        });
    };

    let group_open_gen = RwSignal::new(0u64);
    let open_group = move |group_id: Uuid| {
        let my_gen = group_open_gen.get_untracked().wrapping_add(1);
        group_open_gen.set(my_gen);
        if store
            .active_group
            .get_untracked()
            .map(|d| d.group.id == group_id)
            .unwrap_or(false)
        {
            store.active_group.set(None);
            return;
        }
        if let Some(existing) = store.group_cache.get_untracked().get(&group_id).cloned().or_else(|| {
            store.active_group.get_untracked().filter(|d| d.group.id == group_id)
        }) {
            let first_text = existing
                .channels
                .iter()
                .find(|c| c.channel_type == ChannelType::Text)
                .map(|c| c.id);
            store.active_group.set(Some(existing.clone()));
            if let Some(cid) = first_text {
                let cached = store.message_cache.get_untracked().get(&cid).cloned().unwrap_or_default();
                store.messages.set(cached);
                store.main_screen.set(MainScreen::TextChannel { group_id, channel_id: cid });
                spawn_local(async move {
                    if let Ok(msgs) = api::list_channel_messages(cid).await {
                        let active = store.main_screen.get_untracked() == (MainScreen::TextChannel { group_id, channel_id: cid });
                        apply_fetched_messages(store, cid, msgs, active);
                    }
                });
            } else {
                store.main_screen.set(MainScreen::GroupManage(group_id));
            }
            for ch in existing.channels.iter().filter(|c| c.channel_type == ChannelType::Voice) {
                let vcid = ch.id;
                spawn_local(async move {
                    if let Ok(parts) = api::list_voice_participants(vcid).await {
                        store.voice_channel_participants.update(|m| {
                            m.insert(vcid, parts);
                        });
                    }
                });
            }
            return;
        }
        store.messages.set(vec![]);
        spawn_local(async move {
            if let Ok(detail) = api::get_group_detail(group_id).await {
                store.group_cache.update(|c| {
                    c.insert(group_id, detail.clone());
                });
                if group_open_gen.get_untracked() != my_gen {
                    return;
                }
                store.active_group.set(Some(detail.clone()));
                let first_text = detail
                    .channels
                    .iter()
                    .find(|c| c.channel_type == ChannelType::Text)
                    .map(|c| c.id);
                if let Some(cid) = first_text {
                    store.main_screen.set(MainScreen::TextChannel {
                        group_id,
                        channel_id: cid,
                    });
                    if let Ok(msgs) = api::list_channel_messages(cid).await {
                        let active = store.main_screen.get_untracked()
                            == (MainScreen::TextChannel {
                                group_id,
                                channel_id: cid,
                            });
                        apply_fetched_messages(store, cid, msgs, active);
                    }
                } else {
                    store.main_screen.set(MainScreen::GroupManage(group_id));
                }
            }
        });
    };

    let open_channel = move |group_id: Uuid, channel_id: Uuid, ctype: ChannelType| {
        if ctype == ChannelType::Voice {
            store.main_screen.set(MainScreen::VoiceChannel {
                group_id,
                channel_id,
            });
            join_voice_channel(store, channel_id, None);
        } else {
            store.active_group.update(|ag| {
                if let Some(detail) = ag {
                    if let Some(ch) = detail.channels.iter_mut().find(|c| c.id == channel_id) {
                        ch.unread_count = 0;
                    }
                }
            });
            store.group_cache.update(|cache| {
                if let Some(detail) = cache.get_mut(&group_id) {
                    if let Some(ch) = detail.channels.iter_mut().find(|c| c.id == channel_id) {
                        ch.unread_count = 0;
                    }
                }
            });
            store.main_screen.set(MainScreen::TextChannel {
                group_id,
                channel_id,
            });
            let cached = store
                .message_cache
                .get_untracked()
                .get(&channel_id)
                .cloned()
                .unwrap_or_default();
            store.messages.set(cached);
            spawn_local(async move {
                if let Ok(msgs) = api::list_channel_messages(channel_id).await {
                    if let Some(last) = msgs.last() {
                        let last_id = last.id;
                        spawn_local(async move {
                            let _ = api::mark_channel_read(channel_id, last_id).await;
                        });
                    }
                    let active = store.main_screen.get_untracked()
                        == (MainScreen::TextChannel {
                            group_id,
                            channel_id,
                        });
                    apply_fetched_messages(store, channel_id, msgs, active);
                }
            });
        }
    };

    let status_menu_open = RwSignal::new(false);
    let hover_live_preview = RwSignal::new(Option::<(Uuid, String, i32, i32)>::None);

    Effect::new(move |_| {
        let enabled = store.overlay_enabled.get();
        let active = enabled && store.active_voice_channel.get().is_some();
        let parts = if active {
            store.voice_participants.get()
        } else {
            vec![]
        };
        let payload: Vec<serde_json::Value> = parts
            .into_iter()
            .filter(|p| p.is_speaking)
            .map(|p| {
                let avatar = p.user.avatar_url.map(|u| api::resolve_media_url(&u));
                serde_json::json!({
                    "id": p.user.id.to_string(),
                    "display_name": p.user.display_name,
                    "avatar_url": avatar,
                    "is_speaking": p.is_speaking,
                    "is_muted": p.is_muted,
                    "is_deafened": p.is_deafened,
                })
            })
            .collect();
        if let Ok(json) = serde_json::to_string(&payload) {
            voice_bridge::overlayUpdate(active, &json);
        }
    });

    view! {
        <div class="app-shell" on:click=move |_| status_menu_open.set(false)>
            // LEFT SIDEBAR
            <aside class="left-sidebar">
                <div class="sidebar-scroll">
                    <div class="nav-primary-group">
                        <button
                            class=move || if store.main_screen.get() == MainScreen::Dashboard { "nav-item active" } else { "nav-item" }
                            on:click=move |_| store.main_screen.set(MainScreen::Dashboard)
                        >
                            <span class="nav-label">
                                <svg class="nav-icon" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.6"><path d="M2.5 7.5L8 3l5.5 4.5v5.5a1 1 0 0 1-1 1h-3v-4h-3v4h-3a1 1 0 0 1-1-1V7.5z"/></svg>
                                "Ana Sayfa"
                            </span>
                        </button>
                        <button
                            class=move || if matches!(store.main_screen.get(), MainScreen::FriendsAll | MainScreen::FriendsOnline | MainScreen::FriendsIncoming | MainScreen::FriendsOutgoing) { "nav-item active" } else { "nav-item" }
                            on:click=move |_| store.main_screen.set(MainScreen::FriendsAll)
                        >
                            <span class="nav-label">
                                <svg class="nav-icon" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.6"><circle cx="6" cy="5.5" r="2.5"/><path d="M1.5 13.5c0-2.2 2-3.5 4.5-3.5s4.5 1.3 4.5 3.5"/><circle cx="11.5" cy="6" r="1.8"/><path d="M12.5 10.2c1.4.4 2.2 1.4 2.2 2.8"/></svg>
                                "Arkadaşlar"
                            </span>
                            {move || {
                                let inc = store.friends.get().incoming_requests.len();
                                (inc > 0).then(|| view! { <span class="badge">{inc}</span> })
                            }}
                        </button>
                        <button
                            class=move || if store.main_screen.get() == MainScreen::UserSearch { "nav-item active" } else { "nav-item" }
                            on:click=move |_| store.main_screen.set(MainScreen::UserSearch)
                        >
                            <span class="nav-label">
                                <svg class="nav-icon" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.6"><circle cx="7" cy="7" r="4.5"/><path d="M10.5 10.5L14 14"/></svg>
                                "Kullanıcı Bul"
                            </span>
                        </button>
                        <button
                            class=move || if matches!(store.main_screen.get(), MainScreen::DirectMessages | MainScreen::DirectMessage(_)) { "nav-item active" } else { "nav-item" }
                            on:click=move |_| {
                                store.main_screen.set(MainScreen::DirectMessages);
                                spawn_local(async move {
                                    if let Ok(convs) = api::list_conversations().await {
                                        store.conversations.set(convs);
                                    }
                                });
                            }
                        >
                            <span class="nav-label">
                                <svg class="nav-icon" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.6"><path d="M2.5 3.5h11a1 1 0 0 1 1 1v6.5a1 1 0 0 1-1 1H6l-3.5 2.5V4.5a1 1 0 0 1 1-1z"/></svg>
                                "Mesajlar"
                            </span>
                            {move || {
                                let unread: i64 = store.conversations.get().iter().map(|c| c.unread_count).sum();
                                (unread > 0).then(|| view! { <span class="badge">{unread}</span> })
                            }}
                        </button>
                        <button
                            class=move || if store.main_screen.get() == MainScreen::Notifications { "nav-item active" } else { "nav-item" }
                            on:click=move |_| {
                                store.main_screen.set(MainScreen::Notifications);
                                spawn_local(async move {
                                    if let Ok(n) = api::list_notifications().await {
                                        store.notifications.set(n);
                                    }
                                    if let Ok(invs) = api::list_group_invitations().await {
                                        store.group_invitations.set(invs);
                                    }
                                });
                            }
                        >
                            <span class="nav-label">
                                <svg class="nav-icon" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.6"><path d="M4 6.5a4 4 0 1 1 8 0c0 3 1.5 4.5 1.5 4.5H2.5S4 9.5 4 6.5z"/><path d="M6.5 13a1.5 1.5 0 0 0 3 0"/></svg>
                                "Bildirimler"
                            </span>
                            {move || {
                                let unread = store.notifications.get().iter().filter(|n| !n.is_read && n.kind != "direct_message").count()
                                    + store.group_invitations.get().len();
                                (unread > 0).then(|| view! { <span class="badge">{unread}</span> })
                            }}
                        </button>
                    </div>

                    <div class="nav-section-title">
                        <span>"Gruplar"</span>
                        <button class="icon-btn ghost sm-icon" title="Yeni Grup Oluştur" on:click=move |_| store.main_screen.set(MainScreen::GroupCreate)>
                            <svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.8">
                                <line x1="8" y1="3" x2="8" y2="13"/>
                                <line x1="3" y1="8" x2="13" y2="8"/>
                            </svg>
                        </button>
                    </div>
                    <For
                        each=move || store.groups.get()
                        key=|g| (g.id, g.name.clone(), g.my_role.as_str())
                        children=move |g| {
                            let gid = g.id;
                            let is_owner = g.my_role == GroupRole::Owner;
                            let is_selected = Memo::new(move |_| {
                                store.active_group.get().map(|d| d.group.id == gid).unwrap_or(false)
                            });
                            view! {
                                <div>
                                    <div
                                        class=move || if is_selected.get() { "nav-item active" } else { "nav-item" }
                                        style="padding:4px 6px; cursor:pointer;"
                                        on:click=move |_| open_group(gid)
                                        on:contextmenu=move |ev: web_sys::MouseEvent| {
                                            ev.prevent_default();
                                            ev.stop_propagation();
                                            ctx_menu.set(Some(ContextMenuTarget::Group {
                                                group_id: gid,
                                                is_owner,
                                                x: ev.client_x(),
                                                y: ev.client_y(),
                                            }));
                                        }
                                    >
                                        <span style="flex:1; text-align:left; padding:3px 4px; font-weight:500;">
                                            {g.name.clone()}
                                        </span>
                                        {move || {
                                            let group_unread: i64 = if is_selected.get() {
                                                0
                                            } else {
                                                store.group_cache
                                                    .get()
                                                    .get(&gid)
                                                    .map(|d| d.channels.iter().map(|c| c.unread_count).sum())
                                                    .unwrap_or(0)
                                            };
                                            (group_unread > 0).then(|| view! { <span class="badge">{group_unread}</span> })
                                        }}
                                        {move || if is_selected.get() {
                                            view! {
                                                <button class="icon-btn ghost sm-icon" title="Grup Ayarları" on:click=move |ev: web_sys::MouseEvent| {
                                                    ev.stop_propagation();
                                                    store.main_screen.set(MainScreen::GroupManage(gid));
                                                }>
                                                    <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round">
                                                        <circle cx="12" cy="12" r="3"/>
                                                        <path d="M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 1 1-2.83 2.83l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 0 1-4 0v-.09A1.65 1.65 0 0 0 9 19.4a1.65 1.65 0 0 0-1.82.33l-.06.06a2 2 0 1 1-2.83-2.83l.06-.06a1.65 1.65 0 0 0 .33-1.82 1.65 1.65 0 0 0-1.51-1H3a2 2 0 0 1 0-4h.09A1.65 1.65 0 0 0 4.6 9a1.65 1.65 0 0 0-.33-1.82l-.06-.06a2 2 0 1 1 2.83-2.83l.06.06a1.65 1.65 0 0 0 1.82.33H9a1.65 1.65 0 0 0 1-1.51V3a2 2 0 0 1 4 0v.09a1.65 1.65 0 0 0 1 1.51 1.65 1.65 0 0 0 1.82-.33l.06-.06a2 2 0 1 1 2.83 2.83l-.06.06a1.65 1.65 0 0 0-.33 1.82V9a1.65 1.65 0 0 0 1.51 1H21a2 2 0 0 1 0 4h-.09a1.65 1.65 0 0 0-1.51 1z"/>
                                                    </svg>
                                                </button>
                                            }.into_any()
                                        } else {
                                            view! {
                                                <span class="group-expand-hint" aria-hidden="true">
                                                    <svg width="14" height="14" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round">
                                                        <path d="M6 3.5L10.5 8 6 12.5"/>
                                                    </svg>
                                                </span>
                                            }.into_any()
                                        }}
                                    </div>
                                    {move || {
                                        if !is_selected.get() {
                                            return None;
                                        }
                                        let channels = store.active_group.get()
                                            .filter(|d| d.group.id == gid)
                                            .map(|d| d.channels)
                                            .unwrap_or_default();
                                        if channels.is_empty() {
                                            return None;
                                        }
                                        Some(view! {
                                            <div class="group-tree-channels">
                                                {channels.into_iter().map(|ch| {
                                                    let chid = ch.id;
                                                    let ctype = ch.channel_type;
                                                    let ch_name_for_ctx = ch.name.clone();
                                                    let ch_active = matches!(
                                                        store.main_screen.get(),
                                                        MainScreen::TextChannel { channel_id, .. }
                                                            | MainScreen::VoiceChannel { channel_id, .. }
                                                            | MainScreen::VoiceSettings { channel_id, .. }
                                                        if channel_id == chid
                                                    );
                                                    let ch_parts = if ctype == ChannelType::Voice {
                                                        if store.active_voice_channel.get() == Some(chid) {
                                                            store.voice_participants.get()
                                                        } else {
                                                            store.voice_channel_participants.get().get(&chid).cloned().unwrap_or_default()
                                                        }
                                                    } else {
                                                        vec![]
                                                    };
                                                    let is_connecting_here = store.active_voice_channel.get() == Some(chid)
                                                        && store.voice_status.get().starts_with("Bağlanıyor");
                                                    let me_id = store.current_user.get_untracked().map(|u| u.id);
                                                    view! {
                                                        <div>
                                                            <button
                                                                class=if ch_active { "nav-item active" } else { "nav-item" }
                                                                on:click=move |_| open_channel(gid, chid, ctype)
                                                                on:contextmenu=move |ev: web_sys::MouseEvent| {
                                                                    ev.prevent_default();
                                                                    ev.stop_propagation();
                                                                    ctx_menu.set(Some(ContextMenuTarget::Channel {
                                                                        channel_id: chid,
                                                                        current_name: ch_name_for_ctx.clone(),
                                                                        x: ev.client_x(),
                                                                        y: ev.client_y(),
                                                                    }));
                                                                }
                                                            >
                                                                <span class="nav-label">
                                                                    {if ctype == ChannelType::Voice {
                                                                        view! { <svg class="nav-icon" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.6"><path d="M2.5 6.5h2.5l3-2.5v8l-3-2.5H2.5z"/><path d="M10.5 5.5a3.5 3.5 0 0 1 0 5"/><path d="M12.5 3.5a6 6 0 0 1 0 9"/></svg> }.into_any()
                                                                    } else {
                                                                        view! { <span style="font-weight:700; opacity:0.75; width:16px; text-align:center;">"#"</span> }.into_any()
                                                                    }}
                                                                    <span>{ch.name}</span>
                                                                </span>
                                                                {(ch.unread_count > 0).then(|| view! { <span class="badge">{ch.unread_count}</span> })}
                                                                {(ctype == ChannelType::Voice && store.active_voice_channel.get() != Some(chid)).then(|| view! {
                                                                    <span class="voice-join-hint">"Katıl"</span>
                                                                })}
                                                            </button>
                                                            {(!ch_parts.is_empty()).then(|| view! {
                                                                <div class="voice-tree-users">
                                                                    {ch_parts.into_iter().map(|vp| {
                                                                        let vp_uid = vp.user.id;
                                                                        let vp_user_click = vp.user.clone();
                                                                        let vp_user_ctx = vp.user.clone();
                                                                        let vp_user_gear = vp.user.clone();
                                                                        let init = vp.user.display_name.chars().next().unwrap_or('U').to_uppercase().to_string();
                                                                        let av = vp.user.avatar_url.clone().map(|u| api::resolve_media_url(&u));
                                                                        let in_this_voice = store.active_voice_channel.get() == Some(chid);
                                                                        let ring = if in_this_voice && vp.is_speaking { "box-shadow: 0 0 0 2px var(--success);" } else { "" };
                                                                        let show_timer = !(is_connecting_here && Some(vp_uid) == me_id);
                                                                        let joined_ms = vp.joined_at.timestamp_millis() + api::voice_clock_offset_ms();
                                                                        let is_live = Memo::new(move |_| {
                                                                            let in_map = store
                                                                                .channel_screen_sharers
                                                                                .get()
                                                                                .get(&chid)
                                                                                .map(|list| list.iter().any(|s| s.user.id == vp_uid))
                                                                                .unwrap_or(false);
                                                                            let self_live = store.active_voice_channel.get() == Some(chid)
                                                                                && Some(vp_uid) == me_id
                                                                                && store.screen_sharing_active.get();
                                                                            in_map || self_live
                                                                        });
                                                                        view! {
                                                                            <div
                                                                                class="voice-tree-user"
                                                                                title="Profili görüntüle (sağ tık: kullanıcı ayarları)"
                                                                                on:click=move |_| {
                                                                                    member_action_msg.set(None);
                                                                                    selected_member.set(Some(vp_user_click.clone()));
                                                                                }
                                                                                on:contextmenu=move |ev: web_sys::MouseEvent| {
                                                                                    ev.prevent_default();
                                                                                    ev.stop_propagation();
                                                                                    ctx_menu.set(Some(ContextMenuTarget::Member {
                                                                                        user: vp_user_ctx.clone(),
                                                                                        x: ev.client_x(),
                                                                                        y: ev.client_y(),
                                                                                    }));
                                                                                }
                                                                            >
                                                                                <button
                                                                                    type="button"
                                                                                    class="voice-tree-user-gear"
                                                                                    title="Kullanıcı Ses ve Ayarları"
                                                                                    on:click=move |ev: web_sys::MouseEvent| {
                                                                                        ev.stop_propagation();
                                                                                        ctx_menu.set(Some(ContextMenuTarget::Member {
                                                                                            user: vp_user_gear.clone(),
                                                                                            x: ev.client_x(),
                                                                                            y: ev.client_y(),
                                                                                        }));
                                                                                    }
                                                                                >
                                                                                    <svg width="12" height="12" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.6">
                                                                                        <line x1="3" y1="4" x2="13" y2="4"/>
                                                                                        <circle cx="6" cy="4" r="1.5" fill="currentColor"/>
                                                                                        <line x1="3" y1="8" x2="13" y2="8"/>
                                                                                        <circle cx="10.5" cy="8" r="1.5" fill="currentColor"/>
                                                                                        <line x1="3" y1="12" x2="13" y2="12"/>
                                                                                        <circle cx="5" cy="12" r="1.5" fill="currentColor"/>
                                                                                    </svg>
                                                                                </button>
                                                                                <div class="voice-tree-user-avatar" style=ring>
                                                                                    {match av {
                                                                                        Some(src) => view! { <img src=src alt="Avatar" /> }.into_any(),
                                                                                        None => view! { <span>{init}</span> }.into_any(),
                                                                                    }}
                                                                                </div>
                                                                                <span style="overflow:hidden; text-overflow:ellipsis; white-space:nowrap; flex:1; min-width:0;">{vp.user.display_name.clone()}</span>
                                                                                {move || is_live.get().then(|| {
                                                                                    let live_name = vp.user.display_name.clone();
                                                                                    view! {
                                                                                        <span
                                                                                            style="background:rgba(242,63,67,0.22); color:#ff6469; border:1px solid rgba(242,63,67,0.5); font-size:8.5px; font-weight:700; padding:1px 4px; border-radius:4px; letter-spacing:0.3px; flex-shrink:0; cursor:pointer;"
                                                                                            title="Yayını izlemek için tıkla"
                                                                                            on:mouseenter=move |ev: web_sys::MouseEvent| {
                                                                                                hover_live_preview.set(Some((vp_uid, live_name.clone(), ev.client_x(), ev.client_y())));
                                                                                            }
                                                                                            on:mouseleave=move |_| {
                                                                                                hover_live_preview.set(None);
                                                                                            }
                                                                                            on:click=move |ev: web_sys::MouseEvent| {
                                                                                                ev.stop_propagation();
                                                                                                hover_live_preview.set(None);
                                                                                                if let Some(detail) = store.group_cache.get_untracked().get(&gid).cloned() {
                                                                                                    store.active_group.set(Some(detail));
                                                                                                }
                                                                                                store.main_screen.set(MainScreen::VoiceChannel {
                                                                                                    group_id: gid,
                                                                                                    channel_id: chid,
                                                                                                });
                                                                                                if store.active_voice_channel.get_untracked() != Some(chid) {
                                                                                                    join_voice_channel(store, chid, None);
                                                                                                }
                                                                                                if Some(vp_uid) != me_id {
                                                                                                    watch_screen_share(store, Some(chid), None, vp_uid);
                                                                                                }
                                                                                            }
                                                                                        >
                                                                                            "CANLI"
                                                                                        </span>
                                                                                    }
                                                                                })}
                                                                                {show_timer.then(|| view! {
                                                                                    <span class="voice-tree-timer">{move || format_voice_duration((now_ms.get() - joined_ms) / 1000)}</span>
                                                                                })}
                                                                            </div>
                                                                        }
                                                                    }).collect_view()}
                                                                </div>
                                                            })}
                                                        </div>
                                                    }
                                                }).collect_view()}
                                            </div>
                                        })
                                    }}
                                </div>
                            }
                        }
                    />
                </div>

                {move || store.incoming_call.get().map(|(cid, caller)| view! {
                    <div class="voice-bar" style="background:rgba(34, 255, 102, 0.12); border-top:1px solid var(--accent);">
                        <div style="font-size:12px; font-weight:600; color:var(--accent);">
                            {format!("{} seni arıyor...", caller.display_name)}
                        </div>
                        <div style="display:flex; gap:6px; margin-top:4px;">
                            <button class="btn btn-primary btn-sm" style="flex:1;" on:click=move |_| {
                                store.main_screen.set(MainScreen::DirectMessage(cid));
                                accept_dm_call(store, cid);
                            }>"Katıl"</button>
                            <button class="btn btn-danger btn-sm" style="flex:1;" on:click=move |_| {
                                store.incoming_call.set(None);
                                spawn_local(async move {
                                    let _ = api::leave_dm_call(cid).await;
                                });
                            }>"Reddet"</button>
                        </div>
                    </div>
                })}

                {move || store.active_dm_call.get().map(|dm_cid| {
                    let dm_peer_label = move || -> String {
                        store.conversations
                            .get()
                            .into_iter()
                            .find(|c| c.id == dm_cid)
                            .map(|c| c.peer.display_name)
                            .unwrap_or_else(|| "Direkt Arama".to_string())
                    };
                    view! {
                    <div class="voice-bar">
                        <div class="voice-bar-header">
                            <div class="voice-bar-info">
                                <div
                                    class="voice-bar-status"
                                    style=move || if store.voice_status.get().starts_with("Bağlandı") {
                                        "color:var(--success);"
                                    } else {
                                        "color:var(--warning);"
                                    }
                                >
                                    <span class=move || if store.voice_status.get().starts_with("Bağlandı") {
                                        "status-dot status-online"
                                    } else {
                                        "status-dot status-idle"
                                    }></span>
                                    <span>{move || {
                                        let s = store.voice_status.get();
                                        if s.starts_with("Bağlandı") {
                                            "Ses Bağlı".to_string()
                                        } else {
                                            s
                                        }
                                    }}</span>
                                </div>
                                <div class="voice-bar-channel">
                                    {dm_peer_label}
                                </div>
                            </div>
                            <button
                                class="voice-disconnect-btn"
                                title="Aramayı Bitir"
                                on:click=move |_| leave_dm_call(store, dm_cid)
                            >
                                <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
                                    <path d="M10.68 13.31a16 16 0 0 0 3.41 2.6l1.27-1.27a2 2 0 0 1 2.11-.45 12.84 12.84 0 0 0 2.81.7 2 2 0 0 1 1.72 2v3a2 2 0 0 1-2.18 2 19.79 19.79 0 0 1-8.63-3.07 19.42 19.42 0 0 1-3.33-2.67m-2.67-3.34a19.79 19.79 0 0 1-3.07-8.63A2 2 0 0 1 4.11 2h3a2 2 0 0 1 2 1.72 12.84 12.84 0 0 0 .7 2.81 2 2 0 0 1-.45 2.11L8.09 9.91"/>
                                    <line x1="22" y1="2" x2="2" y2="22"/>
                                </svg>
                            </button>
                        </div>
                        <div class="voice-bar-controls">
                            <button
                                class=move || if store.voice_muted.get() { "voice-ctrl-btn active-muted" } else { "voice-ctrl-btn" }
                                disabled=move || store.voice_deafened.get()
                                title=move || if store.voice_deafened.get() { "Sağırlaştırma açıkken mikrofon açılamaz" } else if store.voice_muted.get() { "Mikrofonu Aç" } else { "Sustur" }
                                on:click=move |_| {
                                    if store.voice_deafened.get_untracked() {
                                        return;
                                    }
                                    let next = !store.voice_muted.get();
                                    store.voice_muted.set(next);
                                    spawn_local(async move {
                                        let _ = voice_bridge::setMuted(next).await;
                                    });
                                }
                            >
                                <svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5">
                                    <rect x="5.5" y="2" width="5" height="8" rx="2.5"/>
                                    <path d="M3 8a5 5 0 0 0 10 0"/>
                                    <path d="M8 13v2"/>
                                    {move || store.voice_muted.get().then(|| view! { <path d="M2.5 2.5l11 11" stroke-width="1.7"/> })}
                                </svg>
                            </button>
                            <button
                                class=move || if store.voice_deafened.get() { "voice-ctrl-btn active-muted" } else { "voice-ctrl-btn" }
                                title=move || if store.voice_deafened.get() { "Sesi Aç" } else { "Sağırlaştır" }
                                on:click=move |_| {
                                    let next = !store.voice_deafened.get();
                                    store.voice_deafened.set(next);
                                    voice_bridge::setDeafened(next);
                                    if next && !store.voice_muted.get_untracked() {
                                        store.voice_muted.set(true);
                                        spawn_local(async move {
                                            let _ = voice_bridge::setMuted(true).await;
                                        });
                                    }
                                }
                            >
                                <svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5">
                                    <path d="M3 9V8a5 5 0 0 1 10 0v1"/>
                                    <rect x="2" y="9" width="2.5" height="4" rx="1"/>
                                    <rect x="11.5" y="9" width="2.5" height="4" rx="1"/>
                                    {move || store.voice_deafened.get().then(|| view! { <path d="M2.5 2.5l11 11" stroke-width="1.7"/> })}
                                </svg>
                            </button>
                            <button
                                class=move || if store.screen_sharing_active.get() { "voice-ctrl-btn active-green" } else { "voice-ctrl-btn" }
                                title=move || if store.screen_sharing_active.get() { "Ekran Paylaşımını Durdur" } else { "Ekran Paylaş (720p 30FPS)" }
                                on:click=move |_| {
                                    if store.screen_sharing_active.get_untracked() {
                                        stop_screen_share(store, None, Some(dm_cid));
                                    } else {
                                        store.screen_share_modal.set(Some((None, Some(dm_cid))));
                                    }
                                }
                            >
                                <svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5">
                                    <rect x="1.5" y="2.5" width="13" height="9" rx="1.5"/>
                                    <path d="M5.5 14h5M8 11.5V14"/>
                                </svg>
                            </button>
                        </div>
                    </div>
                }})}

                {move || store.active_voice_channel.get().map(|vc_id| {
                    let voice_channel_label = move || -> String {
                        if let Some(group) = store.group_cache.get().values().find(|g| g.channels.iter().any(|c| c.id == vc_id)) {
                            if let Some(ch) = group.channels.iter().find(|c| c.id == vc_id) {
                                return format!("{} / {}", group.group.name, ch.name);
                            }
                        }
                        if let Some(group) = store.active_group.get() {
                            if let Some(ch) = group.channels.iter().find(|c| c.id == vc_id) {
                                return format!("{} / {}", group.group.name, ch.name);
                            }
                        }
                        "Sesli Sohbet".to_string()
                    };

                    view! {
                    <div class="voice-bar">
                        <div class="voice-bar-header">
                            <div class="voice-bar-info">
                                <div
                                    class="voice-bar-status"
                                    style=move || if store.voice_status.get().starts_with("Bağlandı") {
                                        "color:var(--success);"
                                    } else {
                                        "color:var(--warning);"
                                    }
                                >
                                    <span class=move || if store.voice_status.get().starts_with("Bağlandı") {
                                        "status-dot status-online"
                                    } else {
                                        "status-dot status-idle"
                                    }></span>
                                    <span>{move || {
                                        let s = store.voice_status.get();
                                        if s.starts_with("Bağlandı") {
                                            "Ses Bağlı".to_string()
                                        } else {
                                            s
                                        }
                                    }}</span>
                                </div>
                                <div class="voice-bar-channel">
                                    {voice_channel_label}
                                </div>
                            </div>
                            <button
                                class="voice-disconnect-btn"
                                title="Sesli Sohbetten Çık"
                                on:click=move |_| leave_voice_channel(store, vc_id)
                            >
                                <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
                                    <path d="M10.68 13.31a16 16 0 0 0 3.41 2.6l1.27-1.27a2 2 0 0 1 2.11-.45 12.84 12.84 0 0 0 2.81.7 2 2 0 0 1 1.72 2v3a2 2 0 0 1-2.18 2 19.79 19.79 0 0 1-8.63-3.07 19.42 19.42 0 0 1-3.33-2.67m-2.67-3.34a19.79 19.79 0 0 1-3.07-8.63A2 2 0 0 1 4.11 2h3a2 2 0 0 1 2 1.72 12.84 12.84 0 0 0 .7 2.81 2 2 0 0 1-.45 2.11L8.09 9.91"/>
                                    <line x1="22" y1="2" x2="2" y2="22"/>
                                </svg>
                            </button>
                        </div>
                        <div class="voice-bar-controls">
                            <button
                                class=move || if store.voice_muted.get() { "voice-ctrl-btn active-muted" } else { "voice-ctrl-btn" }
                                disabled=move || store.voice_deafened.get()
                                title=move || if store.voice_deafened.get() { "Sağırlaştırma açıkken mikrofon açılamaz" } else if store.voice_muted.get() { "Mikrofonu Aç" } else { "Sustur" }
                                on:click=move |_| {
                                    if store.voice_deafened.get_untracked() {
                                        return;
                                    }
                                    let next = !store.voice_muted.get();
                                    store.voice_muted.set(next);
                                    if let Some(me) = store.current_user.get_untracked() {
                                        store.voice_participants.update(|l| {
                                            if let Some(p) = l.iter_mut().find(|x| x.user.id == me.id) { p.is_muted = next; }
                                        });
                                        store.voice_channel_participants.update(|map| {
                                            if let Some(l) = map.get_mut(&vc_id) {
                                                if let Some(p) = l.iter_mut().find(|x| x.user.id == me.id) { p.is_muted = next; }
                                            }
                                        });
                                    }
                                    spawn_local(async move {
                                        let _ = voice_bridge::setMuted(next).await;
                                    });
                                    spawn_local(async move {
                                        let _ = api::update_voice_state(vc_id, UpdateVoiceStateRequest { is_muted: Some(next), is_deafened: None, is_speaking: None }).await;
                                    });
                                }
                            >
                                <svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5">
                                    <rect x="5.5" y="2" width="5" height="8" rx="2.5"/>
                                    <path d="M3 8a5 5 0 0 0 10 0"/>
                                    <path d="M8 13v2"/>
                                    {move || store.voice_muted.get().then(|| view! { <path d="M2.5 2.5l11 11" stroke-width="1.7"/> })}
                                </svg>
                            </button>
                            <button
                                class=move || if store.voice_deafened.get() { "voice-ctrl-btn active-muted" } else { "voice-ctrl-btn" }
                                title=move || if store.voice_deafened.get() { "Sesi Aç" } else { "Sağırlaştır" }
                                on:click=move |_| {
                                    let next = !store.voice_deafened.get();
                                    store.voice_deafened.set(next);
                                    voice_bridge::setDeafened(next);
                                    if next && !store.voice_muted.get_untracked() {
                                        store.voice_muted.set(true);
                                        spawn_local(async move {
                                            let _ = voice_bridge::setMuted(true).await;
                                        });
                                    }
                                    if let Some(me) = store.current_user.get_untracked() {
                                        store.voice_participants.update(|l| {
                                            if let Some(p) = l.iter_mut().find(|x| x.user.id == me.id) {
                                                p.is_deafened = next;
                                                if next { p.is_muted = true; }
                                            }
                                        });
                                        store.voice_channel_participants.update(|map| {
                                            if let Some(l) = map.get_mut(&vc_id) {
                                                if let Some(p) = l.iter_mut().find(|x| x.user.id == me.id) {
                                                    p.is_deafened = next;
                                                    if next { p.is_muted = true; }
                                                }
                                            }
                                        });
                                    }
                                    spawn_local(async move {
                                        let _ = api::update_voice_state(vc_id, UpdateVoiceStateRequest { is_muted: if next { Some(true) } else { None }, is_deafened: Some(next), is_speaking: None }).await;
                                    });
                                }
                            >
                                <svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5">
                                    <path d="M3 9V8a5 5 0 0 1 10 0v1"/>
                                    <rect x="2" y="9" width="2.5" height="4" rx="1"/>
                                    <rect x="11.5" y="9" width="2.5" height="4" rx="1"/>
                                    {move || store.voice_deafened.get().then(|| view! { <path d="M2.5 2.5l11 11" stroke-width="1.7"/> })}
                                </svg>
                            </button>
                            <button
                                class=move || if store.screen_sharing_active.get() { "voice-ctrl-btn active-green" } else { "voice-ctrl-btn" }
                                title=move || if store.screen_sharing_active.get() { "Ekran Paylaşımını Durdur" } else { "Ekran Paylaş (720p 30FPS)" }
                                on:click=move |_| {
                                    if store.screen_sharing_active.get_untracked() {
                                        stop_screen_share(store, Some(vc_id), None);
                                    } else {
                                        store.screen_share_modal.set(Some((Some(vc_id), None)));
                                    }
                                }
                            >
                                <svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5">
                                    <rect x="1.5" y="2.5" width="13" height="9" rx="1.5"/>
                                    <path d="M5.5 14h5M8 11.5V14"/>
                                </svg>
                            </button>
                        </div>
                    </div>
                }
                })}

                {
                    let my_status = Memo::new(move |_| {
                        store.current_user.get().map(|u| u.status).unwrap_or(voices_shared::PresenceStatus::Offline)
                    });
                    let my_profile_info = Memo::new(move |_| {
                        store.current_user.get().map(|u| (u.display_name, u.username, u.avatar_url))
                    });
                    let set_presence = move |new_status: voices_shared::PresenceStatus| {
                        status_menu_open.set(false);
                        store.current_user.update(|u_opt| {
                            if let Some(u) = u_opt {
                                u.status = new_status;
                            }
                        });
                        spawn_local(async move {
                            let req = voices_shared::UpdatePresenceRequest {
                                status: new_status,
                                custom_status: None,
                            };
                            if let Err(e) = api::update_presence(req).await {
                                store.show_toast(true, format!("Durum güncellenemedi: {e}"));
                            }
                        });
                    };
                    view! {
                        <div class="sidebar-footer" style="position:relative;" on:click=move |ev| ev.stop_propagation()>
                            <div
                                class="status-picker-popover"
                                style:display=move || if status_menu_open.get() { "flex" } else { "none" }
                            >
                                <button
                                    type="button"
                                    class=move || if my_status.get() == voices_shared::PresenceStatus::Online { "status-picker-item active" } else { "status-picker-item" }
                                    on:click=move |_| set_presence(voices_shared::PresenceStatus::Online)
                                >
                                    <span class="status-dot status-online"></span>
                                    <span>"Çevrimiçi"</span>
                                </button>
                                <button
                                    type="button"
                                    class=move || if my_status.get() == voices_shared::PresenceStatus::Dnd { "status-picker-item active" } else { "status-picker-item" }
                                    on:click=move |_| set_presence(voices_shared::PresenceStatus::Dnd)
                                >
                                    <span class="status-dot status-dnd"></span>
                                    <span>"Rahatsız Etmeyin"</span>
                                </button>
                                <button
                                    type="button"
                                    class=move || if my_status.get() == voices_shared::PresenceStatus::Invisible { "status-picker-item active" } else { "status-picker-item" }
                                    on:click=move |_| set_presence(voices_shared::PresenceStatus::Invisible)
                                >
                                    <span class="status-dot status-invisible"></span>
                                    <span>"Görünmez"</span>
                                </button>
                            </div>
                            <div class="user-pill-btn" style="display:flex; align-items:center; gap:10px; min-width:0; flex:1;">
                                <button
                                    type="button"
                                    class="avatar-wrap"
                                    style="background:none; border:none; padding:0; cursor:pointer;"
                                    title="Çevrimiçi Durumunu Değiştir"
                                    on:click=move |ev: web_sys::MouseEvent| {
                                        ev.stop_propagation();
                                        status_menu_open.update(|v| *v = !*v);
                                    }
                                >
                                    <div class="avatar sm">
                                        {move || my_profile_info.get().map(|(display_name, _, avatar_url)| {
                                            let initial = display_name.chars().next().unwrap_or('U').to_uppercase().to_string();
                                            let avatar = avatar_url.map(|url| api::resolve_media_url(&url));
                                            let img_err = RwSignal::new(false);
                                            view! {
                                                {move || match avatar.clone() {
                                                    Some(src) if !img_err.get() => view! {
                                                        <img src=src alt="Avatar" on:error=move |_| img_err.set(true) />
                                                    }.into_any(),
                                                    _ => view! { <span>{initial.clone()}</span> }.into_any(),
                                                }}
                                            }
                                        })}
                                    </div>
                                    <span class=move || format!("status-dot status-{}", my_status.get().as_str())></span>
                                </button>
                                <button
                                    type="button"
                                    style="min-width:0; flex:1; background:none; border:none; padding:0; text-align:left; color:inherit; cursor:pointer;"
                                    title="Profili Düzenle"
                                    on:click=move |_| {
                                        status_menu_open.set(false);
                                        store.main_screen.set(MainScreen::Profile);
                                    }
                                >
                                    {move || my_profile_info.get().map(|(display_name, username, _)| view! {
                                        <div style="font-weight:600; font-size:13px; overflow:hidden; text-overflow:ellipsis; white-space:nowrap;">{display_name}</div>
                                        <div style="font-size:11px; color:var(--text-secondary); overflow:hidden; text-overflow:ellipsis; white-space:nowrap;">{format!("@{username}")}</div>
                                    })}
                                </button>
                            </div>
                    <button class="icon-btn ghost" title="Ayarlar" on:click=move |_| store.main_screen.set(MainScreen::SettingsApp)>
                        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round">
                            <circle cx="12" cy="12" r="3"/>
                            <path d="M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 1 1-2.83 2.83l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 0 1-4 0v-.09A1.65 1.65 0 0 0 9 19.4a1.65 1.65 0 0 0-1.82.33l-.06.06a2 2 0 1 1-2.83-2.83l.06-.06a1.65 1.65 0 0 0 .33-1.82 1.65 1.65 0 0 0-1.51-1H3a2 2 0 0 1 0-4h.09A1.65 1.65 0 0 0 4.6 9a1.65 1.65 0 0 0-.33-1.82l-.06-.06a2 2 0 1 1 2.83-2.83l.06.06a1.65 1.65 0 0 0 1.82.33H9a1.65 1.65 0 0 0 1-1.51V3a2 2 0 0 1 4 0v.09a1.65 1.65 0 0 0 1 1.51 1.65 1.65 0 0 0 1.82-.33l.06-.06a2 2 0 1 1 2.83 2.83l-.06.06a1.65 1.65 0 0 0-.33 1.82V9a1.65 1.65 0 0 0 1.51 1H21a2 2 0 0 1 0 4h-.09a1.65 1.65 0 0 0-1.51 1z"/>
                        </svg>
                    </button>
                    <button
                        class="icon-btn ghost"
                        title="Hesaptan Çıkış Yap"
                        style="color:var(--danger);"
                        on:click=move |_| {
                            if let Some(vc_id) = store.active_voice_channel.get_untracked() {
                                leave_voice_channel(store, vc_id);
                            }
                            spawn_local(async move {
                                let _ = api::logout().await;
                                store.current_user.set(None);
                                store.active_group.set(None);
                                store.groups.set(vec![]);
                                store.conversations.set(vec![]);
                                store.messages.set(vec![]);
                                store.main_screen.set(MainScreen::Dashboard);
                            });
                        }
                    >
                        <svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5">
                            <path d="M6 2.5H3.5a1 1 0 0 0-1 1v9a1 1 0 0 0 1 1H6"/>
                            <path d="M10.5 5L13.5 8l-3 3"/>
                            <line x1="6" y1="8" x2="13.5" y2="8"/>
                        </svg>
                    </button>
                </div>
                }}
            </aside>

            // CENTER CONTENT
            <main class="center-pane">
                {move || match store.main_screen.get() {
                    MainScreen::Dashboard => view! {
                        <DashboardView
                            store=store
                            on_open_dm=open_dm
                            on_open_group=open_group
                        />
                    }.into_any(),
                    MainScreen::FriendsAll | MainScreen::FriendsOnline | MainScreen::FriendsIncoming | MainScreen::FriendsOutgoing => {
                        view! { <FriendsView store=store /> }.into_any()
                    }
                    MainScreen::UserSearch => view! { <UserSearchView store=store /> }.into_any(),
                    MainScreen::DirectMessages => view! {
                        <div class="center-header">
                            <strong>"Direkt Mesajlar"</strong>
                            <button class="btn btn-primary btn-sm" on:click=move |_| store.main_screen.set(MainScreen::FriendsAll)>
                                "Yeni Sohbet"
                            </button>
                        </div>
                        <div class="center-body">
                            {move || {
                                let convs = store.conversations.get();
                                if convs.is_empty() {
                                    view! {
                                        <div class="card">
                                            <p style="color:var(--text-secondary);">"Henüz direkt mesaj sohbetin yok. Arkadaşlar sekmesinden bir arkadaşına mesaj gönderebilirsin."</p>
                                        </div>
                                    }.into_any()
                                } else {
                                    view! {
                                        <div class="card" style="display:flex; flex-direction:column; gap:6px;">
                                            {convs.into_iter().map(|c| {
                                                let cid = c.id;
                                                let me_id = store.current_user.get_untracked().map(|u| u.id);
                                                let st_class = format!("status-dot status-{}", c.peer.status.as_str());
                                                let initial = c.peer.display_name.chars().next().unwrap_or('U').to_uppercase().to_string();
                                                let avatar = c.peer.avatar_url.map(|u| api::resolve_media_url(&u));
                                                let (last_preview, last_date, last_time) = match &c.last_message {
                                                    Some(m) if m.deleted_at.is_some() => (
                                                        "Son mesaj: [Mesaj silindi]".to_string(),
                                                        crate::screens::chat_view::format_local_short_date(m.created_at),
                                                        crate::screens::chat_view::format_local_hhmm(m.created_at),
                                                    ),
                                                    Some(m) => {
                                                        let preview = if m.content.trim().is_empty() {
                                                            "Ek gönderildi".to_string()
                                                        } else {
                                                            let mut p: String = m.content.chars().take(48).collect();
                                                            if m.content.chars().count() > 48 {
                                                                p.push_str("...");
                                                            }
                                                            p
                                                        };
                                                        let sender_label = if Some(m.sender.id) == me_id {
                                                            "Ben"
                                                        } else {
                                                            m.sender.display_name.as_str()
                                                        };
                                                        (
                                                            format!("Son mesaj: {}: {}", sender_label, preview),
                                                            crate::screens::chat_view::format_local_short_date(m.created_at),
                                                            crate::screens::chat_view::format_local_hhmm(m.created_at),
                                                        )
                                                    }
                                                    None => (
                                                        String::new(),
                                                        crate::screens::chat_view::format_local_short_date(c.updated_at),
                                                        crate::screens::chat_view::format_local_hhmm(c.updated_at),
                                                    ),
                                                };
                                                view! {
                                                    <div class="list-row" style="cursor:pointer;" on:click=move |_| open_dm(cid)>
                                                        <div style="display:flex; align-items:center; gap:10px; min-width:0; flex:1;">
                                                            <div class="avatar-wrap">
                                                                <div class="avatar sm">
                                                                    {match avatar {
                                                                        Some(src) => view! { <img src=src alt="Avatar" /> }.into_any(),
                                                                        None => view! { <span>{initial}</span> }.into_any(),
                                                                    }}
                                                                </div>
                                                                <span class=st_class></span>
                                                            </div>
                                                            <div style="min-width:0; flex:1;">
                                                                <div style="display:flex; align-items:baseline; gap:8px;">
                                                                    <strong>{c.peer.display_name}</strong>
                                                                    <span style="color:var(--text-secondary); font-size:12px;">{format!("@{}", c.peer.username)}</span>
                                                                </div>
                                                                {(!last_preview.is_empty()).then(|| view! {
                                                                    <div style="font-size:12.5px; color:var(--text-secondary); overflow:hidden; text-overflow:ellipsis; white-space:nowrap; margin-top:2px;">
                                                                        {last_preview}
                                                                    </div>
                                                                })}
                                                            </div>
                                                        </div>
                                                        <div style="display:flex; align-items:center; gap:10px; flex-shrink:0;">
                                                            <div style="display:flex; flex-direction:column; align-items:flex-end; line-height:1.2; font-size:11px; color:var(--text-muted); font-variant-numeric:tabular-nums;">
                                                                <span>{last_date}</span>
                                                                <span>{last_time}</span>
                                                            </div>
                                                            {(c.unread_count > 0).then(|| view! { <span class="badge">{c.unread_count}</span> })}
                                                            <span class="icon-btn ghost" title="Sohbeti Aç" aria-label="Sohbeti Aç">
                                                                <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
                                                                    <path d="M21 15a2 2 0 0 1-2 2H7l-4 4V5a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2z"/>
                                                                </svg>
                                                            </span>
                                                        </div>
                                                    </div>
                                                }
                                            }).collect_view()}
                                        </div>
                                    }.into_any()
                                }
                            }}
                        </div>
                    }.into_any(),
                    MainScreen::DirectMessage(cid) => {
                        let title = Signal::derive(move || {
                            store.conversations.get().into_iter().find(|c| c.id == cid).map(|c| c.peer.display_name).unwrap_or_else(|| "Direkt Mesaj".into())
                        });
                        let subtitle = Signal::derive(move || {
                            store.conversations.get().into_iter().find(|c| c.id == cid).map(|c| format!("@{}", c.peer.username)).unwrap_or_default()
                        });
                        view! { <ChatView store=store title=title subtitle=subtitle conversation_id=Some(cid) channel_id=None /> }.into_any()
                    }
                    MainScreen::GroupCreate => view! { <GroupCreateView store=store /> }.into_any(),
                    MainScreen::GroupManage(gid) => view! { <GroupManageView store=store group_id=gid /> }.into_any(),
                    MainScreen::TextChannel { group_id: _, channel_id } => {
                        let title = Signal::derive(move || {
                            store.active_group.get().and_then(|g| g.channels.into_iter().find(|c| c.id == channel_id)).map(|c| format!("# {}", c.name)).unwrap_or_else(|| "Kanal".into())
                        });
                        let subtitle = Signal::derive(move || {
                            store.active_group.get().and_then(|g| g.channels.into_iter().find(|c| c.id == channel_id)).map(|c| c.topic).unwrap_or_default()
                        });
                        view! { <ChatView store=store title=title subtitle=subtitle conversation_id=None channel_id=Some(channel_id) /> }.into_any()
                    }
                    MainScreen::VoiceChannel { group_id, channel_id } => {
                        view! { <VoiceChannelView store=store group_id=group_id channel_id=channel_id /> }.into_any()
                    }
                    MainScreen::VoiceSettings { group_id, channel_id } => {
                        view! { <VoiceSettingsView store=store group_id=group_id channel_id=channel_id /> }.into_any()
                    }
                    MainScreen::Profile => view! { <ProfileView store=store /> }.into_any(),
                    MainScreen::SettingsApp | MainScreen::SettingsNotifications | MainScreen::SettingsPrivacy => {
                        view! { <SettingsView store=store /> }.into_any()
                    }
                    MainScreen::Notifications => view! { <NotificationsView store=store /> }.into_any(),
                }}
            </main>

            // COLLAPSIBLE RIGHT SIDEBAR (Drag right to close + Header icon)
            {move || {
                if !store.right_sidebar_open.get() {
                    return view! { <></> }.into_any();
                }
                let drag_start_x = RwSignal::new(Option::<i32>::None);
                let drag_offset = RwSignal::new(0i32);

                let on_drag_start = move |ev: web_sys::MouseEvent| {
                    drag_start_x.set(Some(ev.client_x()));
                    drag_offset.set(0);
                };
                let on_drag_move = move |ev: web_sys::MouseEvent| {
                    if let Some(sx) = drag_start_x.get_untracked() {
                        let dx = (ev.client_x() - sx).max(0);
                        drag_offset.set(dx);
                    }
                };
                let on_drag_end = move |_| {
                    if drag_start_x.get_untracked().is_some() {
                        if drag_offset.get_untracked() > 45 {
                            store.right_sidebar_open.set(false);
                        }
                        drag_start_x.set(None);
                        drag_offset.set(0);
                    }
                };

                view! {
                    <aside
                        class="right-sidebar"
                        style=move || {
                            let off = drag_offset.get();
                            if off > 0 {
                                format!("transform: translateX({off}px); opacity: {};", (1.0 - (off as f32 / 240.0)).max(0.25))
                            } else {
                                String::new()
                            }
                        }
                        on:mousemove=on_drag_move
                        on:mouseup=on_drag_end
                        on:mouseleave=on_drag_end
                    >
                        <div class="right-sidebar-drag-edge" title="Sağa sürükleyerek kapat" on:mousedown=on_drag_start></div>
                        <div class="right-sidebar-header" title="Sağa sürükleyerek kapat" on:mousedown=on_drag_start>
                            <span style="font-size:12px; font-weight:700; text-transform:uppercase; letter-spacing:0.05em; color:var(--text-secondary);">
                                {move || if store.active_voice_channel.get().is_some() {
                                    "Odadaki Kişiler"
                                } else if store.active_group.get().is_some() {
                                    "Grup Bilgisi"
                                } else {
                                    "Aktif Arkadaşlar"
                                }}
                            </span>
                            <button
                                class="icon-btn ghost"
                                title="Paneli Kapat"
                                on:mousedown=move |ev: web_sys::MouseEvent| ev.stop_propagation()
                                on:click=move |_| store.right_sidebar_open.set(false)
                            >
                                <svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.6">
                                    <path d="M6 3.5L10.5 8 6 12.5"/>
                                </svg>
                            </button>
                        </div>
                        <div class="right-sidebar-body">
                            {move || if store.active_voice_channel.get().is_some() {
                                let parts = store.voice_participants.get();
                                view! {
                                    <div>
                                        <div class="nav-section-title"><span>{format!("Katılımcılar ({})", parts.len())}</span></div>
                                        {if parts.is_empty() {
                                            view! { <div style="padding:8px; font-size:12.5px; color:var(--text-muted);">"Bağlanılıyor..."</div> }.into_any()
                                        } else {
                                            parts.into_iter().map(|p| {
                                                let initial = p.user.display_name.chars().next().unwrap_or('U').to_uppercase().to_string();
                                                let avatar = p.user.avatar_url.clone().map(|u| api::resolve_media_url(&u));
                                                let avatar_style = if p.is_speaking {
                                                    "box-shadow: 0 0 0 2px var(--success);"
                                                } else {
                                                    ""
                                                };
                                                let p_uid = p.user.id;
                                                let p_live_name = p.user.display_name.clone();
                                                let vc_id = store.active_voice_channel.get_untracked();
                                                let me_id = store.current_user.get_untracked().map(|u| u.id);
                                                let is_live = Memo::new(move |_| {
                                                    let in_map = store.active_screen_sharers.get().iter().any(|s| s.user.id == p_uid);
                                                    let self_live = Some(p_uid) == me_id && store.screen_sharing_active.get();
                                                    in_map || self_live
                                                });
                                                let u_click = p.user.clone();
                                                view! {
                                                    <div class="nav-item" style="padding:7px 8px; cursor:pointer;" on:click=move |_| {
                                                        member_action_msg.set(None);
                                                        selected_member.set(Some(u_click.clone()));
                                                    }>
                                                        <span style="display:flex; align-items:center; gap:9px; min-width:0;">
                                                            <div class="avatar sm" style=avatar_style>
                                                                {match avatar {
                                                                    Some(src) => view! { <img src=src alt="Avatar" /> }.into_any(),
                                                                    None => view! { <span>{initial}</span> }.into_any(),
                                                                }}
                                                            </div>
                                                            <span style="overflow:hidden; text-overflow:ellipsis; white-space:nowrap;">{p.user.display_name}</span>
                                                        </span>
                                                        <span style="display:flex; align-items:center; gap:6px; font-size:11px;">
                                                            {move || is_live.get().then(|| {
                                                                let live_name = p_live_name.clone();
                                                                view! {
                                                                    <span
                                                                        style="background:rgba(242,63,67,0.22); color:#ff6469; border:1px solid rgba(242,63,67,0.5); font-size:9.5px; font-weight:700; padding:1px 5px; border-radius:4px; letter-spacing:0.4px; flex-shrink:0; cursor:pointer;"
                                                                        title="Yayını izlemek için tıkla"
                                                                        on:mouseenter=move |ev: web_sys::MouseEvent| {
                                                                            hover_live_preview.set(Some((p_uid, live_name.clone(), ev.client_x(), ev.client_y())));
                                                                        }
                                                                        on:mouseleave=move |_| {
                                                                            hover_live_preview.set(None);
                                                                        }
                                                                        on:click=move |ev: web_sys::MouseEvent| {
                                                                            ev.stop_propagation();
                                                                            hover_live_preview.set(None);
                                                                            if let Some(chid) = vc_id {
                                                                                let gid_opt = store.group_cache.get_untracked().into_iter().find_map(|(gid, d)| {
                                                                                    if d.channels.iter().any(|c| c.id == chid) {
                                                                                        Some((gid, d))
                                                                                    } else {
                                                                                        None
                                                                                    }
                                                                                });
                                                                                if let Some((gid, detail)) = gid_opt {
                                                                                    store.active_group.set(Some(detail));
                                                                                    store.main_screen.set(MainScreen::VoiceChannel {
                                                                                        group_id: gid,
                                                                                        channel_id: chid,
                                                                                    });
                                                                                }
                                                                                if Some(p_uid) != me_id {
                                                                                    watch_screen_share(store, Some(chid), None, p_uid);
                                                                                }
                                                                            }
                                                                        }
                                                                    >
                                                                        "CANLI"
                                                                    </span>
                                                                }
                                                            })}
                                                            {p.is_speaking.then(|| view! { <span class="status-dot status-online" title="Konuşuyor"></span> })}
                                                            {p.is_muted.then(|| view! {
                                                                <span style="display:inline-flex; color:var(--danger);" title="Mikrofon Kapalı">
                                                                    <svg width="13" height="13" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.6">
                                                                        <rect x="5.5" y="2" width="5" height="8" rx="2.5"/>
                                                                        <path d="M3 8a5 5 0 0 0 10 0"/>
                                                                        <path d="M8 13v2"/>
                                                                        <line x1="2.5" y1="2.5" x2="13.5" y2="13.5" stroke="currentColor" stroke-width="1.8"/>
                                                                    </svg>
                                                                </span>
                                                            })}
                                                            {p.is_deafened.then(|| view! {
                                                                <span style="display:inline-flex; color:var(--danger);" title="Sağırlaştırılmış">
                                                                    <svg width="13" height="13" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.6">
                                                                        <path d="M3 9V8a5 5 0 0 1 10 0v1"/>
                                                                        <rect x="2" y="9" width="2.5" height="4" rx="1"/>
                                                                        <rect x="11.5" y="9" width="2.5" height="4" rx="1"/>
                                                                        <line x1="2.5" y1="2.5" x2="13.5" y2="13.5" stroke="currentColor" stroke-width="1.8"/>
                                                                    </svg>
                                                                </span>
                                                            })}
                                                        </span>
                                                    </div>
                                                }
                                            }).collect_view().into_any()
                                        }}
                                    </div>
                                }.into_any()
                            } else {
                                let my_info = store.current_user.get().map(|u| (u.id, u.status));
                                match store.active_group.get() {
                                    Some(mut detail) => {
                                        if let Some((me_id, me_status)) = my_info {
                                            for m in &mut detail.members {
                                                if m.user.id == me_id {
                                                    m.user.status = me_status;
                                                }
                                            }
                                        }
                                        let (online_members, offline_members): (Vec<_>, Vec<_>) = detail
                                            .members
                                            .into_iter()
                                            .partition(|m| {
                                                !matches!(
                                                    m.user.status,
                                                    voices_shared::PresenceStatus::Offline
                                                        | voices_shared::PresenceStatus::Invisible
                                                )
                                            });
                                        let online_count = online_members.len();
                                        let offline_count = offline_members.len();
                                        view! {
                                            <div>
                                                <div style="padding:4px 8px 12px; font-size:12.5px; color:var(--text-secondary); line-height:1.45;">
                                                    {if detail.group.description.is_empty() { "Açıklama yok".into() } else { detail.group.description }}
                                                </div>
                                                {(!online_members.is_empty()).then(|| view! {
                                                    <div>
                                                        <div class="nav-section-title"><span>{format!("Çevrimiçi ({})", online_count)}</span></div>
                                                        {online_members.into_iter().map(|m| {
                                                            let st = format!("status-dot status-{}", m.user.status.as_str());
                                                            let initial = m.user.display_name.chars().next().unwrap_or('U').to_uppercase().to_string();
                                                            let avatar = m.user.avatar_url.clone().map(|u| api::resolve_media_url(&u));
                                                            let u_click = m.user.clone();
                                                            let u_ctx = m.user.clone();
                                                            view! {
                                                                <div class="nav-item" style="padding:7px 8px; cursor:pointer;"
                                                                    on:click=move |_| {
                                                                        member_action_msg.set(None);
                                                                        selected_member.set(Some(u_click.clone()));
                                                                    }
                                                                    on:contextmenu=move |ev: web_sys::MouseEvent| {
                                                                        ev.prevent_default();
                                                                        ev.stop_propagation();
                                                                        ctx_menu.set(Some(ContextMenuTarget::Member {
                                                                            user: u_ctx.clone(),
                                                                            x: ev.client_x(),
                                                                            y: ev.client_y(),
                                                                        }));
                                                                    }
                                                                >
                                                                    <span style="display:flex; align-items:center; gap:9px; min-width:0;">
                                                                        <div class="avatar-wrap">
                                                                            <div class="avatar sm">
                                                                                {match avatar {
                                                                                    Some(src) => view! { <img src=src alt="Avatar" /> }.into_any(),
                                                                                    None => view! { <span>{initial}</span> }.into_any(),
                                                                                }}
                                                                            </div>
                                                                            <span class=st></span>
                                                                        </div>
                                                                        <span style="overflow:hidden; text-overflow:ellipsis; white-space:nowrap;">{m.user.display_name}</span>
                                                                    </span>
                                                                    <span style="font-size:11px; color:var(--text-muted);">{m.role.as_str()}</span>
                                                                </div>
                                                            }
                                                        }).collect_view()}
                                                    </div>
                                                })}
                                                {(!offline_members.is_empty()).then(|| view! {
                                                    <div>
                                                        <div class="nav-section-title"><span>{format!("Çevrimdışı ({})", offline_count)}</span></div>
                                                        {offline_members.into_iter().map(|m| {
                                                            let st = format!("status-dot status-{}", m.user.status.as_str());
                                                            let initial = m.user.display_name.chars().next().unwrap_or('U').to_uppercase().to_string();
                                                            let avatar = m.user.avatar_url.clone().map(|u| api::resolve_media_url(&u));
                                                            let u_click = m.user.clone();
                                                            let u_ctx = m.user.clone();
                                                            view! {
                                                                <div class="nav-item" style="padding:7px 8px; cursor:pointer; opacity:0.65;"
                                                                    on:click=move |_| {
                                                                        member_action_msg.set(None);
                                                                        selected_member.set(Some(u_click.clone()));
                                                                    }
                                                                    on:contextmenu=move |ev: web_sys::MouseEvent| {
                                                                        ev.prevent_default();
                                                                        ev.stop_propagation();
                                                                        ctx_menu.set(Some(ContextMenuTarget::Member {
                                                                            user: u_ctx.clone(),
                                                                            x: ev.client_x(),
                                                                            y: ev.client_y(),
                                                                        }));
                                                                    }
                                                                >
                                                                    <span style="display:flex; align-items:center; gap:9px; min-width:0;">
                                                                        <div class="avatar-wrap">
                                                                            <div class="avatar sm">
                                                                                {match avatar {
                                                                                    Some(src) => view! { <img src=src alt="Avatar" /> }.into_any(),
                                                                                    None => view! { <span>{initial}</span> }.into_any(),
                                                                                }}
                                                                            </div>
                                                                            <span class=st></span>
                                                                        </div>
                                                                        <span style="overflow:hidden; text-overflow:ellipsis; white-space:nowrap;">{m.user.display_name}</span>
                                                                    </span>
                                                                    <span style="font-size:11px; color:var(--text-muted);">{m.role.as_str()}</span>
                                                                </div>
                                                            }
                                                        }).collect_view()}
                                                    </div>
                                                })}
                                            </div>
                                        }.into_any()
                                    }
                                    None => view! {
                                        <div>
                                            {move || {
                                                let friends = store.friends.get().friends;
                                                if friends.is_empty() {
                                                    view! { <div style="padding:8px; font-size:12.5px; color:var(--text-muted);">"Henüz aktif arkadaş yok."</div> }.into_any()
                                                } else {
                                                    let (online_friends, offline_friends): (Vec<_>, Vec<_>) = friends
                                                        .into_iter()
                                                        .partition(|f| {
                                                            !matches!(
                                                                f.status,
                                                                voices_shared::PresenceStatus::Offline
                                                                    | voices_shared::PresenceStatus::Invisible
                                                            )
                                                        });
                                                    let on_cnt = online_friends.len();
                                                    let off_cnt = offline_friends.len();
                                                    view! {
                                                        <div>
                                                            {(!online_friends.is_empty()).then(|| view! {
                                                                <div>
                                                                    <div class="nav-section-title"><span>{format!("Çevrimiçi ({})", on_cnt)}</span></div>
                                                                    {online_friends.into_iter().map(|f| {
                                                                        let st = format!("status-dot status-{}", f.status.as_str());
                                                                        let initial = f.display_name.chars().next().unwrap_or('U').to_uppercase().to_string();
                                                                        let avatar = f.avatar_url.clone().map(|u| api::resolve_media_url(&u));
                                                                        let u_click = f.clone();
                                                                        let u_ctx = f.clone();
                                                                        view! {
                                                                            <div class="nav-item" style="padding:7px 8px; cursor:pointer;"
                                                                                on:click=move |_| {
                                                                                    member_action_msg.set(None);
                                                                                    selected_member.set(Some(u_click.clone()));
                                                                                }
                                                                                on:contextmenu=move |ev: web_sys::MouseEvent| {
                                                                                    ev.prevent_default();
                                                                                    ev.stop_propagation();
                                                                                    ctx_menu.set(Some(ContextMenuTarget::Member {
                                                                                        user: u_ctx.clone(),
                                                                                        x: ev.client_x(),
                                                                                        y: ev.client_y(),
                                                                                    }));
                                                                                }
                                                                            >
                                                                                <span style="display:flex; align-items:center; gap:9px; min-width:0;">
                                                                                    <div class="avatar-wrap">
                                                                                        <div class="avatar sm">
                                                                                            {match avatar {
                                                                                                Some(src) => view! { <img src=src alt="Avatar" /> }.into_any(),
                                                                                                None => view! { <span>{initial}</span> }.into_any(),
                                                                                            }}
                                                                                        </div>
                                                                                        <span class=st></span>
                                                                                    </div>
                                                                                    <span style="overflow:hidden; text-overflow:ellipsis; white-space:nowrap;">{f.display_name}</span>
                                                                                </span>
                                                                            </div>
                                                                        }
                                                                    }).collect_view()}
                                                                </div>
                                                            })}
                                                            {(!offline_friends.is_empty()).then(|| view! {
                                                                <div>
                                                                    <div class="nav-section-title"><span>{format!("Çevrimdışı ({})", off_cnt)}</span></div>
                                                                    {offline_friends.into_iter().map(|f| {
                                                                        let st = format!("status-dot status-{}", f.status.as_str());
                                                                        let initial = f.display_name.chars().next().unwrap_or('U').to_uppercase().to_string();
                                                                        let avatar = f.avatar_url.clone().map(|u| api::resolve_media_url(&u));
                                                                        let u_click = f.clone();
                                                                        let u_ctx = f.clone();
                                                                        view! {
                                                                            <div class="nav-item" style="padding:7px 8px; cursor:pointer; opacity:0.65;"
                                                                                on:click=move |_| {
                                                                                    member_action_msg.set(None);
                                                                                    selected_member.set(Some(u_click.clone()));
                                                                                }
                                                                                on:contextmenu=move |ev: web_sys::MouseEvent| {
                                                                                    ev.prevent_default();
                                                                                    ev.stop_propagation();
                                                                                    ctx_menu.set(Some(ContextMenuTarget::Member {
                                                                                        user: u_ctx.clone(),
                                                                                        x: ev.client_x(),
                                                                                        y: ev.client_y(),
                                                                                    }));
                                                                                }
                                                                            >
                                                                                <span style="display:flex; align-items:center; gap:9px; min-width:0;">
                                                                                    <div class="avatar-wrap">
                                                                                        <div class="avatar sm">
                                                                                            {match avatar {
                                                                                                Some(src) => view! { <img src=src alt="Avatar" /> }.into_any(),
                                                                                                None => view! { <span>{initial}</span> }.into_any(),
                                                                                            }}
                                                                                        </div>
                                                                                        <span class=st></span>
                                                                                    </div>
                                                                                    <span style="overflow:hidden; text-overflow:ellipsis; white-space:nowrap;">{f.display_name}</span>
                                                                                </span>
                                                                            </div>
                                                                        }
                                                                    }).collect_view()}
                                                                </div>
                                                            })}
                                                        </div>
                                                    }.into_any()
                                                }
                                            }}
                                        </div>
                                    }.into_any(),
                                }
                            }}
                        </div>
                    </aside>
                }.into_any()
            }}

            // LIVE STREAM HOVER PREVIEW POPOVER
            {move || hover_live_preview.get().map(|(uid, display_name, x, y)| {
                let me_id = store.current_user.get_untracked().map(|u| u.id);
                let is_self = Some(uid) == me_id && store.screen_sharing_active.get_untracked();
                let (vw, vh) = web_sys::window()
                    .map(|w| {
                        let iw = w.inner_width().ok().and_then(|v| v.as_f64()).unwrap_or(1280.0) as i32;
                        let ih = w.inner_height().ok().and_then(|v| v.as_f64()).unwrap_or(820.0) as i32;
                        (iw, ih)
                    })
                    .unwrap_or((1280, 820));
                let left = (x + 14).min((vw - 260).max(8)).max(8);
                let top = (y - 20).min((vh - 190).max(8)).max(8);
                let has_stream_preview = RwSignal::new(false);
                let uid_str = uid.to_string();
                spawn_local(async move {
                    gloo_timers::future::TimeoutFuture::new(20).await;
                    let ok = voice_bridge::screenPlayHoverPreview(&uid_str, is_self, "voices-live-hover-preview");
                    let _ = has_stream_preview.try_set(ok);
                });
                view! {
                    <div
                        style=format!(
                            "position:fixed; left:{}px; top:{}px; width:246px; background:var(--bg-elevated, #151821); border:1px solid var(--border-strong, rgba(255,255,255,0.14)); border-radius:10px; padding:8px; box-shadow:0 12px 32px rgba(0,0,0,0.55); z-index:2000; pointer-events:none;",
                            left, top
                        )
                    >
                        <div style="display:flex; align-items:center; justify-content:space-between; gap:6px; margin-bottom:6px;">
                            <span style="font-size:12px; font-weight:600; color:var(--text-primary); overflow:hidden; text-overflow:ellipsis; white-space:nowrap;">
                                {display_name}
                            </span>
                            <span style="background:rgba(242,63,67,0.22); color:#ff6469; border:1px solid rgba(242,63,67,0.5); font-size:9px; font-weight:700; padding:1px 5px; border-radius:4px; letter-spacing:0.4px; flex-shrink:0;">
                                "CANLI"
                            </span>
                        </div>
                        <div style="position:relative; width:100%; aspect-ratio:16/9; background:#0b0d12; border-radius:6px; overflow:hidden; border:1px solid var(--border);">
                            <div id="voices-live-hover-preview" style="width:100%; height:100%;"></div>
                            {move || (!has_stream_preview.get()).then(|| view! {
                                <div style="position:absolute; inset:0; display:flex; align-items:center; justify-content:center; padding:8px; text-align:center; font-size:11px; color:var(--text-secondary);">
                                    "Yayını izlemek için tıkla"
                                </div>
                            })}
                        </div>
                    </div>
                }
            })}

            // RIGHT-CLICK CONTEXT MENU
            {move || ctx_menu.get().map(|target| {
                let (x, y) = match &target {
                    ContextMenuTarget::Group { x, y, .. }
                    | ContextMenuTarget::Channel { x, y, .. }
                    | ContextMenuTarget::Member { x, y, .. } => (*x, *y),
                };
                let (vw, vh) = web_sys::window()
                    .map(|w| {
                        let iw = w.inner_width().ok().and_then(|v| v.as_f64()).unwrap_or(1280.0) as i32;
                        let ih = w.inner_height().ok().and_then(|v| v.as_f64()).unwrap_or(820.0) as i32;
                        (iw, ih)
                    })
                    .unwrap_or((1280, 820));
                let left = x.min((vw - 240).max(8)).max(8);
                let top = y.min((vh - 220).max(8)).max(8);
                view! {
                    <div class="context-menu-backdrop" on:click=move |_| ctx_menu.set(None) on:contextmenu=move |ev: web_sys::MouseEvent| { ev.prevent_default(); ctx_menu.set(None); }>
                        <div
                            class="context-menu"
                            style=format!("left: {}px; top: {}px;", left, top)
                            on:click=move |ev: web_sys::MouseEvent| ev.stop_propagation()
                        >
                            {match target {
                                ContextMenuTarget::Group { group_id, is_owner, .. } => view! {
                                    <>
                                        <button class="context-menu-item" on:click=move |_| {
                                            ctx_menu.set(None);
                                            store.main_screen.set(MainScreen::GroupManage(group_id));
                                        }>"Grup Ayarları"</button>
                                        {is_owner.then(|| view! {
                                            <button class="context-menu-item danger" on:click=move |_| {
                                                ctx_menu.set(None);
                                                spawn_local(async move {
                                                    if api::delete_group(group_id).await.is_ok() {
                                                        store.groups.update(|gs| gs.retain(|g| g.id != group_id));
                                                        store.group_cache.update(|c| { c.remove(&group_id); });
                                                        if store.active_group.get_untracked().map(|d| d.group.id == group_id).unwrap_or(false) {
                                                            store.active_group.set(None);
                                                            store.main_screen.set(MainScreen::Dashboard);
                                                        }
                                                    }
                                                });
                                            }>"Grubu Kaldır"</button>
                                        })}
                                    </>
                                }.into_any(),
                                ContextMenuTarget::Channel { channel_id, current_name, .. } => view! {
                                    <button class="context-menu-item" on:click=move |_| {
                                        ctx_menu.set(None);
                                        rename_error.set(None);
                                        rename_input.set(current_name.clone());
                                        rename_channel.set(Some((channel_id, current_name.clone())));
                                    }>"Oda İsmini Değiştir"</button>
                                }.into_any(),
                                ContextMenuTarget::Member { user, .. } => {
                                    let uid = user.id;
                                    let uid_str = uid.to_string();
                                    let uid_mute = uid_str.clone();
                                    let poke_name = user.display_name.clone();
                                    let header_name = user.display_name.clone();
                                    let header_username = user.username.clone();
                                    let is_me = store.current_user.get_untracked().map(|me| me.id == uid).unwrap_or(false);
                                    let u_profile = user.clone();
                                    let initial_vol = (voice_bridge::getUserVolume(&uid_str) * 100.0).round() as i32;
                                    let vol_pct = RwSignal::new(initial_vol);
                                    let last_nonzero_vol = RwSignal::new(if initial_vol > 0 { initial_vol } else { 100 });
                                    view! {
                                        <>
                                            <div style="padding:6px 10px 8px; border-bottom:1px solid var(--border); margin-bottom:4px;">
                                                <div style="font-size:12.5px; font-weight:600; color:var(--text-primary); overflow:hidden; text-overflow:ellipsis; white-space:nowrap;">
                                                    {header_name}
                                                </div>
                                                <div style="font-size:11px; color:var(--text-muted);">
                                                    {format!("@{}", header_username)}
                                                </div>
                                            </div>
                                            {(!is_me).then(|| view! {
                                                <>
                                                    <div style="padding:6px 10px 8px; display:flex; flex-direction:column; gap:5px;">
                                                        <div style="display:flex; align-items:center; justify-content:space-between; font-size:11.5px; color:var(--text-secondary);">
                                                            <span>"Kullanıcı Ses Seviyesi"</span>
                                                            <span style="font-weight:600; color:var(--text-primary);">{move || format!("{}%", vol_pct.get())}</span>
                                                        </div>
                                                        <input
                                                            type="range"
                                                            min="0"
                                                            max="200"
                                                            step="5"
                                                            prop:value=move || vol_pct.get().to_string()
                                                            style="width:185px; accent-color:var(--accent); cursor:pointer;"
                                                            on:input=move |ev| {
                                                                if let Ok(v) = event_target_value(&ev).parse::<i32>() {
                                                                    let clamped = v.clamp(0, 200);
                                                                    if clamped > 0 {
                                                                        last_nonzero_vol.set(clamped);
                                                                    }
                                                                    vol_pct.set(clamped);
                                                                    voice_bridge::setUserVolume(&uid_str, (clamped as f64) / 100.0);
                                                                }
                                                            }
                                                        />
                                                    </div>
                                                    <button class="context-menu-item" on:click=move |_| {
                                                        let cur = vol_pct.get_untracked();
                                                        let next = if cur > 0 {
                                                            last_nonzero_vol.set(cur);
                                                            0
                                                        } else {
                                                            last_nonzero_vol.get_untracked().max(25)
                                                        };
                                                        vol_pct.set(next);
                                                        voice_bridge::setUserVolume(&uid_mute, (next as f64) / 100.0);
                                                    }>
                                                        {move || if vol_pct.get() == 0 { "Yerel Sesi Aç" } else { "Yerel Olarak Sustur" }}
                                                    </button>
                                                    <button class="context-menu-item" on:click=move |_| {
                                                        ctx_menu.set(None);
                                                        ws::send_ws_event(voices_shared::WsEvent::UserPoke {
                                                            target_user_id: uid,
                                                            message: None,
                                                        });
                                                        store.show_toast(false, format!("{} dürtüldü!", poke_name));
                                                    }>"Dürt (Poke)"</button>
                                                </>
                                            })}
                                            {is_me.then(|| view! {
                                                <button class="context-menu-item" on:click=move |_| {
                                                    ctx_menu.set(None);
                                                    store.main_screen.set(MainScreen::Profile);
                                                }>"Profili Düzenle"</button>
                                            })}
                                            <button class="context-menu-item" on:click=move |_| {
                                                ctx_menu.set(None);
                                                member_action_msg.set(None);
                                                selected_member.set(Some(u_profile.clone()));
                                            }>"Profili Gör"</button>
                                        </>
                                    }.into_any()
                                }
                            }}
                        </div>
                    </div>
                }
            })}

            // RENAME CHANNEL MODAL
            {move || rename_channel.get().map(|(chid, _)| {
                let submit_rename = move |ev: leptos::ev::SubmitEvent| {
                    ev.prevent_default();
                    let next_name = rename_input.get().trim().to_string();
                    if next_name.is_empty() {
                        rename_error.set(Some("Oda adı boş olamaz".into()));
                        return;
                    }
                    if next_name.chars().count() > 24 {
                        rename_error.set(Some("Oda adı en fazla 24 karakter olabilir".into()));
                        return;
                    }
                    spawn_local(async move {
                        match api::update_channel(chid, UpdateChannelRequest { name: Some(next_name), topic: None }).await {
                            Ok(updated) => {
                                store.active_group.update(|ag| {
                                    if let Some(detail) = ag {
                                        if let Some(c) = detail.channels.iter_mut().find(|c| c.id == updated.id) {
                                            *c = updated.clone();
                                        }
                                    }
                                });
                                store.group_cache.update(|cache| {
                                    if let Some(detail) = cache.get_mut(&updated.group_id) {
                                        if let Some(c) = detail.channels.iter_mut().find(|c| c.id == updated.id) {
                                            *c = updated.clone();
                                        }
                                    }
                                });
                                rename_channel.set(None);
                            }
                            Err(e) => rename_error.set(Some(e)),
                        }
                    });
                };
                view! {
                    <div class="modal-backdrop" on:click=move |_| rename_channel.set(None)>
                        <form class="modal-card" on:click=move |ev: web_sys::MouseEvent| ev.stop_propagation() on:submit=submit_rename>
                            <h3 style="margin:0;">"Oda İsmini Değiştir"</h3>
                            {move || rename_error.get().map(|e| view! { <div class="error-banner">{e}</div> })}
                            <input
                                class="input"
                                maxlength="24"
                                prop:value=move || rename_input.get()
                                on:input=move |ev| rename_input.set(event_target_value(&ev))
                            />
                            <div style="font-size:11px; color:var(--text-secondary); text-align:right;">
                                {move || format!("{}/24 karakter", rename_input.get().chars().count())}
                            </div>
                            <div style="display:flex; justify-content:flex-end; gap:8px;">
                                <button type="button" class="btn btn-surface btn-sm" on:click=move |_| rename_channel.set(None)>"İptal"</button>
                                <button type="submit" class="btn btn-primary btn-sm">"Kaydet"</button>
                            </div>
                        </form>
                    </div>
                }
            })}

            // RIGHT SIDEBAR USER QUICK ACTION MODAL
            <crate::screens::friends_screens::UserProfileModal
                store=store
                target=selected_member
                status_msg=member_action_msg
            />

            // INCOMING POKE ALERT MODAL
            {move || store.incoming_poke.get().map(|(from_user, msg)| {
                let initial = from_user.display_name.chars().next().unwrap_or('U').to_uppercase().to_string();
                let avatar = from_user.avatar_url.clone().map(|u| api::resolve_media_url(&u));
                view! {
                    <div class="modal-backdrop" on:click=move |_| store.incoming_poke.set(None)>
                        <div class="modal-card" style="max-width:360px; text-align:center;" on:click=move |ev: web_sys::MouseEvent| ev.stop_propagation()>
                            <div style="display:flex; flex-direction:column; align-items:center; gap:10px;">
                                <div class="avatar lg">
                                    {match avatar {
                                        Some(src) => view! { <img src=src alt="Avatar" /> }.into_any(),
                                        None => view! { <span>{initial}</span> }.into_any(),
                                    }}
                                </div>
                                <div style="font-size:16px; font-weight:700;">
                                    {format!("{} seni dürttü!", from_user.display_name)}
                                </div>
                                <div style="font-size:12.5px; color:var(--text-secondary);">
                                    {format!("@{}", from_user.username)}
                                </div>
                                {msg.map(|m| view! {
                                    <div style="background:var(--bg-surface); border:1px solid var(--border); padding:8px 12px; border-radius:var(--radius-sm); font-size:13px; width:100%;">
                                        {m}
                                    </div>
                                })}
                                <button class="btn btn-primary" style="width:100%; margin-top:6px;" on:click=move |_| store.incoming_poke.set(None)>
                                    "Tamam"
                                </button>
                            </div>
                        </div>
                    </div>
                }
            })}

            // VOICES-THEMED SCREEN SHARE SETUP MODAL (Native Windows Source Picker)
            {move || store.screen_share_modal.get().map(|(ch_id, conv_id)| {
                #[derive(Clone, serde::Deserialize)]
                struct CaptureSrc {
                    id: String,
                    kind: String,
                    title: String,
                    thumbnail: String,
                }
                let selected_mode = RwSignal::new("desktop".to_string());
                let selected_source = RwSignal::new(Option::<String>::None);
                let share_audio = RwSignal::new(true);
                let sources = RwSignal::new(Vec::<CaptureSrc>::new());
                let loading_sources = RwSignal::new(true);

                let reload_sources = move || {
                    loading_sources.set(true);
                    spawn_local(async move {
                        if let Ok(val) = voice_bridge::screenListSources().await {
                            if let Some(json_str) = val.as_string() {
                                if let Ok(list) = serde_json::from_str::<Vec<CaptureSrc>>(&json_str) {
                                    let first_match = list
                                        .iter()
                                        .find(|s| {
                                            if selected_mode.get_untracked() == "game" {
                                                s.kind == "window"
                                            } else {
                                                s.kind == "monitor"
                                            }
                                        })
                                        .or_else(|| list.first())
                                        .map(|s| s.id.clone());
                                    let _ = selected_source.try_set(first_match);
                                    let _ = sources.try_set(list);
                                }
                            }
                        }
                        let _ = loading_sources.try_set(false);
                    });
                };
                reload_sources();

                view! {
                    <div class="modal-backdrop" on:click=move |_| store.screen_share_modal.set(None)>
                        <div class="modal-card" style="max-width:560px;" on:click=move |ev: web_sys::MouseEvent| ev.stop_propagation()>
                            <div style="display:flex; align-items:center; justify-content:space-between; margin-bottom:10px;">
                                <div style="display:flex; align-items:center; gap:8px;">
                                    <svg width="18" height="18" viewBox="0 0 16 16" fill="none" stroke="var(--accent)" stroke-width="1.6">
                                        <rect x="1.5" y="2.5" width="13" height="9" rx="1.5"/>
                                        <path d="M5.5 14h5M8 11.5V14"/>
                                    </svg>
                                    <h3 style="margin:0;">"Ekran Paylaşımı"</h3>
                                </div>
                            </div>

                            <div style="display:flex; align-items:center; justify-content:space-between; gap:8px; margin-bottom:12px;">
                                <div style="display:flex; gap:8px;">
                                    <button
                                        type="button"
                                        class=move || if selected_mode.get() == "desktop" { "btn btn-primary btn-sm" } else { "btn btn-surface btn-sm" }
                                        on:click=move |_| {
                                            selected_mode.set("desktop".into());
                                            let first = sources.get_untracked().into_iter().find(|s| s.kind == "monitor").map(|s| s.id);
                                            selected_source.set(first);
                                        }
                                    >"Tam Masaüstü"</button>
                                    <button
                                        type="button"
                                        class=move || if selected_mode.get() == "game" { "btn btn-primary btn-sm" } else { "btn btn-surface btn-sm" }
                                        on:click=move |_| {
                                            selected_mode.set("game".into());
                                            let first = sources.get_untracked().into_iter().find(|s| s.kind == "window").map(|s| s.id);
                                            selected_source.set(first);
                                        }
                                    >"Oyun / Pencere"</button>
                                </div>
                                <button type="button" class="btn btn-surface btn-sm" on:click=move |_| reload_sources()>
                                    "Yenile"
                                </button>
                            </div>

                            <div style="max-height:310px; overflow-y:auto; margin-bottom:14px;">
                                {move || {
                                    if loading_sources.get() {
                                        return view! {
                                            <div style="padding:28px; text-align:center; color:var(--text-secondary); font-size:13px;">
                                                "Ekran ve pencereler yükleniyor..."
                                            </div>
                                        }.into_any();
                                    }
                                    let want_kind = if selected_mode.get() == "game" { "window" } else { "monitor" };
                                    let filtered: Vec<_> = sources.get().into_iter().filter(|s| s.kind == want_kind).collect();
                                    if filtered.is_empty() {
                                        return view! {
                                            <div style="padding:24px; text-align:center; color:var(--text-secondary); font-size:13px;">
                                                "Bu kategoride paylaşılabilir kaynak bulunamadı."
                                            </div>
                                        }.into_any();
                                    }
                                    view! {
                                        <div style="display:grid; grid-template-columns:repeat(2, minmax(0, 1fr)); gap:10px;">
                                            {filtered.into_iter().map(|src| {
                                                let sid = src.id.clone();
                                                let sid_click = src.id.clone();
                                                view! {
                                                    <button
                                                        type="button"
                                                        class="card"
                                                        style=move || {
                                                            let active = selected_source.get().as_deref() == Some(sid.as_str());
                                                            if active {
                                                                "padding:8px; margin:0; text-align:left; cursor:pointer; border-color:var(--accent); background:var(--accent-soft);"
                                                            } else {
                                                                "padding:8px; margin:0; text-align:left; cursor:pointer;"
                                                            }
                                                        }
                                                        on:click=move |_| selected_source.set(Some(sid_click.clone()))
                                                    >
                                                        <div style="width:100%; aspect-ratio:16/9; background:#0b0d12; border-radius:6px; overflow:hidden; margin-bottom:6px;">
                                                            {(!src.thumbnail.is_empty()).then(|| view! {
                                                                <img src=src.thumbnail.clone() alt="Önizleme" style="width:100%; height:100%; object-fit:cover; display:block;" />
                                                            })}
                                                        </div>
                                                        <div style="font-size:12px; font-weight:600; overflow:hidden; text-overflow:ellipsis; white-space:nowrap;">
                                                            {src.title}
                                                        </div>
                                                    </button>
                                                }
                                            }).collect_view()}
                                        </div>
                                    }.into_any()
                                }}
                            </div>

                            <div style="display:flex; align-items:center; justify-content:space-between; gap:10px; padding-top:4px;">
                                <button
                                    type="button"
                                    on:click=move |_| share_audio.update(|v| *v = !*v)
                                    style=move || {
                                        if share_audio.get() {
                                            "display:inline-flex; align-items:center; gap:9px; padding:7px 11px; border-radius:8px; background:var(--accent-soft); border:1px solid rgba(34,255,102,0.35); color:var(--text-primary); cursor:pointer; font-size:12px; font-weight:500; transition:all 0.15s ease;"
                                        } else {
                                            "display:inline-flex; align-items:center; gap:9px; padding:7px 11px; border-radius:8px; background:var(--bg-surface); border:1px solid var(--border); color:var(--text-secondary); cursor:pointer; font-size:12px; font-weight:500; transition:all 0.15s ease;"
                                        }
                                    }
                                >
                                    <span style=move || {
                                        if share_audio.get() {
                                            "width:28px; height:16px; border-radius:999px; background:var(--accent); position:relative; display:inline-block; flex-shrink:0; transition:background 0.15s ease;"
                                        } else {
                                            "width:28px; height:16px; border-radius:999px; background:rgba(255,255,255,0.16); position:relative; display:inline-block; flex-shrink:0; transition:background 0.15s ease;"
                                        }
                                    }>
                                        <span style=move || {
                                            if share_audio.get() {
                                                "position:absolute; top:2px; left:14px; width:12px; height:12px; border-radius:50%; background:#08100a; transition:left 0.15s ease;"
                                            } else {
                                                "position:absolute; top:2px; left:2px; width:12px; height:12px; border-radius:50%; background:#fff; transition:left 0.15s ease;"
                                            }
                                        }></span>
                                    </span>
                                    <span>
                                        {move || if selected_mode.get() == "game" {
                                            "Uygulama sesini paylaş"
                                        } else {
                                            "Sistem sesini paylaş"
                                        }}
                                    </span>
                                </button>
                                <div style="display:flex; gap:8px;">
                                    <button type="button" class="btn btn-surface" on:click=move |_| store.screen_share_modal.set(None)>
                                        "İptal"
                                    </button>
                                    <button
                                        type="button"
                                        class="btn btn-primary"
                                        disabled=move || selected_source.get().is_none()
                                        on:click=move |_| {
                                            let Some(src_id) = selected_source.get_untracked() else { return };
                                            let mode = selected_mode.get_untracked();
                                            let audio = share_audio.get_untracked();
                                            store.screen_share_modal.set(None);
                                            start_native_screen_share(store, ch_id, conv_id, src_id, mode, audio);
                                        }
                                    >
                                        "Yayını Başlat"
                                    </button>
                                </div>
                            </div>
                        </div>
                    </div>
                }
            })}

            // VOICES-THEMED MICROPHONE PERMISSION MODAL
            {move || store.mic_permission_modal.get().map(|pending| {
                view! {
                    <div class="modal-backdrop" on:click=move |_| store.mic_permission_modal.set(None)>
                        <div class="modal-card" style="max-width:400px;" on:click=move |ev: web_sys::MouseEvent| ev.stop_propagation()>
                            <div style="display:flex; align-items:center; gap:10px; margin-bottom:10px;">
                                <div style="width:36px; height:36px; border-radius:10px; background:var(--accent-soft); border:1px solid rgba(34,255,102,0.3); display:flex; align-items:center; justify-content:center; color:var(--accent); flex-shrink:0;">
                                    <svg width="18" height="18" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.6">
                                        <rect x="5.5" y="2" width="5" height="8" rx="2.5"/>
                                        <path d="M3 8a5 5 0 0 0 10 0"/>
                                        <path d="M8 13v2"/>
                                    </svg>
                                </div>
                                <h3 style="margin:0;">"Mikrofon Erişimi"</h3>
                            </div>
                            <p style="font-size:13px; color:var(--text-secondary); line-height:1.5; margin-bottom:16px;">
                                "Sesli kanallara ve aramalara katılabilmek için Voices'ın mikrofonuna erişmesine izin ver."
                            </p>
                            <div style="display:flex; justify-content:flex-end; gap:8px;">
                                <button type="button" class="btn btn-surface" on:click=move |_| store.mic_permission_modal.set(None)>
                                    "İptal"
                                </button>
                                <button type="button" class="btn btn-primary" on:click=move |_| {
                                    if let Some(storage) = web_sys::window().and_then(|w| w.local_storage().ok().flatten()) {
                                        let _ = storage.set_item("voices_mic_consent", "granted");
                                    }
                                    store.mic_permission_modal.set(None);
                                    match pending.clone() {
                                        crate::state::PendingMicAction::VoiceChannel(cid) => {
                                            join_voice_channel(store, cid, None);
                                        }
                                        crate::state::PendingMicAction::DmCall { conversation_id, is_accept } => {
                                            start_dm_call_inner(store, conversation_id, is_accept);
                                        }
                                    }
                                }>
                                    "Mikrofona İzin Ver"
                                </button>
                            </div>
                        </div>
                    </div>
                }
            })}
        </div>
    }
}

#[component]
fn DashboardView(
    store: AppStore,
    on_open_dm: impl Fn(Uuid) + Copy + Send + Sync + 'static,
    on_open_group: impl Fn(Uuid) + Copy + Send + Sync + 'static,
) -> impl IntoView {
    view! {
        <div class="center-header">
            <strong>"Ana Sayfa"</strong>
            <button
                class="icon-btn ghost"
                title="Sağ Paneli Aç/Kapat"
                on:click=move |_| store.right_sidebar_open.update(|v| *v = !*v)
            >
                <svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5">
                    <rect x="2" y="2.5" width="12" height="11" rx="1.5"/>
                    <line x1="10" y1="2.5" x2="10" y2="13.5"/>
                </svg>
            </button>
        </div>
        <div class="center-body">
            <div class="card">
                <h2 style="margin-bottom:6px;">
                    {move || store.current_user.get().map(|u| format!("Hoş geldin, {}", u.display_name)).unwrap_or_default()}
                </h2>
                <p style="color:var(--text-secondary); margin-bottom:14px;">
                    "Bir sohbet seç, kullanıcı adıyla arkadaş ekle veya metin ve ses kanalları içeren bir grup oluştur."
                </p>
                <div style="display:flex; gap:10px; flex-wrap:wrap;">
                    <button class="btn btn-primary" on:click=move |_| store.main_screen.set(MainScreen::UserSearch)>"Arkadaş Bul"</button>
                    <button class="btn btn-surface" on:click=move |_| store.main_screen.set(MainScreen::GroupCreate)>"Grup Oluştur"</button>
                    <button class="btn btn-surface" on:click=move |_| store.main_screen.set(MainScreen::FriendsAll)>"Arkadaşları Gör"</button>
                </div>
            </div>

            {move || {
                let friends_data = store.friends.get();
                let online_count = friends_data
                    .friends
                    .iter()
                    .filter(|u| matches!(u.status, voices_shared::PresenceStatus::Online | voices_shared::PresenceStatus::Idle | voices_shared::PresenceStatus::Dnd))
                    .count();
                let incoming_count = friends_data.incoming_requests.len();
                let convs = store.conversations.get();
                let unread_dm_count: i64 = convs.iter().map(|c| c.unread_count.max(0)).sum();
                let groups_list = store.groups.get();
                let groups_count = groups_list.len();
                let first_group_id = groups_list.first().map(|g| g.id);

                view! {
                    <div class="dashboard-stats-grid">
                        <button type="button" class="dashboard-stat-card" on:click=move |_| store.main_screen.set(MainScreen::FriendsOnline)>
                            <div>
                                <div class="dashboard-stat-label">"Çevrimiçi Arkadaşlar"</div>
                                <div class="dashboard-stat-value">{online_count}</div>
                            </div>
                            <span class="dashboard-stat-icon">
                                <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
                                    <path d="M17 21v-2a4 4 0 0 0-4-4H5a4 4 0 0 0-4 4v2"/>
                                    <circle cx="9" cy="7" r="4"/>
                                    <path d="M23 21v-2a4 4 0 0 0-3-3.87"/>
                                    <path d="M16 3.13a4 4 0 0 1 0 7.75"/>
                                </svg>
                            </span>
                        </button>

                        <button type="button" class="dashboard-stat-card" on:click=move |_| store.main_screen.set(MainScreen::DirectMessages)>
                            <div>
                                <div class="dashboard-stat-label">"Okunmamış Mesajlar"</div>
                                <div class="dashboard-stat-value">{unread_dm_count}</div>
                            </div>
                            <span class="dashboard-stat-icon">
                                <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
                                    <path d="M21 15a2 2 0 0 1-2 2H7l-4 4V5a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2z"/>
                                </svg>
                            </span>
                        </button>

                        <button type="button" class="dashboard-stat-card" on:click=move |_| store.main_screen.set(MainScreen::FriendsIncoming)>
                            <div>
                                <div class="dashboard-stat-label">"Gelen İstekler"</div>
                                <div class="dashboard-stat-value">{incoming_count}</div>
                            </div>
                            <span class="dashboard-stat-icon">
                                <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
                                    <path d="M16 21v-2a4 4 0 0 0-4-4H5a4 4 0 0 0-4 4v2"/>
                                    <circle cx="8.5" cy="7" r="4"/>
                                    <line x1="20" y1="8" x2="20" y2="14"/>
                                    <line x1="17" y1="11" x2="23" y2="11"/>
                                </svg>
                            </span>
                        </button>

                        <button
                            type="button"
                            class="dashboard-stat-card"
                            on:click=move |_| {
                                if let Some(gid) = first_group_id {
                                    on_open_group(gid);
                                } else {
                                    store.main_screen.set(MainScreen::GroupCreate);
                                }
                            }
                        >
                            <div>
                                <div class="dashboard-stat-label">"Gruplarım"</div>
                                <div class="dashboard-stat-value">{groups_count}</div>
                            </div>
                            <span class="dashboard-stat-icon">
                                <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
                                    <rect x="3" y="3" width="7" height="7" rx="1.5"/>
                                    <rect x="14" y="3" width="7" height="7" rx="1.5"/>
                                    <rect x="3" y="14" width="7" height="7" rx="1.5"/>
                                    <rect x="14" y="14" width="7" height="7" rx="1.5"/>
                                </svg>
                            </span>
                        </button>
                    </div>
                }
            }}

            {move || {
                let incoming = store.friends.get().incoming_requests;
                let has_incoming = !incoming.is_empty();
                let cols_class = if has_incoming { "dashboard-columns" } else { "dashboard-columns single" };
                view! {
                    <div class=cols_class>
                        <div class="card" style="margin-bottom:0;">
                            <div class="dashboard-section-header">
                                <h3>"Son Sohbetler"</h3>
                                <button type="button" class="btn btn-ghost btn-sm" on:click=move |_| store.main_screen.set(MainScreen::DirectMessages)>
                                    "Tümünü Gör"
                                </button>
                            </div>
                            {move || {
                                let convs: Vec<_> = store.conversations.get().into_iter().take(4).collect();
                                if convs.is_empty() {
                                    view! {
                                        <p style="color:var(--text-secondary); font-size:13px;">
                                            "Henüz direkt mesaj sohbetin yok."
                                        </p>
                                    }.into_any()
                                } else {
                                    let me_id = store.current_user.get_untracked().map(|u| u.id);
                                    view! {
                                        <div style="display:flex; flex-direction:column; gap:6px;">
                                            {convs.into_iter().map(|c| {
                                                let cid = c.id;
                                                let st_class = format!("status-dot status-{}", c.peer.status.as_str());
                                                let initial = c.peer.display_name.chars().next().unwrap_or('U').to_uppercase().to_string();
                                                let avatar = c.peer.avatar_url.map(|u| api::resolve_media_url(&u));
                                                let preview = match &c.last_message {
                                                    Some(m) if m.deleted_at.is_some() => "[Mesaj silindi]".to_string(),
                                                    Some(m) => {
                                                        let prefix = if Some(m.sender.id) == me_id { "Ben: " } else { "" };
                                                        let text = if m.content.trim().is_empty() {
                                                            "Ek gönderildi".to_string()
                                                        } else {
                                                            let mut p: String = m.content.chars().take(48).collect();
                                                            if m.content.chars().count() > 48 {
                                                                p.push_str("...");
                                                            }
                                                            p
                                                        };
                                                        format!("{}{}", prefix, text)
                                                    }
                                                    None => format!("@{}", c.peer.username),
                                                };
                                                view! {
                                                    <div class="list-row" style="cursor:pointer; margin-bottom:0;" on:click=move |_| on_open_dm(cid)>
                                                        <div style="display:flex; align-items:center; gap:10px; min-width:0; flex:1;">
                                                            <div class="avatar-wrap">
                                                                <div class="avatar sm">
                                                                    {match avatar {
                                                                        Some(src) => view! { <img src=src alt="Avatar" /> }.into_any(),
                                                                        None => view! { <span>{initial}</span> }.into_any(),
                                                                    }}
                                                                </div>
                                                                <span class=st_class></span>
                                                            </div>
                                                            <div style="min-width:0; flex:1;">
                                                                <div style="font-weight:600; font-size:13.5px; overflow:hidden; text-overflow:ellipsis; white-space:nowrap;">
                                                                    {c.peer.display_name}
                                                                </div>
                                                                <div style="font-size:12px; color:var(--text-secondary); overflow:hidden; text-overflow:ellipsis; white-space:nowrap;">
                                                                    {preview}
                                                                </div>
                                                            </div>
                                                        </div>
                                                        {(c.unread_count > 0).then(|| view! { <span class="badge">{c.unread_count}</span> })}
                                                    </div>
                                                }
                                            }).collect_view()}
                                        </div>
                                    }.into_any()
                                }
                            }}
                        </div>

                        {has_incoming.then(|| view! {
                            <div class="card" style="margin-bottom:0;">
                                <div class="dashboard-section-header">
                                    <h3>"Bekleyen Arkadaşlık İstekleri"</h3>
                                    <button type="button" class="btn btn-ghost btn-sm" on:click=move |_| store.main_screen.set(MainScreen::FriendsIncoming)>
                                        "Tümü"
                                    </button>
                                </div>
                                <div style="display:flex; flex-direction:column; gap:6px;">
                                    {incoming.into_iter().take(3).map(|req| {
                                        let rid = req.id;
                                        let sender_clone = req.sender.clone();
                                        let initial = req.sender.display_name.chars().next().unwrap_or('U').to_uppercase().to_string();
                                        let avatar = req.sender.avatar_url.clone().map(|u| api::resolve_media_url(&u));
                                        view! {
                                            <div class="list-row" style="margin-bottom:0;">
                                                <div style="display:flex; align-items:center; gap:10px; min-width:0; flex:1;">
                                                    <div class="avatar sm">
                                                        {match avatar {
                                                            Some(src) => view! { <img src=src alt="Avatar" /> }.into_any(),
                                                            None => view! { <span>{initial}</span> }.into_any(),
                                                        }}
                                                    </div>
                                                    <div style="min-width:0; flex:1;">
                                                        <div style="font-weight:600; font-size:13.5px; overflow:hidden; text-overflow:ellipsis; white-space:nowrap;">
                                                            {req.sender.display_name}
                                                        </div>
                                                        <div style="font-size:12px; color:var(--text-secondary);">
                                                            {format!("@{}", req.sender.username)}
                                                        </div>
                                                    </div>
                                                </div>
                                                <div style="display:flex; gap:6px;">
                                                    <button
                                                        type="button"
                                                        class="btn btn-success btn-sm"
                                                        on:click=move |_| {
                                                            let s = sender_clone.clone();
                                                            store.friends.update(|f| {
                                                                f.incoming_requests.retain(|r| r.id != rid);
                                                                if !f.friends.iter().any(|u| u.id == s.id) {
                                                                    f.friends.push(s);
                                                                }
                                                            });
                                                            spawn_local(async move {
                                                                if let Err(e) = api::accept_friend_request(rid).await {
                                                                    store.show_toast(true, e);
                                                                }
                                                            });
                                                        }
                                                    >"Kabul Et"</button>
                                                    <button
                                                        type="button"
                                                        class="btn btn-danger btn-sm"
                                                        on:click=move |_| {
                                                            store.friends.update(|f| {
                                                                f.incoming_requests.retain(|r| r.id != rid);
                                                            });
                                                            spawn_local(async move {
                                                                if let Err(e) = api::reject_friend_request(rid).await {
                                                                    store.show_toast(true, e);
                                                                }
                                                            });
                                                        }
                                                    >"Reddet"</button>
                                                </div>
                                            </div>
                                        }
                                    }).collect_view()}
                                </div>
                            </div>
                        })}
                    </div>
                }
            }}
        </div>
    }
}

#[derive(Clone, Debug, serde::Deserialize)]
struct OverlayParticipantItem {
    id: String,
    display_name: String,
    avatar_url: Option<String>,
    is_speaking: bool,
    is_muted: bool,
    is_deafened: bool,
}

#[component]
pub fn VoiceOverlayApp() -> impl IntoView {
    if let Some(doc) = web_sys::window().and_then(|w| w.document()) {
        if let Some(root) = doc.document_element() {
            let _ = root.set_attribute("style", "background: transparent !important; overflow: hidden;");
        }
        if let Some(body) = doc.body() {
            let _ = body.set_attribute("style", "background: transparent !important; margin: 0; padding: 0; overflow: hidden; user-select: none;");
        }
    }

    let participants = RwSignal::new(Vec::<OverlayParticipantItem>::new());

    use wasm_bindgen::JsCast;
    let cb = wasm_bindgen::closure::Closure::<dyn FnMut(String)>::new(move |json_str: String| {
        if let Ok(list) = serde_json::from_str::<Vec<OverlayParticipantItem>>(&json_str) {
            participants.set(list);
        }
    });
    voice_bridge::overlayListen(cb.as_ref().unchecked_ref());
    cb.forget();

    spawn_local(async move {
        if let Ok(val) = voice_bridge::overlayGetInitial().await {
            if let Some(json_str) = val.as_string() {
                if let Ok(list) = serde_json::from_str::<Vec<OverlayParticipantItem>>(&json_str) {
                    participants.set(list);
                }
            }
        }
    });

    view! {
        <div style="display:flex; flex-direction:column; gap:6px; padding:4px; pointer-events:none; background:transparent;">
            <For
                each=move || participants.get()
                key=|p| p.id.clone()
                children=move |p| {
                    let initial = p.display_name.chars().next().unwrap_or('U').to_uppercase().to_string();
                    let avatar_border = if p.is_speaking {
                        "border: 2px solid #22ff66; box-shadow: 0 0 10px rgba(34,255,102,0.55);"
                    } else {
                        "border: 2px solid rgba(255,255,255,0.18);"
                    };
                    let pill_bg = if p.is_speaking {
                        "background: rgba(12, 16, 20, 0.88); color: #ffffff; border: 1px solid rgba(34,255,102,0.35);"
                    } else {
                        "background: rgba(12, 16, 20, 0.72); color: rgba(255,255,255,0.82); border: 1px solid rgba(255,255,255,0.08);"
                    };
                    view! {
                        <div style="display:flex; align-items:center; gap:8px;">
                            <div style=format!(
                                "width:30px; height:30px; border-radius:50%; overflow:hidden; background:#19202a; display:grid; place-items:center; font-size:12px; font-weight:700; color:#fff; flex-shrink:0; transition:all 0.12s ease; {}",
                                avatar_border
                            )>
                                {match p.avatar_url {
                                    Some(src) => view! { <img src=src alt="Avatar" style="width:100%; height:100%; object-fit:cover; display:block;" /> }.into_any(),
                                    None => view! { <span>{initial}</span> }.into_any(),
                                }}
                            </div>
                            <div style=format!(
                                "display:inline-flex; align-items:center; gap:6px; padding:3px 9px; border-radius:999px; font-size:12.5px; font-weight:600; max-width:190px; backdrop-filter:blur(6px); transition:all 0.12s ease; {}",
                                pill_bg
                            )>
                                <span style="overflow:hidden; text-overflow:ellipsis; white-space:nowrap;">
                                    {p.display_name}
                                </span>
                                {p.is_muted.then(|| view! {
                                    <span style="display:inline-flex; color:#ff5c63; flex-shrink:0;">
                                        <svg width="12" height="12" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.7">
                                            <rect x="5.5" y="2" width="5" height="8" rx="2.5"/>
                                            <path d="M3 8a5 5 0 0 0 10 0"/>
                                            <path d="M8 13v2"/>
                                            <line x1="2.5" y1="2.5" x2="13.5" y2="13.5" stroke="currentColor" stroke-width="1.8"/>
                                        </svg>
                                    </span>
                                })}
                                {p.is_deafened.then(|| view! {
                                    <span style="display:inline-flex; color:#ff5c63; flex-shrink:0;">
                                        <svg width="12" height="12" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.7">
                                            <path d="M3 9V8a5 5 0 0 1 10 0v1"/>
                                            <rect x="2" y="9" width="2.5" height="4" rx="1"/>
                                            <rect x="11.5" y="9" width="2.5" height="4" rx="1"/>
                                            <line x1="2.5" y1="2.5" x2="13.5" y2="13.5" stroke="currentColor" stroke-width="1.8"/>
                                        </svg>
                                    </span>
                                })}
                            </div>
                        </div>
                    }
                }
            />
        </div>
    }
}
