use std::cell::RefCell;
use std::collections::VecDeque;
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;
use std::task::{Context, Poll, Waker};

use futures_util::{SinkExt, StreamExt};
use gloo_net::websocket::{futures::WebSocket, Message};
use leptos::prelude::*;
use leptos::task::spawn_local;
use voices_shared::WsEvent;

use crate::api::{self, get_access_token, WS_BASE};
use crate::state::{AppStore, MainScreen};

#[derive(Default)]
struct WsQueueInner {
    items: VecDeque<WsEvent>,
    waker: Option<Waker>,
    closed: bool,
}

#[derive(Clone, Default)]
struct WsQueue {
    inner: Rc<RefCell<WsQueueInner>>,
}

impl WsQueue {
    fn push(&self, ev: WsEvent) {
        let mut inner = self.inner.borrow_mut();
        inner.items.push_back(ev);
        if let Some(w) = inner.waker.take() {
            w.wake();
        }
    }

    fn close(&self) {
        let mut inner = self.inner.borrow_mut();
        inner.closed = true;
        if let Some(w) = inner.waker.take() {
            w.wake();
        }
    }

    fn next_event(&self) -> WsQueueNext {
        WsQueueNext {
            inner: self.inner.clone(),
        }
    }
}

struct WsQueueNext {
    inner: Rc<RefCell<WsQueueInner>>,
}

impl Future for WsQueueNext {
    type Output = Option<WsEvent>;

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        let mut inner = self.inner.borrow_mut();
        if let Some(ev) = inner.items.pop_front() {
            Poll::Ready(Some(ev))
        } else if inner.closed {
            Poll::Ready(None)
        } else {
            inner.waker = Some(cx.waker().clone());
            Poll::Pending
        }
    }
}

thread_local! {
    static WS_TX: RefCell<Option<WsQueue>> = const { RefCell::new(None) };
    static TYPING_GEN: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    static WS_GEN: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

pub fn send_ws_event(ev: WsEvent) {
    WS_TX.with(|tx| {
        if let Some(q) = tx.borrow().as_ref() {
            q.push(ev);
        }
    });
}

pub fn start_ws_loop(store: AppStore) {
    let my_gen = WS_GEN.with(|g| {
        let next = g.get().wrapping_add(1);
        g.set(next);
        next
    });
    spawn_local(async move {
        loop {
            if WS_GEN.with(|g| g.get()) != my_gen || store.current_user.get_untracked().is_none() {
                break;
            }
            let Some(token) = get_access_token() else {
                gloo_timers::future::TimeoutFuture::new(1500).await;
                continue;
            };

            let url = format!("{WS_BASE}?token={token}");
            let Ok(ws) = WebSocket::open(&url) else {
                let _ = api::try_refresh_token().await;
                gloo_timers::future::TimeoutFuture::new(2500).await;
                continue;
            };

            let (mut write, mut read) = ws.split();
            let queue = WsQueue::default();
            let writer_queue = queue.clone();
            WS_TX.with(|cell| *cell.borrow_mut() = Some(queue.clone()));

            // Writer task: forwards queued client events and sends 25s heartbeat pings
            spawn_local(async move {
                loop {
                    let ping_fut = gloo_timers::future::TimeoutFuture::new(25_000);
                    let next_fut = writer_queue.next_event();
                    futures_util::pin_mut!(ping_fut);
                    futures_util::pin_mut!(next_fut);
                    match futures_util::future::select(next_fut, ping_fut).await {
                        futures_util::future::Either::Left((Some(ev), _)) => {
                            if let Ok(json) = serde_json::to_string(&ev) {
                                if write.send(Message::Text(json)).await.is_err() {
                                    break;
                                }
                            }
                        }
                        futures_util::future::Either::Left((None, _)) => break,
                        futures_util::future::Either::Right((_, _)) => {
                            if let Ok(json) = serde_json::to_string(&WsEvent::Ping) {
                                if write.send(Message::Text(json)).await.is_err() {
                                    break;
                                }
                            }
                        }
                    }
                }
            });

            while let Some(msg) = read.next().await {
                if store.current_user.get_untracked().is_none() {
                    break;
                }
                if let Ok(Message::Text(text)) = msg {
                    if let Ok(event) = serde_json::from_str::<WsEvent>(&text) {
                        handle_ws_event(store, event);
                    }
                }
            }

            queue.close();
            WS_TX.with(|cell| *cell.borrow_mut() = None);
            if WS_GEN.with(|g| g.get()) != my_gen || store.current_user.get_untracked().is_none() {
                break;
            }
            let _ = api::try_refresh_token().await;
            gloo_timers::future::TimeoutFuture::new(2000).await;
        }
    });
}

fn message_mentions_user(content: &str, username: &str) -> bool {
    content.split_whitespace().any(|word| {
        if let Some(m) = word.strip_prefix('@') {
            let clean = m.trim_end_matches(|c: char| !c.is_alphanumeric() && c != '_' && c != '-' && c != '.');
            clean.eq_ignore_ascii_case(username)
        } else {
            false
        }
    })
}

fn handle_ws_event(store: AppStore, event: WsEvent) {
    match event {
        WsEvent::MessageCreated(msg) => {
            let me_user = store.current_user.get_untracked();
            let me_id = me_user.as_ref().map(|u| u.id);
            let me_username = me_user.map(|u| u.username);
            if Some(msg.sender.id) == me_id {
                api::adjust_clock_offset(msg.created_at);
            } else if let Some(un) = me_username.as_deref() {
                if msg.deleted_at.is_none()
                    && message_mentions_user(&msg.content, un)
                    && store
                        .settings
                        .get_untracked()
                        .map(|s| s.notify_mentions)
                        .unwrap_or(true)
                {
                    crate::voice_bridge::playMention();
                    crate::voice_bridge::requestAttention();
                }
            }
            if let Some(key) = msg.conversation_id.or(msg.channel_id) {
                store.message_cache.update(|cache| {
                    let list = cache.entry(key).or_default();
                    if let Some(existing) = list.iter_mut().find(|m| m.id == msg.id) {
                        *existing = msg.clone();
                    } else if Some(msg.sender.id) == me_id {
                        if let Some(pos) = list.iter().position(|m| {
                            m.sender.id == msg.sender.id
                                && m.content.trim() == msg.content.trim()
                                && m.id != msg.id
                                && m.edited_at.is_none()
                                && (msg.created_at - m.created_at).num_seconds().abs() < 120
                        }) {
                            list[pos] = msg.clone();
                        } else {
                            list.push(msg.clone());
                        }
                    } else {
                        list.push(msg.clone());
                    }
                    list.sort_by_key(|m| (m.created_at, m.id));
                });
            }
            let screen = store.main_screen.get_untracked();
            let matches_active = match screen {
                MainScreen::DirectMessage(cid) => msg.conversation_id == Some(cid),
                MainScreen::TextChannel { channel_id, .. } => msg.channel_id == Some(channel_id),
                _ => false,
            };
            if matches_active {
                let me_id = store.current_user.get_untracked().map(|u| u.id);
                store.messages.update(|list| {
                    if let Some(existing) = list.iter_mut().find(|m| m.id == msg.id) {
                        *existing = msg.clone();
                    } else if Some(msg.sender.id) == me_id {
                        // Replace optimistic message from current user with server message
                        if let Some(pos) = list.iter().position(|m| {
                            m.sender.id == msg.sender.id
                                && m.content.trim() == msg.content.trim()
                                && m.id != msg.id
                                && m.edited_at.is_none()
                                && (msg.created_at - m.created_at).num_seconds().abs() < 120
                        }) {
                            list[pos] = msg.clone();
                        } else {
                            list.push(msg.clone());
                        }
                    } else {
                        list.push(msg.clone());
                    }
                    list.sort_by_key(|m| (m.created_at, m.id));
                });
            }
            if let Some(cid) = msg.conversation_id {
                let mut found = false;
                store.conversations.update(|convs| {
                    if let Some(c) = convs.iter_mut().find(|c| c.id == cid) {
                        found = true;
                        c.updated_at = msg.created_at;
                        c.last_message = Some(msg.clone());
                        if Some(msg.sender.id) != me_id && !matches_active {
                            c.unread_count += 1;
                        }
                        convs.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
                    }
                });
                if !found {
                    spawn_local(async move {
                        if let Ok(convs) = api::list_conversations().await {
                            store.conversations.set(convs);
                        }
                    });
                }
                if Some(msg.sender.id) != me_id && !matches_active {
                    store.show_toast(false, format!("{} sana mesaj gönderdi", msg.sender.display_name));
                }
            }
            if let Some(chid) = msg.channel_id {
                if Some(msg.sender.id) != me_id && !matches_active {
                    store.active_group.update(|ag| {
                        if let Some(detail) = ag {
                            if let Some(ch) = detail.channels.iter_mut().find(|c| c.id == chid) {
                                ch.unread_count += 1;
                            }
                        }
                    });
                    store.group_cache.update(|cache| {
                        for detail in cache.values_mut() {
                            if let Some(ch) = detail.channels.iter_mut().find(|c| c.id == chid) {
                                ch.unread_count += 1;
                            }
                        }
                    });
                }
            }
            store.typing_indicator.set(None);
        }
        WsEvent::MessageUpdated(msg) => {
            if let Some(key) = msg.conversation_id.or(msg.channel_id) {
                store.message_cache.update(|cache| {
                    if let Some(list) = cache.get_mut(&key) {
                        if let Some(existing) = list.iter_mut().find(|m| m.id == msg.id) {
                            *existing = msg.clone();
                        }
                    }
                });
            }
            store.messages.update(|list| {
                if let Some(existing) = list.iter_mut().find(|m| m.id == msg.id) {
                    *existing = msg;
                }
            });
        }
        WsEvent::MessageDeleted { message_id, .. } => {
            let now = chrono::Utc::now();
            store.message_cache.update(|cache| {
                for list in cache.values_mut() {
                    if let Some(m) = list.iter_mut().find(|m| m.id == message_id) {
                        m.deleted_at = Some(now);
                        m.content.clear();
                        m.attachments.clear();
                    }
                }
            });
            store.messages.update(|list| {
                if let Some(m) = list.iter_mut().find(|m| m.id == message_id) {
                    m.deleted_at = Some(now);
                    m.content.clear();
                    m.attachments.clear();
                }
            });
        }
        WsEvent::UserOnline {
            user_id,
            status,
            custom_status,
        } => {
            store.friends.update(|f| {
                for friend in &mut f.friends {
                    if friend.id == user_id {
                        friend.status = status;
                        friend.custom_status = custom_status.clone();
                    }
                }
            });
            store.conversations.update(|convs| {
                for c in convs {
                    if c.peer.id == user_id {
                        c.peer.status = status;
                        c.peer.custom_status = custom_status.clone();
                    }
                }
            });
            store.active_group.update(|g_opt| {
                if let Some(g) = g_opt {
                    for m in &mut g.members {
                        if m.user.id == user_id {
                            m.user.status = status;
                            m.user.custom_status = custom_status.clone();
                        }
                    }
                }
            });
            store.group_cache.update(|cache| {
                for g in cache.values_mut() {
                    for m in &mut g.members {
                        if m.user.id == user_id {
                            m.user.status = status;
                            m.user.custom_status = custom_status.clone();
                        }
                    }
                }
            });
        }
        WsEvent::UserOffline { user_id } => {
            store.friends.update(|f| {
                for friend in &mut f.friends {
                    if friend.id == user_id {
                        friend.status = voices_shared::PresenceStatus::Offline;
                    }
                }
            });
            store.conversations.update(|convs| {
                for c in convs {
                    if c.peer.id == user_id {
                        c.peer.status = voices_shared::PresenceStatus::Offline;
                    }
                }
            });
            store.active_group.update(|g_opt| {
                if let Some(g) = g_opt {
                    for m in &mut g.members {
                        if m.user.id == user_id {
                            m.user.status = voices_shared::PresenceStatus::Offline;
                        }
                    }
                }
            });
            store.group_cache.update(|cache| {
                for g in cache.values_mut() {
                    for m in &mut g.members {
                        if m.user.id == user_id {
                            m.user.status = voices_shared::PresenceStatus::Offline;
                        }
                    }
                }
            });
        }
        WsEvent::UserTyping {
            user_id,
            username,
            conversation_id,
            channel_id,
        } => {
            if store.current_user.get_untracked().map(|u| u.id) == Some(user_id) {
                return;
            }
            let screen = store.main_screen.get_untracked();
            let active = match screen {
                MainScreen::DirectMessage(cid) => conversation_id == Some(cid),
                MainScreen::TextChannel { channel_id: chid, .. } => channel_id == Some(chid),
                _ => false,
            };
            if active {
                store
                    .typing_indicator
                    .set(Some(format!("{username} yazıyor...")));
                let gen = TYPING_GEN.with(|g| {
                    let next = g.get().wrapping_add(1);
                    g.set(next);
                    next
                });
                spawn_local(async move {
                    gloo_timers::future::TimeoutFuture::new(4000).await;
                    let still_same = TYPING_GEN.with(|g| g.get() == gen);
                    if still_same {
                        store.typing_indicator.set(None);
                    }
                });
            }
        }
        WsEvent::FriendRequested(req) => {
            let sender_name = req.sender.display_name.clone();
            store.friends.update(|f| {
                if !f.incoming_requests.iter().any(|r| r.id == req.id) {
                    f.incoming_requests.insert(0, req);
                }
            });
            store.show_toast(false, format!("{} sana arkadaşlık isteği gönderdi", sender_name));
        }
        WsEvent::FriendAccepted { request_id, friend } => {
            store.friends.update(|f| {
                f.outgoing_requests.retain(|r| r.id != request_id);
                f.incoming_requests.retain(|r| r.id != request_id);
                if !f.friends.iter().any(|u| u.id == friend.id) {
                    f.friends.push(friend);
                }
            });
        }
        WsEvent::FriendRequestRemoved { request_id } => {
            store.friends.update(|f| {
                f.outgoing_requests.retain(|r| r.id != request_id);
                f.incoming_requests.retain(|r| r.id != request_id);
            });
        }
        WsEvent::FriendRemoved { user_id } => {
            store.friends.update(|f| {
                f.friends.retain(|u| u.id != user_id);
                f.incoming_requests.retain(|r| r.sender.id != user_id);
                f.outgoing_requests.retain(|r| r.receiver.id != user_id);
            });
        }
        WsEvent::GroupCreated(group) => {
            let gid = group.id;
            store.groups.update(|g| {
                if !g.iter().any(|x| x.id == gid) {
                    g.push(group);
                }
            });
            spawn_local(async move {
                if let Ok(detail) = api::get_group_detail(gid).await {
                    store.group_cache.update(|c| {
                        c.insert(gid, detail);
                    });
                }
            });
        }
        WsEvent::GroupInvited(inv) => {
            let msg = format!("{} seni '{}' grubuna davet etti", inv.inviter.display_name, inv.group_name);
            store.group_invitations.update(|list| {
                if !list.iter().any(|x| x.id == inv.id) {
                    list.insert(0, inv);
                }
            });
            store.show_toast(false, msg);
        }
        WsEvent::GroupMemberAdded { group_id, user } => {
            let me_id = store.current_user.get_untracked().map(|u| u.id);
            if Some(user.id) == me_id {
                let already_has = store.groups.get_untracked().iter().any(|g| g.id == group_id);
                if !already_has {
                    spawn_local(async move {
                        if let Ok(groups) = api::list_groups().await {
                            store.groups.set(groups);
                        }
                        if let Ok(detail) = api::get_group_detail(group_id).await {
                            store.group_cache.update(|c| {
                                c.insert(group_id, detail);
                            });
                        }
                    });
                }
            }
            let member = voices_shared::GroupMemberDto {
                user,
                role: voices_shared::GroupRole::Member,
                can_manage_channels: false,
                can_invite_members: false,
                can_remove_members: false,
                joined_at: chrono::Utc::now(),
            };
            store.active_group.update(|ag| {
                if let Some(detail) = ag {
                    if detail.group.id == group_id && !detail.members.iter().any(|m| m.user.id == member.user.id) {
                        detail.members.push(member.clone());
                    }
                }
            });
            store.group_cache.update(|c| {
                if let Some(detail) = c.get_mut(&group_id) {
                    if !detail.members.iter().any(|m| m.user.id == member.user.id) {
                        detail.members.push(member);
                    }
                }
            });
        }
        WsEvent::GroupMemberRemoved { group_id, user_id } => {
            let me_id = store.current_user.get_untracked().map(|u| u.id);
            if Some(user_id) == me_id {
                store.groups.update(|g| g.retain(|x| x.id != group_id));
                store.group_cache.update(|c| {
                    c.remove(&group_id);
                });
                if store.active_group.get_untracked().map(|d| d.group.id == group_id).unwrap_or(false) {
                    store.active_group.set(None);
                    store.main_screen.set(MainScreen::Dashboard);
                }
            } else {
                store.active_group.update(|ag| {
                    if let Some(detail) = ag {
                        if detail.group.id == group_id {
                            detail.members.retain(|m| m.user.id != user_id);
                        }
                    }
                });
                store.group_cache.update(|c| {
                    if let Some(detail) = c.get_mut(&group_id) {
                        detail.members.retain(|m| m.user.id != user_id);
                    }
                });
            }
        }
        WsEvent::GroupDeleted { group_id } => {
            store.groups.update(|g| g.retain(|x| x.id != group_id));
            store.group_cache.update(|c| {
                c.remove(&group_id);
            });
            if store
                .active_group
                .get_untracked()
                .map(|d| d.group.id == group_id)
                .unwrap_or(false)
            {
                store.active_group.set(None);
                store.main_screen.set(MainScreen::Dashboard);
            }
        }
        WsEvent::ChannelCreated(channel) => {
            store.active_group.update(|ag| {
                if let Some(detail) = ag {
                    if detail.group.id == channel.group_id
                        && !detail.channels.iter().any(|c| c.id == channel.id)
                    {
                        detail.channels.push(channel.clone());
                    }
                }
            });
            store.group_cache.update(|cache| {
                if let Some(detail) = cache.get_mut(&channel.group_id) {
                    if !detail.channels.iter().any(|c| c.id == channel.id) {
                        detail.channels.push(channel);
                    }
                }
            });
        }
        WsEvent::ChannelUpdated(channel) => {
            store.active_group.update(|ag| {
                if let Some(detail) = ag {
                    if detail.group.id == channel.group_id {
                        if let Some(c) = detail.channels.iter_mut().find(|c| c.id == channel.id) {
                            *c = channel.clone();
                        }
                    }
                }
            });
            store.group_cache.update(|cache| {
                if let Some(detail) = cache.get_mut(&channel.group_id) {
                    if let Some(c) = detail.channels.iter_mut().find(|c| c.id == channel.id) {
                        *c = channel;
                    }
                }
            });
        }
        WsEvent::NotificationCreated(n) => {
            if n.kind != "direct_message" {
                store.notifications.update(|list| list.insert(0, n));
            }
        }
        WsEvent::VoiceUserJoined {
            channel_id,
            participant,
        } => {
            let me_id = store.current_user.get_untracked().map(|u| u.id);
            if Some(participant.user.id) == me_id
                && store.active_voice_channel.get_untracked() != Some(channel_id)
            {
                return;
            }
            store.voice_channel_participants.update(|map| {
                let list = map.entry(channel_id).or_default();
                if !list.iter().any(|x| x.user.id == participant.user.id) {
                    list.push(participant.clone());
                }
            });
            if store.active_voice_channel.get_untracked() == Some(channel_id) {
                let mut newly_joined = false;
                store.voice_participants.update(|p| {
                    if !p.iter().any(|x| x.user.id == participant.user.id) {
                        p.push(participant.clone());
                        newly_joined = true;
                    }
                });
                if newly_joined && Some(participant.user.id) != me_id {
                    crate::voice_bridge::playJoin();
                }
            }
        }
        WsEvent::VoiceUserLeft {
            channel_id,
            user_id,
        } => {
            store.voice_channel_participants.update(|map| {
                if let Some(list) = map.get_mut(&channel_id) {
                    list.retain(|x| x.user.id != user_id);
                }
            });
            if store.active_voice_channel.get_untracked() == Some(channel_id) {
                store
                    .voice_participants
                    .update(|p| p.retain(|x| x.user.id != user_id));
            }
        }
        WsEvent::VoiceSpeaking {
            channel_id,
            user_id,
            is_muted,
            is_deafened,
            is_speaking,
        } => {
            let is_me = store.current_user.get_untracked().map(|u| u.id) == Some(user_id);
            let effective_muted = if is_me {
                store.voice_muted.get_untracked()
            } else {
                is_muted
            };
            let effective_deafened = if is_me {
                store.voice_deafened.get_untracked()
            } else {
                is_deafened
            };
            store.voice_channel_participants.update(|map| {
                if let Some(list) = map.get_mut(&channel_id) {
                    if let Some(p) = list.iter_mut().find(|x| x.user.id == user_id) {
                        p.is_muted = effective_muted;
                        p.is_deafened = effective_deafened;
                        p.is_speaking = is_speaking;
                    }
                }
            });
            if store.active_voice_channel.get_untracked() == Some(channel_id) {
                store.voice_participants.update(|list| {
                    if let Some(p) = list.iter_mut().find(|x| x.user.id == user_id) {
                        p.is_muted = effective_muted;
                        p.is_deafened = effective_deafened;
                        p.is_speaking = is_speaking;
                    }
                });
            }
        }
        WsEvent::IncomingCall {
            conversation_id,
            caller,
        } => {
            if store.active_dm_call.get_untracked() != Some(conversation_id) {
                store.incoming_call.set(Some((conversation_id, caller)));
            }
        }
        WsEvent::CallAccepted {
            conversation_id, ..
        } => {
            if store.active_dm_call.get_untracked() == Some(conversation_id) {
                if let Some(res) = store.pending_dm_call.get_untracked() {
                    store.pending_dm_call.set(None);
                    store.dm_call_accepted.set(None);
                    crate::screens::groups_screens::connect_dm_livekit(store, res);
                } else {
                    store.dm_call_accepted.set(Some(conversation_id));
                }
            }
        }
        WsEvent::CallEnded { conversation_id, .. } => {
            if store
                .incoming_call
                .get_untracked()
                .map(|(cid, _)| cid == conversation_id)
                .unwrap_or(false)
            {
                store.incoming_call.set(None);
            }
            if store.active_dm_call.get_untracked() == Some(conversation_id) {
                store.active_dm_call.set(None);
                store.pending_dm_call.set(None);
                store.voice_status.set("Bağlı değil".into());
                store.voice_muted.set(false);
                store.voice_deafened.set(false);
                store.show_toast(false, "Arama sonlandırıldı.");
                spawn_local(async move {
                    let _ = crate::voice_bridge::leave().await;
                });
            }
        }
        WsEvent::UserPoked { from_user, message } => {
            crate::voice_bridge::playPoke();
            crate::voice_bridge::requestAttention();
            store.incoming_poke.set(Some((from_user, message)));
        }
        WsEvent::VoiceProviderChanged {
            channel_id,
            conversation_id,
            ..
        } => {
            crate::screens::groups_screens::migrate_active_voice(
                store,
                channel_id,
                conversation_id,
            );
        }
        WsEvent::ScreenShareStarted {
            channel_id,
            conversation_id,
            user,
            mode,
        } => {
            let uid = user.id;
            let dto = voices_shared::ScreenShareParticipantDto { user, mode };
            if let Some(cid) = channel_id {
                store.channel_screen_sharers.update(|map| {
                    let list = map.entry(cid).or_default();
                    list.retain(|x| x.user.id != uid);
                    list.push(dto.clone());
                });
            }
            let in_scope = (channel_id.is_some()
                && store.active_voice_channel.get_untracked() == channel_id)
                || (conversation_id.is_some()
                    && store.active_dm_call.get_untracked() == conversation_id);
            if in_scope {
                store.active_screen_sharers.update(|list| {
                    list.retain(|x| x.user.id != uid);
                    list.push(dto);
                });
            }
        }
        WsEvent::ScreenShareStopped {
            channel_id,
            conversation_id,
            user_id,
        } => {
            if let Some(cid) = channel_id {
                store.channel_screen_sharers.update(|map| {
                    if let Some(list) = map.get_mut(&cid) {
                        list.retain(|x| x.user.id != user_id);
                        if list.is_empty() {
                            map.remove(&cid);
                        }
                    }
                });
            }
            let in_scope = (channel_id.is_some()
                && store.active_voice_channel.get_untracked() == channel_id)
                || (conversation_id.is_some()
                    && store.active_dm_call.get_untracked() == conversation_id);
            if in_scope {
                store.active_screen_sharers.update(|list| {
                    list.retain(|x| x.user.id != user_id);
                });
                if store.watching_screen_user.get_untracked() == Some(user_id) {
                    store.watching_screen_user.set(None);
                }
            }
            store.screen_viewers.update(|map| {
                map.remove(&user_id);
            });
        }
        WsEvent::ScreenShareViewers {
            channel_id,
            conversation_id,
            target_user_id,
            viewers,
        } => {
            let in_scope = (channel_id.is_some()
                && store.active_voice_channel.get_untracked() == channel_id)
                || (conversation_id.is_some()
                    && store.active_dm_call.get_untracked() == conversation_id);
            if in_scope {
                store.screen_viewers.update(|map| {
                    if viewers.is_empty() {
                        map.remove(&target_user_id);
                    } else {
                        map.insert(target_user_id, viewers);
                    }
                });
            }
        }
        _ => {}
    }
}
