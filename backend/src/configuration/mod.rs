use std::env;

#[derive(Debug, Clone)]
pub struct AppConfig {
    pub app_host: String,
    pub app_port: u16,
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
    pub stun_url: String,
    pub turn_url: String,
    pub turn_username: String,
    pub turn_password: String,
}

impl AppConfig {
    pub fn from_env() -> Result<Self, String> {
        Ok(Self {
            app_host: env::var("APP_HOST").unwrap_or_else(|_| "0.0.0.0".into()),
            app_port: env::var("APP_PORT")
                .unwrap_or_else(|_| "8080".into())
                .parse()
                .map_err(|e| format!("Invalid APP_PORT: {e}"))?,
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
            stun_url: env::var("STUN_URL").unwrap_or_else(|_| "stun:localhost:3478".into()),
            turn_url: env::var("TURN_URL").unwrap_or_else(|_| "turn:localhost:3478".into()),
            turn_username: env::var("TURN_USERNAME").unwrap_or_else(|_| "voices_turn".into()),
            turn_password: env::var("TURN_PASSWORD")
                .unwrap_or_else(|_| "voices_turn_password_change_me".into()),
        })
    }
}
