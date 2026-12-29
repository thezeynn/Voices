use leptos::prelude::*;
use leptos::task::spawn_local;
use voices_shared::{
    ChangePasswordRequest, PresenceStatus, UpdatePresenceRequest, UpdateProfileRequest,
};
use wasm_bindgen::JsCast;
use web_sys::HtmlInputElement;

use crate::api;
use crate::state::{apply_theme, AppStore, MainScreen};

fn sync_user_everywhere(store: AppStore, u: voices_shared::UserSummary) {
    let uid = u.id;
    store.current_user.set(Some(u.clone()));
    store.active_group.update(|ag| {
        if let Some(detail) = ag {
            for m in &mut detail.members {
                if m.user.id == uid {
                    m.user = u.clone();
                }
            }
        }
    });
    store.group_cache.update(|cache| {
        for detail in cache.values_mut() {
            for m in &mut detail.members {
                if m.user.id == uid {
                    m.user = u.clone();
                }
            }
        }
    });
    store.voice_participants.update(|parts| {
        for p in parts {
            if p.user.id == uid {
                p.user = u.clone();
            }
        }
    });
    store.messages.update(|msgs| {
        for m in msgs {
            if m.sender.id == uid {
                m.sender = u.clone();
            }
        }
    });
    store.message_cache.update(|cache| {
        for msgs in cache.values_mut() {
            for m in msgs {
                if m.sender.id == uid {
                    m.sender = u.clone();
                }
            }
        }
    });
}

#[component]
pub fn ProfileView(store: AppStore) -> impl IntoView {
    let display_name = RwSignal::new(String::new());
    let bio = RwSignal::new(String::new());
    let cur_pw = RwSignal::new(String::new());
    let new_pw = RwSignal::new(String::new());
    let new_pw_confirm = RwSignal::new(String::new());
    let status = RwSignal::new(Option::<String>::None);
    let error = RwSignal::new(Option::<String>::None);
    let uploading = RwSignal::new(false);
    let avatar_input_ref = NodeRef::<leptos::html::Input>::new();

    Effect::new(move |_| {
        if let Some(u) = store.current_user.get() {
            display_name.set(u.display_name);
            bio.set(u.bio);
        }
    });

    let on_avatar = move |ev: leptos::ev::Event| {
        let Some(target) = ev.target() else { return };
        let Ok(input) = target.dyn_into::<HtmlInputElement>() else { return };
        if let Some(file) = input.files().and_then(|f| f.get(0)) {
            input.set_value("");
            uploading.set(true);
            error.set(None);
            status.set(None);
            spawn_local(async move {
                match api::upload_avatar(file).await {
                    Ok(user) => {
                        sync_user_everywhere(store, user);
                        status.set(Some("Profil resmi güncellendi".into()));
                    }
                    Err(e) => error.set(Some(e)),
                }
                uploading.set(false);
            });
        }
    };

    view! {
        <div class="center-header"><strong>"Kullanıcı Profili"</strong></div>
        <div class="center-body">
            {move || status.get().map(|s| view! { <div class="success-banner">{s}</div> })}
            {move || error.get().map(|e| view! { <div class="error-banner">{e}</div> })}

            <div class="card">
                <h3 style="margin-bottom:14px;">"Profil Bilgileri"</h3>
                <div class="form-field" style="display:flex; align-items:center; gap:16px;">
                    {move || {
                        let u = store.current_user.get();
                        let initial = u.as_ref().and_then(|x| x.display_name.chars().next()).unwrap_or('U').to_uppercase().to_string();
                        let avatar = u.and_then(|x| x.avatar_url).map(|url| api::resolve_media_url(&url));
                        view! {
                            <div class="avatar lg">
                                {match avatar {
                                    Some(src) => view! { <img src=src alt="Profil Resmi" /> }.into_any(),
                                    None => view! { <span>{initial}</span> }.into_any(),
                                }}
                            </div>
                        }
                    }}
                    <div>
                        <input node_ref=avatar_input_ref type="file" accept="image/png,image/jpeg,image/webp,image/gif" style="display:none;" on:change=on_avatar />
                        <button
                            type="button"
                            class="btn btn-surface btn-sm"
                            disabled=move || uploading.get()
                            on:click=move |_| {
                                if let Some(el) = avatar_input_ref.get() {
                                    el.click();
                                }
                            }
                        >
                            {move || if uploading.get() { "Yükleniyor..." } else { "Profil Resmi Seç" }}
                        </button>
                        <div style="font-size:12px; color:var(--text-muted); margin-top:6px;">"PNG, JPG, WEBP veya GIF (maks. 5 MB)"</div>
                    </div>
                </div>
                <div class="form-field">
                    <label class="form-label">"Görünen Ad (maks. 24 karakter)"</label>
                    <input class="input" maxlength="24" prop:value=move || display_name.get()
                        on:input=move |ev| {
                            let val: String = event_target_value(&ev).chars().take(24).collect();
                            display_name.set(val);
                        } />
                </div>
                <div class="form-field">
                    <label class="form-label">"Hakkında"</label>
                    <textarea class="textarea" rows="3" prop:value=move || bio.get()
                        on:input=move |ev| bio.set(event_target_value(&ev))></textarea>
                </div>
                <button class="btn btn-primary btn-sm" on:click=move |_| {
                    status.set(None);
                    error.set(None);
                    let dn = display_name.get();
                    if dn.trim().is_empty() {
                        let msg = "Görünen ad boş bırakılamaz.";
                        error.set(Some(msg.into()));
                        store.show_toast(true, msg);
                        return;
                    }
                    let req = UpdateProfileRequest {
                        display_name: Some(dn),
                        bio: Some(bio.get()),
                    };
                    spawn_local(async move {
                        match api::update_profile(req).await {
                            Ok(u) => {
                                sync_user_everywhere(store, u);
                                status.set(Some("Profil kaydedildi".into()));
                                store.show_toast(false, "Profil kaydedildi");
                            }
                            Err(e) => {
                                error.set(Some(e.clone()));
                                store.show_toast(true, e);
                            }
                        }
                    });
                }>"Profili Kaydet"</button>
            </div>

            <div class="card">
                <h3 style="margin-bottom:10px;">"Şifre Değiştir"</h3>
                <div class="form-field">
                    <label class="form-label">"Mevcut Şifre"</label>
                    <input class="input" type="password" prop:value=move || cur_pw.get()
                        on:input=move |ev| cur_pw.set(event_target_value(&ev)) />
                </div>
                <div class="form-field">
                    <label class="form-label">"Yeni Şifre"</label>
                    <input class="input" type="password" prop:value=move || new_pw.get()
                        on:input=move |ev| new_pw.set(event_target_value(&ev)) />
                </div>
                <div class="form-field">
                    <label class="form-label">"Yeni Şifre Tekrar"</label>
                    <input class="input" type="password" prop:value=move || new_pw_confirm.get()
                        on:input=move |ev| new_pw_confirm.set(event_target_value(&ev)) />
                </div>
                <button class="btn btn-surface btn-sm" on:click=move |_| {
                    let req = ChangePasswordRequest {
                        current_password: cur_pw.get(),
                        new_password: new_pw.get(),
                        new_password_confirm: new_pw_confirm.get(),
                    };
                    spawn_local(async move {
                        match api::change_password(req).await {
                            Ok(_) => {
                                status.set(Some("Şifre değiştirildi".into()));
                                store.show_toast(false, "Şifre değiştirildi");
                            }
                            Err(e) => {
                                error.set(Some(e.clone()));
                                store.show_toast(true, e);
                            }
                        }
                    });
                }>"Şifreyi Güncelle"</button>
            </div>
        </div>
    }
}

#[component]
pub fn SettingsView(store: AppStore) -> impl IntoView {
    let status = RwSignal::new(Option::<String>::None);
    let custom_status = RwSignal::new(
        store
            .current_user
            .get_untracked()
            .map(|u| u.custom_status)
            .unwrap_or_default(),
    );
    let save_gen = RwSignal::new(0u64);
    let presence_gen = RwSignal::new(0u64);
    let has_settings = Memo::new(move |_| store.settings.get().is_some());

    let apply_setting = move |mutate: Box<dyn FnOnce(&mut voices_shared::UserSettingsDto)>| {
        let mut updated_opt = None;
        store.settings.update(|opt| {
            if let Some(s) = opt {
                mutate(s);
                apply_theme(&s.theme);
                updated_opt = Some(s.clone());
            }
        });
        let Some(next) = updated_opt else { return };
        let my_gen = save_gen.try_get_untracked().unwrap_or(0).wrapping_add(1);
        let _ = save_gen.try_set(my_gen);
        let _ = status.try_set(Some("Ayarlar kaydedildi".into()));
        store.show_toast(false, "Ayarlar kaydedildi");
        spawn_local(async move {
            match api::update_settings(next).await {
                Ok(server_settings) => {
                    if save_gen.try_get_untracked() == Some(my_gen) {
                        apply_theme(&server_settings.theme);
                    }
                }
                Err(e) => {
                    if save_gen.try_get_untracked() == Some(my_gen) {
                        let _ = status.try_set(Some(e.clone()));
                        store.show_toast(true, e);
                    }
                }
            }
        });
    };

    view! {
        <div class="center-header">
            <strong>"Ayarlar"</strong>
            <div style="display:flex; gap:6px;">
                <button type="button" class="btn btn-surface btn-sm" on:click=move |_| store.main_screen.set(MainScreen::SettingsApp)>"Görünüm"</button>
                <button type="button" class="btn btn-surface btn-sm" on:click=move |_| store.main_screen.set(MainScreen::SettingsNotifications)>"Bildirimler"</button>
                <button type="button" class="btn btn-surface btn-sm" on:click=move |_| store.main_screen.set(MainScreen::SettingsPrivacy)>"Gizlilik"</button>
            </div>
        </div>
        <div class="center-body">
            {move || status.get().map(|s| view! { <div class="success-banner">{s}</div> })}

            {move || has_settings.get().then(|| match store.main_screen.get_untracked() {
                MainScreen::SettingsNotifications => view! {
                    <div class="card">
                        <h3 style="margin-bottom:12px;">"Bildirim Tercihleri"</h3>
                        <label class="list-row">
                            <span>"Direkt Mesajlar"</span>
                            <input type="checkbox"
                                prop:checked=move || store.settings.get().map(|s| s.notify_direct_messages).unwrap_or(false)
                                on:change=move |ev| {
                                    let checked = event_target_checked(&ev);
                                    apply_setting(Box::new(move |s| s.notify_direct_messages = checked));
                                } />
                        </label>
                        <label class="list-row">
                            <span>"Grup Mesajları"</span>
                            <input type="checkbox"
                                prop:checked=move || store.settings.get().map(|s| s.notify_group_messages).unwrap_or(false)
                                on:change=move |ev| {
                                    let checked = event_target_checked(&ev);
                                    apply_setting(Box::new(move |s| s.notify_group_messages = checked));
                                } />
                        </label>
                        <label class="list-row">
                            <span>"Arkadaşlık İstekleri"</span>
                            <input type="checkbox"
                                prop:checked=move || store.settings.get().map(|s| s.notify_friend_requests).unwrap_or(false)
                                on:change=move |ev| {
                                    let checked = event_target_checked(&ev);
                                    apply_setting(Box::new(move |s| s.notify_friend_requests = checked));
                                } />
                        </label>
                        <label class="list-row">
                            <span>"Bahsetmeler (@etiket)"</span>
                            <input type="checkbox"
                                prop:checked=move || store.settings.get().map(|s| s.notify_mentions).unwrap_or(false)
                                on:change=move |ev| {
                                    let checked = event_target_checked(&ev);
                                    apply_setting(Box::new(move |s| s.notify_mentions = checked));
                                } />
                        </label>
                    </div>
                }.into_any(),
                MainScreen::SettingsPrivacy => view! {
                    <div class="card">
                        <h3 style="margin-bottom:12px;">"Gizlilik ve Güvenlik"</h3>
                        <label class="list-row">
                            <span>"Çevrimiçi Durumunu Göster"</span>
                            <input type="checkbox"
                                prop:checked=move || store.settings.get().map(|s| s.show_online_status).unwrap_or(false)
                                on:change=move |ev| {
                                    let checked = event_target_checked(&ev);
                                    apply_setting(Box::new(move |s| s.show_online_status = checked));
                                } />
                        </label>
                        <label class="list-row">
                            <span>"Arkadaş Olmayanlardan DM'e İzin Ver"</span>
                            <input type="checkbox"
                                prop:checked=move || store.settings.get().map(|s| s.allow_dm_from_non_friends).unwrap_or(false)
                                on:change=move |ev| {
                                    let checked = event_target_checked(&ev);
                                    apply_setting(Box::new(move |s| s.allow_dm_from_non_friends = checked));
                                } />
                        </label>
                    </div>
                }.into_any(),
                _ => view! {
                    <div class="card">
                        <h3 style="margin-bottom:12px;">"Uygulama ve Durum"</h3>
                        <div class="form-field">
                            <label class="form-label">"Tema"</label>
                            <div style="display:flex; gap:8px;">
                                <button
                                    type="button"
                                    class=move || if store.settings.get().map(|s| s.theme == "dark").unwrap_or(true) { "btn btn-primary btn-sm" } else { "btn btn-surface btn-sm" }
                                    on:click=move |_| {
                                        apply_setting(Box::new(|s| s.theme = "dark".into()));
                                    }
                                >"Karanlık Mod"</button>
                                <button
                                    type="button"
                                    class=move || if store.settings.get().map(|s| s.theme == "light").unwrap_or(false) { "btn btn-primary btn-sm" } else { "btn btn-surface btn-sm" }
                                    on:click=move |_| {
                                        apply_setting(Box::new(|s| s.theme = "light".into()));
                                    }
                                >"Aydınlık Mod"</button>
                            </div>
                        </div>
                        <div class="form-field">
                            <label class="form-label">"Çevrimiçi Durumu"</label>
                            <div style="display:flex; gap:6px; flex-wrap:wrap;">
                                {[(PresenceStatus::Online, "Çevrimiçi"), (PresenceStatus::Idle, "Boşta"), (PresenceStatus::Dnd, "Rahatsız Etmeyin"), (PresenceStatus::Invisible, "Görünmez")].into_iter().map(|(st, label)| {
                                    let is_cur = move || store.current_user.get().map(|u| u.status == st).unwrap_or(false);
                                    view! {
                                        <button
                                            type="button"
                                            class=move || if is_cur() { "btn btn-primary btn-sm" } else { "btn btn-surface btn-sm" }
                                            on:click=move |_| {
                                                let cs = custom_status.try_get_untracked().unwrap_or_default();
                                                let my_gen = presence_gen.try_get_untracked().unwrap_or(0).wrapping_add(1);
                                                let _ = presence_gen.try_set(my_gen);
                                                store.current_user.update(|u| {
                                                    if let Some(user) = u {
                                                        user.status = st;
                                                        user.custom_status = cs.clone();
                                                    }
                                                });
                                                let _ = status.try_set(Some(format!("Durum güncellendi: {label}")));
                                                store.show_toast(false, format!("Durum güncellendi: {label}"));
                                                spawn_local(async move {
                                                    if let Err(e) = api::update_presence(UpdatePresenceRequest {
                                                        status: st,
                                                        custom_status: Some(cs),
                                                    }).await {
                                                        if presence_gen.try_get_untracked() == Some(my_gen) {
                                                            store.show_toast(true, e);
                                                        }
                                                    }
                                                });
                                            }
                                        >{label}</button>
                                    }
                                }).collect_view()}
                            </div>
                        </div>
                        <div class="form-field">
                            <label class="form-label">"Özel Durum Mesajı"</label>
                            <input class="input" placeholder="Aklından ne geçiyor?" prop:value=move || custom_status.get()
                                on:input=move |ev| custom_status.set(event_target_value(&ev)) />
                        </div>
                        <button type="button" class="btn btn-danger btn-sm" on:click=move |_| {
                            spawn_local(async move {
                                let _ = api::logout().await;
                                store.current_user.set(None);
                            });
                        }>"Çıkış Yap"</button>
                    </div>
                }.into_any(),
            })}
        </div>
    }
}

fn localize_notif_title(title: &str) -> String {
    match title {
        "New Friend Request" => "Yeni Arkadaşlık İsteği".to_string(),
        "Friend Request Accepted" => "Arkadaşlık İsteği Kabul Edildi".to_string(),
        "Added to Group" => "Gruba Eklendin".to_string(),
        t if t.starts_with("Message from ") => {
            format!("{} sana mesaj gönderdi", &t["Message from ".len()..])
        }
        t if t.starts_with("Mentioned in #") => {
            format!("#{} kanalında bahsedildin", &t["Mentioned in #".len()..])
        }
        other => other.to_string(),
    }
}

fn localize_notif_body(body: &str) -> String {
    if body == "Sent an attachment" {
        return "Bir ek gönderdi".to_string();
    }
    if let Some(rest) = body.strip_suffix(" sent you a friend request") {
        return format!("{rest} sana arkadaşlık isteği gönderdi");
    }
    if let Some(rest) = body.strip_suffix(" accepted your friend request") {
        return format!("{rest} arkadaşlık isteğini kabul etti");
    }
    if let Some(rest) = body.strip_prefix("You were added to group ") {
        return format!("{rest} grubuna eklendin");
    }
    if let Some(rest) = body.strip_prefix("You were added to ") {
        return format!("{rest} grubuna eklendin");
    }
    body.to_string()
}

#[component]
pub fn NotificationsView(store: AppStore) -> impl IntoView {
    view! {
        <div class="center-header">
            <strong>"Bildirimler"</strong>
            <button class="btn btn-surface btn-sm" on:click=move |_| {
                spawn_local(async move {
                    let _ = api::mark_all_notifications_read().await;
                    if let Ok(list) = api::list_notifications().await {
                        store.notifications.set(list);
                    }
                });
            }>"Tümünü Okundu İşaretle"</button>
        </div>
        <div class="center-body">
            {move || {
                let invites = store.group_invitations.get();
                (!invites.is_empty()).then(|| view! {
                    <div class="card" style="margin-bottom:14px;">
                        <h3 style="margin-bottom:10px;">"Bekleyen Grup Davetleri"</h3>
                        {invites.into_iter().map(|inv| {
                            let inv_id = inv.id;
                            let gname = inv.group_name.clone();
                            view! {
                                <div class="list-row">
                                    <div>
                                        <strong>{inv.group_name}</strong>
                                        <div style="font-size:13px; color:var(--text-secondary);">
                                            {format!("{} (@{}) seni bu gruba davet etti", inv.inviter.display_name, inv.inviter.username)}
                                        </div>
                                    </div>
                                    <div style="display:flex; gap:6px;">
                                        <button class="btn btn-success btn-sm" on:click=move |_| {
                                            let gn = gname.clone();
                                            spawn_local(async move {
                                                match api::accept_group_invitation(inv_id).await {
                                                    Ok(group) => {
                                                        store.group_invitations.update(|l| l.retain(|x| x.id != inv_id));
                                                        store.groups.update(|gs| {
                                                            if !gs.iter().any(|g| g.id == group.id) {
                                                                gs.push(group);
                                                            }
                                                        });
                                                        store.show_toast(false, format!("'{}' grubuna katıldın.", gn));
                                                    }
                                                    Err(e) => store.show_toast(true, e),
                                                }
                                            });
                                        }>"Kabul Et"</button>
                                        <button class="btn btn-danger btn-sm" on:click=move |_| {
                                            spawn_local(async move {
                                                match api::reject_group_invitation(inv_id).await {
                                                    Ok(_) => {
                                                        store.group_invitations.update(|l| l.retain(|x| x.id != inv_id));
                                                        store.show_toast(false, "Grup daveti reddedildi.");
                                                    }
                                                    Err(e) => store.show_toast(true, e),
                                                }
                                            });
                                        }>"Reddet"</button>
                                    </div>
                                </div>
                            }
                        }).collect_view()}
                    </div>
                })
            }}
            {move || {
                let list: Vec<_> = store
                    .notifications
                    .get()
                    .into_iter()
                    .filter(|n| n.kind != "direct_message")
                    .collect();
                if list.is_empty() && store.group_invitations.get().is_empty() {
                    view! { <p style="color:var(--text-secondary);">"Henüz bildirim yok."</p> }.into_any()
                } else {
                    list.into_iter().map(|n| {
                        let title = localize_notif_title(&n.title);
                        let body = localize_notif_body(&n.body);
                        view! {
                            <div class="list-row">
                                <div>
                                    <strong>{title}</strong>
                                    <div style="font-size:13px; color:var(--text-secondary);">{body}</div>
                                </div>
                                {(!n.is_read).then(|| view! { <span class="badge">"Yeni"</span> })}
                            </div>
                        }
                    }).collect_view().into_any()
                }
            }}
        </div>
    }
}
