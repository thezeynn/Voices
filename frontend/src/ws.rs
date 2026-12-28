use futures_util::{SinkExt, StreamExt};
use gloo_net::websocket::{futures::WebSocket, Message};
use leptos::prelude::*;
use leptos::task::spawn_local;
use voices_shared::WsEvent;

use crate::api::{get_access_token, WS_BASE};
use crate::state::{AppStore, MainScreen};

pub fn start_ws_loop(store: AppStore) {
    spawn_local(async move {
        loop {
            let Some(token) = get_access_token() else {
                gloo_timers::future::TimeoutFuture::new(1500).await;
                continue;
            };

            let url = format!("{WS_BASE}?token={token}");
            let Ok(ws) = WebSocket::open(&url) else {
                gloo_timers::future::TimeoutFuture::new(3000).await;
                continue;
            };

            let (mut write, mut read) = ws.split();

            // Heartbeat ping every 25s
            let ping_handle = spawn_local(async move {
                loop {
                    gloo_timers::future::TimeoutFuture::new(25_000).await;
                    if let Ok(json) = serde_json::to_string(&WsEvent::Ping) {
                        if write.send(Message::Text(json)).await.is_err() {
                            break;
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

            drop(ping_handle);
            gloo_timers::future::TimeoutFuture::new(2500).await;
        }
    });
}

fn handle_ws_event(store: AppStore, event: WsEvent) {
    match event {
        WsEvent::MessageCreated(msg) => {
            if let Some(key) = msg.conversation_id.or(msg.channel_id) {
                let me_id = store.current_user.get_untracked().map(|u| u.id);
                store.message_cache.update(|cache| {
                    let list = cache.entry(key).or_default();
                    if let Some(existing) = list.iter_mut().find(|m| m.id == msg.id) {
                        *existing = msg.clone();
                    } else if Some(msg.sender.id) == me_id {
                        if let Some(pos) = list.iter().position(|m| {
                            m.sender.id == msg.sender.id
                                && m.content == msg.content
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
                                && m.content == msg.content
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
                });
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
            store.message_cache.update(|cache| {
                for list in cache.values_mut() {
                    list.retain(|m| m.id != message_id);
                }
            });
            store.messages.update(|list| {
                list.retain(|m| m.id != message_id);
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
        }
        WsEvent::UserOffline { user_id } => {
            store.friends.update(|f| {
                for friend in &mut f.friends {
                    if friend.id == user_id {
                        friend.status = voices_shared::PresenceStatus::Offline;
                    }
                }
            });
        }
        WsEvent::UserTyping {
            username,
            conversation_id,
            channel_id,
            ..
        } => {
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
            }
        }
        WsEvent::FriendRequested(req) => {
            store.friends.update(|f| {
                if !f.incoming_requests.iter().any(|r| r.id == req.id) {
                    f.incoming_requests.insert(0, req);
                }
            });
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
        WsEvent::GroupCreated(group) => {
            store.groups.update(|g| {
                if !g.iter().any(|x| x.id == group.id) {
                    g.push(group);
                }
            });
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
            store.notifications.update(|list| list.insert(0, n));
        }
        WsEvent::VoiceUserJoined {
            channel_id,
            participant,
        } => {
            if store.active_voice_channel.get_untracked() == Some(channel_id) {
                store.voice_participants.update(|p| {
                    if !p.iter().any(|x| x.user.id == participant.user.id) {
                        p.push(participant);
                    }
                });
            }
        }
        WsEvent::VoiceUserLeft {
            channel_id,
            user_id,
        } => {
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
            if store.active_voice_channel.get_untracked() == Some(channel_id) {
                store.voice_participants.update(|list| {
                    if let Some(p) = list.iter_mut().find(|x| x.user.id == user_id) {
                        p.is_muted = is_muted;
                        p.is_deafened = is_deafened;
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
        WsEvent::CallEnded { conversation_id, .. } => {
            if store
                .incoming_call
                .get_untracked()
                .map(|(cid, _)| cid == conversation_id)
                .unwrap_or(false)
            {
                store.incoming_call.set(None);
            }
        }
        _ => {}
    }
}
