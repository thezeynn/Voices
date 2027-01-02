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

pub fn format_local_short_date(dt: chrono::DateTime<chrono::Utc>) -> String {
    let adjusted_ms = dt.timestamp_millis() + api::clock_offset_ms();
    let d = js_sys::Date::new(&wasm_bindgen::JsValue::from_f64(adjusted_ms as f64));
    let now = js_sys::Date::new_0();
    let same_day = d.get_full_year() == now.get_full_year()
        && d.get_month() == now.get_month()
        && d.get_date() == now.get_date();
    if same_day {
        "Bugün".to_string()
    } else {
        format!("{:02}/{:02}", d.get_date(), d.get_month() + 1)
    }
}

fn push_text_with_mentions(
    text: &str,
    my_username: Option<&str>,
    on_mention: Callback<String>,
    parts: &mut Vec<AnyView>,
) {
    let bytes = text.as_bytes();
    let mut last = 0;
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'@' && (i == 0 || bytes[i - 1].is_ascii_whitespace()) {
            let after = &text[i + 1..];
            let len = after
                .find(|c: char| !c.is_alphanumeric() && c != '_' && c != '-' && c != '.')
                .unwrap_or(after.len());
            let raw_name = &after[..len];
            let clean = raw_name.trim_end_matches('.');
            if !clean.is_empty() {
                if i > last {
                    parts.push(view! { <span>{text[last..i].to_string()}</span> }.into_any());
                }
                let is_me = my_username
                    .map(|u| u.eq_ignore_ascii_case(clean))
                    .unwrap_or(false);
                let cls = if is_me { "mention-tag mine" } else { "mention-tag" };
                let label = format!("@{clean}");
                let uname = clean.to_string();
                parts.push(view! {
                    <span class=cls on:click=move |ev: web_sys::MouseEvent| {
                        ev.stop_propagation();
                        on_mention.run(uname.clone());
                    }>{label}</span>
                }.into_any());
                i += 1 + clean.len();
                last = i;
                continue;
            }
        }
        i += text[i..].chars().next().map(|c| c.len_utf8()).unwrap_or(1);
    }
    if last < text.len() {
        parts.push(view! { <span>{text[last..].to_string()}</span> }.into_any());
    }
}

fn message_mentions_user(content: &str, username: &str) -> bool {
    content.split_whitespace().any(|word| {
        if let Some(m) = word.strip_prefix('@') {
            let clean = m.trim_matches(|c: char| !c.is_alphanumeric() && c != '_' && c != '-' && c != '.');
            !clean.is_empty() && clean.eq_ignore_ascii_case(username)
        } else {
            false
        }
    })
}

fn extract_active_mention(text: &str) -> Option<(usize, String)> {
    let at_pos = text.rfind('@')?;
    if at_pos > 0 && !text[..at_pos].chars().last().map(|c| c.is_whitespace()).unwrap_or(true) {
        return None;
    }
    let query = &text[at_pos + 1..];
    if query.contains(char::is_whitespace) {
        return None;
    }
    Some((at_pos, query.to_string()))
}

fn render_message_content(
    content: &str,
    my_username: Option<&str>,
    on_mention: Callback<String>,
) -> impl IntoView {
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
                push_text_with_mentions(rest, my_username, on_mention, &mut parts);
                break;
            }
            Some(idx) => {
                if idx > 0 {
                    push_text_with_mentions(&rest[..idx], my_username, on_mention, &mut parts);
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

fn apply_reaction_toggle(m: &mut voices_shared::MessageDto, emoji: &str) {
    if let Some(r) = m.reactions.iter_mut().find(|r| r.emoji == emoji) {
        if r.reacted_by_me {
            r.count = (r.count - 1).max(0);
            r.reacted_by_me = false;
        } else {
            r.count += 1;
            r.reacted_by_me = true;
        }
    } else {
        m.reactions.push(voices_shared::ReactionSummary {
            emoji: emoji.to_string(),
            count: 1,
            reacted_by_me: true,
        });
    }
    m.reactions.retain(|r| r.count > 0);
}

fn toggle_reaction_optimistic(
    store: AppStore,
    cache_key: Option<Uuid>,
    msg_id: Uuid,
    emoji: String,
) {
    store.messages.update(|l| {
        if let Some(m) = l.iter_mut().find(|x| x.id == msg_id) {
            apply_reaction_toggle(m, &emoji);
        }
    });
    if let Some(k) = cache_key {
        store.message_cache.update(|c| {
            if let Some(l) = c.get_mut(&k) {
                if let Some(m) = l.iter_mut().find(|x| x.id == msg_id) {
                    apply_reaction_toggle(m, &emoji);
                }
            }
        });
    }
    spawn_local(async move {
        match api::toggle_reaction(msg_id, emoji).await {
            Ok(updated) => {
                store.messages.update(|l| {
                    if let Some(x) = l.iter_mut().find(|m| m.id == msg_id) {
                        *x = updated.clone();
                    }
                });
                if let Some(k) = cache_key {
                    store.message_cache.update(|c| {
                        if let Some(l) = c.get_mut(&k) {
                            if let Some(x) = l.iter_mut().find(|m| m.id == msg_id) {
                                *x = updated;
                            }
                        }
                    });
                }
            }
            Err(e) => store.show_toast(true, e),
        }
    });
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
    let composer_input_ref = NodeRef::<leptos::html::Input>::new();
    let last_typing_ms = RwSignal::new(0.0_f64);
    let just_sent_ids = RwSignal::new(Vec::<Uuid>::new());
    let send_anim = RwSignal::new(false);
    let mention_idx = RwSignal::new(0usize);
    let show_scroll_bottom = RwSignal::new(false);
    let mention_profile_target = RwSignal::new(Option::<voices_shared::UserSummary>::None);
    let mention_profile_status = RwSignal::new(Option::<String>::None);
    let failed_messages = RwSignal::new(std::collections::HashMap::<Uuid, (SendMessageRequest, String)>::new());

    let on_mention_click = Callback::new(move |username: String| {
        mention_profile_status.set(None);
        let target_lower = username.to_ascii_lowercase();
        let found = store
            .active_group
            .get_untracked()
            .and_then(|g| g.members.into_iter().map(|m| m.user).find(|u| u.username.to_ascii_lowercase() == target_lower))
            .or_else(|| {
                store.friends.get_untracked().friends.into_iter().find(|u| u.username.to_ascii_lowercase() == target_lower)
            })
            .or_else(|| {
                store.conversations.get_untracked().into_iter().map(|c| c.peer).find(|u| u.username.to_ascii_lowercase() == target_lower)
            })
            .or_else(|| {
                store.current_user.get_untracked().filter(|u| u.username.to_ascii_lowercase() == target_lower)
            });
        if let Some(u) = found {
            mention_profile_target.set(Some(u));
        } else {
            let uname = username.clone();
            spawn_local(async move {
                if let Ok(res) = api::search_users(&uname).await {
                    if let Some(item) = res.into_iter().find(|r| r.user.username.eq_ignore_ascii_case(&uname)) {
                        mention_profile_target.set(Some(item.user));
                    }
                }
            });
        }
    });

    let mention_candidates = move || -> Vec<(usize, String, voices_shared::UserSummary)> {
        let text = draft.get();
        let Some((at_pos, query)) = extract_active_mention(&text) else {
            return vec![];
        };
        let q = query.to_ascii_lowercase();
        let me_id = store.current_user.get_untracked().map(|u| u.id);
        let mut users: Vec<voices_shared::UserSummary> = if channel_id.is_some() {
            store
                .active_group
                .get()
                .map(|g| g.members.into_iter().map(|m| m.user).collect())
                .unwrap_or_default()
        } else if let Some(cid) = conversation_id {
            store
                .conversations
                .get()
                .into_iter()
                .find(|c| c.id == cid)
                .map(|c| vec![c.peer])
                .unwrap_or_default()
        } else {
            vec![]
        };
        users.retain(|u| Some(u.id) != me_id);
        users.retain(|u| {
            q.is_empty()
                || u.username.to_ascii_lowercase().contains(&q)
                || u.display_name.to_ascii_lowercase().contains(&q)
        });
        users.truncate(6);
        users.into_iter().map(|u| (at_pos, query.clone(), u)).collect()
    };

    let apply_mention = move |at_pos: usize, username: String| {
        let current = draft.get_untracked();
        let prefix = if at_pos <= current.len() { &current[..at_pos] } else { "" };
        draft.set(format!("{prefix}@{username} "));
        mention_idx.set(0);
        if let Some(el) = composer_input_ref.get_untracked() {
            let _ = el.focus();
        }
    };

    let prev_last_id = RwSignal::new(store.messages.get_untracked().last().map(|m| m.id));
    let prev_chat_key = RwSignal::new(Option::<(Option<Uuid>, Option<Uuid>)>::None);
    Effect::new(move |_| {
        let msgs = store.messages.get();
        let chat_key = (conversation_id, channel_id);
        let chat_changed = prev_chat_key.get_untracked() != Some(chat_key);
        if chat_changed {
            prev_chat_key.set(Some(chat_key));
            prev_last_id.set(msgs.last().map(|m| m.id));
            show_scroll_bottom.set(false);
            if let Some(el) = body_ref.get() {
                let elem: &web_sys::Element = el.as_ref();
                voice_bridge::scrollToBottom(elem);
            }
            return;
        }
        let last_msg = msgs.last();
        let new_last_id = last_msg.map(|m| m.id);
        let old_last_id = prev_last_id.get_untracked();
        if new_last_id != old_last_id {
            prev_last_id.set(new_last_id);
            if new_last_id.is_some() {
                let me_id = store.current_user.get_untracked().map(|u| u.id);
                let is_mine = last_msg.map(|m| Some(m.sender.id) == me_id).unwrap_or(false);
                if let Some(el) = body_ref.get_untracked() {
                    let elem: &web_sys::Element = el.as_ref();
                    if is_mine {
                        voice_bridge::scrollToBottom(elem);
                        show_scroll_bottom.set(false);
                    } else {
                        voice_bridge::scrollToBottomIfNear(elem);
                    }
                }
            }
        }
    });

    let dispatch_send = move |temp_id: Uuid, req: SendMessageRequest| {
        let cache_key = conversation_id.or(channel_id);
        let req_for_retry = req.clone();
        failed_messages.update(|map| { map.remove(&temp_id); });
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
                    failed_messages.update(|map| {
                        map.insert(temp_id, (req_for_retry, e));
                    });
                }
            }
        });
    };

    let send = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let text = draft.get();
        let atts = pending_attachments.get();
        if text.trim().is_empty() && atts.is_empty() {
            return;
        }
        let att_ids: Vec<Uuid> = atts.iter().map(|a| a.id).collect();
        let trimmed_text = text.trim().to_string();
        let text_clone = trimmed_text.clone();
        let req = SendMessageRequest {
            content: trimmed_text,
            reply_to_id: reply_to.get(),
            attachment_ids: if att_ids.is_empty() { None } else { Some(att_ids) },
        };
        draft.set(String::new());
        pending_attachments.set(vec![]);
        reply_to.set(None);
        error.set(None);
        mention_idx.set(0);
        send_anim.set(true);
        spawn_local(async move {
            gloo_timers::future::TimeoutFuture::new(360).await;
            let _ = send_anim.try_set(false);
        });

        // Optimistic 0ms UI append
        let temp_id = Uuid::new_v4();
        just_sent_ids.update(|ids| ids.push(temp_id));
        spawn_local(async move {
            gloo_timers::future::TimeoutFuture::new(600).await;
            let _ = just_sent_ids.try_update(|ids| ids.retain(|id| *id != temp_id));
        });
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

        dispatch_send(temp_id, req);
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
            {if let Some(cid) = conversation_id {
                let find_peer = move |tracked: bool| {
                    let list = if tracked {
                        store.conversations.get()
                    } else {
                        store.conversations.get_untracked()
                    };
                    list.into_iter().find_map(|c| {
                        if c.id == cid {
                            Some(c.peer)
                        } else {
                            None
                        }
                    })
                };
                let img_err = RwSignal::new(false);
                view! {
                    <div
                        style="min-width:0; display:flex; align-items:center; gap:10px; cursor:pointer;"
                        title="Profili görüntüle"
                        on:click=move |_| {
                            if let Some(u) = find_peer(false) {
                                mention_profile_status.set(None);
                                mention_profile_target.set(Some(u));
                            }
                        }
                    >
                        {move || match find_peer(true) {
                            Some(peer) => {
                                let initial = peer.display_name.chars().next().unwrap_or('U').to_uppercase().to_string();
                                let avatar = peer.avatar_url.map(|u| api::resolve_media_url(&u));
                                let status_cls = format!("status-dot status-{}", peer.status.as_str());
                                view! {
                                    <>
                                        <div class="avatar-wrap">
                                            <div class="avatar sm">
                                                {match avatar {
                                                    Some(src) if !img_err.get() => view! {
                                                        <img src=src alt="Avatar" on:error=move |_| img_err.set(true) />
                                                    }.into_any(),
                                                    _ => view! { <span>{initial}</span> }.into_any(),
                                                }}
                                            </div>
                                            <span class=status_cls></span>
                                        </div>
                                        <div style="min-width:0; display:flex; flex-direction:column; gap:1px;">
                                            <strong style="font-size:13.5px; line-height:1.2; overflow:hidden; text-overflow:ellipsis; white-space:nowrap;">{peer.display_name}</strong>
                                            <span style="font-size:11.5px; line-height:1.2; color:var(--text-secondary); overflow:hidden; text-overflow:ellipsis; white-space:nowrap;">{format!("@{}", peer.username)}</span>
                                        </div>
                                    </>
                                }.into_any()
                            }
                            None => view! {
                                <div style="min-width:0; display:flex; align-items:baseline; gap:10px;">
                                    <strong>{move || title.get()}</strong>
                                    <span style="font-size:12.5px; color:var(--text-secondary); overflow:hidden; text-overflow:ellipsis; white-space:nowrap;">{move || subtitle.get()}</span>
                                </div>
                            }.into_any(),
                        }}
                    </div>
                }.into_any()
            } else {
                view! {
                    <div style="min-width:0; display:flex; align-items:baseline; gap:10px;">
                        <strong>{move || title.get()}</strong>
                        <span style="font-size:12.5px; color:var(--text-secondary); overflow:hidden; text-overflow:ellipsis; white-space:nowrap;">{move || subtitle.get()}</span>
                    </div>
                }.into_any()
            }}
            <div style="display:flex; align-items:center; gap:6px;">
                {conversation_id.map(|cid| view! {
                    <button
                        type="button"
                        class=move || if store.active_dm_call.get() == Some(cid) { "voice-disconnect-btn" } else { "icon-btn ghost" }
                        style=move || if store.active_dm_call.get() == Some(cid) { "width:30px; height:30px;" } else { "color:var(--accent);" }
                        title=move || if store.active_dm_call.get() == Some(cid) { "Aramayı Bitir" } else { "Sesli Ara" }
                        aria-label="Sesli Arama"
                        on:click=move |_| {
                            if store.active_dm_call.get_untracked() == Some(cid) {
                                leave_dm_call(store, cid);
                            } else {
                                join_dm_call(store, cid);
                            }
                        }
                    >
                        {move || if store.active_dm_call.get() == Some(cid) {
                            view! {
                                <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
                                    <path d="M10.68 13.31a16 16 0 0 0 3.41 2.6l1.27-1.27a2 2 0 0 1 2.11-.45 12.84 12.84 0 0 0 2.81.7 2 2 0 0 1 1.72 2v3a2 2 0 0 1-2.18 2 19.79 19.79 0 0 1-8.63-3.07 19.42 19.42 0 0 1-3.33-2.67m-2.67-3.34a19.79 19.79 0 0 1-3.07-8.63A2 2 0 0 1 4.11 2h3a2 2 0 0 1 2 1.72 12.84 12.84 0 0 0 .7 2.81 2 2 0 0 1-.45 2.11L8.09 9.91"/>
                                    <line x1="22" y1="2" x2="2" y2="22"/>
                                </svg>
                            }.into_any()
                        } else {
                            view! {
                                <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
                                    <path d="M22 16.92v3a2 2 0 0 1-2.18 2 19.79 19.79 0 0 1-8.63-3.07 19.5 19.5 0 0 1-6-6 19.79 19.79 0 0 1-3.07-8.67A2 2 0 0 1 4.11 2h3a2 2 0 0 1 2 1.72 12.84 12.84 0 0 0 .7 2.81 2 2 0 0 1-.45 2.11L8.09 9.91a16 16 0 0 0 6 6l1.27-1.27a2 2 0 0 1 2.11-.45 12.84 12.84 0 0 0 2.81.7A2 2 0 0 1 22 16.92z"/>
                                </svg>
                            }.into_any()
                        }}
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

        <div
            class="center-body chat-scroll"
            node_ref=body_ref
            on:scroll=move |_| {
                if let Some(el) = body_ref.get_untracked() {
                    let elem: &web_sys::Element = el.as_ref();
                    show_scroll_bottom.set(voice_bridge::isScrolledUp(elem));
                }
            }
            on:dragover=move |ev: web_sys::DragEvent| ev.prevent_default()
            on:drop=on_drop
        >
            <div class="message-list">
                {move || error.get().map(|e| view! { <div class="error-banner">{e}</div> })}
                {move || {
                    let me_id_memo = Memo::new(move |_| store.current_user.get().map(|u| u.id));
                    let my_avatar_memo = Memo::new(move |_| store.current_user.get().and_then(|u| u.avatar_url));
                    let me_id = me_id_memo.get();
                    let visible_limit = RwSignal::new(80_usize);
                    view! {
                        {move || {
                            let total = store.messages.get().len();
                            let lim = visible_limit.get();
                            (total > lim).then(|| view! {
                                <div style="display:flex; justify-content:center; padding:8px 0;">
                                    <button
                                        class="btn btn-surface btn-sm"
                                        on:click=move |_| visible_limit.update(|v| *v += 80)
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
                                let my_username = store.current_user.get_untracked().map(|u| u.username);
                                let is_mentioned = !is_deleted
                                    && my_username
                                        .as_deref()
                                        .map(|un| message_mentions_user(&orig_content, un))
                                        .unwrap_or(false);
                                let is_just_sent = just_sent_ids.get_untracked().contains(&msg_id);
                                let row_class = match (is_just_sent, is_mentioned) {
                                    (true, true) => "message-row msg-send-anim message-row-mention",
                                    (true, false) => "message-row msg-send-anim",
                                    (false, true) => "message-row message-row-mention",
                                    (false, false) => "message-row",
                                };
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

                                let sender_avatar_click = msg.sender.clone();
                                let sender_name_click = msg.sender.clone();
                                view! {
                                    {date_header.map(|d| view! {
                                        <div class="date-divider">
                                            <span class="date-divider-line"></span>
                                            <span class="date-divider-label">{d}</span>
                                            <span class="date-divider-line"></span>
                                        </div>
                                    })}
                                    <div class=row_class>
                                        <div
                                            class="avatar"
                                            style="cursor:pointer;"
                                            title="Profili görüntüle"
                                            on:click=move |_| {
                                                mention_profile_status.set(None);
                                                mention_profile_target.set(Some(sender_avatar_click.clone()));
                                            }
                                        >
                                            {move || {
                                                let url_opt = if is_mine {
                                                    my_avatar_memo.get().or_else(|| fallback_avatar.clone())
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
                                                <span
                                                    class="message-author"
                                                    style="cursor:pointer;"
                                                    title="Profili görüntüle"
                                                    on:click=move |_| {
                                                        mention_profile_status.set(None);
                                                        mention_profile_target.set(Some(sender_name_click.clone()));
                                                    }
                                                >{msg.sender.display_name}</span>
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
                                                                let now = chrono::Utc::now();
                                                                let cache_key = conversation_id.or(channel_id);
                                                                editing_id.set(None);
                                                                store.messages.update(|l| {
                                                                    if let Some(m) = l.iter_mut().find(|m| m.id == msg_id) {
                                                                        m.content = new_c.clone();
                                                                        m.edited_at = Some(now);
                                                                    }
                                                                });
                                                                if let Some(k) = cache_key {
                                                                    store.message_cache.update(|c| {
                                                                        if let Some(l) = c.get_mut(&k) {
                                                                            if let Some(m) = l.iter_mut().find(|m| m.id == msg_id) {
                                                                                m.content = new_c.clone();
                                                                                m.edited_at = Some(now);
                                                                            }
                                                                        }
                                                                    });
                                                                }
                                                                spawn_local(async move {
                                                                    match api::edit_message(msg_id, new_c).await {
                                                                        Ok(updated) => {
                                                                            store.messages.update(|l| if let Some(x) = l.iter_mut().find(|m| m.id == msg_id) { *x = updated.clone(); });
                                                                            if let Some(k) = cache_key {
                                                                                store.message_cache.update(|c| {
                                                                                    if let Some(l) = c.get_mut(&k) {
                                                                                        if let Some(x) = l.iter_mut().find(|m| m.id == msg_id) { *x = updated; }
                                                                                    }
                                                                                });
                                                                            }
                                                                        }
                                                                        Err(e) => store.show_toast(true, e),
                                                                    }
                                                                });
                                                            }>"Kaydet"</button>
                                                            <button class="btn btn-surface btn-sm" on:click=move |_| editing_id.set(None)>"İptal"</button>
                                                        </div>
                                                    }.into_any()
                                                } else if is_deleted {
                                                    view! { <div style="color:var(--text-secondary); font-style:italic;">"[Mesaj silindi]"</div> }.into_any()
                                                } else {
                                                    render_message_content(&body_content, my_username.as_deref(), on_mention_click).into_any()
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
                                                        let cache_key = conversation_id.or(channel_id);
                                                        view! {
                                                            <button class=cls on:click=move |_| {
                                                                toggle_reaction_optimistic(store, cache_key, msg_id, emoji.clone());
                                                            }>{format!("{} {}", r.emoji, r.count)}</button>
                                                        }
                                                    }).collect_view()}
                                                </div>
                                            })}

                                            {(!is_deleted).then(|| {
                                                let cache_key = conversation_id.or(channel_id);
                                                view! {
                                                <div class="message-actions">
                                                    <button class="btn btn-sm" on:click=move |_| reply_to.set(Some(msg_id))>"Yanıtla"</button>
                                                    <button class="btn btn-sm" on:click=move |_| {
                                                        toggle_reaction_optimistic(store, cache_key, msg_id, "👍".into());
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
                                            }})}
                                            {move || failed_messages.get().get(&msg_id).cloned().map(|(retry_req, err_text)| {
                                                let cache_key = conversation_id.or(channel_id);
                                                view! {
                                                    <div style="display:flex; align-items:center; gap:8px; margin-top:4px; font-size:12px; color:var(--danger);">
                                                        <span>{format!("Gönderilemedi: {err_text}")}</span>
                                                        <button
                                                            type="button"
                                                            class="btn btn-surface btn-sm"
                                                            style="padding:2px 8px; font-size:11.5px;"
                                                            on:click=move |_| dispatch_send(msg_id, retry_req.clone())
                                                        >"Tekrar dene"</button>
                                                        <button
                                                            type="button"
                                                            class="btn btn-ghost btn-sm"
                                                            style="padding:2px 6px; font-size:11.5px; color:var(--text-secondary);"
                                                            on:click=move |_| {
                                                                failed_messages.update(|m| { m.remove(&msg_id); });
                                                                store.messages.update(|l| l.retain(|m| m.id != msg_id));
                                                                if let Some(k) = cache_key {
                                                                    store.message_cache.update(|c| {
                                                                        if let Some(l) = c.get_mut(&k) {
                                                                            l.retain(|m| m.id != msg_id);
                                                                        }
                                                                    });
                                                                }
                                                            }
                                                        >"Kaldır"</button>
                                                    </div>
                                                }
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

        {move || show_scroll_bottom.get().then(|| view! {
            <div class="scroll-bottom-wrap">
                <button
                    type="button"
                    class="scroll-bottom-btn"
                    on:click=move |_| {
                        if let Some(el) = body_ref.get_untracked() {
                            let elem: &web_sys::Element = el.as_ref();
                            voice_bridge::scrollToBottom(elem);
                        }
                        show_scroll_bottom.set(false);
                    }
                >
                    <span>"En son mesaja git"</span>
                    <svg width="13" height="13" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
                        <path d="M8 3v10"/>
                        <path d="M3.5 8.5L8 13l4.5-4.5"/>
                    </svg>
                </button>
            </div>
        })}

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
            <div style="position:relative;">
                {move || {
                    let cands = mention_candidates();
                    (!cands.is_empty()).then(|| {
                        let sel = mention_idx.get().min(cands.len().saturating_sub(1));
                        view! {
                            <div class="mention-popup">
                                {cands.into_iter().enumerate().map(|(i, (at_pos, _q, u))| {
                                    let uname = u.username.clone();
                                    let dname = u.display_name.clone();
                                    let initial = dname.chars().next().unwrap_or('U').to_uppercase().to_string();
                                    let cls = if i == sel { "mention-item active" } else { "mention-item" };
                                    view! {
                                        <button
                                            type="button"
                                            class=cls
                                            on:mousedown=move |ev: web_sys::MouseEvent| {
                                                ev.prevent_default();
                                                apply_mention(at_pos, uname.clone());
                                            }
                                        >
                                            <span class="mention-avatar">{initial}</span>
                                            <strong>{dname}</strong>
                                            <span style="color:var(--text-secondary); font-size:12px;">{format!("@{}", u.username)}</span>
                                        </button>
                                    }
                                }).collect_view()}
                            </div>
                        }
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
                        node_ref=composer_input_ref
                        class="composer-input"
                        type="text"
                        placeholder="Bir mesaj yaz... (@etiketle, sürükle & bırak)"
                        prop:value=move || draft.get()
                        on:keydown=move |ev: web_sys::KeyboardEvent| {
                            let cands = mention_candidates();
                            if cands.is_empty() {
                                return;
                            }
                            let key = ev.key();
                            if key == "ArrowDown" {
                                ev.prevent_default();
                                mention_idx.update(|i| *i = (*i + 1) % cands.len());
                            } else if key == "ArrowUp" {
                                ev.prevent_default();
                                mention_idx.update(|i| *i = if *i == 0 { cands.len() - 1 } else { *i - 1 });
                            } else if key == "Tab" || key == "Enter" {
                                ev.prevent_default();
                                let sel = mention_idx.get_untracked().min(cands.len() - 1);
                                let (at_pos, _q, u) = &cands[sel];
                                apply_mention(*at_pos, u.username.clone());
                            } else if key == "Escape" {
                                mention_idx.set(0);
                            }
                        }
                        on:input=move |ev| {
                            let val = event_target_value(&ev);
                            draft.set(val.clone());
                            mention_idx.set(0);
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
                    <button
                        class=move || if send_anim.get() { "btn btn-primary btn-send-icon btn-send-anim" } else { "btn btn-primary btn-send-icon" }
                        type="submit"
                        title="Gönder"
                        aria-label="Gönder"
                    >
                        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" style="width:17px; height:17px;">
                            <path d="M3.714 3.048a.498.498 0 0 0-.683.627l2.843 7.627a2 2 0 0 1 0 1.396l-2.842 7.627a.498.498 0 0 0 .682.627l18-8.5a.5.5 0 0 0 0-.904z"/>
                            <path d="M6 12h16"/>
                        </svg>
                    </button>
                </div>
            </div>
        </form>

        <crate::screens::friends_screens::UserProfileModal
            store=store
            target=mention_profile_target
            status_msg=mention_profile_status
        />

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
