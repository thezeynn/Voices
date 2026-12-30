-- Dynamic voice provider configuration (selectable from Supabase Table Editor)
CREATE TABLE IF NOT EXISTS voice_config (
    id INTEGER PRIMARY KEY DEFAULT 1 CHECK (id = 1),
    active_provider VARCHAR(16) NOT NULL DEFAULT 'livekit'
        CHECK (active_provider IN ('livekit', 'agora', 'daily')),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

INSERT INTO voice_config (id, active_provider)
VALUES (1, 'livekit')
ON CONFLICT (id) DO NOTHING;
