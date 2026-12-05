-- Members: the hub's cached copy of Clerk users (ADR 0002). Created on a
-- person's first authenticated request and kept current by Clerk webhooks.
-- A deleted Member keeps the row, without profile data, so what they wrote
-- and the Votes they gave stay, shown as from a deleted Member.
CREATE TABLE members (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    clerk_user_id text NOT NULL UNIQUE,
    -- The public handle. NULL only once the Member is deleted.
    username text,
    -- The primary email address, kept only while Clerk shows it verified.
    email text,
    image_url text,
    -- Clerk's updated_at (Unix ms) of the data above, so an older webhook
    -- never overwrites a newer one.
    clerk_updated_at bigint NOT NULL DEFAULT 0,
    deleted_at timestamptz,
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now()
);

CREATE INDEX members_email_idx ON members (lower(email)) WHERE email IS NOT NULL;
