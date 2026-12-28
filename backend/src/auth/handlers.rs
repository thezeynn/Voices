use std::time::Duration;

use axum::extract::{ConnectInfo, Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::Json;
use serde::Deserialize;
use std::net::SocketAddr;
use uuid::Uuid;
use validator::Validate;
use voices_shared::{
    AuthResponse, LoginRequest, RefreshTokenRequest, RegisterRequest, SessionInfo,
    UsernameAvailabilityResponse,
};

use crate::auth::services;
use crate::error::{AppError, AppResult};
use crate::middleware::{check_rate_limit, AuthUser};
use crate::AppState;

#[derive(Debug, Deserialize)]
pub struct UsernameQuery {
    pub username: String,
}

pub async fn register(
    State(state): State<AppState>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Json(req): Json<RegisterRequest>,
) -> AppResult<(StatusCode, Json<AuthResponse>)> {
    check_rate_limit(
        &state,
        &format!("register:{}", addr.ip()),
        10,
        Duration::from_secs(60),
    )?;
    req.validate()
        .map_err(|e| AppError::BadRequest(e.to_string()))?;

    let ua = headers
        .get(axum::http::header::USER_AGENT)
        .and_then(|v| v.to_str().ok())
        .map(String::from);

    let res = services::register(&state, req, Some(addr.ip().to_string()), ua).await?;
    Ok((StatusCode::CREATED, Json(res)))
}

pub async fn login(
    State(state): State<AppState>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Json(req): Json<LoginRequest>,
) -> AppResult<Json<AuthResponse>> {
    check_rate_limit(
        &state,
        &format!("login:{}", addr.ip()),
        20,
        Duration::from_secs(60),
    )?;
    req.validate()
        .map_err(|e| AppError::BadRequest(e.to_string()))?;

    let ua = headers
        .get(axum::http::header::USER_AGENT)
        .and_then(|v| v.to_str().ok())
        .map(String::from);

    let res = services::login(&state, req, Some(addr.ip().to_string()), ua).await?;
    Ok(Json(res))
}

pub async fn refresh(
    State(state): State<AppState>,
    Json(req): Json<RefreshTokenRequest>,
) -> AppResult<Json<AuthResponse>> {
    let res = services::refresh_session(&state, &req.refresh_token).await?;
    Ok(Json(res))
}

pub async fn logout(State(state): State<AppState>, auth: AuthUser) -> AppResult<StatusCode> {
    state.session_cache.remove(&auth.session_id);
    services::revoke_session(&state.db, auth.user_id, auth.session_id).await?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn username_available(
    State(state): State<AppState>,
    Query(q): Query<UsernameQuery>,
) -> AppResult<Json<UsernameAvailabilityResponse>> {
    let available = services::is_username_available(&state.db, &q.username).await?;
    Ok(Json(UsernameAvailabilityResponse {
        username: q.username,
        available,
    }))
}

pub async fn list_sessions(
    State(state): State<AppState>,
    auth: AuthUser,
) -> AppResult<Json<Vec<SessionInfo>>> {
    let sessions = services::list_sessions(&state.db, auth.user_id, auth.session_id).await?;
    Ok(Json(sessions))
}

pub async fn revoke_session(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(session_id): Path<Uuid>,
) -> AppResult<StatusCode> {
    state.session_cache.remove(&session_id);
    services::revoke_session(&state.db, auth.user_id, session_id).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Debug, Deserialize)]
pub struct GoogleCallbackQuery {
    pub code: Option<String>,
    pub state: Option<String>,
    pub error: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct GooglePollQuery {
    pub state: String,
}

pub async fn google_url(State(state): State<AppState>) -> AppResult<Json<serde_json::Value>> {
    let (url, oauth_state) = services::build_google_auth_url(&state)?;
    Ok(Json(serde_json::json!({ "url": url, "state": oauth_state })))
}

pub async fn google_callback(
    State(state): State<AppState>,
    Query(q): Query<GoogleCallbackQuery>,
) -> axum::response::Html<String> {
    if let Some(err) = q.error {
        return axum::response::Html(format!(
            "<html><body style='font-family:sans-serif;background:#0d0f13;color:#f2f4f8;padding:40px;text-align:center'><h2>Google Giriş İptal Edildi</h2><p>{err}</p></body></html>"
        ));
    }
    let (Some(code), Some(oauth_state)) = (q.code, q.state) else {
        return axum::response::Html(
            "<html><body style='font-family:sans-serif;background:#0d0f13;color:#f2f4f8;padding:40px;text-align:center'><h2>Eksik parametre</h2></body></html>".into()
        );
    };
    match services::complete_google_oauth(&state, &code, &oauth_state).await {
        Ok(_) => axum::response::Html(
            "<html><body style='font-family:sans-serif;background:#0d0f13;color:#22ff66;padding:40px;text-align:center'><h2>Giriş Başarılı!</h2><p style='color:#f2f4f8'>Bu pencereyi kapatıp Voices uygulamasına dönebilirsiniz.</p><script>setTimeout(()=>window.close(),1200)</script></body></html>".into()
        ),
        Err(e) => axum::response::Html(format!(
            "<html><body style='font-family:sans-serif;background:#0d0f13;color:#f23f43;padding:40px;text-align:center'><h2>Giriş Başarısız</h2><p style='color:#f2f4f8'>{e:?}</p></body></html>"
        )),
    }
}

pub async fn google_poll(
    State(state): State<AppState>,
    Query(q): Query<GooglePollQuery>,
) -> AppResult<Json<serde_json::Value>> {
    if let Some(entry) = state.oauth_states.get(&q.state) {
        if let Some(auth) = entry.value().clone() {
            drop(entry);
            state.oauth_states.remove(&q.state);
            return Ok(Json(serde_json::json!({ "ready": true, "auth": auth })));
        }
        return Ok(Json(serde_json::json!({ "ready": false })));
    }
    Err(crate::error::AppError::NotFound("OAuth state not found".into()))
}
