-- Shareable invite links. At most one per (room, role). Resetting a link
-- replaces its token, disabling it deletes the row. Members who already
-- joined through a link keep their membership either way.
CREATE TABLE room_invites (
    token      uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    room_id    uuid NOT NULL REFERENCES rooms (room_id) ON DELETE CASCADE,
    role       text NOT NULL CHECK (role IN ('editor', 'viewer')),
    UNIQUE (room_id, role)
);
