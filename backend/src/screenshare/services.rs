use uuid::Uuid;
use voices_shared::{ScreenShareParticipantDto, ScreenShareTokenResponse};

use crate::conversations::repositories as conv_repo;
use crate::error::{AppError, AppResult};
use crate::groups::repositories as group_repo;
use crate::users::repositories as user_repo;
use crate::voice::providers::generate_agora_rtc_token;
use crate::AppState;

fn build_screen_token(
    state: &AppState,
    user_id: Uuid,
    channel_name: String,
) -> AppResult<ScreenShareTokenResponse> {
    let app_id = state.config.agora_screen_app_id.trim();
    if app_id.is_empty() {
        return Err(AppError::Internal(
            "AGORA_SCREEN_APP_ID sunucuda yapılandırılmamış".into(),
        ));
    }
    let cert = state.config.agora_screen_app_certificate.trim();
    let token = if cert.is_empty() {
        String::new()
    } else {
        generate_agora_rtc_token(app_id, cert, &channel_name, &user_id.to_string(), 3600 * 6)?
    };
    Ok(ScreenShareTokenResponse {
        app_id: app_id.to_string(),
        channel_name,
        user_id: user_id.to_string(),
        token,
    })
}

async fn ensure_channel_access(state: &AppState, user_id: Uuid, channel_id: Uuid) -> AppResult<Uuid> {
    let row: Option<(Uuid, String)> =
        sqlx::query_as("SELECT group_id, channel_type FROM channels WHERE id = $1")
            .bind(channel_id)
            .fetch_optional(&state.db)
            .await?;

    let (group_id, channel_type) =
        row.ok_or_else(|| AppError::NotFound("Kanal bulunamadı".into()))?;
    if channel_type != "voice" {
        return Err(AppError::BadRequest(
            "Ekran paylaşımı yalnızca ses kanallarında kullanılabilir".into(),
        ));
    }
    group_repo::ensure_group_member(&state.db, group_id, user_id).await?;
    Ok(group_id)
}

pub async fn issue_channel_screen_token(
    state: &AppState,
    user_id: Uuid,
    channel_id: Uuid,
) -> AppResult<ScreenShareTokenResponse> {
    ensure_channel_access(state, user_id, channel_id).await?;
    build_screen_token(state, user_id, format!("voices-screen-ch-{channel_id}"))
}

pub async fn issue_dm_screen_token(
    state: &AppState,
    user_id: Uuid,
    conversation_id: Uuid,
) -> AppResult<ScreenShareTokenResponse> {
    conv_repo::ensure_member(&state.db, conversation_id, user_id).await?;
    build_screen_token(state, user_id, format!("voices-screen-dm-{conversation_id}"))
}

async fn hydrate_sharers(
    state: &AppState,
    scope_id: Uuid,
) -> Vec<ScreenShareParticipantDto> {
    let entries: Vec<(Uuid, String)> = state
        .screen_sharers
        .get(&scope_id)
        .map(|v| v.clone())
        .unwrap_or_default();

    let mut out = Vec::with_capacity(entries.len());
    for (uid, mode) in entries {
        if let Ok(user) = user_repo::get_user_summary(&state.db, uid, false).await {
            out.push(ScreenShareParticipantDto { user, mode });
        }
    }
    out
}

pub async fn list_channel_active_sharers(
    state: &AppState,
    user_id: Uuid,
    channel_id: Uuid,
) -> AppResult<Vec<ScreenShareParticipantDto>> {
    ensure_channel_access(state, user_id, channel_id).await?;
    Ok(hydrate_sharers(state, channel_id).await)
}

pub async fn list_dm_active_sharers(
    state: &AppState,
    user_id: Uuid,
    conversation_id: Uuid,
) -> AppResult<Vec<ScreenShareParticipantDto>> {
    conv_repo::ensure_member(&state.db, conversation_id, user_id).await?;
    Ok(hydrate_sharers(state, conversation_id).await)
}
