# Voices — Rust-First Minimalist Real-Time Communication Platform

Voices is a complete, self-hostable desktop communication platform inspired by Discord and Linear, built with a Rust-first architecture and free, open-source infrastructure.

## Architecture

- **Shared (`shared/`)**: Shared DTOs, WebSocket event envelopes (`WsEvent`), enums, and validation rules.
- **Backend (`backend/`)**: Axum + Tokio + SQLx (PostgreSQL) + Argon2id + JWT + WebSocket hub + Local/S3-compatible file storage + LiveKit Community Edition SFU token & room signaling.
- **Frontend (`frontend/`)**: Leptos (CSR / WebAssembly) + minimalist dark/light CSS + LiveKit WebRTC browser bridge (`js/livekit_bridge.js`).
- **Desktop (`src-tauri/`)**: Tauri 2 native desktop application for Windows 10 and Windows 11.
- **Infrastructure**: Docker Compose (`postgres:16-alpine`, `livekit/livekit-server:v1.8.0`, `coturn/coturn:4.6.2-alpine`, `voices-backend`).

## Local Development Setup

### Prerequisites
1. Rust toolchain (`rustup`, `cargo`, `wasm32-unknown-unknown` target)
2. Docker & Docker Compose
3. Trunk (`cargo install trunk`)
4. Tauri CLI (`cargo install tauri-cli --version "^2"`)

### 1. Configure Environment
```bash
cp .env.example .env
```

### 2. Start Backend, PostgreSQL, LiveKit & Coturn

#### Option A: With Docker Compose
```bash
docker compose up -d --build
```
The backend automatically runs SQLx migrations from `migrations/0001_initial_schema.sql` on startup and listens on `http://localhost:8080`.

#### Option B: Without Docker (Native Windows PostgreSQL or Free Cloud PostgreSQL)
1. Install **PostgreSQL 16** natively on Windows (or create a free **Supabase / Neon** PostgreSQL database) and set `DATABASE_URL` in `.env`:
   ```env
   DATABASE_URL=postgres://postgres:your_password@localhost:5432/voices
   ```
2. Create the `voices` database if running locally:
   ```sql
   CREATE DATABASE voices;
   ```
3. Run the Rust backend directly (migrations run automatically on startup):
   ```bash
   cargo run -p voices-backend
   ```
4. (Optional for voice channels without Docker) Run the self-hosted `livekit-server` Windows binary locally with `--config livekit.yaml --dev`.

### 3. Run the Frontend (Web / Dev)
```bash
rustup target add wasm32-unknown-unknown
trunk serve --config frontend/Trunk.toml
```

### 4. Run or Build the Tauri 2 Desktop App (Windows 10/11)
```bash
cargo tauri dev
# Production installer:
cargo tauri build
```

## Running Tests
```bash
cargo test -p voices-backend
```
