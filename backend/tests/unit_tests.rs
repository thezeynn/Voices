use uuid::Uuid;
use voices_backend::auth::services::{
    generate_refresh_token, hash_password, hash_token, validate_password_strength,
    validate_username, verify_password,
};
use voices_backend::configuration::AppConfig;
use voices_backend::files::services::{validate_extension, validate_file_content};
use voices_backend::voice::services::generate_livekit_token;
use voices_backend::websocket::WsHub;
use voices_shared::{PresenceStatus, WsEvent};

#[test]
fn test_argon2_password_hashing_and_verification() {
    let pw = "VoicesSecure99!";
    let hash = hash_password(pw).expect("hashing should succeed");
    assert_ne!(hash, pw);
    assert!(verify_password(pw, &hash));
    assert!(!verify_password("WrongPassword1", &hash));
}

#[test]
fn test_password_strength_and_username_validation() {
    assert!(validate_password_strength("short1").is_err());
    assert!(validate_password_strength("onlyletters").is_err());
    assert!(validate_password_strength("12345678").is_err());
    assert!(validate_password_strength("ValidPass1").is_ok());

    assert!(validate_username("ab").is_err());
    assert!(validate_username("bad user!").is_err());
    assert!(validate_username("alice_dev-01").is_ok());
}

#[test]
fn test_refresh_token_generation_and_hashing() {
    let t1 = generate_refresh_token();
    let t2 = generate_refresh_token();
    assert_ne!(t1, t2);
    assert_eq!(t1.len(), 96);
    assert_eq!(hash_token(&t1), hash_token(&t1));
    assert_ne!(hash_token(&t1), hash_token(&t2));
}

#[test]
fn test_file_extension_validation() {
    for valid in ["photo.png", "doc.pdf", "sheet.xlsx", "archive.zip", "note.txt", "img.WEBP"] {
        assert!(validate_extension(valid).is_ok(), "Expected {valid} to be valid");
    }
    for invalid in ["malware.exe", "script.bat", "payload.sh", "noext"] {
        assert!(validate_extension(invalid).is_err(), "Expected {invalid} to be rejected");
    }
}

#[test]
fn test_livekit_jwt_generation() {
    let uid = Uuid::new_v4();
    let token = generate_livekit_token(
        "devkey",
        "secret_dev_livekit_key_replace_in_production_32chars",
        uid,
        "Alice",
        "voices-channel-test",
    )
    .expect("LiveKit token should generate");
    assert_eq!(token.split('.').count(), 3);
}

#[tokio::test]
async fn test_websocket_hub_multi_session_routing() {
    let hub = WsHub::new();
    let user_a = Uuid::new_v4();
    let user_b = Uuid::new_v4();

    let (conn_a1, mut rx_a1) = hub.register(user_a);
    let (conn_a2, mut rx_a2) = hub.register(user_a);
    let (_conn_b1, mut rx_b1) = hub.register(user_b);

    assert!(hub.is_connected(user_a));
    assert!(hub.is_connected(user_b));

    hub.send_to_user(
        user_a,
        &WsEvent::UserOnline {
            user_id: user_a,
            status: PresenceStatus::Online,
            custom_status: "Testing".into(),
        },
    );

    assert!(rx_a1.try_recv().is_ok());
    assert!(rx_a2.try_recv().is_ok());
    assert!(rx_b1.try_recv().is_err());

    // Unregistering one session keeps user_a connected
    assert!(!hub.unregister(user_a, conn_a1));
    assert!(hub.is_connected(user_a));

    // Unregistering last session marks user_a offline
    assert!(hub.unregister(user_a, conn_a2));
    assert!(!hub.is_connected(user_a));
}

#[test]
fn test_file_magic_byte_validation() {
    assert!(validate_file_content("png", &[0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00]).is_ok());
    assert!(validate_file_content("pdf", b"%PDF-1.7\n...").is_ok());
    assert!(validate_file_content("txt", b"hello voices").is_ok());

    // Spoofed executable disguised as PNG or TXT
    assert!(validate_file_content("png", b"MZ\x90\x00fake_exe").is_err());
    assert!(validate_file_content("txt", b"MZ\x90\x00fake_exe").is_err());
    assert!(validate_file_content("txt", b"abc\x00def").is_err());
    assert!(validate_file_content("png", &[]).is_err());
}

#[test]
fn test_production_config_validation() {
    let mut cfg = AppConfig::from_env().expect("default config should load");
    cfg.app_env = "development".into();
    assert!(cfg.validate_for_env().is_ok());

    cfg.app_env = "production".into();
    cfg.jwt_access_secret = "dev_access_secret_replace_with_32_plus_random_bytes_in_prod".into();
    assert!(cfg.validate_for_env().is_err());

    cfg.jwt_access_secret = "prod_access_secret_with_at_least_32_random_characters_1".into();
    cfg.jwt_refresh_secret = "prod_refresh_secret_with_at_least_32_random_characters_2".into();
    cfg.livekit_api_secret = "prod_livekit_secret_with_at_least_32_random_characters_3".into();
    cfg.database_url = "postgres://voices:strong_real_password@db.example.com:5432/voices".into();
    assert!(cfg.validate_for_env().is_ok());
}
