use std::collections::BTreeMap;
use std::io::Write;

use base64::Engine;
use chrono::Utc;
use flate2::write::ZlibEncoder;
use flate2::Compression;
use hmac::{Hmac, Mac};
use jsonwebtoken::{encode, EncodingKey, Header};
use serde::{Deserialize, Serialize};
use sha2::Sha256;
use sqlx::PgPool;
use uuid::Uuid;

use crate::configuration::AppConfig;
use crate::error::{AppError, AppResult};

type HmacSha256 = Hmac<Sha256>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VoiceProvider {
    LiveKit,
    Agora,
    Daily,
}

impl VoiceProvider {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::LiveKit => "livekit",
            Self::Agora => "agora",
            Self::Daily => "daily",
        }
    }

    pub fn from_str_lossy(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "agora" => Self::Agora,
            "daily" => Self::Daily,
            _ => Self::LiveKit,
        }
    }
}

pub struct VoiceCredentials {
    pub provider: VoiceProvider,
    pub app_id: String,
    pub url: String,
    pub token: String,
}

pub async fn get_active_voice_provider(db: &PgPool) -> VoiceProvider {
    let row: Result<Option<String>, _> =
        sqlx::query_scalar("SELECT active_provider FROM voice_config WHERE id = 1")
            .fetch_optional(db)
            .await;

    match row {
        Ok(Some(val)) => VoiceProvider::from_str_lossy(&val),
        _ => VoiceProvider::LiveKit,
    }
}

pub async fn issue_voice_credentials(
    db: &PgPool,
    config: &AppConfig,
    user_id: Uuid,
    display_name: &str,
    room_name: &str,
) -> AppResult<VoiceCredentials> {
    let provider = get_active_voice_provider(db).await;
    match provider {
        VoiceProvider::LiveKit => {
            let token = generate_livekit_token(
                &config.livekit_api_key,
                &config.livekit_api_secret,
                user_id,
                display_name,
                room_name,
            )?;
            Ok(VoiceCredentials {
                provider,
                app_id: String::new(),
                url: config.livekit_public_url.clone(),
                token,
            })
        }
        VoiceProvider::Agora => {
            if config.agora_app_id.trim().is_empty() {
                return Err(AppError::Internal(
                    "AGORA_APP_ID is not configured on the server".into(),
                ));
            }
            let token = if config.agora_app_certificate.trim().is_empty() {
                String::new()
            } else {
                generate_agora_rtc_token(
                    config.agora_app_id.trim(),
                    config.agora_app_certificate.trim(),
                    room_name,
                    &user_id.to_string(),
                    3600 * 6,
                )?
            };
            Ok(VoiceCredentials {
                provider,
                app_id: config.agora_app_id.trim().to_string(),
                url: String::new(),
                token,
            })
        }
        VoiceProvider::Daily => {
            if config.daily_api_key.trim().is_empty() {
                return Err(AppError::Internal(
                    "DAILY_API_KEY is not configured on the server".into(),
                ));
            }
            let (room_url, token) = create_daily_room_and_token(
                config.daily_api_key.trim(),
                config.daily_domain.trim(),
                room_name,
                user_id,
                display_name,
            )
            .await?;
            Ok(VoiceCredentials {
                provider,
                app_id: String::new(),
                url: room_url,
                token,
            })
        }
    }
}

// --- LiveKit JWT ---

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

// --- Agora AccessToken2 (007) ---

fn pack_uint16(buf: &mut Vec<u8>, v: u16) {
    buf.extend_from_slice(&v.to_le_bytes());
}

fn pack_uint32(buf: &mut Vec<u8>, v: u32) {
    buf.extend_from_slice(&v.to_le_bytes());
}

fn pack_bytes(buf: &mut Vec<u8>, bytes: &[u8]) {
    pack_uint16(buf, bytes.len() as u16);
    buf.extend_from_slice(bytes);
}

fn pack_map_uint32(buf: &mut Vec<u8>, map: &BTreeMap<u16, u32>) {
    pack_uint16(buf, map.len() as u16);
    for (&k, &v) in map {
        pack_uint16(buf, k);
        pack_uint32(buf, v);
    }
}

fn hmac_sha256(key: &[u8], data: &[u8]) -> AppResult<Vec<u8>> {
    let mut mac = HmacSha256::new_from_slice(key)
        .map_err(|e| AppError::Internal(format!("HMAC init failed: {e}")))?;
    mac.update(data);
    Ok(mac.finalize().into_bytes().to_vec())
}

pub fn generate_agora_rtc_token(
    app_id: &str,
    app_certificate: &str,
    channel_name: &str,
    user_account: &str,
    expire_seconds: u32,
) -> AppResult<String> {
    let issue_ts = Utc::now().timestamp().max(0) as u32;
    let salt: u32 = (rand::random::<u32>() % 99_999_999) + 1;

    build_agora_token_007(
        app_id,
        app_certificate,
        channel_name,
        user_account,
        issue_ts,
        expire_seconds,
        salt,
    )
}

fn build_agora_token_007(
    app_id: &str,
    app_certificate: &str,
    channel_name: &str,
    user_account: &str,
    issue_ts: u32,
    expire_seconds: u32,
    salt: u32,
) -> AppResult<String> {
    let mut issue_buf = Vec::with_capacity(4);
    pack_uint32(&mut issue_buf, issue_ts);
    let signing_step1 = hmac_sha256(&issue_buf, app_certificate.as_bytes())?;

    let mut salt_buf = Vec::with_capacity(4);
    pack_uint32(&mut salt_buf, salt);
    let signing_key = hmac_sha256(&salt_buf, &signing_step1)?;

    // ServiceRtc (type = 1)
    let mut privileges = BTreeMap::new();
    privileges.insert(1u16, expire_seconds); // JoinChannel
    privileges.insert(2u16, expire_seconds); // PublishAudioStream
    privileges.insert(3u16, expire_seconds); // PublishVideoStream
    privileges.insert(4u16, expire_seconds); // PublishDataStream

    let mut service_buf = Vec::new();
    pack_uint16(&mut service_buf, 1); // ServiceRtc::kServiceType
    pack_map_uint32(&mut service_buf, &privileges);
    pack_bytes(&mut service_buf, channel_name.as_bytes());
    pack_bytes(&mut service_buf, user_account.as_bytes());

    let mut signing_info = Vec::new();
    pack_bytes(&mut signing_info, app_id.as_bytes());
    pack_uint32(&mut signing_info, issue_ts);
    pack_uint32(&mut signing_info, expire_seconds);
    pack_uint32(&mut signing_info, salt);
    pack_uint16(&mut signing_info, 1); // 1 service
    signing_info.extend_from_slice(&service_buf);

    let signature = hmac_sha256(&signing_key, &signing_info)?;

    let mut raw_payload = Vec::with_capacity(2 + signature.len() + signing_info.len());
    pack_bytes(&mut raw_payload, &signature);
    raw_payload.extend_from_slice(&signing_info);

    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
    encoder
        .write_all(&raw_payload)
        .map_err(|e| AppError::Internal(format!("Agora token compression failed: {e}")))?;
    let compressed = encoder
        .finish()
        .map_err(|e| AppError::Internal(format!("Agora token compression finish failed: {e}")))?;

    let encoded = base64::engine::general_purpose::STANDARD.encode(compressed);
    Ok(format!("007{encoded}"))
}

// --- Daily.co REST API ---

#[derive(Debug, Deserialize)]
struct DailyRoomResponse {
    url: String,
}

#[derive(Debug, Deserialize)]
struct DailyTokenResponse {
    token: String,
}

async fn create_daily_room_and_token(
    api_key: &str,
    domain: &str,
    room_name: &str,
    user_id: Uuid,
    display_name: &str,
) -> AppResult<(String, String)> {
    let client = reqwest::Client::new();
    let auth_header = format!("Bearer {api_key}");

    // 1. Check if room already exists, otherwise create it
    let get_url = format!("https://api.daily.co/v1/rooms/{room_name}");
    let get_resp = client
        .get(&get_url)
        .header("Authorization", &auth_header)
        .send()
        .await
        .map_err(|e| AppError::Internal(format!("Daily room lookup failed: {e}")))?;

    let room_url = if get_resp.status().is_success() {
        let room: DailyRoomResponse = get_resp
            .json()
            .await
            .map_err(|e| AppError::Internal(format!("Daily room JSON parse failed: {e}")))?;
        room.url
    } else {
        let create_resp = client
            .post("https://api.daily.co/v1/rooms")
            .header("Authorization", &auth_header)
            .json(&serde_json::json!({
                "name": room_name,
                "privacy": "private",
                "properties": {
                    "enable_chat": false,
                    "start_video_off": true,
                    "start_audio_off": false
                }
            }))
            .send()
            .await
            .map_err(|e| AppError::Internal(format!("Daily room creation failed: {e}")))?;

        if create_resp.status().is_success() {
            let room: DailyRoomResponse = create_resp
                .json()
                .await
                .map_err(|e| AppError::Internal(format!("Daily room JSON parse failed: {e}")))?;
            room.url
        } else {
            // Handle concurrent room creation race gracefully
            let retry_resp = client
                .get(&get_url)
                .header("Authorization", &auth_header)
                .send()
                .await
                .map_err(|e| AppError::Internal(format!("Daily room retry failed: {e}")))?;
            if retry_resp.status().is_success() {
                let room: DailyRoomResponse = retry_resp.json().await.map_err(|e| {
                    AppError::Internal(format!("Daily room JSON parse failed: {e}"))
                })?;
                room.url
            } else if !domain.is_empty() {
                let clean = domain
                    .trim_start_matches("https://")
                    .trim_start_matches("http://")
                    .trim_end_matches('/');
                format!("https://{clean}/{room_name}")
            } else {
                let body = create_resp.text().await.unwrap_or_default();
                return Err(AppError::Internal(format!(
                    "Daily room creation error: {body}"
                )));
            }
        }
    };

    // 2. Create meeting token
    let exp = Utc::now().timestamp() + 3600 * 6;
    let token_resp = client
        .post("https://api.daily.co/v1/meeting-tokens")
        .header("Authorization", &auth_header)
        .json(&serde_json::json!({
            "properties": {
                "room_name": room_name,
                "user_id": user_id.to_string(),
                "user_name": display_name,
                "start_video_off": true,
                "exp": exp
            }
        }))
        .send()
        .await
        .map_err(|e| AppError::Internal(format!("Daily token request failed: {e}")))?;

    if !token_resp.status().is_success() {
        let body = token_resp.text().await.unwrap_or_default();
        return Err(AppError::Internal(format!(
            "Daily meeting token error: {body}"
        )));
    }

    let token_data: DailyTokenResponse = token_resp
        .json()
        .await
        .map_err(|e| AppError::Internal(format!("Daily token JSON parse failed: {e}")))?;

    Ok((room_url, token_data.token))
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::read::ZlibDecoder;
    use std::io::Read;

    #[test]
    fn agora_token_007_structure_and_signature() {
        let app_id = "970CA35de60c44645bbae8a215061b33";
        let app_cert = "5CFd2fd1755d40ecb72977518be15d3b";
        let token = build_agora_token_007(
            app_id,
            app_cert,
            "voices-channel-test",
            "user-123",
            1_700_000_000,
            21_600,
            123_456,
        )
        .expect("token build");

        assert!(token.starts_with("007"));
        let compressed = base64::engine::general_purpose::STANDARD
            .decode(&token[3..])
            .expect("base64 decode");
        let mut decoder = ZlibDecoder::new(&compressed[..]);
        let mut raw = Vec::new();
        decoder.read_to_end(&mut raw).expect("zlib decompress");

        let sig_len = u16::from_le_bytes([raw[0], raw[1]]) as usize;
        assert_eq!(sig_len, 32);
        let sig = &raw[2..2 + sig_len];
        let signing_info = &raw[2 + sig_len..];

        let mut issue_buf = Vec::new();
        pack_uint32(&mut issue_buf, 1_700_000_000);
        let step1 = hmac_sha256(&issue_buf, app_cert.as_bytes()).unwrap();
        let mut salt_buf = Vec::new();
        pack_uint32(&mut salt_buf, 123_456);
        let key = hmac_sha256(&salt_buf, &step1).unwrap();
        let expected_sig = hmac_sha256(&key, signing_info).unwrap();
        assert_eq!(sig, expected_sig.as_slice());
    }
}
