use axum::extract::State;
use axum::http::StatusCode;
use axum::Json;
use voices_shared::{PresenceStatus, UpdatePresenceRequest, WsEvent};

use crate::error::AppResult;
use crate::middleware::AuthUser;
use crate::websocket::broadcast_presence_to_peers;
use crate::AppState;

pub async fn update_presence(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(req): Json<UpdatePresenceRequest>,
) -> AppResult<StatusCode> {
    let custom = req.custom_status.unwrap_or_default().trim().to_string();
    let status_str = req.status.as_str();
    let preferred: Option<&str> = match req.status {
        PresenceStatus::Dnd => Some("dnd"),
        PresenceStatus::Invisible => Some("invisible"),
        _ => None,
    };

    sqlx::query(
        "UPDATE user_presence SET status = $2, preferred_status = $3, custom_status = $4, last_seen_at = NOW(), updated_at = NOW() WHERE user_id = $1",
    )
    .bind(auth.user_id)
    .bind(status_str)
    .bind(preferred)
    .bind(&custom)
    .execute(&state.db)
    .await?;

    let event = if req.status == PresenceStatus::Invisible || req.status == PresenceStatus::Offline {
        WsEvent::UserOffline {
            user_id: auth.user_id,
        }
    } else {
        WsEvent::UserOnline {
            user_id: auth.user_id,
            status: req.status,
            custom_status: custom,
        }
    };

    broadcast_presence_to_peers(&state, auth.user_id, event).await;
    Ok(StatusCode::NO_CONTENT)
}
