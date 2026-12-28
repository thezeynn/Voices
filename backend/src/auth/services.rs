use argon2::password_hash::rand_core::OsRng;
use argon2::password_hash::SaltString;
use argon2::{Argon2, PasswordHash, PasswordHasher, PasswordVerifier};
use chrono::{DateTime, Duration, Utc};
use jsonwebtoken::{encode, EncodingKey, Header};
use rand::RngCore;
use sha2::{Digest, Sha256};
use sqlx::PgPool;
use uuid::Uuid;
use voices_shared::{AuthResponse, LoginRequest, RegisterRequest, SessionInfo};

use crate::auth::repositories;
use crate::error::{AppError, AppResult};
use crate::middleware::AccessClaims;
use crate::users::repositories as user_repo;
use crate::AppState;

pub fn hash_password(password: &str) -> AppResult<String> {
    let salt = SaltString::generate(&mut OsRng);
    Argon2::default()
        .hash_password(password.as_bytes(), &salt)
        .map(|h| h.to_string())
        .map_err(|e| AppError::Internal(format!("Password hashing failed: {e}")))
}

pub fn verify_password(password: &str, hash: &str) -> bool {
    let Ok(parsed) = PasswordHash::new(hash) else {
        return false;
    };
    Argon2::default()
        .verify_password(password.as_bytes(), &parsed)
        .is_ok()
}

pub fn validate_password_strength(password: &str) -> AppResult<()> {
    if password.len() < 8 {
        return Err(AppError::BadRequest(
            "Password must be at least 8 characters".into(),
        ));
    }
    let has_letter = password.chars().any(|c| c.is_ascii_alphabetic());
    let has_digit = password.chars().any(|c| c.is_ascii_digit());
    if !has_letter || !has_digit {
        return Err(AppError::BadRequest(
            "Password must contain at least one letter and one number".into(),
        ));
    }
    Ok(())
}

pub fn validate_username(username: &str) -> AppResult<()> {
    if username.len() < 3 || username.len() > 32 {
        return Err(AppError::BadRequest(
            "Username must be between 3 and 32 characters".into(),
        ));
    }
    if !username
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '.' || c == '-')
    {
        return Err(AppError::BadRequest(
            "Username may only contain letters, numbers, underscores, dots, and hyphens".into(),
        ));
    }
    Ok(())
}

pub fn generate_refresh_token() -> String {
    let mut bytes = [0u8; 48];
    rand::thread_rng().fill_bytes(&mut bytes);
    hex::encode(bytes)
}

pub fn hash_token(token: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(token.as_bytes());
    hex::encode(hasher.finalize())
}

fn issue_access_token(state: &AppState, user_id: Uuid, session_id: Uuid, username: &str) -> AppResult<String> {
    let now = Utc::now().timestamp() as usize;
    let exp = now + state.config.jwt_access_ttl_seconds as usize;
    let claims = AccessClaims {
        sub: user_id,
        sid: session_id,
        username: username.to_string(),
        iat: now,
        exp,
    };
    encode(
        &Header::default(),
        &claims,
        &EncodingKey::from_secret(state.config.jwt_access_secret.as_bytes()),
    )
    .map_err(|e| AppError::Internal(format!("JWT encode failed: {e}")))
}

pub async fn register(
    state: &AppState,
    req: RegisterRequest,
    ip: Option<String>,
    ua: Option<String>,
) -> AppResult<AuthResponse> {
    let username = req.username.trim().to_string();
    let email = req.email.trim().to_lowercase();
    validate_username(&username)?;
    validate_password_strength(&req.password)?;

    if req.password != req.password_confirm {
        return Err(AppError::BadRequest("Passwords do not match".into()));
    }

    if repositories::find_user_by_username_or_email(&state.db, &username)
        .await?
        .is_some()
    {
        return Err(AppError::Conflict("Username is already taken".into()));
    }
    if repositories::find_user_by_username_or_email(&state.db, &email)
        .await?
        .is_some()
    {
        return Err(AppError::Conflict("Email is already registered".into()));
    }

    let password_hash = hash_password(&req.password)?;
    let display_name = req
        .display_name
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| username.clone());
    if display_name.chars().count() > 24 {
        return Err(AppError::BadRequest(
            "Görünen ad en fazla 24 karakter olabilir".into(),
        ));
    }

    let user_id = repositories::create_user_tx(&state.db, &username, &email, &password_hash, &display_name).await?;

    create_session_response(state, user_id, &username, "Desktop", ip, ua).await
}

pub async fn login(
    state: &AppState,
    req: LoginRequest,
    ip: Option<String>,
    ua: Option<String>,
) -> AppResult<AuthResponse> {
    let identifier = req.identifier.trim();
    let user = repositories::find_user_by_username_or_email(&state.db, identifier)
        .await?
        .ok_or_else(|| AppError::Unauthorized("Invalid credentials".into()))?;

    if !user.is_active || !verify_password(&req.password, &user.password_hash) {
        return Err(AppError::Unauthorized("Invalid credentials".into()));
    }

    let device_name = req.device_name.unwrap_or_else(|| "Desktop".into());
    create_session_response(state, user.id, &user.username, &device_name, ip, ua).await
}

async fn create_session_response(
    state: &AppState,
    user_id: Uuid,
    username: &str,
    device_name: &str,
    ip: Option<String>,
    ua: Option<String>,
) -> AppResult<AuthResponse> {
    let refresh_token = generate_refresh_token();
    let refresh_hash = hash_token(&refresh_token);
    let expires_at = Utc::now() + Duration::seconds(state.config.jwt_refresh_ttl_seconds);

    let session_id = repositories::insert_session(
        &state.db,
        user_id,
        &refresh_hash,
        device_name,
        ip.as_deref(),
        ua.as_deref(),
        expires_at,
    )
    .await?;

    let access_token = issue_access_token(state, user_id, session_id, username)?;
    let user = user_repo::get_user_summary(&state.db, user_id, true).await?;

    Ok(AuthResponse {
        access_token,
        refresh_token,
        expires_in: state.config.jwt_access_ttl_seconds,
        user,
    })
}

pub async fn refresh_session(state: &AppState, refresh_token: &str) -> AppResult<AuthResponse> {
    let old_hash = hash_token(refresh_token);
    let row = repositories::find_active_session_by_hash(&state.db, &old_hash)
        .await?
        .ok_or_else(|| AppError::Unauthorized("Invalid or expired refresh token".into()))?;

    let new_refresh = generate_refresh_token();
    let new_hash = hash_token(&new_refresh);
    let new_expires = Utc::now() + Duration::seconds(state.config.jwt_refresh_ttl_seconds);

    repositories::rotate_session_token(&state.db, row.session_id, &new_hash, new_expires).await?;

    let access_token = issue_access_token(state, row.user_id, row.session_id, &row.username)?;
    let user = user_repo::get_user_summary(&state.db, row.user_id, true).await?;

    Ok(AuthResponse {
        access_token,
        refresh_token: new_refresh,
        expires_in: state.config.jwt_access_ttl_seconds,
        user,
    })
}

pub async fn revoke_session(db: &PgPool, user_id: Uuid, session_id: Uuid) -> AppResult<()> {
    repositories::revoke_session(db, user_id, session_id).await
}

pub async fn is_username_available(db: &PgPool, username: &str) -> AppResult<bool> {
    if validate_username(username.trim()).is_err() {
        return Ok(false);
    }
    let exists = repositories::find_user_by_username_or_email(db, username.trim())
        .await?
        .is_some();
    Ok(!exists)
}

pub async fn list_sessions(
    db: &PgPool,
    user_id: Uuid,
    current_session_id: Uuid,
) -> AppResult<Vec<SessionInfo>> {
    let rows = repositories::list_user_sessions(db, user_id).await?;
    Ok(rows
        .into_iter()
        .map(|r| SessionInfo {
            id: r.id,
            device_name: r.device_name,
            ip_address: r.ip_address,
            created_at: r.created_at,
            last_used_at: r.last_used_at,
            expires_at: r.expires_at,
            is_current: r.id == current_session_id,
        })
        .collect())
}

#[allow(dead_code)]
pub struct SessionRow {
    pub id: Uuid,
    pub device_name: String,
    pub ip_address: Option<String>,
    pub created_at: DateTime<Utc>,
    pub last_used_at: DateTime<Utc>,
    pub expires_at: DateTime<Utc>,
}

fn google_oauth_config() -> AppResult<(String, String, String)> {
    let client_id = std::env::var("GOOGLE_CLIENT_ID")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| {
            AppError::BadRequest(
                "Google ile giriş henüz sunucuda yapılandırılmamış (GOOGLE_CLIENT_ID eksik)".into(),
            )
        })?;
    let client_secret = std::env::var("GOOGLE_CLIENT_SECRET")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| {
            AppError::BadRequest(
                "Google ile giriş henüz sunucuda yapılandırılmamış (GOOGLE_CLIENT_SECRET eksik)"
                    .into(),
            )
        })?;
    let redirect_uri = std::env::var("GOOGLE_REDIRECT_URI")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "https://voices-jhph.onrender.com/api/v1/auth/google/callback".into());
    Ok((client_id, client_secret, redirect_uri))
}

pub fn build_google_auth_url(state: &AppState) -> AppResult<(String, String)> {
    let (client_id, _, redirect_uri) = google_oauth_config()?;
    let oauth_state = Uuid::new_v4().to_string();
    state.oauth_states.insert(oauth_state.clone(), None);

    let mut url = reqwest::Url::parse("https://accounts.google.com/o/oauth2/v2/auth")
        .map_err(|e| AppError::Internal(e.to_string()))?;
    url.query_pairs_mut()
        .append_pair("client_id", &client_id)
        .append_pair("redirect_uri", &redirect_uri)
        .append_pair("response_type", "code")
        .append_pair("scope", "openid email profile")
        .append_pair("state", &oauth_state)
        .append_pair("prompt", "select_account");
    Ok((url.to_string(), oauth_state))
}

#[derive(serde::Deserialize)]
struct GoogleTokenResp {
    access_token: String,
}

#[derive(serde::Deserialize)]
struct GoogleUserInfo {
    email: String,
    name: Option<String>,
    picture: Option<String>,
}

pub async fn complete_google_oauth(
    state: &AppState,
    code: &str,
    oauth_state: &str,
) -> AppResult<()> {
    if !state.oauth_states.contains_key(oauth_state) {
        return Err(AppError::BadRequest("Invalid or expired OAuth state".into()));
    }
    let (client_id, client_secret, redirect_uri) = google_oauth_config()?;
    let client = reqwest::Client::new();

    let token_resp: GoogleTokenResp = client
        .post("https://oauth2.googleapis.com/token")
        .form(&[
            ("code", code),
            ("client_id", client_id.as_str()),
            ("client_secret", client_secret.as_str()),
            ("redirect_uri", redirect_uri.as_str()),
            ("grant_type", "authorization_code"),
        ])
        .send()
        .await
        .map_err(|e| AppError::Internal(format!("Google token request failed: {e}")))?
        .json()
        .await
        .map_err(|e| AppError::Internal(format!("Google token parse failed: {e}")))?;

    let info: GoogleUserInfo = client
        .get("https://www.googleapis.com/oauth2/v2/userinfo")
        .bearer_auth(&token_resp.access_token)
        .send()
        .await
        .map_err(|e| AppError::Internal(format!("Google userinfo failed: {e}")))?
        .json()
        .await
        .map_err(|e| AppError::Internal(format!("Google userinfo parse failed: {e}")))?;

    let email = info.email.trim().to_lowercase();
    let existing = repositories::find_user_by_username_or_email(&state.db, &email).await?;
    let (user_id, username) = if let Some(u) = existing {
        (u.id, u.username)
    } else {
        let raw_prefix: String = email
            .split('@')
            .next()
            .unwrap_or("user")
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '_')
            .take(20)
            .collect();
        let base = if raw_prefix.len() < 3 {
            format!("user_{raw_prefix}")
        } else {
            raw_prefix
        };
        let mut candidate = base.clone();
        let mut suffix = 1u32;
        while repositories::find_user_by_username_or_email(&state.db, &candidate)
            .await?
            .is_some()
        {
            candidate = format!("{base}_{suffix}");
            suffix += 1;
        }
        let random_pw = generate_refresh_token();
        let pw_hash = hash_password(&random_pw)?;
        let display_name: String = info
            .name
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| candidate.clone())
            .chars()
            .take(24)
            .collect();
        let uid = repositories::create_user_tx(&state.db, &candidate, &email, &pw_hash, &display_name)
            .await?;
        if let Some(pic) = info.picture {
            let _ = sqlx::query("UPDATE users SET avatar_url = $1 WHERE id = $2")
                .bind(pic)
                .bind(uid)
                .execute(&state.db)
                .await;
        }
        (uid, candidate)
    };

    let auth = create_session_response(state, user_id, &username, "Google OAuth", None, None).await?;
    state.oauth_states.insert(oauth_state.to_string(), Some(auth));
    Ok(())
}
