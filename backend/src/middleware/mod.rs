use std::time::{Duration, Instant};

use axum::extract::FromRequestParts;
use axum::http::request::Parts;
use jsonwebtoken::{decode, DecodingKey, Validation};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::error::AppError;
use crate::AppState;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AccessClaims {
    pub sub: Uuid,
    pub sid: Uuid,
    pub username: String,
    pub exp: usize,
    pub iat: usize,
}

#[derive(Debug, Clone)]
pub struct AuthUser {
    pub user_id: Uuid,
    pub session_id: Uuid,
    pub username: String,
}

impl FromRequestParts<AppState> for AuthUser {
    type Rejection = AppError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let header = parts
            .headers
            .get(axum::http::header::AUTHORIZATION)
            .and_then(|v| v.to_str().ok())
            .ok_or_else(|| AppError::Unauthorized("Missing Authorization header".into()))?;

        let token = header
            .strip_prefix("Bearer ")
            .ok_or_else(|| AppError::Unauthorized("Invalid Authorization scheme".into()))?;

        verify_access_token(state, token).await
    }
}

pub async fn verify_access_token(state: &AppState, token: &str) -> Result<AuthUser, AppError> {
    let data = decode::<AccessClaims>(
        token,
        &DecodingKey::from_secret(state.config.jwt_access_secret.as_bytes()),
        &Validation::default(),
    )
    .map_err(|_| AppError::Unauthorized("Invalid or expired access token".into()))?;

    let now = Instant::now();
    let cached_valid = state
        .session_cache
        .get(&data.claims.sid)
        .map(|entry| entry.0 == data.claims.sub && now.duration_since(entry.1) < Duration::from_secs(60))
        .unwrap_or(false);

    if !cached_valid {
        // Verify session is not revoked or expired in DB
        let active: Option<(Uuid,)> = sqlx::query_as(
            "SELECT id FROM user_sessions WHERE id = $1 AND user_id = $2 AND revoked_at IS NULL AND expires_at > NOW()",
        )
        .bind(data.claims.sid)
        .bind(data.claims.sub)
        .fetch_optional(&state.db)
        .await?;

        if active.is_none() {
            state.session_cache.remove(&data.claims.sid);
            return Err(AppError::Unauthorized("Session revoked or expired".into()));
        }

        state
            .session_cache
            .insert(data.claims.sid, (data.claims.sub, now));
    }

    Ok(AuthUser {
        user_id: data.claims.sub,
        session_id: data.claims.sid,
        username: data.claims.username,
    })
}

/// Simple sliding-window rate limiter keyed by endpoint + actor.
pub fn check_rate_limit(
    state: &AppState,
    key: &str,
    max_requests: usize,
    window: Duration,
) -> Result<(), AppError> {
    let now = Instant::now();
    let mut entry = state.rate_limits.entry(key.to_string()).or_default();
    entry.retain(|t| now.duration_since(*t) < window);
    if entry.len() >= max_requests {
        return Err(AppError::RateLimited(
            "Too many requests; please slow down".into(),
        ));
    }
    entry.push(now);
    Ok(())
}
