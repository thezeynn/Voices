use leptos::prelude::*;
use leptos::task::spawn_local;
use uuid::Uuid;
use voices_shared::{FriendState, GroupRole, PresenceStatus, SendFriendRequestDto, UserSearchResult, UserSummary};

use crate::api;
use crate::screens::groups_screens::join_dm_call;
use crate::state::{AppStore, MainScreen};

fn empty_notice_box(msg: &str) -> impl IntoView {
    let text = msg.to_string();
    view! {
        <div style="background:var(--bg-surface); border:1px solid var(--border); color:var(--text-secondary); padding:10px 14px; border-radius:var(--radius-sm); font-size:13px;">
            {text}
        </div>
    }
}

fn navigate_to_dm(store: AppStore, cid: Uuid) {
    store.active_group.set(None);
    store.conversations.update(|convs| {
        if let Some(c) = convs.iter_mut().find(|c| c.id == cid) {
            c.unread_count = 0;
        }
    });
    let cached = store
        .message_cache
        .get_untracked()
        .get(&cid)
        .cloned()
        .unwrap_or_default();
    store.messages.set(cached);
    store.main_screen.set(MainScreen::DirectMessage(cid));
    spawn_local(async move {
        if let Ok(msgs) = api::list_dm_messages(cid).await {
            if let Some(last) = msgs.last() {
                let last_id = last.id;
                spawn_local(async move {
                    let _ = api::mark_dm_read(cid, last_id).await;
                });
            }
            store.message_cache.update(|c| {
                c.insert(cid, msgs.clone());
            });
            if store.main_screen.get_untracked() == MainScreen::DirectMessage(cid) {
                store.messages.set(msgs);
            }
        }
    });
}

fn render_user_avatar(user: &voices_shared::UserSummary) -> impl IntoView {
    let initial = user
        .display_name
        .chars()
        .next()
        .unwrap_or('U')
        .to_uppercase()
        .to_string();
    let avatar = user.avatar_url.as_deref().map(api::resolve_media_url);
    let img_err = RwSignal::new(false);
    view! {
        <div class="avatar sm">
            {move || match avatar.clone() {
                Some(src) if !img_err.get() => view! {
                    <img src=src alt="Avatar" on:error=move |_| img_err.set(true) />
                }.into_any(),
                _ => view! { <span>{initial.clone()}</span> }.into_any(),
            }}
        </div>
    }
}

fn render_user_avatar_with_status(user: &voices_shared::UserSummary) -> impl IntoView {
    let status_class = format!("status-dot status-{}", user.status.as_str());
    view! {
        <div class="avatar-wrap">
            {render_user_avatar(user)}
            <span class=status_class></span>
        </div>
    }
}

#[component]
pub fn UserProfileModal(
    store: AppStore,
    target: RwSignal<Option<UserSummary>>,
    status_msg: RwSignal<Option<String>>,
) -> impl IntoView {
    view! {
        {move || target.get().map(|u| {
            let uid = u.id;
            let u_for_block = u.clone();
            let me_id = store.current_user.get_untracked().map(|me| me.id);
            let is_me = Some(uid) == me_id;
            let is_friend = store.friends.get().friends.iter().any(|f| f.id == uid);
            let initial = u.display_name.chars().next().unwrap_or('U').to_uppercase().to_string();
            let avatar = u.avatar_url.clone().map(|p| api::resolve_media_url(&p));
            let menu_open = RwSignal::new(false);
            let invited_groups = RwSignal::new(std::collections::HashSet::<Uuid>::new());
            view! {
                <div class="modal-backdrop" on:click=move |_| {
                    menu_open.set(false);
                    target.set(None);
                }>
                    <div class="modal-card" on:click=move |ev: web_sys::MouseEvent| {
                        ev.stop_propagation();
                        menu_open.set(false);
                    }>
                        <div style="display:flex; align-items:center; gap:12px;">
                            <div class="avatar-wrap">
                                <div class="avatar">
                                    {match avatar {
                                        Some(src) => view! { <img src=src alt="Avatar" /> }.into_any(),
                                        None => view! { <span>{initial}</span> }.into_any(),
                                    }}
                                </div>
                                <span class=move || {
                                    let st = if is_me {
                                        store.current_user.get().map(|me| me.status).unwrap_or(u.status)
                                    } else {
                                        u.status
                                    };
                                    format!("status-dot status-{}", st.as_str())
                                }></span>
                            </div>
                            <div style="min-width:0; flex:1;">
                                <div style="font-weight:700; font-size:15px; overflow:hidden; text-overflow:ellipsis; white-space:nowrap;">{u.display_name}</div>
                                <div style="font-size:12.5px; color:var(--text-secondary);">{format!("@{}", u.username)}</div>
                            </div>
                            {(!is_me).then(|| view! {
                                <div style="position:relative; flex-shrink:0;">
                                    <button
                                        type="button"
                                        class="icon-btn ghost"
                                        title="Diğer İşlemler"
                                        aria-label="Diğer İşlemler"
                                        on:click=move |ev: web_sys::MouseEvent| {
                                            ev.stop_propagation();
                                            menu_open.update(|v| *v = !*v);
                                        }
                                    >
                                        <svg viewBox="0 0 16 16" fill="currentColor">
                                            <circle cx="8" cy="3" r="1.4"/>
                                            <circle cx="8" cy="8" r="1.4"/>
                                            <circle cx="8" cy="13" r="1.4"/>
                                        </svg>
                                    </button>
                                    {move || menu_open.get().then(|| {
                                        let u_blk = u_for_block.clone();
                                        view! {
                                        <div
                                            class="context-menu"
                                            style="position:absolute; right:0; top:34px; min-width:165px; z-index:20;"
                                            on:click=move |ev: web_sys::MouseEvent| ev.stop_propagation()
                                        >
                                            <button class="context-menu-item" on:click=move |_| {
                                                menu_open.set(false);
                                                crate::ws::send_ws_event(voices_shared::WsEvent::UserPoke {
                                                    target_user_id: uid,
                                                    message: None,
                                                });
                                                status_msg.set(Some("Kullanıcı dürtüldü!".into()));
                                            }>"Dürt (Poke)"</button>
                                            {is_friend.then(|| view! {
                                                <button class="context-menu-item" on:click=move |_| {
                                                    menu_open.set(false);
                                                    target.set(None);
                                                    store.friends.update(|f| {
                                                        f.friends.retain(|x| x.id != uid);
                                                    });
                                                    spawn_local(async move {
                                                        if let Err(e) = api::remove_friend(uid).await {
                                                            store.show_toast(true, e);
                                                            if let Ok(list) = api::list_friends().await {
                                                                store.friends.set(list);
                                                            }
                                                        }
                                                    });
                                                }>"Arkadaşlıktan Çıkar"</button>
                                            })}
                                            <button class="context-menu-item danger" on:click=move |_| {
                                                menu_open.set(false);
                                                target.set(None);
                                                let blk = u_blk.clone();
                                                store.friends.update(|f| {
                                                    f.friends.retain(|x| x.id != uid);
                                                    f.incoming_requests.retain(|r| r.sender.id != uid);
                                                    f.outgoing_requests.retain(|r| r.receiver.id != uid);
                                                    if !f.blocked_users.iter().any(|b| b.id == uid) {
                                                        f.blocked_users.push(blk);
                                                    }
                                                });
                                                spawn_local(async move {
                                                    if let Err(e) = api::block_user(uid).await {
                                                        store.show_toast(true, e);
                                                        if let Ok(list) = api::list_friends().await {
                                                            store.friends.set(list);
                                                        }
                                                    }
                                                });
                                            }>"Engelle"</button>
                                        </div>
                                        }
                                    })}
                                </div>
                            })}
                        </div>
                        {(!u.bio.trim().is_empty()).then(|| view! {
                            <div style="font-size:13px; color:var(--text-secondary); background:var(--bg-main); padding:8px 10px; border-radius:var(--radius-sm);">
                                {u.bio}
                            </div>
                        })}
                        {move || status_msg.get().map(|m| view! {
                            <div style="font-size:12.5px; color:var(--accent);">{m}</div>
                        })}
                        {(!is_me).then(|| {
                            let g_cache = store.group_cache.get();
                            let active_g = store.active_group.get();
                            let invitable_groups: Vec<_> = store.groups.get().into_iter()
                                .filter(|g| matches!(g.my_role, GroupRole::Owner | GroupRole::Admin))
                                .filter(|g| {
                                    let in_cache = g_cache.get(&g.id).map(|d| d.members.iter().any(|m| m.user.id == uid)).unwrap_or(false);
                                    let in_active = active_g.as_ref().filter(|d| d.group.id == g.id).map(|d| d.members.iter().any(|m| m.user.id == uid)).unwrap_or(false);
                                    !in_cache && !in_active
                                })
                                .collect();
                            (!invitable_groups.is_empty()).then(|| view! {
                                <div style="display:flex; flex-direction:column; gap:6px; border-top:1px solid var(--border); padding-top:8px;">
                                    <span style="font-size:12px; color:var(--text-secondary); font-weight:600;">"Gruba Davet Et"</span>
                                    <div style="display:flex; gap:6px; flex-wrap:wrap;">
                                        {invitable_groups.into_iter().map(|g| {
                                            let gid = g.id;
                                            let gname = g.name.clone();
                                            let gname_label = g.name.clone();
                                            view! {
                                                <button
                                                    class="btn btn-surface btn-sm"
                                                    disabled=move || invited_groups.get().contains(&gid)
                                                    on:click=move |_| {
                                                        let gn = gname.clone();
                                                        invited_groups.update(|s| { s.insert(gid); });
                                                        status_msg.set(Some(format!("'{}' grubuna davet gönderildi.", gn)));
                                                        spawn_local(async move {
                                                            if let Err(e) = api::invite_group_member(gid, uid).await {
                                                                invited_groups.update(|s| { s.remove(&gid); });
                                                                status_msg.set(Some(e));
                                                            }
                                                        });
                                                    }
                                                >
                                                    {move || if invited_groups.get().contains(&gid) {
                                                        format!("✓ {}", gname_label)
                                                    } else {
                                                        format!("+ {}", gname_label)
                                                    }}
                                                </button>
                                            }
                                        }).collect_view()}
                                    </div>
                                </div>
                            })
                        })}
                        <div style="display:flex; gap:8px; justify-content:flex-end; align-items:center; flex-wrap:wrap;">
                            {(!is_me).then(|| view! {
                                <>
                                    {(!is_friend).then(|| view! {
                                        <button
                                            type="button"
                                            class="icon-btn ghost"
                                            title="Arkadaş Ekle"
                                            aria-label="Arkadaş Ekle"
                                            on:click=move |_| {
                                                status_msg.set(Some("Arkadaşlık isteği gönderildi.".into()));
                                                spawn_local(async move {
                                                    let req = SendFriendRequestDto {
                                                        target_user_id: Some(uid),
                                                        target_username: None,
                                                    };
                                                    match api::send_friend_request(req).await {
                                                        Ok(dto) => {
                                                            store.friends.update(|f| {
                                                                if !f.outgoing_requests.iter().any(|r| r.id == dto.id) {
                                                                    f.outgoing_requests.insert(0, dto);
                                                                }
                                                            });
                                                        }
                                                        Err(e) => status_msg.set(Some(e)),
                                                    }
                                                });
                                            }
                                        >
                                            <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
                                                <path d="M16 21v-2a4 4 0 0 0-4-4H5a4 4 0 0 0-4 4v2"/>
                                                <circle cx="8.5" cy="7" r="4"/>
                                                <line x1="20" y1="8" x2="20" y2="14"/>
                                                <line x1="17" y1="11" x2="23" y2="11"/>
                                            </svg>
                                        </button>
                                    })}
                                    {is_friend.then(|| view! {
                                        <button
                                            type="button"
                                            class="icon-btn ghost"
                                            title="Sesli Ara"
                                            aria-label="Sesli Ara"
                                            on:click=move |_| {
                                                target.set(None);
                                                if let Some(existing) = store.conversations.get_untracked().into_iter().find(|c| c.peer.id == uid) {
                                                    let cid = existing.id;
                                                    navigate_to_dm(store, cid);
                                                    join_dm_call(store, cid);
                                                } else {
                                                    spawn_local(async move {
                                                        match api::open_dm(uid).await {
                                                            Ok(conv) => {
                                                                let cid = conv.id;
                                                                store.conversations.update(|list| {
                                                                    if !list.iter().any(|c| c.id == cid) {
                                                                        list.insert(0, conv);
                                                                    }
                                                                });
                                                                navigate_to_dm(store, cid);
                                                                join_dm_call(store, cid);
                                                            }
                                                            Err(e) => store.show_toast(true, e),
                                                        }
                                                    });
                                                }
                                            }
                                        >
                                            <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
                                                <path d="M22 16.92v3a2 2 0 0 1-2.18 2 19.79 19.79 0 0 1-8.63-3.07 19.5 19.5 0 0 1-6-6 19.79 19.79 0 0 1-3.07-8.67A2 2 0 0 1 4.11 2h3a2 2 0 0 1 2 1.72 12.84 12.84 0 0 0 .7 2.81 2 2 0 0 1-.45 2.11L8.09 9.91a16 16 0 0 0 6 6l1.27-1.27a2 2 0 0 1 2.11-.45 12.84 12.84 0 0 0 2.81.7A2 2 0 0 1 22 16.92z"/>
                                            </svg>
                                        </button>
                                    })}
                                    <button
                                        type="button"
                                        class="icon-btn ghost"
                                        title="Mesaj Gönder"
                                        aria-label="Mesaj Gönder"
                                        on:click=move |_| {
                                            target.set(None);
                                            if let Some(existing) = store.conversations.get_untracked().into_iter().find(|c| c.peer.id == uid) {
                                                navigate_to_dm(store, existing.id);
                                            } else {
                                                spawn_local(async move {
                                                    match api::open_dm(uid).await {
                                                        Ok(conv) => {
                                                            let cid = conv.id;
                                                            store.conversations.update(|list| {
                                                                if !list.iter().any(|c| c.id == cid) {
                                                                    list.insert(0, conv);
                                                                }
                                                            });
                                                            navigate_to_dm(store, cid);
                                                        }
                                                        Err(e) => store.show_toast(true, e),
                                                    }
                                                });
                                            }
                                        }
                                    >
                                        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
                                            <path d="M21 15a2 2 0 0 1-2 2H7l-4 4V5a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2z"/>
                                        </svg>
                                    </button>
                                </>
                            })}
                            <button class="btn btn-danger btn-sm" on:click=move |_| target.set(None)>"Kapat"</button>
                        </div>
                    </div>
                </div>
            }
        })}
    }
}

#[component]
pub fn FriendsView(store: AppStore) -> impl IntoView {
    let feedback = RwSignal::new(Option::<String>::None);
    let invite_target = RwSignal::new(Option::<UserSummary>::None);
    let invite_status = RwSignal::new(Option::<String>::None);
    let action_menu = RwSignal::new(Option::<(UserSummary, i32, i32)>::None);
    let filter_query = RwSignal::new(String::new());

    let refresh_friends = move || {
        spawn_local(async move {
            if let Ok(list) = api::list_friends().await {
                store.friends.set(list);
            }
        });
    };

    let start_dm_call = move |peer_id: Uuid| {
        if let Some(existing) = store.conversations.get_untracked().into_iter().find(|c| c.peer.id == peer_id) {
            let cid = existing.id;
            navigate_to_dm(store, cid);
            join_dm_call(store, cid);
            return;
        }
        spawn_local(async move {
            match api::open_dm(peer_id).await {
                Ok(conv) => {
                    let cid = conv.id;
                    store.conversations.update(|list| {
                        if !list.iter().any(|c| c.id == cid) {
                            list.insert(0, conv);
                        }
                    });
                    navigate_to_dm(store, cid);
                    join_dm_call(store, cid);
                }
                Err(e) => store.show_toast(true, e),
            }
        });
    };

    let open_dm = move |peer_id: Uuid| {
        if let Some(existing) = store.conversations.get_untracked().into_iter().find(|c| c.peer.id == peer_id) {
            navigate_to_dm(store, existing.id);
            return;
        }
        spawn_local(async move {
            if let Ok(conv) = api::open_dm(peer_id).await {
                let cid = conv.id;
                store.conversations.update(|list| {
                    if !list.iter().any(|c| c.id == cid) {
                        list.insert(0, conv);
                    }
                });
                navigate_to_dm(store, cid);
                spawn_local(async move {
                    if let Ok(convs) = api::list_conversations().await {
                        store.conversations.set(convs);
                    }
                });
            }
        });
    };

    view! {
        <div class="center-header">
            <div style="display:flex; align-items:center; gap:10px;">
                <strong>"Arkadaşlar"</strong>
            </div>
            <button
                type="button"
                class="icon-btn ghost"
                title="Arkadaş Ekle"
                aria-label="Arkadaş Ekle"
                on:click=move |_| store.main_screen.set(MainScreen::UserSearch)
            >
                <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
                    <path d="M16 21v-2a4 4 0 0 0-4-4H5a4 4 0 0 0-4 4v2"/>
                    <circle cx="8.5" cy="7" r="4"/>
                    <line x1="20" y1="8" x2="20" y2="14"/>
                    <line x1="17" y1="11" x2="23" y2="11"/>
                </svg>
            </button>
        </div>
        <div class="center-body">
            <div class="tabs">
                <button class=move || if store.main_screen.get() == MainScreen::FriendsAll { "btn btn-tab-active btn-sm" } else { "btn btn-surface btn-sm" }
                    on:click=move |_| store.main_screen.set(MainScreen::FriendsAll)>"Tüm Arkadaşlar"</button>
                <button class=move || if store.main_screen.get() == MainScreen::FriendsOnline { "btn btn-tab-active btn-sm" } else { "btn btn-surface btn-sm" }
                    on:click=move |_| store.main_screen.set(MainScreen::FriendsOnline)>"Çevrimiçi"</button>
                <button class=move || if store.main_screen.get() == MainScreen::FriendsIncoming { "btn btn-tab-active btn-sm" } else { "btn btn-surface btn-sm" }
                    on:click=move |_| store.main_screen.set(MainScreen::FriendsIncoming)>
                    {move || format!("Gelen ({})", store.friends.get().incoming_requests.len())}
                </button>
                <button class=move || if store.main_screen.get() == MainScreen::FriendsOutgoing { "btn btn-tab-active btn-sm" } else { "btn btn-surface btn-sm" }
                    on:click=move |_| store.main_screen.set(MainScreen::FriendsOutgoing)>
                    {move || format!("Giden ({})", store.friends.get().outgoing_requests.len())}
                </button>
            </div>

            <div class="search-input-wrap" style="margin: 4px 0 12px 0;">
                <input
                    class="input"
                    type="text"
                    placeholder="Arkadaşlarda ara (isim veya @kullanıcıadı)..."
                    prop:value=move || filter_query.get()
                    on:input=move |ev| filter_query.set(event_target_value(&ev))
                />
                {move || (!filter_query.get().is_empty()).then(|| view! {
                    <button
                        type="button"
                        class="search-input-action"
                        title="Temizle"
                        aria-label="Temizle"
                        on:click=move |_| filter_query.set(String::new())
                    >
                        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
                            <line x1="18" y1="6" x2="6" y2="18"/>
                            <line x1="6" y1="6" x2="18" y2="18"/>
                        </svg>
                    </button>
                })}
            </div>

            {move || feedback.get().map(|f| view! { <div class="success-banner">{f}</div> })}

            {move || {
                let data = store.friends.get();
                let q = filter_query.get().trim().to_ascii_lowercase();
                let matches_user = |u: &UserSummary| {
                    q.is_empty()
                        || u.display_name.to_ascii_lowercase().contains(&q)
                        || u.username.to_ascii_lowercase().contains(&q)
                };
                match store.main_screen.get() {
                    MainScreen::FriendsOnline => {
                        let online: Vec<_> = data.friends.into_iter()
                            .filter(|u| u.status == PresenceStatus::Online || u.status == PresenceStatus::Idle || u.status == PresenceStatus::Dnd)
                            .filter(|u| matches_user(u))
                            .collect();
                        if online.is_empty() {
                            let msg = if q.is_empty() { "Şu anda çevrimiçi arkadaşın yok." } else { "Aramanızla eşleşen çevrimiçi arkadaş bulunamadı." };
                            empty_notice_box(msg).into_any()
                        } else {
                            online.into_iter().map(|u| {
                                let uid = u.id;
                                let u_click = u.clone();
                                let u_menu = u.clone();
                                let u_ctx = u.clone();
                                view! {
                                    <div
                                        class="list-row"
                                        on:contextmenu=move |ev: web_sys::MouseEvent| {
                                            ev.prevent_default();
                                            ev.stop_propagation();
                                            action_menu.set(Some((u_ctx.clone(), ev.client_x(), ev.client_y())));
                                        }
                                    >
                                        <div style="display:flex; align-items:center; gap:10px; cursor:pointer;" on:click=move |_| {
                                            invite_status.set(None);
                                            invite_target.set(Some(u_click.clone()));
                                        }>
                                            {render_user_avatar_with_status(&u)}
                                            <div>
                                                <strong>{u.display_name}</strong>
                                                <span style="color:var(--text-secondary); margin-left:8px;">{format!("@{}", u.username)}</span>
                                            </div>
                                        </div>
                                        <div style="display:flex; align-items:center; gap:6px;">
                                            <button
                                                type="button"
                                                class="icon-btn ghost"
                                                title="Sesli Ara"
                                                aria-label="Sesli Ara"
                                                on:click=move |_| start_dm_call(uid)
                                            >
                                                <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
                                                    <path d="M22 16.92v3a2 2 0 0 1-2.18 2 19.79 19.79 0 0 1-8.63-3.07 19.5 19.5 0 0 1-6-6 19.79 19.79 0 0 1-3.07-8.67A2 2 0 0 1 4.11 2h3a2 2 0 0 1 2 1.72 12.84 12.84 0 0 0 .7 2.81 2 2 0 0 1-.45 2.11L8.09 9.91a16 16 0 0 0 6 6l1.27-1.27a2 2 0 0 1 2.11-.45 12.84 12.84 0 0 0 2.81.7A2 2 0 0 1 22 16.92z"/>
                                                </svg>
                                            </button>
                                            <button
                                                type="button"
                                                class="icon-btn ghost"
                                                title="Mesaj Gönder"
                                                aria-label="Mesaj Gönder"
                                                on:click=move |_| open_dm(uid)
                                            >
                                                <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
                                                    <path d="M21 15a2 2 0 0 1-2 2H7l-4 4V5a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2z"/>
                                                </svg>
                                            </button>
                                            <button
                                                class="icon-btn ghost"
                                                title="Diğer İşlemler"
                                                on:click=move |ev: web_sys::MouseEvent| {
                                                    ev.stop_propagation();
                                                    action_menu.set(Some((u_menu.clone(), ev.client_x(), ev.client_y())));
                                                }
                                            >
                                                <svg viewBox="0 0 16 16" fill="currentColor">
                                                    <circle cx="8" cy="3" r="1.4"/>
                                                    <circle cx="8" cy="8" r="1.4"/>
                                                    <circle cx="8" cy="13" r="1.4"/>
                                                </svg>
                                            </button>
                                        </div>
                                    </div>
                                }
                            }).collect_view().into_any()
                        }
                    }
                    MainScreen::FriendsIncoming => {
                        let incoming: Vec<_> = data.incoming_requests.into_iter().filter(|r| matches_user(&r.sender)).collect();
                        if incoming.is_empty() {
                            let msg = if q.is_empty() { "Gelen arkadaşlık isteği yok." } else { "Aramanızla eşleşen gelen istek bulunamadı." };
                            empty_notice_box(msg).into_any()
                        } else {
                            incoming.into_iter().map(|req| {
                                let rid = req.id;
                                let sender_clone = req.sender.clone();
                                view! {
                                    <div class="list-row">
                                        <div style="display:flex; align-items:center; gap:10px;">
                                            {render_user_avatar(&req.sender)}
                                            <div>
                                                <strong>{req.sender.display_name}</strong>
                                                <span style="color:var(--text-secondary); margin-left:8px;">{format!("@{}", req.sender.username)}</span>
                                            </div>
                                        </div>
                                        <div style="display:flex; gap:6px;">
                                            <button class="btn btn-success btn-sm" on:click=move |_| {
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
                                                        refresh_friends();
                                                    }
                                                });
                                            }>"Kabul Et"</button>
                                            <button class="btn btn-danger btn-sm" on:click=move |_| {
                                                store.friends.update(|f| {
                                                    f.incoming_requests.retain(|r| r.id != rid);
                                                });
                                                spawn_local(async move {
                                                    if let Err(e) = api::reject_friend_request(rid).await {
                                                        store.show_toast(true, e);
                                                        refresh_friends();
                                                    }
                                                });
                                            }>"Reddet"</button>
                                        </div>
                                    </div>
                                }
                            }).collect_view().into_any()
                        }
                    }
                    MainScreen::FriendsOutgoing => {
                        let outgoing: Vec<_> = data.outgoing_requests.into_iter().filter(|r| matches_user(&r.receiver)).collect();
                        if outgoing.is_empty() {
                            let msg = if q.is_empty() { "Giden arkadaşlık isteği yok." } else { "Aramanızla eşleşen giden istek bulunamadı." };
                            empty_notice_box(msg).into_any()
                        } else {
                            outgoing.into_iter().map(|req| {
                                let rid = req.id;
                                view! {
                                    <div class="list-row">
                                        <div style="display:flex; align-items:center; gap:10px;">
                                            {render_user_avatar(&req.receiver)}
                                            <div>
                                                <strong>{req.receiver.display_name}</strong>
                                                <span style="color:var(--text-secondary); margin-left:8px;">{format!("@{}", req.receiver.username)}</span>
                                            </div>
                                        </div>
                                        <button class="btn btn-surface btn-sm" on:click=move |_| {
                                            store.friends.update(|f| {
                                                f.outgoing_requests.retain(|r| r.id != rid);
                                            });
                                            spawn_local(async move {
                                                if let Err(e) = api::cancel_friend_request(rid).await {
                                                    store.show_toast(true, e);
                                                    refresh_friends();
                                                }
                                            });
                                        }>"İptal Et"</button>
                                    </div>
                                }
                            }).collect_view().into_any()
                        }
                    }
                    _ => {
                        let all_empty = data.friends.is_empty();
                        let filtered: Vec<_> = data.friends.into_iter().filter(|u| matches_user(u)).collect();
                        if filtered.is_empty() {
                            let msg = if all_empty {
                                "Henüz arkadaş eklemedin. Kullanıcı adıyla aramak için 'Arkadaş Ekle'ye tıkla."
                            } else {
                                "Aramanızla eşleşen arkadaş bulunamadı."
                            };
                            empty_notice_box(msg).into_any()
                        } else {
                            filtered.into_iter().map(|u| {
                                let uid = u.id;
                                let u_click = u.clone();
                                let u_menu = u.clone();
                                let u_ctx = u.clone();
                                view! {
                                    <div
                                        class="list-row"
                                        on:contextmenu=move |ev: web_sys::MouseEvent| {
                                            ev.prevent_default();
                                            ev.stop_propagation();
                                            action_menu.set(Some((u_ctx.clone(), ev.client_x(), ev.client_y())));
                                        }
                                    >
                                        <div style="display:flex; align-items:center; gap:10px; cursor:pointer;" on:click=move |_| {
                                            invite_status.set(None);
                                            invite_target.set(Some(u_click.clone()));
                                        }>
                                            {render_user_avatar_with_status(&u)}
                                            <div>
                                                <strong>{u.display_name}</strong>
                                                <span style="color:var(--text-secondary); margin-left:8px;">{format!("@{}", u.username)}</span>
                                            </div>
                                        </div>
                                        <div style="display:flex; align-items:center; gap:6px;">
                                            <button
                                                type="button"
                                                class="icon-btn ghost"
                                                title="Sesli Ara"
                                                aria-label="Sesli Ara"
                                                on:click=move |_| start_dm_call(uid)
                                            >
                                                <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
                                                    <path d="M22 16.92v3a2 2 0 0 1-2.18 2 19.79 19.79 0 0 1-8.63-3.07 19.5 19.5 0 0 1-6-6 19.79 19.79 0 0 1-3.07-8.67A2 2 0 0 1 4.11 2h3a2 2 0 0 1 2 1.72 12.84 12.84 0 0 0 .7 2.81 2 2 0 0 1-.45 2.11L8.09 9.91a16 16 0 0 0 6 6l1.27-1.27a2 2 0 0 1 2.11-.45 12.84 12.84 0 0 0 2.81.7A2 2 0 0 1 22 16.92z"/>
                                                </svg>
                                            </button>
                                            <button
                                                type="button"
                                                class="icon-btn ghost"
                                                title="Mesaj Gönder"
                                                aria-label="Mesaj Gönder"
                                                on:click=move |_| open_dm(uid)
                                            >
                                                <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
                                                    <path d="M21 15a2 2 0 0 1-2 2H7l-4 4V5a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2z"/>
                                                </svg>
                                            </button>
                                            <button
                                                class="icon-btn ghost"
                                                title="Diğer İşlemler"
                                                on:click=move |ev: web_sys::MouseEvent| {
                                                    ev.stop_propagation();
                                                    action_menu.set(Some((u_menu.clone(), ev.client_x(), ev.client_y())));
                                                }
                                            >
                                                <svg viewBox="0 0 16 16" fill="currentColor">
                                                    <circle cx="8" cy="3" r="1.4"/>
                                                    <circle cx="8" cy="8" r="1.4"/>
                                                    <circle cx="8" cy="13" r="1.4"/>
                                                </svg>
                                            </button>
                                        </div>
                                    </div>
                                }
                            }).collect_view().into_any()
                        }
                    }
                }
            }}

            {move || action_menu.get().map(|(u, x, y)| {
                let uid = u.id;
                let poke_name = u.display_name.clone();
                let u_for_invite = u.clone();
                let u_for_block = u.clone();
                view! {
                    <div class="context-menu-backdrop" on:click=move |_| action_menu.set(None) on:contextmenu=move |ev: web_sys::MouseEvent| { ev.prevent_default(); action_menu.set(None); }>
                        <div
                            class="context-menu"
                            style=format!("left: {}px; top: {}px; transform: translateX(-85%);", x, y)
                            on:click=move |ev: web_sys::MouseEvent| ev.stop_propagation()
                        >
                            <button class="context-menu-item" on:click=move |_| {
                                action_menu.set(None);
                                crate::ws::send_ws_event(voices_shared::WsEvent::UserPoke {
                                    target_user_id: uid,
                                    message: None,
                                });
                                store.show_toast(false, format!("{} dürtüldü!", poke_name));
                            }>"Dürt (Poke)"</button>
                            <button class="context-menu-item" on:click=move |_| {
                                action_menu.set(None);
                                invite_status.set(None);
                                invite_target.set(Some(u_for_invite.clone()));
                            }>"Gruba Davet Et"</button>
                            <button class="context-menu-item" on:click=move |_| {
                                action_menu.set(None);
                                store.friends.update(|f| {
                                    f.friends.retain(|x| x.id != uid);
                                });
                                spawn_local(async move {
                                    if let Err(e) = api::remove_friend(uid).await {
                                        store.show_toast(true, e);
                                        refresh_friends();
                                    }
                                });
                            }>"Arkadaşlıktan Çıkar"</button>
                            <button class="context-menu-item danger" on:click=move |_| {
                                action_menu.set(None);
                                let blk = u_for_block.clone();
                                store.friends.update(|f| {
                                    f.friends.retain(|x| x.id != uid);
                                    f.incoming_requests.retain(|r| r.sender.id != uid);
                                    f.outgoing_requests.retain(|r| r.receiver.id != uid);
                                    if !f.blocked_users.iter().any(|b| b.id == uid) {
                                        f.blocked_users.push(blk);
                                    }
                                });
                                spawn_local(async move {
                                    if let Err(e) = api::block_user(uid).await {
                                        store.show_toast(true, e);
                                        refresh_friends();
                                    }
                                });
                            }>"Engelle"</button>
                        </div>
                    </div>
                }
            })}

            <UserProfileModal store=store target=invite_target status_msg=invite_status />
        </div>
    }
}

#[component]
pub fn UserSearchView(store: AppStore) -> impl IntoView {
    let query = RwSignal::new(String::new());
    let results = RwSignal::new(Vec::<UserSearchResult>::new());
    let status_msg = RwSignal::new(Option::<String>::None);
    let search_menu = RwSignal::new(Option::<(UserSummary, FriendState, i32, i32)>::None);
    let invite_target = RwSignal::new(Option::<UserSummary>::None);
    let invite_status = RwSignal::new(Option::<String>::None);

    let do_search = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let q = query.get();
        if q.trim().is_empty() {
            return;
        }
        status_msg.set(None);
        spawn_local(async move {
            match api::search_users(&q).await {
                Ok(r) => {
                    if r.is_empty() {
                        status_msg.set(Some("Eşleşen kullanıcı bulunamadı.".into()));
                    }
                    results.set(r);
                }
                Err(e) => status_msg.set(Some(e)),
            }
        });
    };

    view! {
        <div class="center-header">
            <strong>"Kullanıcı Bul"</strong>
            <button class="btn btn-surface btn-sm" on:click=move |_| store.main_screen.set(MainScreen::FriendsAll)>"Arkadaşlara Dön"</button>
        </div>
        <div class="center-body">
            <form class="card" on:submit=do_search>
                <div class="search-input-wrap">
                    <input
                        class="input"
                        type="text"
                        placeholder="Tam veya kısmi kullanıcı adıyla ara..."
                        prop:value=move || query.get()
                        on:input=move |ev| query.set(event_target_value(&ev))
                    />
                    <button
                        class="search-input-action"
                        type="submit"
                        title="Ara"
                        aria-label="Ara"
                    >
                        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
                            <circle cx="11" cy="11" r="8"/>
                            <line x1="21" y1="21" x2="16.65" y2="16.65"/>
                        </svg>
                    </button>
                </div>
            </form>
            {move || status_msg.get().map(|m| view! {
                <div style="background:var(--bg-surface); border:1px solid var(--border); color:var(--text-secondary); padding:10px 14px; border-radius:var(--radius-sm); font-size:13px; margin:4px 0 8px 0;">
                    {m}
                </div>
            })}
            {move || results.get().into_iter().map(|item| {
                let uid = item.user.id;
                let u_menu = item.user.clone();
                let u_for_req = item.user.clone();
                let me_for_req = store.current_user.get_untracked();
                let reactive_state = move || {
                    let f = store.friends.get();
                    if f.friends.iter().any(|x| x.id == uid) {
                        FriendState::Friends
                    } else if f.outgoing_requests.iter().any(|r| r.receiver.id == uid) {
                        FriendState::PendingOutgoing
                    } else if f.incoming_requests.iter().any(|r| r.sender.id == uid) {
                        FriendState::PendingIncoming
                    } else if f.blocked_users.iter().any(|b| b.id == uid) {
                        FriendState::Blocked
                    } else {
                        FriendState::None
                    }
                };
                view! {
                    <div class="list-row">
                        <div style="display:flex; align-items:center; gap:10px;">
                            {render_user_avatar(&item.user)}
                            <div>
                                <strong>{item.user.display_name}</strong>
                                <span style="color:var(--text-secondary); margin-left:8px;">{format!("@{}", item.user.username)}</span>
                                <div style="font-size:12px; color:var(--text-secondary);">{item.user.bio}</div>
                            </div>
                        </div>
                        <div style="display:flex; align-items:center; gap:6px;">
                            {move || match reactive_state() {
                                FriendState::None => {
                                    let u_req = u_for_req.clone();
                                    let me_req = me_for_req.clone();
                                    view! {
                                        <button class="btn btn-primary btn-sm" on:click=move |_| {
                                            let temp_id = Uuid::new_v4();
                                            if let Some(me) = me_req.clone() {
                                                let optimistic = voices_shared::FriendRequestDto {
                                                    id: temp_id,
                                                    sender: me,
                                                    receiver: u_req.clone(),
                                                    status: "pending".into(),
                                                    created_at: chrono::Utc::now(),
                                                };
                                                store.friends.update(|f| {
                                                    if !f.outgoing_requests.iter().any(|r| r.receiver.id == uid) {
                                                        f.outgoing_requests.insert(0, optimistic);
                                                    }
                                                });
                                            }
                                            spawn_local(async move {
                                                match api::send_friend_request(SendFriendRequestDto {
                                                    target_user_id: Some(uid),
                                                    target_username: None,
                                                }).await {
                                                    Ok(dto) => {
                                                        store.friends.update(|f| {
                                                            f.outgoing_requests.retain(|r| r.id != temp_id && r.id != dto.id);
                                                            f.outgoing_requests.insert(0, dto);
                                                        });
                                                    }
                                                    Err(e) => {
                                                        store.friends.update(|f| {
                                                            f.outgoing_requests.retain(|r| r.id != temp_id);
                                                        });
                                                        status_msg.set(Some(e));
                                                    }
                                                }
                                            });
                                        }>"Arkadaş Ekle"</button>
                                    }.into_any()
                                }
                                FriendState::Friends => view! {
                                    <span style="background:rgba(34,255,102,0.12); color:var(--accent); border:1px solid rgba(34,255,102,0.28); padding:3px 10px; border-radius:999px; font-size:12px; font-weight:600;">
                                        "Arkadaş"
                                    </span>
                                }.into_any(),
                                FriendState::PendingOutgoing => view! { <span style="color:var(--text-secondary); font-size:12px;">"İstek Gönderildi"</span> }.into_any(),
                                FriendState::PendingIncoming => view! { <span style="color:var(--accent); font-size:12px;">"Onay Bekliyor"</span> }.into_any(),
                                FriendState::Blocked => view! { <span style="color:var(--danger); font-size:12px;">"Engellendi"</span> }.into_any(),
                            }}
                            <button
                                class="icon-btn ghost"
                                title="Diğer İşlemler"
                                on:click=move |ev: web_sys::MouseEvent| {
                                    ev.stop_propagation();
                                    search_menu.set(Some((u_menu.clone(), reactive_state(), ev.client_x(), ev.client_y())));
                                }
                            >
                                <svg viewBox="0 0 16 16" fill="currentColor">
                                    <circle cx="8" cy="3" r="1.4"/>
                                    <circle cx="8" cy="8" r="1.4"/>
                                    <circle cx="8" cy="13" r="1.4"/>
                                </svg>
                            </button>
                        </div>
                    </div>
                }
            }).collect_view()}

            {move || search_menu.get().map(|(u, state, x, y)| {
                let uid = u.id;
                let u_for_invite = u.clone();
                let u_for_block = u.clone();
                view! {
                    <div class="context-menu-backdrop" on:click=move |_| search_menu.set(None) on:contextmenu=move |ev: web_sys::MouseEvent| { ev.prevent_default(); search_menu.set(None); }>
                        <div
                            class="context-menu"
                            style=format!("left: {}px; top: {}px; transform: translateX(-85%);", x, y)
                            on:click=move |ev: web_sys::MouseEvent| ev.stop_propagation()
                        >
                            <button class="context-menu-item" on:click=move |_| {
                                search_menu.set(None);
                                if let Some(existing) = store.conversations.get_untracked().into_iter().find(|c| c.peer.id == uid) {
                                    navigate_to_dm(store, existing.id);
                                } else {
                                    spawn_local(async move {
                                        match api::open_dm(uid).await {
                                            Ok(conv) => {
                                                let cid = conv.id;
                                                store.conversations.update(|list| {
                                                    if !list.iter().any(|c| c.id == cid) {
                                                        list.insert(0, conv);
                                                    }
                                                });
                                                navigate_to_dm(store, cid);
                                            }
                                            Err(e) => status_msg.set(Some(e)),
                                        }
                                    });
                                }
                            }>"Mesaj Gönder"</button>
                            <button class="context-menu-item" on:click=move |_| {
                                search_menu.set(None);
                                invite_status.set(None);
                                invite_target.set(Some(u_for_invite.clone()));
                            }>"Gruba Davet Et"</button>
                            {(state == FriendState::Friends).then(|| view! {
                                <button class="context-menu-item" on:click=move |_| {
                                    search_menu.set(None);
                                    store.friends.update(|f| {
                                        f.friends.retain(|x| x.id != uid);
                                    });
                                    spawn_local(async move {
                                        if let Err(e) = api::remove_friend(uid).await {
                                            store.show_toast(true, e);
                                            if let Ok(list) = api::list_friends().await {
                                                store.friends.set(list);
                                            }
                                        }
                                    });
                                }>"Arkadaşlıktan Çıkar"</button>
                            })}
                            {(state != FriendState::Blocked).then(|| view! {
                                <button class="context-menu-item danger" on:click=move |_| {
                                    search_menu.set(None);
                                    let blk = u_for_block.clone();
                                    store.friends.update(|f| {
                                        f.friends.retain(|x| x.id != uid);
                                        f.incoming_requests.retain(|r| r.sender.id != uid);
                                        f.outgoing_requests.retain(|r| r.receiver.id != uid);
                                        if !f.blocked_users.iter().any(|b| b.id == uid) {
                                            f.blocked_users.push(blk);
                                        }
                                    });
                                    spawn_local(async move {
                                        if let Err(e) = api::block_user(uid).await {
                                            store.show_toast(true, e);
                                            if let Ok(list) = api::list_friends().await {
                                                store.friends.set(list);
                                            }
                                        }
                                    });
                                }>"Engelle"</button>
                            })}
                        </div>
                    </div>
                }
            })}

            <UserProfileModal store=store target=invite_target status_msg=invite_status />
        </div>
    }
}
