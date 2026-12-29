-- Group invitations table for pending/accepted/rejected group invites
CREATE TABLE IF NOT EXISTS group_invitations (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    group_id UUID NOT NULL REFERENCES groups(id) ON DELETE CASCADE,
    inviter_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    invitee_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    status VARCHAR(16) NOT NULL DEFAULT 'pending',
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    CONSTRAINT chk_group_invite_not_self CHECK (inviter_id <> invitee_id),
    CONSTRAINT chk_group_invite_status CHECK (status IN ('pending', 'accepted', 'rejected'))
);

CREATE UNIQUE INDEX IF NOT EXISTS uq_group_invitations_pending
    ON group_invitations (group_id, invitee_id)
    WHERE status = 'pending';

CREATE INDEX IF NOT EXISTS idx_group_invitations_invitee
    ON group_invitations (invitee_id, status);
