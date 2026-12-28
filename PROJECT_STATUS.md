# Project Status (`PROJECT_STATUS.md`)

## Completed Phases (Code & Configuration)
- **Phase 1 — Foundation**: Cargo workspace (`shared`, `backend`, `frontend`, `src-tauri`), `docker-compose.yml` (PostgreSQL 16, LiveKit CE, Coturn, Backend), `.env.example`, `.env`, `migrations/0001_initial_schema.sql` (all 19 normalized tables), local PostgreSQL 16 binaries in `.local-pg/` (for Docker-free local runs).
- **Phase 2 — Authentication & Users**: Argon2id password hashing, JWT access tokens, refresh token rotation, session listing/revocation, username availability check, profile/avatar/email/password/account management, rate-limited username search.
- **Phase 3 — Friend System**: Send/accept/reject/cancel friend requests, remove friend, block/unblock, real-time WebSocket friend events.
- **Phase 4 — Direct Messaging**: 1-on-1 DM conversations, paginated message history, edit/delete/reply, emoji reactions, read receipts, typing indicators, unread counters.
- **Phase 5 — Groups & Channels**: Group creation, roles (Owner/Admin/Member) & granular permissions, ownership transfer, text & voice channels, channel messaging & `@mention` notifications.
- **Phase 6 — File Sharing**: Multipart upload/download with extension/MIME/size validation, private access control, image previews.
- **Phase 7 — Voice Communication**: LiveKit CE JWT generation, STUN/TURN config, `voice_sessions` tracking, WebRTC audio bridge (`livekit_bridge.js`), mute/deafen/speaking indicators.
- **Phase 8 — Notifications & Presence**: Online/Idle/DND/Invisible/Offline presence, custom status, notification history & read state, user settings.
- **Phase 9 — Complete UI & Desktop Shell**: Leptos WASM 3-section desktop UI with dark/light themes, all 17 screens, Tauri 2 Windows configuration + generated icons in `src-tauri/icons/`.
- **Phase 10 — Testing & Documentation**: Unit & async WebSocket hub tests in `backend/tests/unit_tests.rs`, live E2E API verification against PostgreSQL 16, `README.md`, `FREE_DEPLOYMENT.md`.

## Verified Build & Test Results (2026-12-28)
- `cargo check --workspace` — **PASSED** (0 errors).
- `cargo check -p voices-frontend --target wasm32-unknown-unknown` — **PASSED** (0 errors).
- `trunk build --config frontend/Trunk.toml` — **PASSED** (`frontend/dist/` WASM + CSS + JS bundle built cleanly).
- `cargo test -p voices-backend` — **PASSED (6/6 tests passed in `backend/tests/unit_tests.rs`)**:
  - `test_argon2_password_hashing_and_verification` — ok
  - `test_password_strength_and_username_validation` — ok
  - `test_refresh_token_generation_and_hashing` — ok
  - `test_file_extension_validation` — ok
  - `test_livekit_jwt_generation` — ok
  - `test_websocket_hub_multi_session_routing` — ok
- **Live PostgreSQL 16 + `voices-backend` E2E Verification** — **PASSED**:
  - Automatic SQLx migration (`0001_initial_schema.sql`) applied to local PostgreSQL 16.
  - `/health` returned `ok`.
  - Independent registration of two real users (`alice_1900`, `bob_1900`), PostgreSQL username search, friend request + acceptance, real DM conversation & message persistence, and group + text channel creation & messaging all verified against live PostgreSQL.
- **Not Yet Live-Tested**:
  - LiveKit SFU WebRTC audio (`livekit-server` binary is not running locally; voice signaling JWT & `voice_sessions` DB logic are implemented and unit-tested).
