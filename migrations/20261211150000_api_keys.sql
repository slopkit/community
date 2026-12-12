-- API keys (GLOSSARY "API key"): a Member's signed token for the JSON API
-- under /api/v1, carrying the Permissions it may use in its `scope` claim.
--
-- The token itself (a JWT signed with API_KEY_SECRET) is shown once and never
-- stored. The row is what makes it revocable: a token whose row is revoked,
-- or whose Member is deleted, stops working at once, whatever its `exp`.

CREATE TABLE api_keys (
    -- The token's `jti`.
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    -- The token's `sub`: the Member the API acts as.
    member_id uuid NOT NULL REFERENCES members (id) ON DELETE CASCADE,
    -- The Member's label for it, such as "agency bot".
    name text NOT NULL CHECK (char_length(name) BETWEEN 1 AND 80),
    -- Permission names, the same as the token's `scope` claim.
    scopes text[] NOT NULL CHECK (cardinality(scopes) > 0),
    created_at timestamptz NOT NULL DEFAULT now(),
    -- The token's `exp`; NULL for a key that does not expire.
    expires_at timestamptz,
    last_used_at timestamptz,
    revoked_at timestamptz
);
CREATE INDEX api_keys_member ON api_keys (member_id, created_at DESC);

-- Every Member may make API keys, and see and revoke their own.
INSERT INTO role_grants (role_id, permission, rules)
SELECT r.id, g.permission, g.rules
FROM (VALUES
    ('member', 'api_key.create', '{}'::text[]),
    ('member', 'api_key.read', '{own}'),
    ('member', 'api_key.delete', '{own}')
) AS g (role, permission, rules)
JOIN roles r ON r.key = g.role
ON CONFLICT DO NOTHING;
