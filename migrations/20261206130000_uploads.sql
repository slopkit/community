-- Uploads (H8): images Members add to a Suggestion or Comment. The file is
-- in the Push bucket under `uploads/<id>.<ext>`; this row says whose it is
-- and what it is. Every file was re-encoded on the way in.
CREATE TABLE uploads (
    id uuid PRIMARY KEY,
    owner_id uuid NOT NULL REFERENCES members (id),
    content_type text NOT NULL
        CHECK (content_type IN ('image/png', 'image/jpeg', 'image/webp', 'image/gif')),
    -- Bytes stored (after re-encoding).
    size integer NOT NULL CHECK (size > 0),
    width integer NOT NULL CHECK (width > 0),
    height integer NOT NULL CHECK (height > 0),
    -- An animated GIF that kept its frames.
    animated boolean NOT NULL DEFAULT false,
    -- SHA-256 of the stored bytes, hex.
    sha256 text NOT NULL,
    created_at timestamptz NOT NULL DEFAULT now(),
    -- When a saved Suggestion or Comment first showed it. Uploads still NULL
    -- after 24 hours are deleted, file and row (`upload::sweep_orphans`).
    attached_at timestamptz
);

CREATE INDEX uploads_owner ON uploads (owner_id, created_at);
CREATE INDEX uploads_orphans ON uploads (created_at) WHERE attached_at IS NULL;
