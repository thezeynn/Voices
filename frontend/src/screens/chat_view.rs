use leptos::prelude::*;
use leptos::task::spawn_local;
use uuid::Uuid;
use voices_shared::{AttachmentDto, SendMessageRequest};
use wasm_bindgen::JsCast;
use web_sys::HtmlInputElement;

use crate::api;
use crate::screens::groups_screens::{join_dm_call, leave_dm_call};
use crate::state::AppStore;
use crate::voice_bridge;
use crate::ws;

pub fn format_local_hhmm(dt: chrono::DateTime<chrono::Utc>) -> String {
    let adjusted_ms = dt.timestamp_millis() + api::clock_offset_ms();
    let d = js_sys::Date::new(&wasm_bindgen::JsValue::from_f64(adjusted_ms as f64));
    format!("{:02}:{:02}", d.get_hours(), d.get_minutes())
}

pub fn format_local_date(dt: chrono::DateTime<chrono::Utc>) -> String {
    let adjusted_ms = dt.timestamp_millis() + api::clock_offset_ms();
    let d = js_sys::Date::new(&wasm_bindgen::JsValue::from_f64(adjusted_ms as f64));
    let now = js_sys::Date::new_0();
    let same_day = d.get_full_year() == now.get_full_year()
        && d.get_month() == now.get_month()
        && d.get_date() == now.get_date();
    if same_day {
        "Bugün".to_string()
    } else {
        format!(
            "{:02}.{:02}.{}",
            d.get_date(),
            d.get_month() + 1,
            d.get_full_year()
        )
    }
}

fn render_message_content(content: &str) -> impl IntoView {
    let mut parts: Vec<AnyView> = Vec::new();
    let mut rest = content;

    while !rest.is_empty() {
        let next_http = rest.find("http://");
        let next_https = rest.find("https://");
        let next_www = rest.find("www.");

        let earliest = [next_http, next_https, next_www]
            .into_iter()
            .flatten()
            .min();

        match earliest {
            None => {
                parts.push(view! { <span>{rest.to_string()}</span> }.into_any());
                break;
            }
            Some(idx) => {
                if idx > 0 {
                    parts.push(view! { <span>{rest[..idx].to_string()}</span> }.into_any());
                }
                let after = &rest[idx..];
                let end = after.find(char::is_whitespace).unwrap_or(after.len());
                let raw_tok = &after[..end];
                let trimmed = raw_tok.trim_end_matches(&['.', ',', ')', ']', '!', '?'][..]);
                let trailing = &raw_tok[trimmed.len()..];

                if !trimmed.is_empty() {
                    let href = if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
                        trimmed.to_string()
                    } else {
                        format!("https://{trimmed}")
                    };
                    let display = trimmed.to_string();
                    let click_url = href.clone();
                    parts.push(
                        view! {
                            <a
                                class="chat-link"
                                href=href
                                on:click=move |ev: web_sys::MouseEvent| {
                                    ev.prevent_default();
                                    voice_bridge::openExternal(&click_url);
                                }
                            >
                                {display}
                            </a>
                        }
                        .into_any(),
                    );
                }
                if !trailing.is_empty() {
                    parts.push(view! { <span>{trailing.to_string()}</span> }.into_any());
                }
                rest = &after[end..];
            }
        }
    }

    view! { <div class="message-content">{parts}</div> }
}

#[component]
pub fn ChatView(
    store: AppStore,
    title: Signal<String>,
    subtitle: Signal<String>,
    conversation_id: Option<Uuid>,
    channel_id: Option<Uuid>,
) -> impl IntoView {
    let draft = RwSignal::new(String::new());
    let pending_attachments = RwSignal::new(Vec::<AttachmentDto>::new());
    let reply_to = RwSignal::new(Option::<Uuid>::None);
    let editing_id = RwSignal::new(Option::<Uuid>::None);
    let edit_text = RwSignal::new(String::new());
    let uploading = RwSignal::new(false);
    let error = RwSignal::new(Option::<String>::None);
    let lightbox_url = RwSignal::new(Option::<(String, String)>::None);
    let file_input_ref = NodeRef::<leptos::html::Input>::new();
    let body_ref = NodeRef::<leptos::html::Div>::new();
    let last_typing_ms = RwSignal::new(0.0_f64);

    Effect::new(move |_| {
        let msgs = store.messages.get();
        let _track = (conversation_id, channel_id, msgs.len(), msgs.last().map(|m| m.id));
        if let Some(el) = body_ref.get() {
            let elem: &web_sys::Element = el.as_ref();
            voice_bridge::scrollToBottom(elem);
        }
    });

    let send = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let text = draft.get();
        let atts = pending_attachments.get();
        if text.trim().is_empty() && atts.is_empty() {
            return;
        }
        let att_ids: Vec<Uuid> = atts.iter().map(|a| a.id).collect();
        let text_clone = text.clone();
        let req = SendMessageRequest {
            content: text,
            reply_to_id: reply_to.get(),
            attachment_ids: if att_ids.is_empty() { None } else { Some(att_ids) },
        };
        draft.set(String::new());
        pending_attachments.set(vec![]);
        reply_to.set(None);
        error.set(None);

        // Optimistic 0ms UI append
        let temp_id = Uuid::new_v4();
        let cache_key = conversation_id.or(channel_id);
        if let Some(me) = store.current_user.get_untracked() {
            let optimistic = voices_shared::MessageDto {
                id: temp_id,
                conversation_id,
                channel_id,
                sender: me,
                reply_to_id: req.reply_to_id,
                content: text_clone,
                attachments: atts,
                reactions: vec![],
                edited_at: None,
                deleted_at: None,
                created_at: chrono::Utc::now() - chrono::Duration::milliseconds(api::clock_offset_ms()),
            };
            store.messages.update(|list| list.push(optimistic.clone()));
            if let Some(k) = cache_key {
                store.message_cache.update(|c| {
                    c.entry(k).or_default().push(optimistic);
                });
            }
        }

        spawn_local(async move {
            let res = if let Some(cid) = conversation_id {
                api::send_dm_message(cid, req).await
            } else if let Some(chid) = channel_id {
                api::send_channel_message(chid, req).await
            } else {
                Err("Aktif sohbet yok".into())
            };
            match res {
                Ok(msg) => {
                    api::adjust_clock_offset(msg.created_at);
                    store.messages.update(|list| {
                        if list.iter().any(|m| m.id == msg.id) {
                            list.retain(|m| m.id != temp_id);
                        } else if let Some(pos) = list.iter().position(|m| m.id == temp_id) {
                            list[pos] = msg.clone();
                        } else {
                            list.push(msg.clone());
                        }
                        list.sort_by_key(|m| (m.created_at, m.id));
                    });
                    if let Some(k) = cache_key {
                        store.message_cache.update(|c| {
                            let list = c.entry(k).or_default();
                            if list.iter().any(|m| m.id == msg.id) {
                                list.retain(|m| m.id != temp_id);
                            } else if let Some(pos) = list.iter().position(|m| m.id == temp_id) {
                                list[pos] = msg;
                            } else {
                                list.push(msg);
                            }
                            list.sort_by_key(|m| (m.created_at, m.id));
                        });
                    }
                }
                Err(e) => {
                    store.messages.update(|list| list.retain(|m| m.id != temp_id));
                    if let Some(k) = cache_key {
                        store.message_cache.update(|c| {
                            if let Some(list) = c.get_mut(&k) {
                                list.retain(|m| m.id != temp_id);
                            }
                        });
                    }
                    error.set(Some(e));
                }
            }
        });
    };

    let on_file_selected = move |ev: leptos::ev::Event| {
        let Some(target) = ev.target() else { return };
        let Ok(input) = target.dyn_into::<HtmlInputElement>() else { return };
        let Some(files) = input.files() else { return };
        if let Some(file) = files.get(0) {
            input.set_value("");
            uploading.set(true);
            error.set(None);
            spawn_local(async move {
                match api::upload_attachment(file).await {
                    Ok(att) => pending_attachments.update(|list| list.push(att)),
                    Err(e) => error.set(Some(e)),
                }
                uploading.set(false);
            });
        }
    };

    let on_drop = move |ev: web_sys::DragEvent| {
        ev.prevent_default();
        if let Some(dt) = ev.data_transfer() {
            if let Some(files) = dt.files() {
                if let Some(file) = files.get(0) {
                    uploading.set(true);
                    error.set(None);
                    spawn_local(async move {
                        match api::upload_attachment(file).await {
                            Ok(att) => pending_attachments.update(|list| list.push(att)),
                            Err(e) => error.set(Some(e)),
                        }
                        uploading.set(false);
                    });
                }
            }
        }
    };

    view! {
        <div class="center-header">
            <div style="min-width:0; display:flex; align-items:baseline; gap:10px;">
                <strong>{move || title.get()}</strong>
                <span style="font-size:12.5px; color:var(--text-secondary); overflow:hidden; text-overflow:ellipsis; white-space:nowrap;">{move || subtitle.get()}</span>
            </div>
            <div style="display:flex; align-items:center; gap:6px;">
                {conversation_id.map(|cid| view! {
                    <button
                        class=move || if store.active_dm_call.get() == Some(cid) { "btn btn-danger btn-sm" } else { "btn btn-primary btn-sm" }
                        title="Sesli Arama"
                        on:click=move |_| {
                            if store.active_dm_call.get_untracked() == Some(cid) {
                                leave_dm_call(store, cid);
                            } else {
                                join_dm_call(store, cid);
                            }
                        }
                    >
                        {move || if store.active_dm_call.get() == Some(cid) { "Aramayı Bitir" } else { "Sesli Ara" }}
                    </button>
                })}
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

        <div class="center-body" node_ref=body_ref on:dragover=move |ev: web_sys::DragEvent| ev.prevent_default() on:drop=on_drop>
            {move || error.get().map(|e| view! { <div class="error-banner">{e}</div> })}
            <div class="message-list">
                {move || {
                    let me_id = store.current_user.get().map(|u| u.id);
                    let visible_limit = RwSignal::new(150_usize);
                    view! {
                        {move || {
                            let total = store.messages.get().len();
                            let lim = visible_limit.get();
                            (total > lim).then(|| view! {
                                <div style="display:flex; justify-content:center; padding:8px 0;">
                                    <button
                                        class="btn btn-surface btn-sm"
                                        on:click=move |_| visible_limit.update(|v| *v += 100)
                                    >
                                        {format!("Daha eski mesajları göster ({} gizli)", total - lim)}
                                    </button>
                                </div>
                            })
                        }}
                        <For
                            each=move || {
                                let msgs = store.messages.get();
                                let lim = visible_limit.get();
                                let slice = if msgs.len() > lim {
                                    &msgs[msgs.len() - lim..]
                                } else {
                                    &msgs[..]
                                };
                                let mut last_date: Option<String> = None;
                                slice
                                    .iter()
                                    .map(|m| {
                                        let date_str = format_local_date(m.created_at);
                                        let header = if last_date.as_deref() != Some(date_str.as_str()) {
                                            last_date = Some(date_str.clone());
                                            Some(date_str)
                                        } else {
                                            None
                                        };
                                        (header, m.clone())
                                    })
                                    .collect::<Vec<_>>()
                            }
                            key=|(date_header, m)| {
                                let rx: Vec<(String, i64, bool)> = m
                                    .reactions
                                    .iter()
                                    .map(|r| (r.emoji.clone(), r.count, r.reacted_by_me))
                                    .collect();
                                (
                                    m.id,
                                    date_header.clone(),
                                    m.edited_at.map(|t| t.timestamp_millis()),
                                    m.deleted_at.is_some(),
                                    m.sender.avatar_url.clone(),
                                    rx,
                                )
                            }
                            children=move |(date_header, msg)| {
                                let all_msgs = store.messages.get_untracked();
                                let msg_id = msg.id;
                                let is_mine = Some(msg.sender.id) == me_id;
                                let initial = msg.sender.display_name.chars().next().unwrap_or('U').to_uppercase().to_string();
                                let fallback_avatar = msg.sender.avatar_url.clone();
                                let img_err = RwSignal::new(false);
                                let time_str = format_local_hhmm(msg.created_at);
                                let is_deleted = msg.deleted_at.is_some();
                                let orig_content = msg.content.clone();
                                let reply_preview = msg.reply_to_id.map(|rid| {
                                    all_msgs
                                        .iter()
                                        .find(|m| m.id == rid)
                                        .map(|target| {
                                            let snippet: String = if target.deleted_at.is_some() {
                                                "[Silinmiş mesaj]".into()
                                            } else if target.content.chars().count() > 60 {
                                                format!("{}...", target.content.chars().take(60).collect::<String>())
                                            } else if target.content.is_empty() {
                                                "[Ek]".into()
                                            } else {
                                                target.content.clone()
                                            };
                                            (target.sender.display_name.clone(), snippet)
                                        })
                                        .unwrap_or_else(|| ("Mesaj".to_string(), "Yanıtlanan mesaj".to_string()))
                                });

                                view! {
                                    {date_header.map(|d| view! {
                                        <div class="date-divider">
                                            <span class="date-divider-line"></span>
                                            <span class="date-divider-label">{d}</span>
                                            <span class="date-divider-line"></span>
                                        </div>
                                    })}
                                    <div class="message-row">
                                        <div class="avatar">
                                            {move || {
                                                let url_opt = if is_mine {
                                                    store.current_user.get().and_then(|u| u.avatar_url).or_else(|| fallback_avatar.clone())
                                                } else {
                                                    fallback_avatar.clone()
                                                };
                                                match url_opt.map(|u| api::resolve_media_url(&u)) {
                                                    Some(src) if !img_err.get() => view! {
                                                        <img src=src alt="Avatar" on:error=move |_| img_err.set(true) />
                                                    }.into_any(),
                                                    _ => view! { <span>{initial.clone()}</span> }.into_any(),
                                                }
                                            }}
                                        </div>
                                        <div style="flex:1; min-width:0;">
                                            {reply_preview.map(|(author, snippet)| view! {
                                                <div style="display:flex; align-items:center; gap:6px; font-size:12px; color:var(--text-secondary); margin-bottom:3px; padding:3px 8px; border-left:2px solid var(--accent); background:var(--accent-soft); border-radius:4px;">
                                                    <span style="color:var(--accent); font-weight:600;">{format!("↳ @{author}:")}</span>
                                                    <span style="overflow:hidden; text-overflow:ellipsis; white-space:nowrap;">{snippet}</span>
                                                </div>
                                            })}
                                            <div class="message-meta">
                                                <span class="message-author">{msg.sender.display_name}</span>
                                                <span class="message-time">{time_str}</span>
                                                {msg.edited_at.map(|_| view! { <span class="message-time">"(düzenlendi)"</span> })}
                                            </div>

                                            {{
                                                let body_content = orig_content.clone();
                                                move || if editing_id.get() == Some(msg_id) {
                                                    view! {
                                                        <div style="display:flex; gap:6px; margin-top:4px;">
                                                            <input class="input" prop:value=move || edit_text.get()
                                                                on:input=move |ev| edit_text.set(event_target_value(&ev)) />
                                                            <button class="btn btn-primary btn-sm" on:click=move |_| {
                                                                let new_c = edit_text.get();
                                                                editing_id.set(None);
                                                                spawn_local(async move {
                                                                    if let Ok(updated) = api::edit_message(msg_id, new_c).await {
                                                                        store.messages.update(|l| if let Some(x) = l.iter_mut().find(|m| m.id == msg_id) { *x = updated; });
                                                                    }
                                                                });
                                                            }>"Kaydet"</button>
                                                            <button class="btn btn-surface btn-sm" on:click=move |_| editing_id.set(None)>"İptal"</button>
                                                        </div>
                                                    }.into_any()
                                                } else if is_deleted {
                                                    view! { <div style="color:var(--text-secondary); font-style:italic;">"[Mesaj silindi]"</div> }.into_any()
                                                } else {
                                                    render_message_content(&body_content).into_any()
                                                }
                                            }}

                                            {(!is_deleted).then(|| msg.attachments.into_iter().map(|att| {
                                                let tok = api::get_access_token().unwrap_or_default();
                                                let base_url = api::resolve_media_url(&att.download_url);
                                                let url = format!("{base_url}?token={tok}");
                                                let dl_url = url.clone();
                                                let dl_name = att.file_name.clone();
                                                if att.is_image {
                                                    let zoom_url = url.clone();
                                                    let zoom_name = att.file_name.clone();
                                                    view! {
                                                        <div class="attachment-image-wrap">
                                                            <img
                                                                class="attachment-preview"
                                                                loading="lazy"
                                                                src=url.clone()
                                                                alt=att.file_name.clone()
                                                                title="Büyütmek için tıklayın"
                                                                on:click=move |_| lightbox_url.set(Some((zoom_url.clone(), zoom_name.clone())))
                                                            />
                                                            <button
                                                                type="button"
                                                                class="btn btn-surface btn-sm attachment-download-btn"
                                                                on:click=move |_| voice_bridge::downloadFile(&dl_url, &dl_name)
                                                            >
                                                                "İndir"
                                                            </button>
                                                        </div>
                                                    }.into_any()
                                                } else {
                                                    view! {
                                                        <div class="attachment-card">
                                                            <span>{att.file_name}</span>
                                                            <span style="font-size:11px; color:var(--text-secondary);">{format!("{} KB", att.file_size / 1024)}</span>
                                                            <button
                                                                type="button"
                                                                class="btn btn-surface btn-sm"
                                                                on:click=move |_| voice_bridge::downloadFile(&dl_url, &dl_name)
                                                            >
                                                                "İndir"
                                                            </button>
                                                        </div>
                                                    }.into_any()
                                                }
                                            }).collect_view())}

                                            {(!is_deleted && !msg.reactions.is_empty()).then(|| view! {
                                                <div class="reaction-bar">
                                                    {msg.reactions.into_iter().map(|r| {
                                                        let emoji = r.emoji.clone();
                                                        let cls = if r.reacted_by_me { "reaction-chip mine" } else { "reaction-chip" };
                                                        view! {
                                                            <button class=cls on:click=move |_| {
                                                                let em = emoji.clone();
                                                                spawn_local(async move {
                                                                    if let Ok(updated) = api::toggle_reaction(msg_id, em).await {
                                                                        store.messages.update(|l| if let Some(x) = l.iter_mut().find(|m| m.id == msg_id) { *x = updated; });
                                                                    }
                                                                });
                                                            }>{format!("{} {}", r.emoji, r.count)}</button>
                                                        }
                                                    }).collect_view()}
                                                </div>
                                            })}

                                            {(!is_deleted).then(|| view! {
                                                <div class="message-actions">
                                                    <button class="btn btn-sm" on:click=move |_| reply_to.set(Some(msg_id))>"Yanıtla"</button>
                                                    <button class="btn btn-sm" on:click=move |_| {
                                                        store.messages.update(|l| {
                                                            if let Some(m) = l.iter_mut().find(|x| x.id == msg_id) {
                                                                if let Some(r) = m.reactions.iter_mut().find(|r| r.emoji == "👍") {
                                                                    if r.reacted_by_me {
                                                                        r.count = (r.count - 1).max(0);
                                                                        r.reacted_by_me = false;
                                                                    } else {
                                                                        r.count += 1;
                                                                        r.reacted_by_me = true;
                                                                    }
                                                                } else {
                                                                    m.reactions.push(voices_shared::ReactionSummary {
                                                                        emoji: "👍".into(),
                                                                        count: 1,
                                                                        reacted_by_me: true,
                                                                    });
                                                                }
                                                                m.reactions.retain(|r| r.count > 0);
                                                            }
                                                        });
                                                        spawn_local(async move {
                                                            if let Ok(updated) = api::toggle_reaction(msg_id, "👍".into()).await {
                                                                store.messages.update(|l| if let Some(x) = l.iter_mut().find(|m| m.id == msg_id) { *x = updated; });
                                                            }
                                                        });
                                                    }>"👍"</button>
                                                    {is_mine.then(|| view! {
                                                        <>
                                                            <button class="btn btn-sm" on:click=move |_| {
                                                                edit_text.set(orig_content.clone());
                                                                editing_id.set(Some(msg_id));
                                                            }>"Düzenle"</button>
                                                            <button class="btn btn-sm" style="color:var(--danger);" on:click=move |_| {
                                                                let now = chrono::Utc::now();
                                                                store.messages.update(|l| {
                                                                    if let Some(m) = l.iter_mut().find(|m| m.id == msg_id) {
                                                                        m.deleted_at = Some(now);
                                                                        m.content.clear();
                                                                        m.attachments.clear();
                                                                    }
                                                                });
                                                                if let Some(k) = conversation_id.or(channel_id) {
                                                                    store.message_cache.update(|c| {
                                                                        if let Some(l) = c.get_mut(&k) {
                                                                            if let Some(m) = l.iter_mut().find(|m| m.id == msg_id) {
                                                                                m.deleted_at = Some(now);
                                                                                m.content.clear();
                                                                                m.attachments.clear();
                                                                            }
                                                                        }
                                                                    });
                                                                }
                                                                spawn_local(async move {
                                                                    let _ = api::delete_message(msg_id).await;
                                                                });
                                                            }>"Sil"</button>
                                                        </>
                                                    })}
                                                </div>
                                            })}
                                        </div>
                                    </div>
                                }
                            }
                        />
                    }
                }}
            </div>
        </div>

        <div class="typing-line">
            {move || store.typing_indicator.get().unwrap_or_default()}
        </div>

        <form class="composer-wrap" on:submit=send>
            {move || reply_to.get().map(|rid| {
                let target_info = store.messages.get().into_iter().find(|m| m.id == rid).map(|m| {
                    let preview: String = m.content.chars().take(48).collect();
                    format!("@{} yanıtlanıyor: {}", m.sender.display_name, preview)
                }).unwrap_or_else(|| "Mesaja yanıt veriliyor".to_string());
                view! {
                    <div style="font-size:12px; color:var(--accent); margin-bottom:6px; display:flex; justify-content:space-between; align-items:center; padding:4px 8px; background:var(--accent-soft); border-radius:6px;">
                        <span style="overflow:hidden; text-overflow:ellipsis; white-space:nowrap;">{target_info}</span>
                        <button type="button" style="font-weight:700;" on:click=move |_| reply_to.set(None)>"İptal"</button>
                    </div>
                }
            })}
            {move || uploading.get().then(|| view! {
                <div style="font-size:12px; color:var(--accent); margin-bottom:6px;">"Dosya yükleniyor..."</div>
            })}
            {move || {
                let atts = pending_attachments.get();
                (!atts.is_empty()).then(|| view! {
                    <div style="display:flex; gap:8px; flex-wrap:wrap; margin-bottom:8px;">
                        {atts.into_iter().map(|a| {
                            let aid = a.id;
                            view! {
                                <span class="reaction-chip" style="display:inline-flex; align-items:center; gap:6px;">
                                    <span>{a.file_name}</span>
                                    <button type="button" style="color:var(--danger); font-weight:700;" on:click=move |_| {
                                        pending_attachments.update(|list| list.retain(|x| x.id != aid));
                                    }>"×"</button>
                                </span>
                            }
                        }).collect_view()}
                    </div>
                })
            }}
            <div class="composer-box">
                <input node_ref=file_input_ref type="file" style="display:none;" on:change=on_file_selected />
                <button
                    type="button"
                    class="icon-btn"
                    title="Dosya veya Görsel Ekle"
                    on:click=move |_| {
                        if let Some(el) = file_input_ref.get() {
                            el.click();
                        }
                    }
                >
                    <svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.8">
                        <line x1="8" y1="3" x2="8" y2="13"/>
                        <line x1="3" y1="8" x2="13" y2="8"/>
                    </svg>
                </button>
                <input
                    class="composer-input"
                    type="text"
                    placeholder="Bir mesaj yaz... (sürükle & bırak desteklenir)"
                    prop:value=move || draft.get()
                    on:input=move |ev| {
                        let val = event_target_value(&ev);
                        draft.set(val.clone());
                        if !val.trim().is_empty() {
                            let now = js_sys::Date::now();
                            if now - last_typing_ms.get_untracked() > 2500.0 {
                                last_typing_ms.set(now);
                                ws::send_ws_event(voices_shared::WsEvent::TypingStart {
                                    conversation_id,
                                    channel_id,
                                });
                            }
                        }
                    }
                />
                <button class="btn btn-primary btn-sm" type="submit">"Gönder"</button>
            </div>
        </form>

        {move || lightbox_url.get().map(|(src, fname)| {
            let dl_src = src.clone();
            let dl_fname = fname.clone();
            view! {
                <div class="lightbox-overlay" on:click=move |_| lightbox_url.set(None)>
                    <button class="lightbox-download" title="Görseli İndir" on:click=move |ev: web_sys::MouseEvent| {
                        ev.stop_propagation();
                        voice_bridge::downloadFile(&dl_src, &dl_fname);
                    }>
                        "İndir"
                    </button>
                    <button class="lightbox-close" title="Kapat" on:click=move |ev: web_sys::MouseEvent| {
                        ev.stop_propagation();
                        lightbox_url.set(None);
                    }>
                        <svg width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.8">
                            <path d="M3 3l10 10M13 3L3 13"/>
                        </svg>
                    </button>
                    <img class="lightbox-img" src=src alt="Büyük Görsel" on:click=move |ev: web_sys::MouseEvent| ev.stop_propagation() />
                </div>
            }
        })}
    }
}
