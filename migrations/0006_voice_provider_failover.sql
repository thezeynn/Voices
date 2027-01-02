-- Automatic voice provider rotation & cooldown support
ALTER TABLE voice_config
    ADD COLUMN IF NOT EXISTS auto_rotate BOOLEAN NOT NULL DEFAULT TRUE,
    ADD COLUMN IF NOT EXISTS livekit_cooldown_until TIMESTAMPTZ,
    ADD COLUMN IF NOT EXISTS agora_cooldown_until TIMESTAMPTZ,
    ADD COLUMN IF NOT EXISTS daily_cooldown_until TIMESTAMPTZ;
