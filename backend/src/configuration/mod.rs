use std::env;

#[derive(Debug, Clone)]
pub struct AppConfig {
    pub app_env: String,
    pub app_host: String,
    pub app_port: u16,
    pub cors_allowed_origins: Vec<String>,
    pub database_url: String,
    pub jwt_access_secret: String,
    pub jwt_refresh_secret: String,
    pub jwt_access_ttl_seconds: i64,
    pub jwt_refresh_ttl_seconds: i64,
    pub storage_backend: String,
    pub local_storage_path: String,
    pub max_upload_size_bytes: usize,
    pub livekit_url: String,
    pub livekit_public_url: String,
    pub livekit_api_key: String,
    pub livekit_api_secret: String,
    pub agora_app_id: String,
    pub agora_app_certificate: String,
    pub agora_screen_app_id: String,
    pub agora_screen_app_certificate: String,
    pub daily_api_key: String,
    pub daily_domain: String,
    pub stun_url: String,
    pub turn_url: String,
    pub turn_username: String,
    pub turn_password: String,
}

impl AppConfig {
    pub fn from_env() -> Result<Self, String> {
        let cors_allowed_origins = env::var("CORS_ALLOWED_ORIGINS")
            .unwrap_or_default()
            .split(',')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();

        Ok(Self {
            app_env: env::var("APP_ENV").unwrap_or_else(|_| "development".into()),
            app_host: env::var("APP_HOST").unwrap_or_else(|_| "0.0.0.0".into()),
            app_port: env::var("APP_PORT")
                .unwrap_or_else(|_| "8080".into())
                .parse()
                .map_err(|e| format!("Invalid APP_PORT: {e}"))?,
            cors_allowed_origins,
            database_url: env::var("DATABASE_URL")
                .unwrap_or_else(|_| "postgres://voices:voices_dev_password_change_me@localhost:5432/voices".into()),
            jwt_access_secret: env::var("JWT_ACCESS_SECRET")
                .unwrap_or_else(|_| "dev_access_secret_replace_with_32_plus_random_bytes_in_prod".into()),
            jwt_refresh_secret: env::var("JWT_REFRESH_SECRET")
                .unwrap_or_else(|_| "dev_refresh_secret_replace_with_32_plus_random_bytes_in_prod".into()),
            jwt_access_ttl_seconds: env::var("JWT_ACCESS_TTL_SECONDS")
                .unwrap_or_else(|_| "900".into())
                .parse()
                .unwrap_or(900),
            jwt_refresh_ttl_seconds: env::var("JWT_REFRESH_TTL_SECONDS")
                .unwrap_or_else(|_| "2592000".into())
                .parse()
                .unwrap_or(2_592_000),
            storage_backend: env::var("STORAGE_BACKEND").unwrap_or_else(|_| "local".into()),
            local_storage_path: env::var("LOCAL_STORAGE_PATH")
                .unwrap_or_else(|_| "./data/uploads".into()),
            max_upload_size_bytes: env::var("MAX_UPLOAD_SIZE_BYTES")
                .unwrap_or_else(|_| "26214400".into())
                .parse()
                .unwrap_or(26_214_400),
            livekit_url: env::var("LIVEKIT_URL").unwrap_or_else(|_| "ws://localhost:7880".into()),
            livekit_public_url: env::var("LIVEKIT_PUBLIC_URL")
                .unwrap_or_else(|_| "ws://localhost:7880".into()),
            livekit_api_key: env::var("LIVEKIT_API_KEY").unwrap_or_else(|_| "devkey".into()),
            livekit_api_secret: env::var("LIVEKIT_API_SECRET")
                .unwrap_or_else(|_| "secret_dev_livekit_key_replace_in_production_32chars".into()),
            agora_app_id: env::var("AGORA_APP_ID").unwrap_or_default(),
            agora_app_certificate: env::var("AGORA_APP_CERTIFICATE").unwrap_or_default(),
            agora_screen_app_id: env::var("AGORA_SCREEN_APP_ID").unwrap_or_default(),
            agora_screen_app_certificate: env::var("AGORA_SCREEN_APP_CERTIFICATE").unwrap_or_default(),
            daily_api_key: env::var("DAILY_API_KEY").unwrap_or_default(),
            daily_domain: env::var("DAILY_DOMAIN").unwrap_or_default(),
            stun_url: env::var("STUN_URL").unwrap_or_else(|_| "stun:localhost:3478".into()),
            turn_url: env::var("TURN_URL").unwrap_or_else(|_| "turn:localhost:3478".into()),
            turn_username: env::var("TURN_USERNAME").unwrap_or_else(|_| "voices_turn".into()),
            turn_password: env::var("TURN_PASSWORD")
                .unwrap_or_else(|_| "voices_turn_password_change_me".into()),
        })
    }

    /// Rejects insecure development defaults when running in production mode.
    pub fn validate_for_env(&self) -> Result<(), String> {
        let is_prod = self.app_env.eq_ignore_ascii_case("production")
            || self.app_env.eq_ignore_ascii_case("prod");
        if !is_prod {
            return Ok(());
        }

        if self.jwt_access_secret.starts_with("dev_") || self.jwt_access_secret.len() < 32 {
            return Err("JWT_ACCESS_SECRET must be at least 32 non-default chars in production".into());
        }
        if self.jwt_refresh_secret.starts_with("dev_") || self.jwt_refresh_secret.len() < 32 {
            return Err(
                "JWT_REFRESH_SECRET must be at least 32 non-default chars in production".into(),
            );
        }
        if self.livekit_api_secret.starts_with("secret_dev_") || self.livekit_api_secret.len() < 32
        {
            return Err(
                "LIVEKIT_API_SECRET must be at least 32 non-default chars in production".into(),
            );
        }
        if self.database_url.contains("voices_dev_password_change_me") {
            return Err("DATABASE_URL must not use the default development password in production".into());
        }
        Ok(())
    }
}
