# Free & Self-Hosted Deployment Guide (`FREE_DEPLOYMENT.md`)

Voices is designed to run with **zero mandatory paid APIs or commercial subscriptions**.

## 1. Self-Hosted Single-VPS / Oracle Cloud Always Free
- **Oracle Cloud Always Free** (subject to regional availability & account eligibility):
  - Up to 4 ARM Ampere A1 cores & 24 GB RAM, or 2 AMD Micro VMs (1 GB RAM each).
  - Run the entire `docker-compose.yml` stack (`voices-backend`, `postgres`, `livekit`, `coturn`) on a single Ampere A1 instance.
  - **Limitations**: Free tier capacity is limited by region; outbound bandwidth is capped at 10 TB/month. Exceeding CPU/RAM/storage quotas requires upgrading to Pay-As-You-Go.

## 2. Managed Free PostgreSQL (Supabase Free)
- **Supabase Free**:
  - Provides 500 MB PostgreSQL storage, automatic SSL, and zero local DB setup.
  - **How to connect**:
    1. Create a free project on Supabase.
    2. Go to **Project Settings -> Database -> Connection string -> URI** and select **Session pooler** (port `5432`, IPv4 compatible, supports SQLx migrations & prepared statements).
    3. Paste it into `.env` as `DATABASE_URL=postgresql://postgres.<PROJECT_REF>:<DB_PASSWORD>@aws-0-<REGION>.pooler.supabase.com:5432/postgres`.
    4. Run `cargo run -p voices-backend` — `migrations/0001_initial_schema.sql` will automatically create all 19 tables in Supabase.
  - **Important**: Supabase Free provides the PostgreSQL database (and optional storage), not custom Rust server hosting. For internet-wide access without running `voices-backend` on your own PC, deploy `Dockerfile.backend` to a free container host (e.g., Render Free, Koyeb Free, or Oracle Cloud Always Free).
  - **Limitations**: Projects pause after 7 days of inactivity; 500 MB database limit; 5 GB egress/month. At scale, self-hosted PostgreSQL on your VPS has no row or pause limits.

## 3. Domain, DNS, & HTTPS (Cloudflare Free)
- Use **Cloudflare Free** for DNS, DDoS protection, and SSL/TLS termination, or **Caddy / Nginx + Let's Encrypt** directly on your VPS for automatic HTTPS (`wss://` and `https://` are required for WebRTC microphone access in production).
- **Note**: Cloudflare's free HTTP proxy does not proxy arbitrary UDP ports for LiveKit/Coturn WebRTC media — set DNS records for `turn.yourdomain.com` and `rtc.yourdomain.com` to **DNS Only (grey cloud)**.

## 4. LiveKit Community Edition & STUN/TURN
- `livekit.yaml`: Set `rtc.use_external_ip: true` in production and open TCP `7880`, `7881`, and UDP `50000-50100` (or `7882`) on your firewall.
- `turnserver.conf`: Update `realm`, `user`, and `external-ip` for your public server IP so NAT-restricted peers can connect.
- **Cost at scale**: Self-hosted LiveKit & Coturn have no per-minute API fees; your only cost at scale is server bandwidth if voice traffic exceeds your VPS monthly egress allowance.

## 5. File Storage (Local vs Cloudflare R2)
- Development uses `STORAGE_BACKEND=local` (`./data/uploads`).
- For production, **Cloudflare R2** offers a free tier (10 GB storage, 1M Class A ops, 10M Class B ops, zero egress fees; requires a payment method on file for overages) or self-hosted **MinIO** (S3-compatible, zero cost).

## 6. Required Production Environment Variables
- Replace `JWT_ACCESS_SECRET`, `JWT_REFRESH_SECRET`, `LIVEKIT_API_SECRET`, `POSTGRES_PASSWORD`, and `TURN_PASSWORD` with cryptographically random secrets (`openssl rand -base64 48`).
- Set `LIVEKIT_PUBLIC_URL=wss://livekit.yourdomain.com` and `CORS_ALLOWED_ORIGINS` to your production frontend origin.
