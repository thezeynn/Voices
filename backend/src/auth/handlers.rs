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
