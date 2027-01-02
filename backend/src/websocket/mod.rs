use std::collections::HashMap;

use axum::extract::ws::{Message, WebSocket};
use axum::extract::{Query, State, WebSocketUpgrade};
use axum::response::IntoResponse;
use dashmap::DashMap;
use futures_util::{SinkExt, StreamExt};
use serde::Deserialize;
use tokio::sync::mpsc;
use uuid::Uuid;
use voices_shared::{PresenceStatus, WsEvent};

use crate::error::AppError;
use crate::middleware::verify_access_token;
use crate::AppState;

type ConnId = Uuid;

#[derive(Default)]
pub struct WsHub {
    /// user_id -> map of conn_id -> sender (supports multiple active sessions per user)
    connections: DashMap<Uuid, HashMap<ConnId, mpsc::UnboundedSender<WsEvent>>>,
}

impl WsHub {
    pub fn new() -> Self {
        Self {
            connections: DashMap::new(),
        }
    }

    pub fn register(&self, user_id: Uuid) -> (ConnId, mpsc::UnboundedReceiver<WsEvent>) {
        let conn_id = Uuid::new_v4();
        let (tx, rx) = mpsc::unbounded_channel();
        self.connections
            .entry(user_id)
            .or_default()
            .insert(conn_id, tx);
        (conn_id, rx)
    }

    pub fn unregister(&self, user_id: Uuid, conn_id: ConnId) -> bool {
        let mut became_offline = false;
        if let Some(mut entry) = self.connections.get_mut(&user_id) {
            entry.remove(&conn_id);
            if entry.is_empty() {
                became_offline = true;
            }
        }
        if became_offline {
            self.connections.remove(&user_id);
        }
        became_offline
    }

    pub fn is_connected(&self, user_id: Uuid) -> bool {
        self.connections
            .get(&user_id)
            .map(|m| !m.is_empty())
            .unwrap_or(false)
    }

    pub fn send_to_user(&self, user_id: Uuid, event: &WsEvent) {
        if let Some(conns) = self.connections.get(&user_id) {
            for tx in conns.values() {
                let _ = tx.send(event.clone());
            }
        }
    }

    pub fn send_to_users(&self, user_ids: &[Uuid], event: &WsEvent) {
        for &uid in user_ids {
            self.send_to_user(uid, event);
        }
    }

    pub fn broadcast_all(&self, event: &WsEvent) {
        for entry in self.connections.iter() {
            for tx in entry.value().values() {
                let _ = tx.send(event.clone());
            }
        }
    }
}

#[derive(Debug, Deserialize)]
pub struct WsQuery {
    pub token: String,
}

pub async fn ws_handler(
    ws: WebSocketUpgrade,
    Query(query): Query<WsQuery>,
    State(state): State<AppState>,
) -> Result<impl IntoResponse, AppError> {
    let auth = verify_access_token(&state, &query.token).await?;
    Ok(ws.on_upgrade(move |socket| handle_socket(socket, state, auth.user_id, auth.username)))
}

async fn handle_socket(socket: WebSocket, state: AppState, user_id: Uuid, username: String) {
    let (mut ws_sender, mut ws_receiver) = socket.split();
    let (conn_id, mut rx) = state.ws_hub.register(user_id);

    // Restore preferred_status (dnd/invisible) if set, otherwise default to online
    let _ = sqlx::query(
        r#"
        UPDATE user_presence
        SET status = COALESCE(preferred_status, 'online'),
            last_seen_at = NOW(),
            updated_at = NOW()
        WHERE user_id = $1
        "#,
    )
    .bind(user_id)
    .execute(&state.db)
    .await;

    if let Ok(Some((status_str, custom_status))) = sqlx::query_as::<_, (String, String)>(
        "SELECT status, custom_status FROM user_presence WHERE user_id = $1",
    )
    .bind(user_id)
    .fetch_optional(&state.db)
    .await
    {
        let status = PresenceStatus::from_str_lossy(&status_str);
        if status != PresenceStatus::Invisible {
            broadcast_presence_to_peers(
                &state,
                user_id,
                WsEvent::UserOnline {
                    user_id,
                    status,
                    custom_status,
                },
            )
            .await;
        }
    }

    let send_task = tokio::spawn(async move {
        while let Some(event) = rx.recv().await {
            if let Ok(json) = serde_json::to_string(&event) {
                if ws_sender.send(Message::Text(json.into())).await.is_err() {
                    break;
                }
            }
        }
    });

    let state_clone = state.clone();
    let recv_task = tokio::spawn(async move {
        while let Some(Ok(msg)) = ws_receiver.next().await {
            match msg {
                Message::Text(text) => {
                    if let Ok(event) = serde_json::from_str::<WsEvent>(&text) {
                        handle_client_event(&state_clone, user_id, &username, event).await;
                    }
                }
                Message::Close(_) => break,
                _ => {}
            }
        }
    });

    tokio::select! {
        _ = send_task => {},
        _ = recv_task => {},
    }

    let became_offline = state.ws_hub.unregister(user_id, conn_id);
    if became_offline {
        let _ = sqlx::query(
            "UPDATE user_presence SET status = 'offline', last_seen_at = NOW(), updated_at = NOW() WHERE user_id = $1",
        )
        .bind(user_id)
        .execute(&state.db)
        .await;

        broadcast_presence_to_peers(&state, user_id, WsEvent::UserOffline { user_id }).await;

        // Clean up any active voice sessions if the user disconnected without leaving cleanly
        if let Ok(left_channels) = sqlx::query_scalar::<_, Uuid>(
            "UPDATE voice_sessions SET left_at = NOW() WHERE user_id = $1 AND left_at IS NULL RETURNING channel_id",
        )
        .bind(user_id)
        .fetch_all(&state.db)
        .await
        {
            for channel_id in left_channels {
                if let Ok(group_id) =
                    sqlx::query_scalar::<_, Uuid>("SELECT group_id FROM channels WHERE id = $1")
                        .bind(channel_id)
                        .fetch_one(&state.db)
                        .await
                {
                    if let Ok(members) =
                        crate::groups::repositories::list_group_member_ids(&state.db, group_id)
                            .await
                    {
                        state.ws_hub.send_to_users(
                            &members,
                            &WsEvent::VoiceUserLeft {
                                channel_id,
                                user_id,
                            },
                        );
                    }
                }
            }
        }

        // Clean up any active screen shares for this user
        let mut stopped_scopes = Vec::new();
        for mut entry in state.screen_sharers.iter_mut() {
            let before = entry.value().len();
            entry.value_mut().retain(|(uid, _)| *uid != user_id);
            if entry.value().len() != before {
                stopped_scopes.push(*entry.key());
            }
        }
        state.screen_sharers.retain(|_, list| !list.is_empty());
        for scope_id in stopped_scopes {
            state.screen_viewers.remove(&(scope_id, user_id));
            broadcast_screenshare_event(
                &state,
                Some(scope_id),
                Some(scope_id),
                &WsEvent::ScreenShareStopped {
                    channel_id: Some(scope_id),
                    conversation_id: Some(scope_id),
                    user_id,
                },
            )
            .await;
        }

        // Remove disconnecting user from any streams they were watching
        let mut updated_viewer_streams = Vec::new();
        for mut entry in state.screen_viewers.iter_mut() {
            let before = entry.value().len();
            entry.value_mut().retain(|&vid| vid != user_id);
            if entry.value().len() != before {
                updated_viewer_streams.push(*entry.key());
            }
        }
        state.screen_viewers.retain(|_, list| !list.is_empty());
        for (scope_id, target_uid) in updated_viewer_streams {
            broadcast_screen_viewers(&state, Some(scope_id), Some(scope_id), scope_id, target_uid)
                .await;
        }
    }
}

async fn handle_client_event(state: &AppState, user_id: Uuid, username: &str, event: WsEvent) {
    match event {
        WsEvent::Ping => {
            state.ws_hub.send_to_user(user_id, &WsEvent::Pong);
        }
        WsEvent::TypingStart {
            conversation_id,
            channel_id,
        } => {
            let out = WsEvent::UserTyping {
                user_id,
                username: username.to_string(),
                conversation_id,
                channel_id,
            };
            if let Some(conv_id) = conversation_id {
                if let Ok(members) = sqlx::query_scalar::<_, Uuid>(
                    "SELECT user_id FROM conversation_members WHERE conversation_id = $1 AND user_id <> $2",
                )
                .bind(conv_id)
                .bind(user_id)
                .fetch_all(&state.db)
                .await
                {
                    state.ws_hub.send_to_users(&members, &out);
                }
            } else if let Some(chan_id) = channel_id {
                if let Ok(members) = sqlx::query_scalar::<_, Uuid>(
                    r#"
                    SELECT gm.user_id FROM group_members gm
                    JOIN channels c ON c.group_id = gm.group_id
                    WHERE c.id = $1 AND gm.user_id <> $2
                    "#,
                )
                .bind(chan_id)
                .bind(user_id)
                .fetch_all(&state.db)
                .await
                {
                    state.ws_hub.send_to_users(&members, &out);
                }
            }
        }
        WsEvent::VoiceSpeakingUpdate {
            channel_id,
            is_speaking,
        } => {
            if let Ok(Some((is_muted, is_deafened))) = sqlx::query_as::<_, (bool, bool)>(
                r#"
                UPDATE voice_sessions
                SET is_speaking = $1
                WHERE channel_id = $2 AND user_id = $3 AND left_at IS NULL
                RETURNING is_muted, is_deafened
                "#,
            )
            .bind(is_speaking)
            .bind(channel_id)
            .bind(user_id)
            .fetch_optional(&state.db)
            .await
            {
                if let Ok(members) = sqlx::query_scalar::<_, Uuid>(
                    r#"
                    SELECT gm.user_id FROM group_members gm
                    JOIN channels c ON c.group_id = gm.group_id
                    WHERE c.id = $1
                    "#,
                )
                .bind(channel_id)
                .fetch_all(&state.db)
                .await
                {
                    state.ws_hub.send_to_users(
                        &members,
                        &WsEvent::VoiceSpeaking {
                            channel_id,
                            user_id,
                            is_muted,
                            is_deafened,
                            is_speaking,
                        },
                    );
                }
            }
        }
        WsEvent::UserPoke {
            target_user_id,
            message,
        } => {
            if target_user_id == user_id {
                return;
            }
            if let Ok(from_user) =
                crate::users::repositories::get_user_summary(&state.db, user_id, false).await
            {
                let clean_msg = message
                    .map(|m| m.trim().chars().take(120).collect::<String>())
                    .filter(|m| !m.is_empty());
                state.ws_hub.send_to_user(
                    target_user_id,
                    &WsEvent::UserPoked {
                        from_user,
                        message: clean_msg,
                    },
                );
            }
        }
        WsEvent::ScreenShareStart {
            channel_id,
            conversation_id,
            mode,
        } => {
            let Some(scope_id) = channel_id.or(conversation_id) else {
                return;
            };
            let clean_mode = if mode == "game" { "game" } else { "desktop" }.to_string();
            {
                let mut entry = state.screen_sharers.entry(scope_id).or_default();
                entry.retain(|(uid, _)| *uid != user_id);
                entry.push((user_id, clean_mode.clone()));
            }
            if let Ok(user) =
                crate::users::repositories::get_user_summary(&state.db, user_id, false).await
            {
                broadcast_screenshare_event(
                    state,
                    channel_id,
                    conversation_id,
                    &WsEvent::ScreenShareStarted {
                        channel_id,
                        conversation_id,
                        user,
                        mode: clean_mode,
                    },
                )
                .await;
            }
        }
        WsEvent::ScreenShareStop {
            channel_id,
            conversation_id,
        } => {
            let Some(scope_id) = channel_id.or(conversation_id) else {
                return;
            };
            if let Some(mut entry) = state.screen_sharers.get_mut(&scope_id) {
                entry.retain(|(uid, _)| *uid != user_id);
            }
            state.screen_sharers.retain(|_, list| !list.is_empty());
            state.screen_viewers.remove(&(scope_id, user_id));
            broadcast_screenshare_event(
                state,
                channel_id,
                conversation_id,
                &WsEvent::ScreenShareStopped {
                    channel_id,
                    conversation_id,
                    user_id,
                },
            )
            .await;
        }
        WsEvent::ScreenShareWatch {
            channel_id,
            conversation_id,
            target_user_id,
        } => {
            let Some(scope_id) = channel_id.or(conversation_id) else {
                return;
            };
            let mut prev_targets = Vec::new();
            for mut entry in state.screen_viewers.iter_mut() {
                let (s_id, t_id) = *entry.key();
                if s_id == scope_id && t_id != target_user_id {
                    let before = entry.value().len();
                    entry.value_mut().retain(|&vid| vid != user_id);
                    if entry.value().len() != before {
                        prev_targets.push(t_id);
                    }
                }
            }
            {
                let mut entry = state.screen_viewers.entry((scope_id, target_user_id)).or_default();
                if !entry.contains(&user_id) {
                    entry.push(user_id);
                }
            }
            state.screen_viewers.retain(|_, list| !list.is_empty());
            for prev_t in prev_targets {
                broadcast_screen_viewers(state, channel_id, conversation_id, scope_id, prev_t)
                    .await;
            }
            broadcast_screen_viewers(state, channel_id, conversation_id, scope_id, target_user_id)
                .await;
        }
        WsEvent::ScreenShareUnwatch {
            channel_id,
            conversation_id,
            target_user_id,
        } => {
            let Some(scope_id) = channel_id.or(conversation_id) else {
                return;
            };
            let mut changed = false;
            if let Some(mut entry) = state.screen_viewers.get_mut(&(scope_id, target_user_id)) {
                let before = entry.len();
                entry.retain(|&vid| vid != user_id);
                changed = entry.len() != before;
            }
            state.screen_viewers.retain(|_, list| !list.is_empty());
            if changed {
                broadcast_screen_viewers(state, channel_id, conversation_id, scope_id, target_user_id)
                    .await;
            }
        }
        _ => {}
    }
}

async fn broadcast_screen_viewers(
    state: &AppState,
    channel_id: Option<Uuid>,
    conversation_id: Option<Uuid>,
    scope_id: Uuid,
    target_user_id: Uuid,
) {
    let viewer_ids: Vec<Uuid> = state
        .screen_viewers
        .get(&(scope_id, target_user_id))
        .map(|v| v.clone())
        .unwrap_or_default();
    let mut viewers = Vec::with_capacity(viewer_ids.len());
    for vid in viewer_ids {
        if let Ok(u) = crate::users::repositories::get_user_summary(&state.db, vid, false).await {
            viewers.push(u);
        }
    }
    broadcast_screenshare_event(
        state,
        channel_id,
        conversation_id,
        &WsEvent::ScreenShareViewers {
            channel_id,
            conversation_id,
            target_user_id,
            viewers,
        },
    )
    .await;
}

async fn broadcast_screenshare_event(
    state: &AppState,
    channel_id: Option<Uuid>,
    conversation_id: Option<Uuid>,
    event: &WsEvent,
) {
    if let Some(cid) = channel_id {
        if let Ok(group_id) =
            sqlx::query_scalar::<_, Uuid>("SELECT group_id FROM channels WHERE id = $1")
                .bind(cid)
                .fetch_one(&state.db)
                .await
        {
            if let Ok(members) =
                crate::groups::repositories::list_group_member_ids(&state.db, group_id).await
            {
                state.ws_hub.send_to_users(&members, event);
                return;
            }
        }
    }
    if let Some(conv_id) = conversation_id {
        if let Ok(members) = sqlx::query_scalar::<_, Uuid>(
            "SELECT user_id FROM conversation_members WHERE conversation_id = $1",
        )
        .bind(conv_id)
        .fetch_all(&state.db)
        .await
        {
            state.ws_hub.send_to_users(&members, event);
        }
    }
}

pub async fn broadcast_presence_to_peers(state: &AppState, user_id: Uuid, event: WsEvent) {
    // Notify friends and shared group members
    let peers: Vec<Uuid> = sqlx::query_scalar(
        r#"
        SELECT DISTINCT peer_id FROM (
            SELECT CASE WHEN user_a_id = $1 THEN user_b_id ELSE user_a_id END AS peer_id
            FROM friendships WHERE user_a_id = $1 OR user_b_id = $1
            UNION
            SELECT gm2.user_id AS peer_id
            FROM group_members gm1
            JOIN group_members gm2 ON gm1.group_id = gm2.group_id
            WHERE gm1.user_id = $1 AND gm2.user_id <> $1
        ) sub
        "#,
    )
    .bind(user_id)
    .fetch_all(&state.db)
    .await
    .unwrap_or_default();

    state.ws_hub.send_to_users(&peers, &event);
}
