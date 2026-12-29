use chrono::{DateTime, Utc};
use jsonwebtoken::{encode, EncodingKey, Header};
use serde::Serialize;
use sqlx::{FromRow, PgPool};
use uuid::Uuid;
use voices_shared::{JoinVoiceResponse, UpdateVoiceStateRequest, VoiceParticipantDto, WsEvent};

use crate::error::{AppError, AppResult};
use crate::groups::repositories as group_repo;
use crate::users::repositories as user_repo;
use crate::AppState;

#[derive(Debug, Serialize)]
struct LiveKitVideoGrant {
    #[serde(rename = "roomJoin")]
    room_join: bool,
    room: String,
    #[serde(rename = "canPublish")]
    can_publish: bool,
    #[serde(rename = "canSubscribe")]
    can_subscribe: bool,
    #[serde(rename = "canPublishData")]
    can_publish_data: bool,
}

#[derive(Debug, Serialize)]
struct LiveKitClaims {
    iss: String,
    sub: String,
    name: String,
    nbf: usize,
    exp: usize,
    video: LiveKitVideoGrant,
}

#[derive(Debug, FromRow)]
struct VoiceRow {
    user_id: Uuid,
    is_muted: bool,
    is_deafened: bool,
    is_speaking: bool,
    joined_at: DateTime<Utc>,
}

pub fn generate_livekit_token(
    api_key: &str,
    api_secret: &str,
    user_id: Uuid,
    display_name: &str,
    room_name: &str,
) -> AppResult<String> {
    let now = Utc::now().timestamp() as usize;
    let claims = LiveKitClaims {
        iss: api_key.to_string(),
        sub: user_id.to_string(),
        name: display_name.to_string(),
        nbf: now.saturating_sub(10),
        exp: now + 3600 * 6,
        video: LiveKitVideoGrant {
            room_join: true,
            room: room_name.to_string(),
            can_publish: true,
            can_subscribe: true,
            can_publish_data: true,
        },
    };

    encode(
        &Header::default(),
        &claims,
        &EncodingKey::from_secret(api_secret.as_bytes()),
    )
    .map_err(|e| AppError::Internal(format!("Failed generating LiveKit token: {e}")))
}

async fn ensure_voice_channel(db: &PgPool, channel_id: Uuid, user_id: Uuid) -> AppResult<Uuid> {
    let row: Option<(Uuid, String)> =
        sqlx::query_as("SELECT group_id, channel_type FROM channels WHERE id = $1")
            .bind(channel_id)
            .fetch_optional(db)
            .await?;

    let (group_id, channel_type) =
        row.ok_or_else(|| AppError::NotFound("Channel not found".into()))?;
    if channel_type != "voice" {
        return Err(AppError::BadRequest("Channel is not a voice channel".into()));
    }
    group_repo::ensure_group_member(db, group_id, user_id).await?;
    Ok(group_id)
}

pub async fn join_voice(
    state: &AppState,
    user_id: Uuid,
    channel_id: Uuid,
) -> AppResult<JoinVoiceResponse> {
    let group_id = ensure_voice_channel(&state.db, channel_id, user_id).await?;
    let room_name = format!("voices-channel-{channel_id}");

    // Leave any previous active voice sessions for this user
    let prev_channels: Vec<Uuid> = sqlx::query_scalar(
        "UPDATE voice_sessions SET left_at = NOW() WHERE user_id = $1 AND left_at IS NULL AND channel_id <> $2 RETURNING channel_id",
    )
    .bind(user_id)
    .bind(channel_id)
    .fetch_all(&state.db)
    .await?;

    for prev_chan in prev_channels {
        if let Ok(prev_group) = sqlx::query_scalar::<_, Uuid>("SELECT group_id FROM channels WHERE id = $1")
            .bind(prev_chan)
            .fetch_one(&state.db)
            .await
        {
            if let Ok(members) = group_repo::list_group_member_ids(&state.db, prev_group).await {
                state.ws_hub.send_to_users(
                    &members,
                    &WsEvent::VoiceUserLeft {
                        channel_id: prev_chan,
                        user_id,
                    },
                );
            }
        }
    }

    let joined_at: DateTime<Utc> = sqlx::query_scalar(
        r#"
        INSERT INTO voice_sessions (channel_id, user_id, livekit_room)
        VALUES ($1, $2, $3)
        ON CONFLICT (channel_id, user_id) WHERE left_at IS NULL
        DO UPDATE SET livekit_room = EXCLUDED.livekit_room
        RETURNING joined_at
        "#,
    )
    .bind(channel_id)
    .bind(user_id)
    .bind(&room_name)
    .fetch_one(&state.db)
    .await?;

    let user = user_repo::get_user_summary(&state.db, user_id, false).await?;
    let token = generate_livekit_token(
        &state.config.livekit_api_key,
        &state.config.livekit_api_secret,
        user_id,
        &user.display_name,
        &room_name,
    )?;

    let participant = VoiceParticipantDto {
        user,
        is_muted: false,
        is_deafened: false,
        is_speaking: false,
        joined_at,
    };

    let members = group_repo::list_group_member_ids(&state.db, group_id).await?;
    state.ws_hub.send_to_users(
        &members,
        &WsEvent::VoiceUserJoined {
            channel_id,
            participant,
        },
    );

    let participants = fetch_active_participants(&state.db, channel_id).await?;
    Ok(JoinVoiceResponse {
        channel_id,
        livekit_url: state.config.livekit_public_url.clone(),
        livekit_room: room_name,
        token,
        stun_url: state.config.stun_url.clone(),
        turn_url: state.config.turn_url.clone(),
        turn_username: state.config.turn_username.clone(),
        turn_password: state.config.turn_password.clone(),
        participants,
    })
}

pub async fn leave_voice(state: &AppState, user_id: Uuid, channel_id: Uuid) -> AppResult<()> {
    let group_id = ensure_voice_channel(&state.db, channel_id, user_id).await?;
    sqlx::query(
        "UPDATE voice_sessions SET left_at = NOW() WHERE channel_id = $1 AND user_id = $2 AND left_at IS NULL",
    )
    .bind(channel_id)
    .bind(user_id)
    .execute(&state.db)
    .await?;

    let members = group_repo::list_group_member_ids(&state.db, group_id).await?;
    state.ws_hub.send_to_users(
        &members,
        &WsEvent::VoiceUserLeft {
            channel_id,
            user_id,
        },
    );
    Ok(())
}

pub async fn update_voice_state(
    state: &AppState,
    user_id: Uuid,
    channel_id: Uuid,
    req: UpdateVoiceStateRequest,
) -> AppResult<()> {
    let group_id = ensure_voice_channel(&state.db, channel_id, user_id).await?;
    let row: Option<(bool, bool, bool)> = sqlx::query_as(
        r#"
        UPDATE voice_sessions
        SET is_muted = COALESCE($3, is_muted),
            is_deafened = COALESCE($4, is_deafened),
            is_speaking = COALESCE($5, is_speaking)
        WHERE channel_id = $1 AND user_id = $2 AND left_at IS NULL
        RETURNING is_muted, is_deafened, is_speaking
        "#,
    )
    .bind(channel_id)
    .bind(user_id)
    .bind(req.is_muted)
    .bind(req.is_deafened)
    .bind(req.is_speaking)
    .fetch_optional(&state.db)
    .await?;

    if let Some((is_muted, is_deafened, is_speaking)) = row {
        let members = group_repo::list_group_member_ids(&state.db, group_id).await?;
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
    Ok(())
}

pub async fn list_participants(
    db: &PgPool,
    user_id: Uuid,
    channel_id: Uuid,
) -> AppResult<Vec<VoiceParticipantDto>> {
    ensure_voice_channel(db, channel_id, user_id).await?;
    fetch_active_participants(db, channel_id).await
}

async fn fetch_active_participants(
    db: &PgPool,
    channel_id: Uuid,
) -> AppResult<Vec<VoiceParticipantDto>> {
    let rows = sqlx::query_as::<_, VoiceRow>(
        "SELECT user_id, is_muted, is_deafened, is_speaking, joined_at FROM voice_sessions WHERE channel_id = $1 AND left_at IS NULL ORDER BY joined_at ASC",
    )
    .bind(channel_id)
    .fetch_all(db)
    .await?;

    let mut out = Vec::with_capacity(rows.len());
    for r in rows {
        let user = user_repo::get_user_summary(db, r.user_id, false).await?;
        out.push(VoiceParticipantDto {
            user,
            is_muted: r.is_muted,
            is_deafened: r.is_deafened,
            is_speaking: r.is_speaking,
            joined_at: r.joined_at,
        });
    }
    Ok(out)
}

async fn get_dm_peer_id(db: &PgPool, conversation_id: Uuid, user_id: Uuid) -> AppResult<Uuid> {
    let members: Vec<Uuid> = sqlx::query_scalar(
        "SELECT user_id FROM conversation_members WHERE conversation_id = $1",
    )
    .bind(conversation_id)
    .fetch_all(db)
    .await?;

    if !members.contains(&user_id) {
        return Err(AppError::Forbidden(
            "You are not a member of this conversation".into(),
        ));
    }
    let peer_id = members
        .into_iter()
        .find(|&id| id != user_id)
        .unwrap_or(user_id);
    Ok(peer_id)
}

pub async fn join_dm_call(
    state: &AppState,
    user_id: Uuid,
    conversation_id: Uuid,
) -> AppResult<JoinVoiceResponse> {
    let peer_id = get_dm_peer_id(&state.db, conversation_id, user_id).await?;
    let room_name = format!("voices-dm-{conversation_id}");
    let user = user_repo::get_user_summary(&state.db, user_id, false).await?;
    let token = generate_livekit_token(
        &state.config.livekit_api_key,
        &state.config.livekit_api_secret,
        user_id,
        &user.display_name,
        &room_name,
    )?;

    if peer_id != user_id {
        let is_answering = state
            .dm_calls
            .get(&conversation_id)
            .map(|caller| *caller != user_id)
            .unwrap_or(false);
        if is_answering {
            state.ws_hub.send_to_user(
                peer_id,
                &WsEvent::CallAccepted {
                    conversation_id,
                    user_id,
                },
            );
        } else {
            state.dm_calls.insert(conversation_id, user_id);
            state.ws_hub.send_to_user(
                peer_id,
                &WsEvent::IncomingCall {
                    conversation_id,
                    caller: user.clone(),
                },
            );
        }
    }

    Ok(JoinVoiceResponse {
        channel_id: conversation_id,
        livekit_url: state.config.livekit_public_url.clone(),
        livekit_room: room_name,
        token,
        stun_url: state.config.stun_url.clone(),
        turn_url: state.config.turn_url.clone(),
        turn_username: state.config.turn_username.clone(),
        turn_password: state.config.turn_password.clone(),
        participants: vec![VoiceParticipantDto {
            user,
            is_muted: false,
            is_deafened: false,
            is_speaking: false,
            joined_at: Utc::now(),
        }],
    })
}

pub async fn leave_dm_call(
    state: &AppState,
    user_id: Uuid,
    conversation_id: Uuid,
) -> AppResult<()> {
    state.dm_calls.remove(&conversation_id);
    let peer_id = get_dm_peer_id(&state.db, conversation_id, user_id).await?;
    if peer_id != user_id {
        state.ws_hub.send_to_user(
            peer_id,
            &WsEvent::CallEnded {
                conversation_id,
                user_id,
            },
        );
    }
    Ok(())
}
