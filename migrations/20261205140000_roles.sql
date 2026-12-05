-- Roles, what they grant, and who holds them (ADR 0001).
--
-- Guest and Member are held implicitly (by everyone, by every signed-in
-- Member) and never appear in member_roles. The four built-in Roles carry a
-- `key`; Roles made on the Roles screen have none.

CREATE TABLE roles (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    key text UNIQUE,
    name text NOT NULL,
    description text NOT NULL DEFAULT '',
    position integer NOT NULL DEFAULT 100,
    created_at timestamptz NOT NULL DEFAULT now()
);
CREATE UNIQUE INDEX roles_name ON roles (lower(name));

-- One row per Permission a Role grants. `rules` holds Rule keys; an empty
-- list grants unconditionally.
CREATE TABLE role_grants (
    role_id uuid NOT NULL REFERENCES roles (id) ON DELETE CASCADE,
    permission text NOT NULL,
    rules text[] NOT NULL DEFAULT '{}',
    PRIMARY KEY (role_id, permission)
);

CREATE TABLE member_roles (
    member_id uuid NOT NULL REFERENCES members (id) ON DELETE CASCADE,
    role_id uuid NOT NULL REFERENCES roles (id) ON DELETE CASCADE,
    granted_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (member_id, role_id)
);
CREATE INDEX member_roles_role ON member_roles (role_id);

INSERT INTO roles (key, name, description, position) VALUES
    ('guest', 'Guest', 'Everyone, signed in or not', 0),
    ('member', 'Member', 'Every signed-in person', 1),
    ('contributor', 'Contributor', 'Writes any number of suggestions', 2),
    ('admin', 'Admin', 'Runs the hub', 3);

INSERT INTO role_grants (role_id, permission, rules)
SELECT r.id, g.permission, g.rules
FROM (VALUES
    ('guest', 'suggestion.read', '{}'::text[]),
    ('guest', 'comment.read', '{}'),
    ('guest', 'project.read', '{}'),

    ('member', 'suggestion.create', '{under_suggestion_cap}'),
    ('member', 'suggestion.update', '{own,open_without_comments}'),
    ('member', 'suggestion.delete', '{own,open_without_comments}'),
    ('member', 'vote.create', '{voting_open}'),
    ('member', 'vote.delete', '{own,voting_open}'),
    ('member', 'comment.create', '{under_comment_rate}'),
    ('member', 'comment.update', '{own}'),
    ('member', 'comment_vote.create', '{}'),
    ('member', 'comment_vote.delete', '{own}'),
    ('member', 'upload.create', '{}'),

    ('contributor', 'suggestion.create', '{}'),

    ('admin', 'suggestion.update', '{}'),
    ('admin', 'suggestion.delete', '{}'),
    ('admin', 'suggestion.status', '{}'),
    ('admin', 'comment.update', '{}'),
    ('admin', 'comment.delete', '{}'),
    ('admin', 'revision.read', '{}'),
    ('admin', 'project.create', '{}'),
    ('admin', 'project.update', '{}'),
    ('admin', 'project.delete', '{}'),
    ('admin', 'roles.manage', '{}')
) AS g (role, permission, rules)
JOIN roles r ON r.key = g.role;
