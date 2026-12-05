-- M3: everyone may read the chat rooms on the hub (they are public and
-- world-readable on the homeserver too).
INSERT INTO role_grants (role_id, permission, rules)
SELECT id, 'chat.read', '{}'::text[] FROM roles WHERE key = 'guest'
ON CONFLICT DO NOTHING;
