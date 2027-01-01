ALTER TABLE user_presence
    ADD COLUMN IF NOT EXISTS preferred_status VARCHAR(16);

ALTER TABLE user_presence
    DROP CONSTRAINT IF EXISTS chk_preferred_presence_status;

ALTER TABLE user_presence
    ADD CONSTRAINT chk_preferred_presence_status
    CHECK (preferred_status IS NULL OR preferred_status IN ('dnd', 'invisible'));
