use std::collections::HashSet;

use leptos::prelude::*;
use leptos::task::spawn_local;
use uuid::Uuid;
use voices_shared::{
    ChannelType, CreateChannelRequest, CreateGroupRequest, GroupRole, UpdateChannelRequest,
    UpdateGroupRequest, UpdateMemberRoleRequest, UpdateVoiceStateRequest,
};
use wasm_bindgen::closure::Closure;
use wasm_bindgen::JsCast;

use crate::api;
use crate::state::{AppStore, MainScreen};
use crate::voice_bridge;

#[component]
pub fn GroupCreateView(store: AppStore) -> impl IntoView {
    let name = RwSignal::new(String::new());
    let description = RwSignal::new(String::new());
    let selected = RwSignal::new(HashSet::<Uuid>::new());
    let error = RwSignal::new(Option::<String>::None);
    let submitting = RwSignal::new(false);

    let submit = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        if submitting.get() {
            return;
        }
        submitting.set(true);
        error.set(None);
        let req = CreateGroupRequest {
            name: name.get(),
            description: Some(description.get()),
            member_ids: selected.get().into_iter().collect(),
        };
        spawn_local(async move {
            match api::create_group(req).await {
                Ok(detail) => {
                    let gid = detail.group.id;
                    let first_text = detail
                        .channels
                        .iter()
                        .find(|c| c.channel_type == ChannelType::Text)
                        .map(|c| c.id);
                    store.active_group.set(Some(detail));
                    if let Ok(gs) = api::list_groups().await {
                        store.groups.set(gs);
                    }
                    if let Some(cid) = first_text {
                        store.main_screen.set(MainScreen::TextChannel {
                            group_id: gid,
                            channel_id: cid,
                        });
                        if let Ok(msgs) = api::list_channel_messages(cid).await {
                            store.messages.set(msgs);
                        }
                    } else {
                        store.main_screen.set(MainScreen::GroupManage(gid));
                    }
                }
                Err(e) => error.set(Some(e)),
            }
            submitting.set(false);
        });
    };

    view! {
        <div class="center-header">
            <strong>"Grup Oluştur"</strong>
        </div>
        <div class="center-body">
            <form class="card" on:submit=submit>
                {move || error.get().map(|e| view! { <div class="error-banner">{e}</div> })}
                <div class="form-field">
                    <label class="form-label">"Grup Adı"</label>
                    <input class="input" required=true prop:value=move || name.get()
                        on:input=move |ev| name.set(event_target_value(&ev)) />
                </div>
                <div class="form-field">
                    <label class="form-label">"Açıklama"</label>
                    <textarea class="textarea" rows="3" prop:value=move || description.get()
                        on:input=move |ev| description.set(event_target_value(&ev))></textarea>
                </div>
                <button class="btn btn-primary" type="submit" disabled=move || submitting.get()>
                    {move || if submitting.get() { "Oluşturuluyor..." } else { "Grup Oluştur" }}
                </button>
            </form>
        </div>
    }
}

#[component]
pub fn GroupManageView(store: AppStore, group_id: Uuid) -> impl IntoView {
    let group_name = RwSignal::new(String::new());
    let group_desc = RwSignal::new(String::new());
    let chan_name = RwSignal::new(String::new());
    let chan_type = RwSignal::new("text".to_string());
    let status_msg = RwSignal::new(Option::<String>::None);

    Effect::new(move |_| {
        if let Some(detail) = store.active_group.get() {
            if detail.group.id == group_id {
                group_name.set(detail.group.name);
                group_desc.set(detail.group.description);
            }
        }
    });

    let reload = move || {
        spawn_local(async move {
            if let Ok(detail) = api::get_group_detail(group_id).await {
                store.group_cache.update(|c| {
                    c.insert(group_id, detail.clone());
                });
                store.active_group.set(Some(detail));
            }
            if let Ok(gs) = api::list_groups().await {
                store.groups.set(gs);
            }
        });
    };

    view! {
        <div class="center-header">
            <strong>"Grup Ayarları ve Kanallar"</strong>
        </div>
        <div class="center-body">
            {move || status_msg.get().map(|m| view! { <div class="success-banner">{m}</div> })}

            <div class="card">
                <h3 style="margin-bottom:10px;">"Grup Bilgileri"</h3>
                <div class="form-field">
                    <label class="form-label">"Ad"</label>
                    <input class="input" prop:value=move || group_name.get()
                        on:input=move |ev| group_name.set(event_target_value(&ev)) />
                </div>
                <div class="form-field">
                    <label class="form-label">"Açıklama"</label>
                    <textarea class="textarea" rows="2" prop:value=move || group_desc.get()
                        on:input=move |ev| group_desc.set(event_target_value(&ev))></textarea>
                </div>
                <div style="display:flex; gap:8px;">
                    <button class="btn btn-primary btn-sm" on:click=move |_| {
                        let req = UpdateGroupRequest {
                            name: Some(group_name.get()),
                            description: Some(group_desc.get()),
                        };
                        spawn_local(async move {
                            match api::update_group(group_id, req).await {
                                Ok(updated) => {
                                    store.groups.update(|gs| {
                                        if let Some(g) = gs.iter_mut().find(|g| g.id == group_id) {
                                            *g = updated.clone();
                                        }
                                    });
                                    store.active_group.update(|ag| {
                                        if let Some(d) = ag {
                                            if d.group.id == group_id {
                                                d.group = updated.clone();
                                            }
                                        }
                                    });
                                    store.group_cache.update(|c| {
                                        if let Some(d) = c.get_mut(&group_id) {
                                            d.group = updated;
                                        }
                                    });
                                    status_msg.set(Some("Grup güncellendi".into()));
                                }
                                Err(e) => status_msg.set(Some(e)),
                            }
                        });
                    }>"Değişiklikleri Kaydet"</button>
                    <button class="btn btn-danger btn-sm" on:click=move |_| {
                        store.active_group.set(None);
                        store.groups.update(|gs| gs.retain(|g| g.id != group_id));
                        store.group_cache.update(|c| { c.remove(&group_id); });
                        store.main_screen.set(MainScreen::Dashboard);
                        spawn_local(async move {
                            if let Err(e) = api::delete_group(group_id).await {
                                store.show_toast(true, e);
                                if let Ok(gs) = api::list_groups().await {
                                    store.groups.set(gs);
                                }
                            }
                        });
                    }>"Grubu Sil"</button>
                </div>
            </div>

            <div class="card">
                <h3 style="margin-bottom:10px;">"Kanal Oluştur"</h3>
                <div style="display:flex; gap:8px;">
                    <input class="input" maxlength="24" placeholder="Oda adı (boşsa varsayılan)" prop:value=move || chan_name.get()
                        on:input=move |ev| chan_name.set(event_target_value(&ev)) />
                    <select class="select" style="max-width:140px;" on:change=move |ev| chan_type.set(event_target_value(&ev))>
                        <option value="text">"Metin"</option>
                        <option value="voice">"Ses"</option>
                    </select>
                    <button class="btn btn-primary btn-sm" on:click=move |_| {
                        let ct = if chan_type.get() == "voice" { ChannelType::Voice } else { ChannelType::Text };
                        let req = CreateChannelRequest {
                            name: chan_name.get(),
                            topic: None,
                            channel_type: ct,
                            is_private: Some(false),
                        };
                        chan_name.set(String::new());
                        spawn_local(async move {
                            match api::create_channel(group_id, req).await {
                                Ok(ch) => {
                                    store.active_group.update(|ag| {
                                        if let Some(d) = ag {
                                            if d.group.id == group_id && !d.channels.iter().any(|c| c.id == ch.id) {
                                                d.channels.push(ch.clone());
                                            }
                                        }
                                    });
                                    store.group_cache.update(|c| {
                                        if let Some(d) = c.get_mut(&group_id) {
                                            if !d.channels.iter().any(|x| x.id == ch.id) {
                                                d.channels.push(ch);
                                            }
                                        }
                                    });
                                    status_msg.set(Some("Kanal oluşturuldu".into()));
                                }
                                Err(e) => status_msg.set(Some(e)),
                            }
                        });
                    }>"Oluştur"</button>
                </div>
            </div>

            <div class="card">
                <h3 style="margin-bottom:10px;">"Mevcut Odalar"</h3>
                {move || store.active_group.get().map(|detail| {
                    let can_manage = matches!(detail.group.my_role, GroupRole::Owner | GroupRole::Admin);
                    detail.channels.into_iter().map(|ch| {
                        let chid = ch.id;
                        let name_sig = RwSignal::new(ch.name.clone());
                        view! {
                            <div class="list-row" style="gap:8px;">
                                <input
                                    class="input"
                                    style="flex:1;"
                                    maxlength="24"
                                    disabled=!can_manage
                                    prop:value=move || name_sig.get()
                                    on:input=move |ev| name_sig.set(event_target_value(&ev))
                                />
                                {can_manage.then(|| view! {
                                    <>
                                        <button class="btn btn-surface btn-sm" on:click=move |_| {
                                            let next = name_sig.get();
                                            spawn_local(async move {
                                                match api::update_channel(chid, UpdateChannelRequest { name: Some(next), topic: None }).await {
                                                    Ok(updated) => {
                                                        store.active_group.update(|ag| {
                                                            if let Some(d) = ag {
                                                                if let Some(c) = d.channels.iter_mut().find(|c| c.id == updated.id) {
                                                                    *c = updated.clone();
                                                                }
                                                            }
                                                        });
                                                        store.group_cache.update(|c| {
                                                            if let Some(d) = c.get_mut(&updated.group_id) {
                                                                if let Some(ch) = d.channels.iter_mut().find(|c| c.id == updated.id) {
                                                                    *ch = updated.clone();
                                                                }
                                                            }
                                                        });
                                                        status_msg.set(Some("Oda adı güncellendi".into()));
                                                    }
                                                    Err(e) => status_msg.set(Some(e)),
                                                }
                                            });
                                        }>"Kaydet"</button>
                                        <button class="btn btn-danger btn-sm" on:click=move |_| {
                                            store.active_group.update(|ag| {
                                                if let Some(d) = ag {
                                                    d.channels.retain(|c| c.id != chid);
                                                }
                                            });
                                            store.group_cache.update(|c| {
                                                if let Some(d) = c.get_mut(&group_id) {
                                                    d.channels.retain(|c| c.id != chid);
                                                }
                                            });
                                            status_msg.set(Some("Oda silindi".into()));
                                            spawn_local(async move {
                                                if let Err(e) = api::delete_channel(chid).await {
                                                    status_msg.set(Some(e));
                                                    reload();
                                                }
                                            });
                                        }>"Sil"</button>
                                    </>
                                })}
                            </div>
                        }
                    }).collect_view()
                })}
            </div>

            <div class="card">
                <h3 style="margin-bottom:10px;">"Arkadaş Davet Et / Üye Ekle"</h3>
                {
                    let invite_search = RwSignal::new(String::new());
                    view! {
                        <div class="form-field" style="margin-bottom:10px;">
                            <input
                                class="input"
                                type="text"
                                placeholder="Arkadaş ara (isim veya @kullanıcı)..."
                                prop:value=move || invite_search.get()
                                on:input=move |ev| invite_search.set(event_target_value(&ev))
                            />
                        </div>
                        {move || {
                            let member_ids: HashSet<Uuid> = store
                                .active_group
                                .get()
                                .map(|d| d.members.iter().map(|m| m.user.id).collect())
                                .unwrap_or_default();
                            let all_invitable: Vec<_> = store
                                .friends
                                .get()
                                .friends
                                .into_iter()
                                .filter(|f| !member_ids.contains(&f.id))
                                .collect();
                            if all_invitable.is_empty() {
                                return view! { <p style="color:var(--text-secondary); font-size:13px;">"Gruba eklenebilecek başka arkadaşın yok."</p> }.into_any();
                            }
                            let q = invite_search.get().trim().to_ascii_lowercase();
                            let invitable: Vec<_> = if q.is_empty() {
                                all_invitable
                            } else {
                                all_invitable
                                    .into_iter()
                                    .filter(|f| {
                                        f.display_name.to_ascii_lowercase().contains(&q)
                                            || f.username.to_ascii_lowercase().contains(&q)
                                    })
                                    .collect()
                            };
                            if invitable.is_empty() {
                                view! { <p style="color:var(--text-secondary); font-size:13px;">"Aramana uygun arkadaş bulunamadı."</p> }.into_any()
                            } else {
                                invitable.into_iter().map(|f| {
                                    let fid = f.id;
                                    let fname = f.display_name.clone();
                                    view! {
                                        <div class="list-row">
                                            <div>
                                                <strong>{f.display_name}</strong>
                                                <span style="color:var(--text-secondary); margin-left:8px;">{format!("@{}", f.username)}</span>
                                            </div>
                                            <button class="btn btn-primary btn-sm" on:click=move |_| {
                                                let label = fname.clone();
                                                status_msg.set(Some(format!("{label} gruba eklendi")));
                                                spawn_local(async move {
                                                    if api::add_group_member(group_id, fid).await.is_ok() {
                                                        reload();
                                                    }
                                                });
                                            }>"Gruba Ekle"</button>
                                        </div>
                                    }
                                }).collect_view().into_any()
                            }
                        }}
                    }
                }
            </div>

            <div class="card">
                <h3 style="margin-bottom:10px;">"Üyeler ve Roller"</h3>
                {move || store.active_group.get().map(|detail| {
                    let is_owner = detail.group.my_role == GroupRole::Owner;
                    detail.members.into_iter().map(|m| {
                        let uid = m.user.id;
                        let is_target_owner = m.role == GroupRole::Owner;
                        view! {
                            <div class="list-row">
                                <div>
                                    <strong>{m.user.display_name}</strong>
                                    <span style="color:var(--text-secondary); margin-left:8px;">{format!("@{} · {}", m.user.username, m.role.as_str())}</span>
                                </div>
                                {(is_owner && !is_target_owner).then(|| view! {
                                    <div style="display:flex; gap:6px;">
                                        <button class="btn btn-surface btn-sm" on:click=move |_| {
                                            let next_role = if m.role == GroupRole::Admin { GroupRole::Member } else { GroupRole::Admin };
                                            store.active_group.update(|ag| {
                                                if let Some(d) = ag {
                                                    if let Some(mem) = d.members.iter_mut().find(|x| x.user.id == uid) {
                                                        mem.role = next_role;
                                                    }
                                                }
                                            });
                                            store.group_cache.update(|c| {
                                                if let Some(d) = c.get_mut(&group_id) {
                                                    if let Some(mem) = d.members.iter_mut().find(|x| x.user.id == uid) {
                                                        mem.role = next_role;
                                                    }
                                                }
                                            });
                                            spawn_local(async move {
                                                if let Err(e) = api::update_member_role(group_id, uid, UpdateMemberRoleRequest {
                                                    role: next_role,
                                                    can_manage_channels: None,
                                                    can_invite_members: None,
                                                    can_remove_members: None,
                                                }).await {
                                                    status_msg.set(Some(e));
                                                    reload();
                                                }
                                            });
                                        }>{if m.role == GroupRole::Admin { "Yetkiyi Al" } else { "Yönetici Yap" }}</button>
                                        <button class="btn btn-surface btn-sm" on:click=move |_| {
                                            spawn_local(async move {
                                                let _ = api::transfer_ownership(group_id, uid).await;
                                                reload();
                                            });
                                        }>"Sahipliği Devret"</button>
                                        <button class="btn btn-danger btn-sm" on:click=move |_| {
                                            store.active_group.update(|ag| {
                                                if let Some(d) = ag {
                                                    d.members.retain(|x| x.user.id != uid);
                                                }
                                            });
                                            store.group_cache.update(|c| {
                                                if let Some(d) = c.get_mut(&group_id) {
                                                    d.members.retain(|x| x.user.id != uid);
                                                }
                                            });
                                            spawn_local(async move {
                                                if let Err(e) = api::remove_group_member(group_id, uid).await {
                                                    status_msg.set(Some(e));
                                                    reload();
                                                }
                                            });
                                        }>"Çıkar"</button>
                                    </div>
                                })}
                            </div>
                        }
                    }).collect_view()
                })}
            </div>
        </div>
    }
}

fn has_mic_consent() -> bool {
    web_sys::window()
        .and_then(|w| w.local_storage().ok().flatten())
        .and_then(|s| s.get_item("voices_mic_consent").ok().flatten())
        .map(|v| v == "granted")
        .unwrap_or(false)
}

pub fn join_dm_call(store: AppStore, conversation_id: Uuid) {
    start_dm_call_inner(store, conversation_id, false);
}

pub fn accept_dm_call(store: AppStore, conversation_id: Uuid) {
    start_dm_call_inner(store, conversation_id, true);
}

pub fn start_dm_call_inner(store: AppStore, conversation_id: Uuid, is_accept: bool) {
    if !has_mic_consent() {
        store
            .mic_permission_modal
            .set(Some(crate::state::PendingMicAction::DmCall {
                conversation_id,
                is_accept,
            }));
        return;
    }
    if store.active_dm_call.get_untracked() == Some(conversation_id) {
        return;
    }
    if let Some(vc_id) = store.active_voice_channel.get_untracked() {
        leave_voice_channel(store, vc_id);
    }
    store.incoming_call.set(None);
    store.active_dm_call.set(Some(conversation_id));
    store.pending_dm_call.set(None);
    store.dm_call_accepted.set(None);
    store
        .voice_status
        .set(if is_accept { "Bağlanıyor..." } else { "Çalıyor..." }.into());

    spawn_local(async move {
        match api::join_dm_call(conversation_id).await {
            Ok(res) => {
                if store.active_dm_call.get_untracked() != Some(conversation_id) {
                    return;
                }
                if is_accept || store.dm_call_accepted.get_untracked() == Some(conversation_id) {
                    store.dm_call_accepted.set(None);
                    connect_dm_livekit(store, res);
                } else {
                    store.pending_dm_call.set(Some(res));
                    spawn_local(async move {
                        gloo_timers::future::TimeoutFuture::new(30_000).await;
                        if store.active_dm_call.get_untracked() == Some(conversation_id)
                            && store.pending_dm_call.get_untracked().is_some()
                        {
                            store.show_toast(false, "Arama yanıtlanmadı.");
                            leave_dm_call(store, conversation_id);
                        }
                    });
                }
            }
            Err(_) => {
                store.active_dm_call.set(None);
                store.pending_dm_call.set(None);
                store.voice_status.set("Bağlı değil".into());
            }
        }
    });
}

pub fn connect_dm_livekit(store: AppStore, res: voices_shared::JoinVoiceResponse) {
    store.voice_status.set("Bağlanıyor...".into());
    let prefs: AudioPrefsState =
        serde_json::from_str(&voice_bridge::getAudioPrefs()).unwrap_or_default();
    let ptt_cb = Closure::<dyn FnMut(bool)>::new(move |muted: bool| {
        store.voice_muted.set(muted);
    });
    voice_bridge::setPttListener(prefs.ptt_enabled, &prefs.ptt_key, ptt_cb.as_ref().unchecked_ref());
    ptt_cb.forget();
    let conversation_id = res.channel_id;
    spawn_local(async move {
        let cb = Closure::<dyn FnMut(bool)>::new(move |_speaking: bool| {});
        let cb_fn = cb.as_ref().unchecked_ref::<js_sys::Function>().clone();
        cb.forget();

        let d_cb = Closure::<dyn FnMut(String, String)>::new(move |provider: String, reason: String| {
            if store.active_dm_call.get_untracked() == Some(conversation_id) {
                spawn_local(async move {
                    let _ = api::report_voice_provider_failure(
                        voices_shared::ReportVoiceProviderFailureRequest {
                            failed_provider: provider,
                            channel_id: None,
                            conversation_id: Some(conversation_id),
                            reason: Some(reason),
                        },
                    )
                    .await;
                    if store.active_dm_call.get_untracked() == Some(conversation_id) {
                        store.show_toast(false, "Ses sağlayıcısı otomatik değiştirildi, yeniden bağlanılıyor...");
                        if let Ok(next_res) = api::join_dm_call(conversation_id).await {
                            if store.active_dm_call.get_untracked() == Some(conversation_id) {
                                connect_dm_livekit(store, next_res);
                            }
                        }
                    }
                });
            }
        });
        voice_bridge::setDisconnectListener(d_cb.as_ref().unchecked_ref());
        d_cb.forget();

        let mut current = res;
        for attempt in 0..3 {
            if store.active_dm_call.get_untracked() != Some(conversation_id) {
                return;
            }
            match voice_bridge::join(
                &current.provider,
                &current.app_id,
                &current.user_id,
                &current.livekit_room,
                &current.livekit_url,
                &current.token,
                &current.stun_url,
                &current.turn_url,
                &current.turn_username,
                &current.turn_password,
                &cb_fn,
            )
            .await
            {
                Ok(_) => {
                    store.voice_status.set("Aramada".into());
                    return;
                }
                Err(e) => {
                    if attempt < 2 {
                        store.voice_status.set("Sağlayıcı değiştiriliyor...".into());
                        let _ = api::report_voice_provider_failure(
                            voices_shared::ReportVoiceProviderFailureRequest {
                                failed_provider: current.provider.clone(),
                                channel_id: None,
                                conversation_id: Some(conversation_id),
                                reason: Some(format!("{:?}", e)),
                            },
                        )
                        .await;
                        if let Ok(next_res) = api::join_dm_call(conversation_id).await {
                            current = next_res;
                            continue;
                        }
                    }
                    store.voice_status.set("Bağlantı Hatası".into());
                    store.show_toast(true, format!("Sesli arama bağlantısı kurulamadı: {:?}", e));
                    return;
                }
            }
        }
    });
}

pub fn migrate_active_voice(
    store: AppStore,
    channel_id: Option<Uuid>,
    conversation_id: Option<Uuid>,
) {
    if let Some(cid) = channel_id {
        if store.active_voice_channel.get_untracked() == Some(cid) {
            store.show_toast(false, "Ses sağlayıcısı otomatik değiştirildi, yeniden bağlanılıyor...");
            reconnect_voice_channel(store, cid);
        }
        return;
    }
    if let Some(conv_id) = conversation_id {
        if store.active_dm_call.get_untracked() == Some(conv_id) {
            store.show_toast(false, "Ses sağlayıcısı otomatik değiştirildi, yeniden bağlanılıyor...");
            spawn_local(async move {
                if let Ok(res) = api::join_dm_call(conv_id).await {
                    if store.active_dm_call.get_untracked() == Some(conv_id) {
                        connect_dm_livekit(store, res);
                    }
                }
            });
        }
    }
}

pub fn leave_dm_call(store: AppStore, conversation_id: Uuid) {
    store.active_dm_call.set(None);
    store.pending_dm_call.set(None);
    store.dm_call_accepted.set(None);
    store.voice_status.set("Bağlı değil".into());
    store.voice_muted.set(false);
    store.voice_deafened.set(false);
    cleanup_screen_share(store, None, Some(conversation_id));
    spawn_local(async move {
        let _ = futures_util::join!(voice_bridge::leave(), api::leave_dm_call(conversation_id));
    });
}

pub fn cleanup_screen_share(
    store: AppStore,
    channel_id: Option<Uuid>,
    conversation_id: Option<Uuid>,
) {
    let was_sharing = store.screen_sharing_active.get_untracked();
    let prev_watching = store.watching_screen_user.get_untracked();
    store.screen_sharing_active.set(false);
    store.active_screen_sharers.set(vec![]);
    store.watching_screen_user.set(None);
    store.screen_viewers.set(std::collections::HashMap::new());
    if let Some(target_user_id) = prev_watching {
        crate::ws::send_ws_event(voices_shared::WsEvent::ScreenShareUnwatch {
            channel_id,
            conversation_id,
            target_user_id,
        });
    }
    if was_sharing {
        crate::ws::send_ws_event(voices_shared::WsEvent::ScreenShareStop {
            channel_id,
            conversation_id,
        });
    }
    spawn_local(async move {
        let _ = voice_bridge::screenLeave().await;
    });
}

pub fn start_native_screen_share(
    store: AppStore,
    channel_id: Option<Uuid>,
    conversation_id: Option<Uuid>,
    source_id: String,
    mode: String,
    share_audio: bool,
) {
    let mode_for_ws = mode.clone();
    spawn_local(async move {
        let token_res = if let Some(cid) = channel_id {
            api::get_channel_screen_token(cid).await
        } else if let Some(dm_id) = conversation_id {
            api::get_dm_screen_token(dm_id).await
        } else {
            return;
        };

        let creds = match token_res {
            Ok(c) => c,
            Err(e) => {
                store.show_toast(true, e);
                return;
            }
        };

        let remote_cb = Closure::<dyn FnMut(String, bool)>::new(move |_uid: String, _added: bool| {
            store.screen_remote_ready.update(|v| *v = v.wrapping_add(1));
        });
        let remote_fn = remote_cb.as_ref().unchecked_ref::<js_sys::Function>().clone();
        remote_cb.forget();

        let stopped_cb = Closure::<dyn FnMut()>::new(move || {
            store.screen_sharing_active.set(false);
            crate::ws::send_ws_event(voices_shared::WsEvent::ScreenShareStop {
                channel_id,
                conversation_id,
            });
            store.show_toast(false, "Ekran paylaşımı sonlandırıldı");
        });
        let stopped_fn = stopped_cb.as_ref().unchecked_ref::<js_sys::Function>().clone();
        stopped_cb.forget();

        match voice_bridge::screenStartNativeShare(
            &creds.app_id,
            &creds.channel_name,
            &creds.user_id,
            &creds.token,
            &source_id,
            &mode,
            share_audio,
            &remote_fn,
            &stopped_fn,
        )
        .await
        {
            Ok(_) => {
                store.screen_share_mode.set(mode);
                store.screen_share_audio.set(share_audio);
                store.screen_sharing_active.set(true);
                crate::ws::send_ws_event(voices_shared::WsEvent::ScreenShareStart {
                    channel_id,
                    conversation_id,
                    mode: mode_for_ws,
                });
            }
            Err(e) => {
                store.screen_sharing_active.set(false);
                store.show_toast(true, format!("Ekran paylaşımı başlatılamadı: {:?}", e));
            }
        }
    });
}

pub fn start_screen_share(
    store: AppStore,
    channel_id: Option<Uuid>,
    conversation_id: Option<Uuid>,
    mode: String,
) {
    let mode_for_ws = mode.clone();
    spawn_local(async move {
        let token_res = if let Some(cid) = channel_id {
            api::get_channel_screen_token(cid).await
        } else if let Some(dm_id) = conversation_id {
            api::get_dm_screen_token(dm_id).await
        } else {
            return;
        };

        let creds = match token_res {
            Ok(c) => c,
            Err(e) => {
                store.show_toast(true, e);
                return;
            }
        };

        let remote_cb = Closure::<dyn FnMut(String, bool)>::new(move |_uid: String, _added: bool| {
            store.screen_remote_ready.update(|v| *v = v.wrapping_add(1));
        });
        let remote_fn = remote_cb.as_ref().unchecked_ref::<js_sys::Function>().clone();
        remote_cb.forget();

        let stopped_cb = Closure::<dyn FnMut()>::new(move || {
            store.screen_sharing_active.set(false);
            crate::ws::send_ws_event(voices_shared::WsEvent::ScreenShareStop {
                channel_id,
                conversation_id,
            });
            store.show_toast(false, "Ekran paylaşımı sonlandırıldı");
        });
        let stopped_fn = stopped_cb.as_ref().unchecked_ref::<js_sys::Function>().clone();
        stopped_cb.forget();

        match voice_bridge::screenStartShare(
            &creds.app_id,
            &creds.channel_name,
            &creds.user_id,
            &creds.token,
            &mode,
            &remote_fn,
            &stopped_fn,
        )
        .await
        {
            Ok(_) => {
                store.screen_share_mode.set(mode);
                store.screen_sharing_active.set(true);
                crate::ws::send_ws_event(voices_shared::WsEvent::ScreenShareStart {
                    channel_id,
                    conversation_id,
                    mode: mode_for_ws,
                });
            }
            Err(e) => {
                store.screen_sharing_active.set(false);
                store.show_toast(true, format!("Ekran paylaşımı başlatılamadı: {:?}", e));
            }
        }
    });
}

pub fn stop_screen_share(
    store: AppStore,
    channel_id: Option<Uuid>,
    conversation_id: Option<Uuid>,
) {
    store.screen_sharing_active.set(false);
    crate::ws::send_ws_event(voices_shared::WsEvent::ScreenShareStop {
        channel_id,
        conversation_id,
    });
    spawn_local(async move {
        let _ = voice_bridge::screenStopShare().await;
    });
}

pub fn stop_watching_screen_share(
    store: AppStore,
    channel_id: Option<Uuid>,
    conversation_id: Option<Uuid>,
) {
    if let Some(target_user_id) = store.watching_screen_user.get_untracked() {
        store.watching_screen_user.set(None);
        crate::ws::send_ws_event(voices_shared::WsEvent::ScreenShareUnwatch {
            channel_id,
            conversation_id,
            target_user_id,
        });
        voice_bridge::screenStopWatching();
    }
}

pub fn watch_screen_share(
    store: AppStore,
    channel_id: Option<Uuid>,
    conversation_id: Option<Uuid>,
    target_user_id: Uuid,
) {
    if let Some(prev_uid) = store.watching_screen_user.get_untracked() {
        if prev_uid != target_user_id {
            crate::ws::send_ws_event(voices_shared::WsEvent::ScreenShareUnwatch {
                channel_id,
                conversation_id,
                target_user_id: prev_uid,
            });
        }
    }
    store.watching_screen_user.set(Some(target_user_id));
    crate::ws::send_ws_event(voices_shared::WsEvent::ScreenShareWatch {
        channel_id,
        conversation_id,
        target_user_id,
    });
    spawn_local(async move {
        let token_res = if let Some(cid) = channel_id {
            api::get_channel_screen_token(cid).await
        } else if let Some(dm_id) = conversation_id {
            api::get_dm_screen_token(dm_id).await
        } else {
            return;
        };

        let creds = match token_res {
            Ok(c) => c,
            Err(e) => {
                store.show_toast(true, e);
                return;
            }
        };

        let remote_cb = Closure::<dyn FnMut(String, bool)>::new(move |_uid: String, _added: bool| {
            store.screen_remote_ready.update(|v| *v = v.wrapping_add(1));
        });
        let remote_fn = remote_cb.as_ref().unchecked_ref::<js_sys::Function>().clone();
        remote_cb.forget();

        let target_uid_str = target_user_id.to_string();
        if let Err(e) = voice_bridge::screenConnectViewer(
            &creds.app_id,
            &creds.channel_name,
            &creds.user_id,
            &creds.token,
            &target_uid_str,
            &remote_fn,
        )
        .await
        {
            store.show_toast(true, format!("Ekran yayınına bağlanılamadı: {:?}", e));
        } else {
            store.screen_remote_ready.update(|v| *v = v.wrapping_add(1));
        }
    });
}

thread_local! {
    static VOICE_JOIN_GEN: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

pub fn join_voice_channel(
    store: AppStore,
    channel_id: Uuid,
    error_signal: Option<RwSignal<Option<String>>>,
) {
    if !has_mic_consent() {
        store
            .mic_permission_modal
            .set(Some(crate::state::PendingMicAction::VoiceChannel(channel_id)));
        return;
    }
    if let Some(prev_id) = store.active_voice_channel.get_untracked() {
        if prev_id == channel_id {
            return;
        }
        leave_voice_channel(store, prev_id);
    }
    let my_gen = VOICE_JOIN_GEN.with(|g| {
        let next = g.get().wrapping_add(1);
        g.set(next);
        next
    });
    if let Some(err_sig) = error_signal {
        err_sig.set(None);
    }
    store.active_voice_channel.set(Some(channel_id));
    store.voice_status.set("Bağlanıyor...".into());
    store.right_sidebar_open.set(true);
    if let Some(me) = store.current_user.get_untracked() {
        let mut initial_parts = store
            .voice_channel_participants
            .get_untracked()
            .get(&channel_id)
            .cloned()
            .unwrap_or_default();
        if !initial_parts.iter().any(|x| x.user.id == me.id) {
            initial_parts.push(voices_shared::VoiceParticipantDto {
                user: me,
                is_muted: store.voice_muted.get_untracked(),
                is_deafened: store.voice_deafened.get_untracked(),
                is_speaking: false,
                joined_at: chrono::Utc::now(),
            });
        }
        store.voice_participants.set(initial_parts);
    }
    spawn_voice_channel_connect(store, channel_id, my_gen, error_signal);
}

pub fn reconnect_voice_channel(store: AppStore, channel_id: Uuid) {
    if store.active_voice_channel.get_untracked() != Some(channel_id) {
        return;
    }
    let my_gen = VOICE_JOIN_GEN.with(|g| {
        let next = g.get().wrapping_add(1);
        g.set(next);
        next
    });
    store.voice_status.set("Yeniden bağlanıyor...".into());
    if let Some(me) = store.current_user.get_untracked() {
        store.voice_participants.update(|list| {
            if let Some(p) = list.iter_mut().find(|x| x.user.id == me.id) {
                p.is_speaking = false;
            }
        });
        store.voice_channel_participants.update(|map| {
            if let Some(list) = map.get_mut(&channel_id) {
                if let Some(p) = list.iter_mut().find(|x| x.user.id == me.id) {
                    p.is_speaking = false;
                }
            }
        });
    }
    spawn_voice_channel_connect(store, channel_id, my_gen, None);
}

fn spawn_voice_channel_connect(
    store: AppStore,
    channel_id: Uuid,
    my_gen: u64,
    error_signal: Option<RwSignal<Option<String>>>,
) {
    spawn_local(async move {
        for attempt in 0..3 {
            match api::join_voice(channel_id).await {
                Ok(res) => {
                    if VOICE_JOIN_GEN.with(|g| g.get()) != my_gen
                        || store.active_voice_channel.get_untracked() != Some(channel_id)
                    {
                        let _ = futures_util::join!(voice_bridge::leave(), api::leave_voice(channel_id));
                        return;
                    }
                    if let Some(me) = store.current_user.get_untracked() {
                        if let Some(me_vp) = res.participants.iter().find(|p| p.user.id == me.id) {
                            api::calibrate_voice_clock(me_vp.joined_at);
                        }
                    }
                    store.voice_participants.set(res.participants);

                    let cb = Closure::<dyn FnMut(bool)>::new(move |speaking: bool| {
                        if VOICE_JOIN_GEN.with(|g| g.get()) != my_gen
                            || store.active_voice_channel.get_untracked() != Some(channel_id)
                            || !store.voice_status.get_untracked().starts_with("Bağlandı")
                        {
                            return;
                        }
                        if let Some(me) = store.current_user.get_untracked() {
                            store.voice_participants.update(|list| {
                                if let Some(p) = list.iter_mut().find(|x| x.user.id == me.id) {
                                    p.is_speaking = speaking;
                                }
                            });
                            store.voice_channel_participants.update(|map| {
                                if let Some(list) = map.get_mut(&channel_id) {
                                    if let Some(p) = list.iter_mut().find(|x| x.user.id == me.id) {
                                        p.is_speaking = speaking;
                                    }
                                }
                            });
                        }
                        crate::ws::send_ws_event(voices_shared::WsEvent::VoiceSpeakingUpdate {
                            channel_id,
                            is_speaking: speaking,
                        });
                    });
                    let cb_fn = cb.as_ref().unchecked_ref::<js_sys::Function>().clone();
                    cb.forget();

                    let q_cb = Closure::<dyn FnMut(String)>::new(move |label: String| {
                        if VOICE_JOIN_GEN.with(|g| g.get()) == my_gen
                            && store.active_voice_channel.get_untracked() == Some(channel_id)
                        {
                            store.voice_status.set(format!("Bağlandı · {label}"));
                        }
                    });
                    voice_bridge::setConnectionQualityListener(q_cb.as_ref().unchecked_ref());
                    q_cb.forget();

                    let d_cb = Closure::<dyn FnMut(String, String)>::new(move |provider: String, reason: String| {
                        if VOICE_JOIN_GEN.with(|g| g.get()) == my_gen
                            && store.active_voice_channel.get_untracked() == Some(channel_id)
                        {
                            spawn_local(async move {
                                let _ = api::report_voice_provider_failure(
                                    voices_shared::ReportVoiceProviderFailureRequest {
                                        failed_provider: provider,
                                        channel_id: Some(channel_id),
                                        conversation_id: None,
                                        reason: Some(reason),
                                    },
                                )
                                .await;
                                if VOICE_JOIN_GEN.with(|g| g.get()) == my_gen
                                    && store.active_voice_channel.get_untracked() == Some(channel_id)
                                {
                                    store.show_toast(false, "Ses sağlayıcısı otomatik değiştirildi, yeniden bağlanılıyor...");
                                    reconnect_voice_channel(store, channel_id);
                                }
                            });
                        }
                    });
                    voice_bridge::setDisconnectListener(d_cb.as_ref().unchecked_ref());
                    d_cb.forget();

                    let join_res = voice_bridge::join(
                        &res.provider,
                        &res.app_id,
                        &res.user_id,
                        &res.livekit_room,
                        &res.livekit_url,
                        &res.token,
                        &res.stun_url,
                        &res.turn_url,
                        &res.turn_username,
                        &res.turn_password,
                        &cb_fn,
                    )
                    .await;

                    if VOICE_JOIN_GEN.with(|g| g.get()) != my_gen
                        || store.active_voice_channel.get_untracked() != Some(channel_id)
                    {
                        let _ = voice_bridge::leave().await;
                        let _ = api::leave_voice(channel_id).await;
                        return;
                    }

                    match join_res {
                        Ok(_) => {
                            store.voice_status.set("Bağlandı".into());
                            spawn_local(async move {
                                if let Ok(sharers) = api::list_channel_screen_sharers(channel_id).await {
                                    if store.active_voice_channel.get_untracked() == Some(channel_id) {
                                        store.active_screen_sharers.set(sharers.clone());
                                        store.channel_screen_sharers.update(|map| {
                                            if sharers.is_empty() {
                                                map.remove(&channel_id);
                                            } else {
                                                map.insert(channel_id, sharers);
                                            }
                                        });
                                    }
                                }
                            });
                            if let Some(me) = store.current_user.get_untracked() {
                                if let Some(now_server_dt) = chrono::DateTime::from_timestamp_millis(
                                    js_sys::Date::now() as i64 - api::voice_clock_offset_ms(),
                                ) {
                                    store.voice_participants.update(|list| {
                                        if let Some(p) = list.iter_mut().find(|x| x.user.id == me.id) {
                                            p.joined_at = now_server_dt;
                                        }
                                    });
                                    store.voice_channel_participants.update(|map| {
                                        if let Some(list) = map.get_mut(&channel_id) {
                                            if let Some(p) = list.iter_mut().find(|x| x.user.id == me.id) {
                                                p.joined_at = now_server_dt;
                                            }
                                        }
                                    });
                                }
                            }
                            let prefs: AudioPrefsState =
                                serde_json::from_str(&voice_bridge::getAudioPrefs()).unwrap_or_default();
                            if prefs.ptt_enabled {
                                store.voice_muted.set(true);
                                if let Some(me) = store.current_user.get_untracked() {
                                    store.voice_participants.update(|list| {
                                        if let Some(p) = list.iter_mut().find(|x| x.user.id == me.id) {
                                            p.is_muted = true;
                                        }
                                    });
                                }
                                let _ = api::update_voice_state(
                                    channel_id,
                                    UpdateVoiceStateRequest {
                                        is_muted: Some(true),
                                        is_deafened: None,
                                        is_speaking: None,
                                    },
                                )
                                .await;
                            }
                            return;
                        }
                        Err(e) => {
                            if attempt < 2 {
                                store.voice_status.set("Sağlayıcı değiştiriliyor...".into());
                                let _ = api::report_voice_provider_failure(
                                    voices_shared::ReportVoiceProviderFailureRequest {
                                        failed_provider: res.provider.clone(),
                                        channel_id: Some(channel_id),
                                        conversation_id: None,
                                        reason: Some(format!("{:?}", e)),
                                    },
                                )
                                .await;
                                continue;
                            }
                            let msg = format!("Ses bağlantısı başarısız: {:?}", e);
                            store.voice_status.set("Hata".into());
                            if let Some(err_sig) = error_signal {
                                err_sig.set(Some(msg));
                            }
                            return;
                        }
                    }
                }
                Err(e) => {
                    store.voice_status.set("Bağlı değil".into());
                    if let Some(err_sig) = error_signal {
                        err_sig.set(Some(e));
                    }
                    return;
                }
            }
        }
    });
}

pub fn leave_voice_channel(store: AppStore, channel_id: Uuid) {
    VOICE_JOIN_GEN.with(|g| g.set(g.get().wrapping_add(1)));
    store.active_voice_channel.set(None);
    store.voice_participants.set(vec![]);
    if let Some(me) = store.current_user.get_untracked() {
        store.voice_channel_participants.update(|map| {
            if let Some(list) = map.get_mut(&channel_id) {
                list.retain(|x| x.user.id != me.id);
            }
        });
    }
    store.voice_status.set("Bağlı değil".into());
    store.voice_muted.set(false);
    store.voice_deafened.set(false);
    store.right_sidebar_open.set(false);
    cleanup_screen_share(store, Some(channel_id), None);
    spawn_local(async move {
        let _ = futures_util::join!(voice_bridge::leave(), api::leave_voice(channel_id));
    });
}

#[derive(Clone, Debug, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct AudioDeviceItem {
    device_id: String,
    label: String,
}

#[derive(Clone, Debug, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct AudioPrefsState {
    ptt_enabled: bool,
    ptt_key: String,
    noise_suppression: bool,
    input_device_id: String,
    #[serde(default)]
    output_device_id: String,
    #[serde(default = "default_audio_quality")]
    audio_quality: String,
    #[serde(default = "default_volume_pct")]
    mic_volume: i32,
    #[serde(default = "default_volume_pct")]
    master_volume: i32,
    #[serde(default = "default_noise_gate")]
    noise_gate_threshold: i32,
}

fn default_audio_quality() -> String {
    "high".into()
}

fn default_volume_pct() -> i32 {
    100
}

fn default_noise_gate() -> i32 {
    15
}

impl Default for AudioPrefsState {
    fn default() -> Self {
        Self {
            ptt_enabled: false,
            ptt_key: "Space".into(),
            noise_suppression: true,
            input_device_id: String::new(),
            output_device_id: String::new(),
            audio_quality: "high".into(),
            mic_volume: 100,
            master_volume: 100,
            noise_gate_threshold: 15,
        }
    }
}

#[component]
pub fn VoiceChannelView(store: AppStore, group_id: Uuid, channel_id: Uuid) -> impl IntoView {
    let error = RwSignal::new(Option::<String>::None);

    let initial_prefs: AudioPrefsState =
        serde_json::from_str(&voice_bridge::getAudioPrefs()).unwrap_or_default();
    let cb = Closure::<dyn FnMut(bool)>::new(move |muted: bool| {
        store.voice_muted.set(muted);
        if let Some(me) = store.current_user.get_untracked() {
            store.voice_participants.update(|list| {
                if let Some(p) = list.iter_mut().find(|x| x.user.id == me.id) {
                    p.is_muted = muted;
                }
            });
        }
        spawn_local(async move {
            let _ = api::update_voice_state(
                channel_id,
                UpdateVoiceStateRequest {
                    is_muted: Some(muted),
                    is_deafened: None,
                    is_speaking: None,
                },
            )
            .await;
        });
    });
    voice_bridge::setPttListener(
        initial_prefs.ptt_enabled,
        &initial_prefs.ptt_key,
        cb.as_ref().unchecked_ref(),
    );
    cb.forget();

    view! {
        <div class="center-header">
            <div style="display:flex; align-items:center; gap:10px;">
                <strong>"Ses Kanalı"</strong>
                <span style="font-size:12px; color:var(--text-secondary);">{move || store.voice_status.get()}</span>
            </div>
            <div style="display:flex; align-items:center; gap:6px;">
                <button
                    type="button"
                    class="icon-btn ghost"
                    title="Ses ve Bas-Konuş Ayarları"
                    aria-label="Ses ve Bas-Konuş Ayarları"
                    on:click=move |_| store.main_screen.set(MainScreen::VoiceSettings { group_id, channel_id })
                >
                    <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round">
                        <circle cx="12" cy="12" r="3"/>
                        <path d="M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 1 1-2.83 2.83l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 0 1-4 0v-.09A1.65 1.65 0 0 0 9 19.4a1.65 1.65 0 0 0-1.82.33l-.06.06a2 2 0 1 1-2.83-2.83l.06-.06a1.65 1.65 0 0 0 .33-1.82 1.65 1.65 0 0 0-1.51-1H3a2 2 0 0 1 0-4h.09A1.65 1.65 0 0 0 4.6 9a1.65 1.65 0 0 0-.33-1.82l-.06-.06a2 2 0 1 1 2.83-2.83l.06.06a1.65 1.65 0 0 0 1.82.33H9a1.65 1.65 0 0 0 1-1.51V3a2 2 0 0 1 4 0v.09a1.65 1.65 0 0 0 1 1.51 1.65 1.65 0 0 0 1.82-.33l.06-.06a2 2 0 1 1 2.83 2.83l-.06.06a1.65 1.65 0 0 0-.33 1.82V9a1.65 1.65 0 0 0 1.51 1H21a2 2 0 0 1 0 4h-.09a1.65 1.65 0 0 0-1.51 1z"/>
                    </svg>
                </button>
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
        </div>
        <div class="center-body">
            {move || error.get().map(|e| view! { <div class="error-banner">{e}</div> })}

            {move || {
                if store.voice_participants.get().is_empty() {
                    view! {
                        <div class="card" style="text-align:center; padding:32px 20px;">
                            <p style="color:var(--text-secondary);">"Bu ses kanalında henüz kimse yok."</p>
                        </div>
                    }.into_any()
                } else {
                    let is_compact = move || {
                        if store.screen_sharing_active.get() || store.watching_screen_user.get().is_some() {
                            "voice-participants-grid is-compact"
                        } else {
                            "voice-participants-grid"
                        }
                    };
                    view! {
                        <div class=is_compact>
                            <For
                                each=move || store.voice_participants.get()
                                key=|p| p.user.id
                                children=move |p| {
                                    let pid = p.user.id;
                                    let me_id = store.current_user.get_untracked().map(|u| u.id);
                                    let is_self = Some(pid) == me_id;
                                    let is_other = !is_self;
                                    let uid_str = pid.to_string();
                                    let initial_vol = (voice_bridge::getUserVolume(&uid_str) * 100.0).round() as i32;
                                    let vol_pct = RwSignal::new(initial_vol);
                                    let img_err = RwSignal::new(false);
                                    let live_state = Memo::new(move |_| {
                                        store
                                            .voice_participants
                                            .get()
                                            .into_iter()
                                            .find(|x| x.user.id == pid)
                                            .map(|x| (x.is_speaking, x.is_muted, x.is_deafened))
                                            .unwrap_or((false, false, false))
                                    });
                                    let sharer_info = Memo::new(move |_| {
                                        let sharers = store.active_screen_sharers.get();
                                        if let Some(s) = sharers.into_iter().find(|s| s.user.id == pid) {
                                            Some(s.mode)
                                        } else if is_self && store.screen_sharing_active.get() {
                                            Some(store.screen_share_mode.get())
                                        } else {
                                            None
                                        }
                                    });
                                    let initial = p.user.display_name.chars().next().unwrap_or('U').to_uppercase().to_string();
                                    let avatar = p.user.avatar_url.clone().map(|u| api::resolve_media_url(&u));
                                    let display_name = p.user.display_name.clone();
                                    let username = p.user.username.clone();
                                    view! {
                                        <div class=move || {
                                            let speaking = live_state.get().0;
                                            let sharing = sharer_info.get().is_some();
                                            match (speaking, sharing) {
                                                (true, true) => "voice-user-card is-speaking is-sharing",
                                                (true, false) => "voice-user-card is-speaking",
                                                (false, true) => "voice-user-card is-sharing",
                                                (false, false) => "voice-user-card",
                                            }
                                        }>
                                            {move || sharer_info.get().is_some().then(|| view! {
                                                <span class="voice-live-pill" title="Ekran Paylaşıyor">"CANLI"</span>
                                            })}

                                            <div class="voice-card-avatar-wrap">
                                                <div class="voice-card-avatar">
                                                    {move || match avatar.clone() {
                                                        Some(src) if !img_err.get() => view! {
                                                            <img src=src alt="Avatar" on:error=move |_| img_err.set(true) />
                                                        }.into_any(),
                                                        _ => view! { <span>{initial.clone()}</span> }.into_any(),
                                                    }}
                                                </div>
                                                <div class="voice-card-badges">
                                                    {move || {
                                                        let (_, muted, deafened) = live_state.get();
                                                        view! {
                                                            <>
                                                                <span
                                                                    class=if muted { "voice-card-badge-icon muted" } else { "voice-card-badge-icon open" }
                                                                    title=if muted { "Mikrofon Kapalı" } else { "Mikrofon Açık" }
                                                                >
                                                                    <svg width="12" height="12" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.7">
                                                                        <rect x="5.5" y="2" width="5" height="8" rx="2.5"/>
                                                                        <path d="M3 8a5 5 0 0 0 10 0"/>
                                                                        <path d="M8 13v2"/>
                                                                        {muted.then(|| view! { <line x1="2.5" y1="2.5" x2="13.5" y2="13.5" stroke="currentColor" stroke-width="1.9"/> })}
                                                                    </svg>
                                                                </span>
                                                                {deafened.then(|| view! {
                                                                    <span class="voice-card-badge-icon deafened" title="Sağırlaştırılmış">
                                                                        <svg width="12" height="12" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.7">
                                                                            <path d="M3 9V8a5 5 0 0 1 10 0v1"/>
                                                                            <rect x="2" y="9" width="2.5" height="4" rx="1"/>
                                                                            <rect x="11.5" y="9" width="2.5" height="4" rx="1"/>
                                                                            <line x1="2.5" y1="2.5" x2="13.5" y2="13.5" stroke="currentColor" stroke-width="1.9"/>
                                                                        </svg>
                                                                    </span>
                                                                })}
                                                            </>
                                                        }
                                                    }}
                                                </div>
                                            </div>

                                            <div class="voice-card-identity">
                                                <div class="voice-card-name" title=display_name.clone()>{display_name.clone()}</div>
                                                <div class="voice-card-username" title=format!("@{}", username)>{format!("@{}", username)}</div>
                                            </div>

                                            <div class="voice-card-status-row">
                                                {move || {
                                                    let (speaking, muted, _) = live_state.get();
                                                    let voice_status = store.voice_status.get();
                                                    if is_self && !voice_status.starts_with("Bağlandı") {
                                                        view! { <span style="color:var(--warning); font-weight:600;">{voice_status}</span> }.into_any()
                                                    } else if speaking {
                                                        view! { <span style="color:var(--success); font-weight:600;">"Konuşuyor"</span> }.into_any()
                                                    } else if muted {
                                                        view! { <span style="color:var(--text-muted);">"Susturuldu"</span> }.into_any()
                                                    } else {
                                                        view! { <span style="color:var(--success);">"Ses Bağlı"</span> }.into_any()
                                                    }
                                                }}
                                            </div>

                                            {move || sharer_info.get().map(|mode| {
                                                let mode_label = if mode == "game" { "Oyun / Pencere" } else { "Tam Masaüstü" };
                                                let watching = store.watching_screen_user.get() == Some(pid);
                                                if is_self {
                                                    view! {
                                                        <div style="width:100%; text-align:center; font-size:11px; color:var(--accent); background:var(--accent-soft); padding:5px 8px; border-radius:8px; font-weight:600;">
                                                            {format!("Paylaşıyorsun · {mode_label}")}
                                                        </div>
                                                    }.into_any()
                                                } else if watching {
                                                    view! {
                                                        <button
                                                            class="btn btn-surface btn-sm"
                                                            style="width:100%;"
                                                            on:click=move |_| stop_watching_screen_share(store, Some(channel_id), None)
                                                        >
                                                            "İzlemeyi Bırak"
                                                        </button>
                                                    }.into_any()
                                                } else {
                                                    view! {
                                                        <button
                                                            class="btn btn-primary btn-sm"
                                                            style="width:100%;"
                                                            on:click=move |_| watch_screen_share(store, Some(channel_id), None, pid)
                                                        >
                                                            "Yayını İzle"
                                                        </button>
                                                    }.into_any()
                                                }
                                            })}

                                            {is_other.then(|| {
                                                let uid_for_slider = uid_str.clone();
                                                view! {
                                                    <div class="voice-card-volume" title="Kullanıcı Ses Seviyesi">
                                                        <svg width="13" height="13" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5" style="color:var(--text-secondary); flex-shrink:0;">
                                                            <path d="M2 6h3l4-3v10L5 10H2z"/>
                                                            <path d="M11.5 5.5a3.5 3.5 0 0 1 0 5"/>
                                                        </svg>
                                                        <input
                                                            type="range"
                                                            min="0"
                                                            max="200"
                                                            step="5"
                                                            style="flex:1; min-width:0; accent-color:var(--accent); cursor:pointer;"
                                                            prop:value=move || vol_pct.get().to_string()
                                                            on:input=move |ev| {
                                                                let val = event_target_value(&ev).parse::<i32>().unwrap_or(100).clamp(0, 200);
                                                                vol_pct.set(val);
                                                                voice_bridge::setUserVolume(&uid_for_slider, val as f64 / 100.0);
                                                            }
                                                        />
                                                        <span style="min-width:32px; text-align:right; color:var(--text-secondary); font-variant-numeric:tabular-nums;">
                                                            {move || format!("{}%", vol_pct.get())}
                                                        </span>
                                                    </div>
                                                }
                                            })}
                                        </div>
                                    }
                                }
                            />
                        </div>
                    }.into_any()
                }
            }}

            {move || {
                let sharers = store.active_screen_sharers.get();
                let is_sharing = store.screen_sharing_active.get();
                let watching = store.watching_screen_user.get();
                let _tick = store.screen_remote_ready.get();
                let me_id = store.current_user.get_untracked().map(|u| u.id);

                if !is_sharing && watching.is_none() {
                    return view! { <></> }.into_any();
                }

                let active_sharer_id = watching.or(if is_sharing { me_id } else { None });
                let active_sharer = active_sharer_id.and_then(|sid| sharers.iter().find(|s| s.user.id == sid).cloned());
                let stream_title = if watching.is_some() {
                    active_sharer
                        .as_ref()
                        .map(|s| format!("{} · Ekran Paylaşımı", s.user.display_name))
                        .unwrap_or_else(|| "Ekran Paylaşımı".to_string())
                } else {
                    "Ekran Paylaşımın".to_string()
                };
                let stream_badge = if is_sharing && watching.is_none() {
                    if store.screen_share_audio.get() {
                        if store.screen_share_mode.get() == "game" {
                            "720p · 30 FPS · Uygulama Sesi"
                        } else {
                            "720p · 30 FPS · Yankısız Ses"
                        }
                    } else {
                        "720p · 30 FPS"
                    }
                } else {
                    match active_sharer.as_ref().map(|s| s.mode.as_str()) {
                        Some("game") => "Oyun / Pencere",
                        Some(_) => "Tam Masaüstü",
                        None => "720p · 30 FPS",
                    }
                };

                // Trigger video attach on next microtask after DOM renders
                if let Some(w_uid) = watching {
                    let uid_s = w_uid.to_string();
                    spawn_local(async move {
                        gloo_timers::future::TimeoutFuture::new(30).await;
                        let _ = voice_bridge::screenPlayRemoteVideo(&uid_s, "voices-screen-player");
                    });
                } else if is_sharing {
                    spawn_local(async move {
                        gloo_timers::future::TimeoutFuture::new(30).await;
                        let _ = voice_bridge::screenPlayLocalPreview("voices-screen-player");
                    });
                }

                view! {
                    <div class="card screen-share-card">
                        <div style="display:flex; align-items:center; justify-content:space-between; gap:10px; margin-bottom:10px;">
                            <div style="display:flex; align-items:center; gap:8px; min-width:0;">
                                <span class="status-dot status-online"></span>
                                <strong style="overflow:hidden; text-overflow:ellipsis; white-space:nowrap;">{stream_title}</strong>
                                <span style="font-size:11px; color:var(--text-secondary); background:var(--bg-elevated, rgba(255,255,255,0.06)); padding:2px 7px; border-radius:4px; flex-shrink:0;">
                                    {stream_badge}
                                </span>
                            </div>
                            {(watching.is_some() || is_sharing).then(|| {
                                let stream_vol = RwSignal::new(voice_bridge::screenGetStreamVolume().round() as i32);
                                let last_nonzero_vol = RwSignal::new(
                                    if stream_vol.get_untracked() > 0 { stream_vol.get_untracked() } else { 100 }
                                );
                                view! {
                                    <div style="display:flex; align-items:center; gap:8px;">
                                        {watching.is_some().then(|| view! {
                                            <div
                                                style="display:flex; align-items:center; gap:6px; background:var(--bg-elevated, rgba(255,255,255,0.05)); padding:3px 8px; border-radius:6px; border:1px solid var(--border);"
                                                title="Yayın Ses Seviyesi"
                                            >
                                                <button
                                                    type="button"
                                                    style="background:none; border:none; padding:0; display:inline-flex; color:var(--text-secondary); cursor:pointer;"
                                                    title=move || if stream_vol.get() == 0 { "Yayın Sesini Aç" } else { "Yayın Sesini Kapat" }
                                                    on:click=move |_| {
                                                        let cur = stream_vol.get_untracked();
                                                        let next = if cur > 0 {
                                                            last_nonzero_vol.set(cur);
                                                            0
                                                        } else {
                                                            last_nonzero_vol.get_untracked().max(25)
                                                        };
                                                        stream_vol.set(next);
                                                        voice_bridge::screenSetStreamVolume(next as f64);
                                                    }
                                                >
                                                    <svg width="14" height="14" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5">
                                                        <path d="M2 6h3l4-3v10L5 10H2z"/>
                                                        {move || if stream_vol.get() == 0 {
                                                            view! {
                                                                <line x1="11.5" y1="5.5" x2="14.5" y2="10.5"/>
                                                                <line x1="14.5" y1="5.5" x2="11.5" y2="10.5"/>
                                                            }.into_any()
                                                        } else {
                                                            view! { <path d="M11.5 5.5a3.5 3.5 0 0 1 0 5"/> }.into_any()
                                                        }}
                                                    </svg>
                                                </button>
                                                <input
                                                    type="range"
                                                    min="0"
                                                    max="100"
                                                    step="5"
                                                    prop:value=move || stream_vol.get().to_string()
                                                    style="width:76px; accent-color:var(--accent); cursor:pointer;"
                                                    on:input=move |ev| {
                                                        if let Ok(v) = event_target_value(&ev).parse::<i32>() {
                                                            let clamped = v.clamp(0, 100);
                                                            if clamped > 0 {
                                                                last_nonzero_vol.set(clamped);
                                                            }
                                                            stream_vol.set(clamped);
                                                            voice_bridge::screenSetStreamVolume(clamped as f64);
                                                        }
                                                    }
                                                />
                                                <span style="font-size:11px; color:var(--text-secondary); min-width:30px; text-align:right;">
                                                    {move || format!("{}%", stream_vol.get())}
                                                </span>
                                            </div>
                                        })}
                                        <button class="btn btn-surface btn-sm" on:click=move |_| voice_bridge::screenToggleFullscreen("voices-screen-player")>
                                            "Tam Ekran"
                                        </button>
                                        {watching.is_some().then(|| view! {
                                            <button class="btn btn-surface btn-sm" on:click=move |_| stop_watching_screen_share(store, Some(channel_id), None)>
                                                "İzlemeyi Durdur"
                                            </button>
                                        })}
                                    </div>
                                }
                            })}
                        </div>

                        {(watching.is_some() || is_sharing).then(|| view! {
                            <div
                                id="voices-screen-player"
                                class="screen-player-box"
                            ></div>
                        })}
                        {(watching.is_some() || is_sharing).then(|| {
                            let active_sharer_id = watching.or(if is_sharing { me_id } else { None });
                            let viewers = active_sharer_id
                                .and_then(|sid| store.screen_viewers.get().get(&sid).cloned())
                                .unwrap_or_default();
                            view! {
                                <div style="display:flex; align-items:center; flex-wrap:wrap; gap:6px; margin-top:10px; padding-top:8px; border-top:1px solid var(--border); font-size:12px;">
                                    <span style="color:var(--text-secondary); font-weight:600;">
                                        {format!("İzleyenler ({}):", viewers.len())}
                                    </span>
                                    {if viewers.is_empty() {
                                        view! {
                                            <span style="color:var(--text-muted);">"Henüz izleyen yok"</span>
                                        }.into_any()
                                    } else {
                                        viewers.into_iter().map(|v| {
                                            let init = v.display_name.chars().next().unwrap_or('U').to_uppercase().to_string();
                                            let av = v.avatar_url.map(|u| api::resolve_media_url(&u));
                                            view! {
                                                <span style="display:inline-flex; align-items:center; gap:5px; padding:2px 8px 2px 4px; border-radius:999px; background:var(--bg-elevated, rgba(255,255,255,0.06)); border:1px solid var(--border);">
                                                    <span class="avatar xs" style="width:18px; height:18px; font-size:10px;">
                                                        {match av {
                                                            Some(src) => view! { <img src=src alt="Avatar" /> }.into_any(),
                                                            None => view! { <span>{init}</span> }.into_any(),
                                                        }}
                                                    </span>
                                                    <span>{v.display_name}</span>
                                                </span>
                                            }
                                        }).collect_view().into_any()
                                    }}
                                </div>
                            }
                        })}
                    </div>
                }.into_any()
            }}
        </div>
    }
}

#[component]
pub fn VoiceSettingsView(store: AppStore, group_id: Uuid, channel_id: Uuid) -> impl IntoView {
    let error = RwSignal::new(Option::<String>::None);

    let initial_prefs: AudioPrefsState =
        serde_json::from_str(&voice_bridge::getAudioPrefs()).unwrap_or_default();
    let ptt_enabled = RwSignal::new(initial_prefs.ptt_enabled);
    let ptt_key = RwSignal::new(initial_prefs.ptt_key);
    let noise_suppression = RwSignal::new(initial_prefs.noise_suppression);
    let input_device_id = RwSignal::new(initial_prefs.input_device_id);
    let output_device_id = RwSignal::new(initial_prefs.output_device_id);
    let audio_quality = RwSignal::new(initial_prefs.audio_quality);
    let mic_volume = RwSignal::new(initial_prefs.mic_volume);
    let master_volume = RwSignal::new(initial_prefs.master_volume);
    let noise_gate_threshold = RwSignal::new(initial_prefs.noise_gate_threshold);
    let audio_inputs = RwSignal::new(Vec::<AudioDeviceItem>::new());
    let audio_outputs = RwSignal::new(Vec::<AudioDeviceItem>::new());
    let mic_testing = RwSignal::new(false);
    let mic_level = RwSignal::new(0_u32);

    on_cleanup(move || {
        voice_bridge::stopMicTest();
    });

    let save_all_prefs = move || {
        voice_bridge::setAudioPrefs(
            ptt_enabled.get_untracked(),
            &ptt_key.get_untracked(),
            noise_suppression.get_untracked(),
            &input_device_id.get_untracked(),
            &output_device_id.get_untracked(),
            &audio_quality.get_untracked(),
            mic_volume.get_untracked() as f64,
            master_volume.get_untracked() as f64,
            noise_gate_threshold.get_untracked() as f64,
        );
    };

    let refresh_devices = move || {
        spawn_local(async move {
            if let Ok(val) = voice_bridge::listAudioInputs().await {
                if let Some(json) = val.as_string() {
                    if let Ok(list) = serde_json::from_str::<Vec<AudioDeviceItem>>(&json) {
                        audio_inputs.set(list);
                    }
                }
            }
            if let Ok(val) = voice_bridge::listAudioOutputs().await {
                if let Some(json) = val.as_string() {
                    if let Ok(list) = serde_json::from_str::<Vec<AudioDeviceItem>>(&json) {
                        audio_outputs.set(list);
                    }
                }
            }
        });
    };
    refresh_devices();

    let register_ptt_callback = move |enabled: bool, key: String| {
        let cb = Closure::<dyn FnMut(bool)>::new(move |muted: bool| {
            store.voice_muted.set(muted);
            if let Some(me) = store.current_user.get_untracked() {
                store.voice_participants.update(|list| {
                    if let Some(p) = list.iter_mut().find(|x| x.user.id == me.id) {
                        p.is_muted = muted;
                    }
                });
            }
            spawn_local(async move {
                let _ = api::update_voice_state(
                    channel_id,
                    UpdateVoiceStateRequest {
                        is_muted: Some(muted),
                        is_deafened: None,
                        is_speaking: None,
                    },
                )
                .await;
            });
        });
        voice_bridge::setPttListener(enabled, &key, cb.as_ref().unchecked_ref());
        cb.forget();
    };

    view! {
        <div class="center-header">
            <div style="display:flex; align-items:center; gap:10px;">
                <button
                    type="button"
                    class="btn btn-surface btn-sm"
                    on:click=move |_| store.main_screen.set(MainScreen::VoiceChannel { group_id, channel_id })
                >
                    "← Geri Dön"
                </button>
                <strong>"Ses ve Bas-Konuş Ayarları"</strong>
            </div>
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
            {move || error.get().map(|e| view! { <div class="error-banner">{e}</div> })}

            {move || {
                if store.voice_participants.get().is_empty() {
                    view! {
                        <div class="card" style="text-align:center; padding:32px 20px;">
                            <p style="color:var(--text-secondary);">"Bu ses kanalında henüz kimse yok."</p>
                        </div>
                    }.into_any()
                } else {
                    let is_compact = move || {
                        if store.screen_sharing_active.get() || store.watching_screen_user.get().is_some() {
                            "voice-participants-grid is-compact"
                        } else {
                            "voice-participants-grid"
                        }
                    };
                    view! {
                        <div class=is_compact>
                            <For
                                each=move || store.voice_participants.get()
                                key=|p| p.user.id
                                children=move |p| {
                                    let pid = p.user.id;
                                    let me_id = store.current_user.get_untracked().map(|u| u.id);
                                    let is_self = Some(pid) == me_id;
                                    let is_other = !is_self;
                                    let uid_str = pid.to_string();
                                    let initial_vol = (voice_bridge::getUserVolume(&uid_str) * 100.0).round() as i32;
                                    let vol_pct = RwSignal::new(initial_vol);
                                    let img_err = RwSignal::new(false);
                                    let live_state = Memo::new(move |_| {
                                        store
                                            .voice_participants
                                            .get()
                                            .into_iter()
                                            .find(|x| x.user.id == pid)
                                            .map(|x| (x.is_speaking, x.is_muted, x.is_deafened))
                                            .unwrap_or((false, false, false))
                                    });
                                    let sharer_info = Memo::new(move |_| {
                                        let sharers = store.active_screen_sharers.get();
                                        if let Some(s) = sharers.into_iter().find(|s| s.user.id == pid) {
                                            Some(s.mode)
                                        } else if is_self && store.screen_sharing_active.get() {
                                            Some(store.screen_share_mode.get())
                                        } else {
                                            None
                                        }
                                    });
                                    let initial = p.user.display_name.chars().next().unwrap_or('U').to_uppercase().to_string();
                                    let avatar = p.user.avatar_url.clone().map(|u| api::resolve_media_url(&u));
                                    let display_name = p.user.display_name.clone();
                                    let username = p.user.username.clone();
                                    view! {
                                        <div class=move || {
                                            let speaking = live_state.get().0;
                                            let sharing = sharer_info.get().is_some();
                                            match (speaking, sharing) {
                                                (true, true) => "voice-user-card is-speaking is-sharing",
                                                (true, false) => "voice-user-card is-speaking",
                                                (false, true) => "voice-user-card is-sharing",
                                                (false, false) => "voice-user-card",
                                            }
                                        }>
                                            {move || sharer_info.get().is_some().then(|| view! {
                                                <span class="voice-live-pill" title="Ekran Paylaşıyor">"CANLI"</span>
                                            })}

                                            <div class="voice-card-avatar-wrap">
                                                <div class="voice-card-avatar">
                                                    {move || match avatar.clone() {
                                                        Some(src) if !img_err.get() => view! {
                                                            <img src=src alt="Avatar" on:error=move |_| img_err.set(true) />
                                                        }.into_any(),
                                                        _ => view! { <span>{initial.clone()}</span> }.into_any(),
                                                    }}
                                                </div>
                                                <div class="voice-card-badges">
                                                    {move || {
                                                        let (_, muted, deafened) = live_state.get();
                                                        view! {
                                                            <>
                                                                <span
                                                                    class=if muted { "voice-card-badge-icon muted" } else { "voice-card-badge-icon open" }
                                                                    title=if muted { "Mikrofon Kapalı" } else { "Mikrofon Açık" }
                                                                >
                                                                    <svg width="12" height="12" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.7">
                                                                        <rect x="5.5" y="2" width="5" height="8" rx="2.5"/>
                                                                        <path d="M3 8a5 5 0 0 0 10 0"/>
                                                                        <path d="M8 13v2"/>
                                                                        {muted.then(|| view! { <line x1="2.5" y1="2.5" x2="13.5" y2="13.5" stroke="currentColor" stroke-width="1.9"/> })}
                                                                    </svg>
                                                                </span>
                                                                {deafened.then(|| view! {
                                                                    <span class="voice-card-badge-icon deafened" title="Sağırlaştırılmış">
                                                                        <svg width="12" height="12" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.7">
                                                                            <path d="M3 9V8a5 5 0 0 1 10 0v1"/>
                                                                            <rect x="2" y="9" width="2.5" height="4" rx="1"/>
                                                                            <rect x="11.5" y="9" width="2.5" height="4" rx="1"/>
                                                                            <line x1="2.5" y1="2.5" x2="13.5" y2="13.5" stroke="currentColor" stroke-width="1.9"/>
                                                                        </svg>
                                                                    </span>
                                                                })}
                                                            </>
                                                        }
                                                    }}
                                                </div>
                                            </div>

                                            <div class="voice-card-identity">
                                                <div class="voice-card-name" title=display_name.clone()>{display_name.clone()}</div>
                                                <div class="voice-card-username" title=format!("@{}", username)>{format!("@{}", username)}</div>
                                            </div>

                                            <div class="voice-card-status-row">
                                                {move || {
                                                    let (speaking, muted, _) = live_state.get();
                                                    let voice_status = store.voice_status.get();
                                                    if is_self && !voice_status.starts_with("Bağlandı") {
                                                        view! { <span style="color:var(--warning); font-weight:600;">{voice_status}</span> }.into_any()
                                                    } else if speaking {
                                                        view! { <span style="color:var(--success); font-weight:600;">"Konuşuyor"</span> }.into_any()
                                                    } else if muted {
                                                        view! { <span style="color:var(--text-muted);">"Susturuldu"</span> }.into_any()
                                                    } else {
                                                        view! { <span style="color:var(--success);">"Ses Bağlı"</span> }.into_any()
                                                    }
                                                }}
                                            </div>

                                            {move || sharer_info.get().map(|mode| {
                                                let mode_label = if mode == "game" { "Oyun / Pencere" } else { "Tam Masaüstü" };
                                                let watching = store.watching_screen_user.get() == Some(pid);
                                                if is_self {
                                                    view! {
                                                        <div style="width:100%; text-align:center; font-size:11px; color:var(--accent); background:var(--accent-soft); padding:5px 8px; border-radius:8px; font-weight:600;">
                                                            {format!("Paylaşıyorsun · {mode_label}")}
                                                        </div>
                                                    }.into_any()
                                                } else if watching {
                                                    view! {
                                                        <button
                                                            class="btn btn-surface btn-sm"
                                                            style="width:100%;"
                                                            on:click=move |_| stop_watching_screen_share(store, Some(channel_id), None)
                                                        >
                                                            "İzlemeyi Bırak"
                                                        </button>
                                                    }.into_any()
                                                } else {
                                                    view! {
                                                        <button
                                                            class="btn btn-primary btn-sm"
                                                            style="width:100%;"
                                                            on:click=move |_| watch_screen_share(store, Some(channel_id), None, pid)
                                                        >
                                                            "Yayını İzle"
                                                        </button>
                                                    }.into_any()
                                                }
                                            })}

                                            {is_other.then(|| {
                                                let uid_for_slider = uid_str.clone();
                                                view! {
                                                    <div class="voice-card-volume" title="Kullanıcı Ses Seviyesi">
                                                        <svg width="13" height="13" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5" style="color:var(--text-secondary); flex-shrink:0;">
                                                            <path d="M2 6h3l4-3v10L5 10H2z"/>
                                                            <path d="M11.5 5.5a3.5 3.5 0 0 1 0 5"/>
                                                        </svg>
                                                        <input
                                                            type="range"
                                                            min="0"
                                                            max="200"
                                                            step="5"
                                                            style="flex:1; min-width:0; accent-color:var(--accent); cursor:pointer;"
                                                            prop:value=move || vol_pct.get().to_string()
                                                            on:input=move |ev| {
                                                                let val = event_target_value(&ev).parse::<i32>().unwrap_or(100).clamp(0, 200);
                                                                vol_pct.set(val);
                                                                voice_bridge::setUserVolume(&uid_for_slider, val as f64 / 100.0);
                                                            }
                                                        />
                                                        <span style="min-width:32px; text-align:right; color:var(--text-secondary); font-variant-numeric:tabular-nums;">
                                                            {move || format!("{}%", vol_pct.get())}
                                                        </span>
                                                    </div>
                                                }
                                            })}
                                        </div>
                                    }
                                }
                            />
                        </div>
                    }.into_any()
                }
            }}

            <div class="card">
                <div style="display:flex; align-items:center; justify-content:space-between; margin-bottom:10px;">
                    <strong>"Ses ve Bas-Konuş Ayarları"</strong>
                    <button class="btn btn-surface btn-sm" on:click=move |_| refresh_devices()>
                        "Cihazları Yenile"
                    </button>
                </div>
                <div style="display:grid; grid-template-columns: repeat(auto-fit, minmax(200px, 1fr)); gap:12px; align-items:end;">
                    <div>
                        <label style="display:block; font-size:12px; color:var(--text-secondary); margin-bottom:4px;">
                            "Konuşma Modu"
                        </label>
                        <button
                            class=move || if ptt_enabled.get() { "btn btn-primary btn-sm" } else { "btn btn-surface btn-sm" }
                            style="width:100%;"
                            on:click=move |_| {
                                let next = !ptt_enabled.get();
                                ptt_enabled.set(next);
                                let key = ptt_key.get_untracked();
                                save_all_prefs();
                                register_ptt_callback(next, key);
                                if store.active_voice_channel.get_untracked() == Some(channel_id) {
                                    store.voice_muted.set(next);
                                    spawn_local(async move {
                                        let _ = voice_bridge::setMuted(next).await;
                                        let _ = api::update_voice_state(
                                            channel_id,
                                            UpdateVoiceStateRequest {
                                                is_muted: Some(next),
                                                is_deafened: None,
                                                is_speaking: None,
                                            },
                                        )
                                        .await;
                                    });
                                }
                            }
                        >
                            {move || if ptt_enabled.get() { "Bas-Konuş (Aktif)" } else { "Sesle Aktivasyon (Açık)" }}
                        </button>
                    </div>

                    <div>
                        <label style="display:block; font-size:12px; color:var(--text-secondary); margin-bottom:4px;">
                            "Bas-Konuş Tuşu"
                        </label>
                        <select
                            class="input"
                            style="width:100%; padding:6px 8px;"
                            prop:value=move || ptt_key.get()
                            on:change=move |ev| {
                                let val = event_target_value(&ev);
                                ptt_key.set(val.clone());
                                save_all_prefs();
                                register_ptt_callback(ptt_enabled.get_untracked(), val);
                            }
                        >
                            <option value="Space">"Space (Boşluk)"</option>
                            <option value="KeyV">"V Tuşu"</option>
                            <option value="KeyT">"T Tuşu"</option>
                            <option value="CapsLock">"CapsLock"</option>
                            <option value="ShiftLeft">"Sol Shift"</option>
                            <option value="ControlLeft">"Sol Ctrl"</option>
                        </select>
                    </div>

                    <div>
                        <label style="display:block; font-size:12px; color:var(--text-secondary); margin-bottom:4px;">
                            "Mikrofon Cihazı"
                        </label>
                        <select
                            class="input"
                            style="width:100%; padding:6px 8px;"
                            prop:value=move || input_device_id.get()
                            on:change=move |ev| {
                                let val = event_target_value(&ev);
                                input_device_id.set(val.clone());
                                save_all_prefs();
                                spawn_local(async move {
                                    let _ = voice_bridge::setInputDevice(&val).await;
                                });
                            }
                        >
                            <option value="">"Varsayılan Mikrofon"</option>
                            {move || audio_inputs.get().into_iter().map(|d| {
                                let id = d.device_id.clone();
                                view! {
                                    <option value=id>{d.label}</option>
                                }
                            }).collect_view()}
                        </select>
                    </div>

                    <div>
                        <label style="display:block; font-size:12px; color:var(--text-secondary); margin-bottom:4px;">
                            "Hoparlör / Kulaklık"
                        </label>
                        <select
                            class="input"
                            style="width:100%; padding:6px 8px;"
                            prop:value=move || output_device_id.get()
                            on:change=move |ev| {
                                let val = event_target_value(&ev);
                                output_device_id.set(val.clone());
                                save_all_prefs();
                                spawn_local(async move {
                                    let _ = voice_bridge::setOutputDevice(&val).await;
                                });
                            }
                        >
                            <option value="">"Varsayılan Çıkış"</option>
                            {move || audio_outputs.get().into_iter().map(|d| {
                                let id = d.device_id.clone();
                                view! {
                                    <option value=id>{d.label}</option>
                                }
                            }).collect_view()}
                        </select>
                    </div>

                    <div>
                        <label style="display:block; font-size:12px; color:var(--text-secondary); margin-bottom:4px;">
                            "Ses Kalitesi"
                        </label>
                        <select
                            class="input"
                            style="width:100%; padding:6px 8px;"
                            prop:value=move || audio_quality.get()
                            on:change=move |ev| {
                                let val = event_target_value(&ev);
                                audio_quality.set(val);
                                save_all_prefs();
                            }
                        >
                            <option value="high">"Yüksek (64 kbps + RED)"</option>
                            <option value="speech">"Standart (32 kbps + RED)"</option>
                        </select>
                    </div>

                    <div>
                        <label style="display:flex; align-items:center; gap:8px; cursor:pointer; font-size:13px; padding:6px 0;">
                            <input
                                type="checkbox"
                                prop:checked=move || noise_suppression.get()
                                on:change=move |ev| {
                                    let checked = event_target_checked(&ev);
                                    noise_suppression.set(checked);
                                    save_all_prefs();
                                }
                            />
                            "Gürültü Engelleme"
                        </label>
                    </div>
                </div>

                <div style="margin-top:12px; display:grid; grid-template-columns: repeat(auto-fit, minmax(200px, 1fr)); gap:12px;">
                    <div>
                        <div style="display:flex; justify-content:space-between; font-size:12px; color:var(--text-secondary); margin-bottom:4px;">
                            <span>"Mikrofon Sesi"</span>
                            <span>{move || format!("{}%", mic_volume.get())}</span>
                        </div>
                        <input
                            type="range"
                            min="0"
                            max="200"
                            style="width:100%;"
                            prop:value=move || mic_volume.get().to_string()
                            on:input=move |ev| {
                                if let Ok(v) = event_target_value(&ev).parse::<i32>() {
                                    mic_volume.set(v);
                                    voice_bridge::setMicVolume(v as f64);
                                }
                            }
                        />
                    </div>

                    <div>
                        <div style="display:flex; justify-content:space-between; font-size:12px; color:var(--text-secondary); margin-bottom:4px;">
                            <span>"Kulaklık / Çıkış Sesi"</span>
                            <span>{move || format!("{}%", master_volume.get())}</span>
                        </div>
                        <input
                            type="range"
                            min="0"
                            max="200"
                            style="width:100%;"
                            prop:value=move || master_volume.get().to_string()
                            on:input=move |ev| {
                                if let Ok(v) = event_target_value(&ev).parse::<i32>() {
                                    master_volume.set(v);
                                    voice_bridge::setMasterVolume(v as f64);
                                }
                            }
                        />
                    </div>

                    <div>
                        <div style="display:flex; justify-content:space-between; font-size:12px; color:var(--text-secondary); margin-bottom:4px;">
                            <span>"Gürültü Kapısı (Klavye / Uğultu)"</span>
                            <span>{move || if noise_gate_threshold.get() == 0 { "Kapalı".into() } else { format!("{}%", noise_gate_threshold.get()) }}</span>
                        </div>
                        <input
                            type="range"
                            min="0"
                            max="75"
                            style="width:100%;"
                            prop:value=move || noise_gate_threshold.get().to_string()
                            on:input=move |ev| {
                                if let Ok(v) = event_target_value(&ev).parse::<i32>() {
                                    noise_gate_threshold.set(v);
                                    voice_bridge::setNoiseGate(v as f64);
                                }
                            }
                        />
                    </div>
                </div>

                <div style="margin-top:12px; padding-top:10px; border-top:1px solid var(--border); display:flex; align-items:center; gap:12px;">
                    <button
                        class=move || if mic_testing.get() { "btn btn-danger btn-sm" } else { "btn btn-surface btn-sm" }
                        on:click=move |_| {
                            if mic_testing.get() {
                                voice_bridge::stopMicTest();
                                mic_testing.set(false);
                                mic_level.set(0);
                            } else {
                                let cb = Closure::<dyn FnMut(u32)>::new(move |pct: u32| {
                                    mic_level.set(pct);
                                });
                                let cb_fn = cb.as_ref().unchecked_ref::<js_sys::Function>().clone();
                                cb.forget();
                                mic_testing.set(true);
                                spawn_local(async move {
                                    if voice_bridge::startMicTest(&cb_fn).await.is_err() {
                                        mic_testing.set(false);
                                        mic_level.set(0);
                                        error.set(Some("Mikrofon testi başlatılamadı (mikrofon izni gerekebilir).".into()));
                                    }
                                });
                            }
                        }
                    >
                        {move || if mic_testing.get() { "Testi Durdur" } else { "Mikrofonu Test Et" }}
                    </button>
                    <div style="flex:1; height:8px; background:var(--bg-surface); border-radius:999px; overflow:hidden; border:1px solid var(--border);">
                        <div
                            style=move || format!(
                                "height:100%; width:{}%; background:var(--success); transition:width 0.06s linear;",
                                mic_level.get()
                            )
                        ></div>
                    </div>
                    <span style="font-size:11px; color:var(--text-secondary); min-width:34px; text-align:right;">
                        {move || format!("{}%", mic_level.get())}
                    </span>
                </div>

                {move || ptt_enabled.get().then(|| view! {
                    <div style="margin-top:8px; font-size:12px; color:var(--text-secondary);">
                        {format!("Bas-Konuş aktif: konuşmak için [{}] tuşuna basılı tutun.", ptt_key.get())}
                    </div>
                })}
            </div>
        </div>
    }
}
