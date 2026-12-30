use leptos::prelude::*;
use leptos::task::spawn_local;
use uuid::Uuid;
use voices_shared::{FriendState, GroupRole, PresenceStatus, SendFriendRequestDto, UserSearchResult, UserSummary};

use crate::api;
use crate::screens::groups_screens::join_dm_call;
use crate::state::{AppStore, MainScreen};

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

#[component]
pub fn FriendsView(store: AppStore) -> impl IntoView {
    let feedback = RwSignal::new(Option::<String>::None);
    let invite_target = RwSignal::new(Option::<UserSummary>::None);
    let invite_status = RwSignal::new(Option::<String>::None);
    let action_menu = RwSignal::new(Option::<(UserSummary, i32, i32)>::None);

    let refresh_friends = move || {
        spawn_local(async move {
            if let Ok(list) = api::list_friends().await {
                store.friends.set(list);
            }
        });
    };

    let open_dm = move |peer_id: Uuid| {
        if let Some(existing) = store.conversations.get_untracked().into_iter().find(|c| c.peer.id == peer_id) {
            let cid = existing.id;
            let cached = store.message_cache.get_untracked().get(&cid).cloned().unwrap_or_default();
            store.messages.set(cached);
            store.main_screen.set(MainScreen::DirectMessage(cid));
            spawn_local(async move {
                if let Ok(msgs) = api::list_dm_messages(cid).await {
                    store.message_cache.update(|c| { c.insert(cid, msgs.clone()); });
                    if store.main_screen.get_untracked() == MainScreen::DirectMessage(cid) {
                        store.messages.set(msgs);
                    }
                }
            });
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
                store.main_screen.set(MainScreen::DirectMessage(cid));
                spawn_local(async move {
                    if let Ok(convs) = api::list_conversations().await {
                        store.conversations.set(convs);
                    }
                });
                if let Ok(msgs) = api::list_dm_messages(cid).await {
                    store.message_cache.update(|c| { c.insert(cid, msgs.clone()); });
                    if store.main_screen.get_untracked() == MainScreen::DirectMessage(cid) {
                        store.messages.set(msgs);
                    }
                }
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

            {move || feedback.get().map(|f| view! { <div class="success-banner">{f}</div> })}

            {move || {
                let data = store.friends.get();
                match store.main_screen.get() {
                    MainScreen::FriendsOnline => {
                        let online: Vec<_> = data.friends.into_iter().filter(|u| u.status == PresenceStatus::Online || u.status == PresenceStatus::Idle || u.status == PresenceStatus::Dnd).collect();
                        if online.is_empty() {
                            view! { <p style="color:var(--text-secondary);">"Şu anda çevrimiçi arkadaşın yok."</p> }.into_any()
                        } else {
                            online.into_iter().map(|u| {
                                let uid = u.id;
                                let u_click = u.clone();
                                let u_menu = u.clone();
                                let status_class = format!("status-dot status-{}", u.status.as_str());
                                view! {
                                    <div class="list-row">
                                        <div style="display:flex; align-items:center; gap:10px; cursor:pointer;" on:click=move |_| {
                                            invite_status.set(None);
                                            invite_target.set(Some(u_click.clone()));
                                        }>
                                            {render_user_avatar(&u)}
                                            <span class=status_class></span>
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
                                                on:click=move |_| {
                                                    spawn_local(async move {
                                                        if let Ok(conv) = api::open_dm(uid).await {
                                                            let cid = conv.id;
                                                            store.conversations.update(|list| {
                                                                if !list.iter().any(|c| c.id == cid) {
                                                                    list.insert(0, conv);
                                                                }
                                                            });
                                                            store.main_screen.set(MainScreen::DirectMessage(cid));
                                                            join_dm_call(store, cid);
                                                        }
                                                    });
                                                }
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
                        if data.incoming_requests.is_empty() {
                            view! { <p style="color:var(--text-secondary);">"Gelen arkadaşlık isteği yok."</p> }.into_any()
                        } else {
                            data.incoming_requests.into_iter().map(|req| {
                                let rid = req.id;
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
                                                spawn_local(async move {
                                                    let _ = api::accept_friend_request(rid).await;
                                                    refresh_friends();
                                                });
                                            }>"Kabul Et"</button>
                                            <button class="btn btn-danger btn-sm" on:click=move |_| {
                                                spawn_local(async move {
                                                    let _ = api::reject_friend_request(rid).await;
                                                    refresh_friends();
                                                });
                                            }>"Reddet"</button>
                                        </div>
                                    </div>
                                }
                            }).collect_view().into_any()
                        }
                    }
                    MainScreen::FriendsOutgoing => {
                        if data.outgoing_requests.is_empty() {
                            view! { <p style="color:var(--text-secondary);">"Giden arkadaşlık isteği yok."</p> }.into_any()
                        } else {
                            data.outgoing_requests.into_iter().map(|req| {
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
                                            spawn_local(async move {
                                                let _ = api::cancel_friend_request(rid).await;
                                                refresh_friends();
                                            });
                                        }>"İptal Et"</button>
                                    </div>
                                }
                            }).collect_view().into_any()
                        }
                    }
                    _ => {
                        if data.friends.is_empty() {
                            view! { <p style="color:var(--text-secondary);">"Henüz arkadaş eklemedin. Kullanıcı adıyla aramak için 'Arkadaş Ekle'ye tıkla."</p> }.into_any()
                        } else {
                            data.friends.into_iter().map(|u| {
                                let uid = u.id;
                                let u_click = u.clone();
                                let u_menu = u.clone();
                                let status_class = format!("status-dot status-{}", u.status.as_str());
                                view! {
                                    <div class="list-row">
                                        <div style="display:flex; align-items:center; gap:10px; cursor:pointer;" on:click=move |_| {
                                            invite_status.set(None);
                                            invite_target.set(Some(u_click.clone()));
                                        }>
                                            {render_user_avatar(&u)}
                                            <span class=status_class></span>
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
                                                on:click=move |_| {
                                                    spawn_local(async move {
                                                        if let Ok(conv) = api::open_dm(uid).await {
                                                            let cid = conv.id;
                                                            store.conversations.update(|list| {
                                                                if !list.iter().any(|c| c.id == cid) {
                                                                    list.insert(0, conv);
                                                                }
                                                            });
                                                            store.main_screen.set(MainScreen::DirectMessage(cid));
                                                            join_dm_call(store, cid);
                                                        }
                                                    });
                                                }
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
                let u_for_invite = u.clone();
                view! {
                    <div class="context-menu-backdrop" on:click=move |_| action_menu.set(None) on:contextmenu=move |ev: web_sys::MouseEvent| { ev.prevent_default(); action_menu.set(None); }>
                        <div
                            class="context-menu"
                            style=format!("left: {}px; top: {}px; transform: translateX(-85%);", x, y)
                            on:click=move |ev: web_sys::MouseEvent| ev.stop_propagation()
                        >
                            <button class="context-menu-item" on:click=move |_| {
                                action_menu.set(None);
                                open_dm(uid);
                            }>"Mesaj Gönder"</button>
                            <button class="context-menu-item" on:click=move |_| {
                                action_menu.set(None);
                                spawn_local(async move {
                                    if let Ok(conv) = api::open_dm(uid).await {
                                        let cid = conv.id;
                                        store.conversations.update(|list| {
                                            if !list.iter().any(|c| c.id == cid) {
                                                list.insert(0, conv);
                                            }
                                        });
                                        store.main_screen.set(MainScreen::DirectMessage(cid));
                                        join_dm_call(store, cid);
                                    }
                                });
                            }>"Sesli Ara"</button>
                            <button class="context-menu-item" on:click=move |_| {
                                action_menu.set(None);
                                invite_status.set(None);
                                invite_target.set(Some(u_for_invite.clone()));
                            }>"Gruba Davet Et"</button>
                            <button class="context-menu-item" on:click=move |_| {
                                action_menu.set(None);
                                spawn_local(async move {
                                    let _ = api::remove_friend(uid).await;
                                    refresh_friends();
                                });
                            }>"Arkadaşlıktan Çıkar"</button>
                            <button class="context-menu-item danger" on:click=move |_| {
                                action_menu.set(None);
                                spawn_local(async move {
                                    let _ = api::block_user(uid).await;
                                    refresh_friends();
                                });
                            }>"Engelle"</button>
                        </div>
                    </div>
                }
            })}

            {move || invite_target.get().map(|u| {
                let uid = u.id;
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
                view! {
                    <div class="modal-backdrop" on:click=move |_| invite_target.set(None)>
                        <div class="modal-card" on:click=move |ev: web_sys::MouseEvent| ev.stop_propagation()>
                            <div style="display:flex; align-items:center; gap:10px;">
                                {render_user_avatar(&u)}
                                <div>
                                    <h3 style="margin:0;">{u.display_name.clone()}</h3>
                                    <span style="font-size:12.5px; color:var(--text-secondary);">{format!("@{}", u.username)}</span>
                                </div>
                            </div>
                            {move || invite_status.get().map(|m| view! {
                                <div class="success-banner" style="margin:0;">{m}</div>
                            })}
                            <div style="display:flex; flex-direction:column; gap:6px;">
                                <span style="font-size:12.5px; color:var(--text-secondary); font-weight:600;">"Gruba Davet Et"</span>
                                {if invitable_groups.is_empty() {
                                    view! { <p style="font-size:12.5px; color:var(--text-muted); margin:0;">"Davet edebileceğin uygun bir grup yok."</p> }.into_any()
                                } else {
                                    invitable_groups.into_iter().map(|g| {
                                        let gid = g.id;
                                        let gname = g.name.clone();
                                        view! {
                                            <div class="list-row" style="padding:8px 10px;">
                                                <span>{g.name}</span>
                                                <button class="btn btn-primary btn-sm" on:click=move |_| {
                                                    let gn = gname.clone();
                                                    spawn_local(async move {
                                                        match api::invite_group_member(gid, uid).await {
                                                            Ok(_) => invite_status.set(Some(format!("'{}' grubuna davet gönderildi.", gn))),
                                                            Err(e) => invite_status.set(Some(e)),
                                                        }
                                                    });
                                                }>"Davet Et"</button>
                                            </div>
                                        }
                                    }).collect_view().into_any()
                                }}
                            </div>
                            <div style="display:flex; justify-content:flex-end; gap:8px; flex-wrap:wrap;">
                                <button class="btn btn-surface btn-sm" on:click=move |_| {
                                    invite_target.set(None);
                                    spawn_local(async move {
                                        if let Ok(conv) = api::open_dm(uid).await {
                                            let cid = conv.id;
                                            store.conversations.update(|list| {
                                                if !list.iter().any(|c| c.id == cid) {
                                                    list.insert(0, conv);
                                                }
                                            });
                                            store.main_screen.set(MainScreen::DirectMessage(cid));
                                            join_dm_call(store, cid);
                                        }
                                    });
                                }>"Sesli Ara"</button>
                                <button class="btn btn-primary btn-sm" on:click=move |_| {
                                    invite_target.set(None);
                                    open_dm(uid);
                                }>"Mesaj Gönder"</button>
                                <button class="btn btn-surface btn-sm" on:click=move |_| invite_target.set(None)>"Kapat"</button>
                            </div>
                        </div>
                    </div>
                }
            })}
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
            <form class="card" style="display:flex; gap:10px;" on:submit=do_search>
                <input
                    class="input"
                    type="text"
                    placeholder="Tam veya kısmi kullanıcı adıyla ara..."
                    prop:value=move || query.get()
                    on:input=move |ev| query.set(event_target_value(&ev))
                />
                <button class="btn btn-primary" type="submit">"Ara"</button>
            </form>
            {move || status_msg.get().map(|m| view! {
                <div style="background:var(--bg-surface); border:1px solid var(--border); color:var(--text-secondary); padding:10px 14px; border-radius:var(--radius-sm); font-size:13px;">
                    {m}
                </div>
            })}
            {move || results.get().into_iter().map(|item| {
                let uid = item.user.id;
                let state = item.friend_state;
                let u_menu = item.user.clone();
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
                            {match state {
                                FriendState::None => view! {
                                    <button class="btn btn-primary btn-sm" on:click=move |_| {
                                        spawn_local(async move {
                                            match api::send_friend_request(SendFriendRequestDto {
                                                target_user_id: Some(uid),
                                                target_username: None,
                                            }).await {
                                                Ok(_) => {
                                                    status_msg.set(Some("Arkadaşlık isteği gönderildi!".into()));
                                                    if let Ok(list) = api::list_friends().await {
                                                        store.friends.set(list);
                                                    }
                                                }
                                                Err(e) => status_msg.set(Some(e)),
                                            }
                                        });
                                    }>"Arkadaş Ekle"</button>
                                }.into_any(),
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
                                    search_menu.set(Some((u_menu.clone(), state, ev.client_x(), ev.client_y())));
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
                view! {
                    <div class="context-menu-backdrop" on:click=move |_| search_menu.set(None) on:contextmenu=move |ev: web_sys::MouseEvent| { ev.prevent_default(); search_menu.set(None); }>
                        <div
                            class="context-menu"
                            style=format!("left: {}px; top: {}px; transform: translateX(-85%);", x, y)
                            on:click=move |ev: web_sys::MouseEvent| ev.stop_propagation()
                        >
                            <button class="context-menu-item" on:click=move |_| {
                                search_menu.set(None);
                                spawn_local(async move {
                                    match api::open_dm(uid).await {
                                        Ok(conv) => {
                                            let cid = conv.id;
                                            store.conversations.update(|list| {
                                                if !list.iter().any(|c| c.id == cid) {
                                                    list.insert(0, conv);
                                                }
                                            });
                                            store.main_screen.set(MainScreen::DirectMessage(cid));
                                        }
                                        Err(e) => status_msg.set(Some(e)),
                                    }
                                });
                            }>"Mesaj Gönder"</button>
                            <button class="context-menu-item" on:click=move |_| {
                                search_menu.set(None);
                                invite_status.set(None);
                                invite_target.set(Some(u_for_invite.clone()));
                            }>"Gruba Davet Et"</button>
                            {(state == FriendState::Friends).then(|| view! {
                                <button class="context-menu-item" on:click=move |_| {
                                    search_menu.set(None);
                                    spawn_local(async move {
                                        let _ = api::remove_friend(uid).await;
                                        if let Ok(list) = api::list_friends().await {
                                            store.friends.set(list);
                                        }
                                    });
                                }>"Arkadaşlıktan Çıkar"</button>
                            })}
                            {(state != FriendState::Blocked).then(|| view! {
                                <button class="context-menu-item danger" on:click=move |_| {
                                    search_menu.set(None);
                                    spawn_local(async move {
                                        let _ = api::block_user(uid).await;
                                        if let Ok(list) = api::list_friends().await {
                                            store.friends.set(list);
                                        }
                                    });
                                }>"Engelle"</button>
                            })}
                        </div>
                    </div>
                }
            })}

            {move || invite_target.get().map(|u| {
                let uid = u.id;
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
                view! {
                    <div class="modal-backdrop" on:click=move |_| invite_target.set(None)>
                        <div class="modal-card" on:click=move |ev: web_sys::MouseEvent| ev.stop_propagation()>
                            <div style="display:flex; align-items:center; gap:10px;">
                                {render_user_avatar(&u)}
                                <div>
                                    <h3 style="margin:0;">{u.display_name.clone()}</h3>
                                    <span style="font-size:12.5px; color:var(--text-secondary);">{format!("@{}", u.username)}</span>
                                </div>
                            </div>
                            {move || invite_status.get().map(|m| view! {
                                <div class="success-banner" style="margin:0;">{m}</div>
                            })}
                            <div style="display:flex; flex-direction:column; gap:6px;">
                                <span style="font-size:12.5px; color:var(--text-secondary); font-weight:600;">"Gruba Davet Et"</span>
                                {if invitable_groups.is_empty() {
                                    view! { <p style="font-size:12.5px; color:var(--text-muted); margin:0;">"Davet edebileceğin uygun bir grup yok."</p> }.into_any()
                                } else {
                                    invitable_groups.into_iter().map(|g| {
                                        let gid = g.id;
                                        let gname = g.name.clone();
                                        view! {
                                            <div class="list-row" style="padding:8px 10px;">
                                                <span>{g.name}</span>
                                                <button class="btn btn-primary btn-sm" on:click=move |_| {
                                                    let gn = gname.clone();
                                                    spawn_local(async move {
                                                        match api::invite_group_member(gid, uid).await {
                                                            Ok(_) => invite_status.set(Some(format!("'{}' grubuna davet gönderildi.", gn))),
                                                            Err(e) => invite_status.set(Some(e)),
                                                        }
                                                    });
                                                }>"Davet Et"</button>
                                            </div>
                                        }
                                    }).collect_view().into_any()
                                }}
                            </div>
                            <div style="display:flex; justify-content:flex-end;">
                                <button class="btn btn-surface btn-sm" on:click=move |_| invite_target.set(None)>"Kapat"</button>
                            </div>
                        </div>
                    </div>
                }
            })}
        </div>
    }
}
