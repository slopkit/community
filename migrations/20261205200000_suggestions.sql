-- Suggestions (GLOSSARY "Suggestion"), their Projects, Revisions, Status
-- history, and the Votes table H6 fills.
--
-- A Suggestion is never removed: deleting one sets deleted_at, so it still
-- counts toward its author's three (SUGGESTION_CAP) and its Votes, Revisions
-- and history stay. Lists and pages skip deleted rows.

CREATE TABLE suggestions (
    -- Shown as #12, and the address /suggestions/12.
    id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    -- Stays when the Member is deleted; the page shows a deleted Member.
    author_id uuid NOT NULL REFERENCES members (id),
    title text NOT NULL CHECK (char_length(title) BETWEEN 1 AND 120),
    -- Markdown source; rendered and sanitised on the server (src/markdown.rs).
    body text NOT NULL DEFAULT '',
    status text NOT NULL DEFAULT 'open'
        CHECK (status IN ('open', 'roadmap', 'shipped', 'duplicate', 'rejected')),
    -- Each Status that needs a detail carries exactly its own one.
    shipped_version text,
    rejected_reason text,
    -- The original of a Duplicate. Votes stay on the Suggestion they were
    -- given to; the vote count of an original adds its Duplicates' Votes
    -- (suggestion_vote_counts below), so unmarking returns them.
    duplicate_of bigint REFERENCES suggestions (id),
    status_changed_at timestamptz NOT NULL DEFAULT now(),
    -- Full-text search over the title, for similar-title hints and the
    -- Duplicate picker.
    search tsvector GENERATED ALWAYS AS (to_tsvector('english', title)) STORED,
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now(),
    deleted_at timestamptz,
    CONSTRAINT suggestions_shipped_version CHECK ((status = 'shipped') = (shipped_version IS NOT NULL)),
    CONSTRAINT suggestions_rejected_reason CHECK ((status = 'rejected') = (rejected_reason IS NOT NULL)),
    CONSTRAINT suggestions_duplicate_of CHECK ((status = 'duplicate') = (duplicate_of IS NOT NULL)),
    CONSTRAINT suggestions_not_own_duplicate CHECK (duplicate_of <> id)
);
CREATE INDEX suggestions_author ON suggestions (author_id);
CREATE INDEX suggestions_listed ON suggestions (status, created_at DESC) WHERE deleted_at IS NULL;
CREATE INDEX suggestions_duplicate_of ON suggestions (duplicate_of) WHERE duplicate_of IS NOT NULL;
CREATE INDEX suggestions_search ON suggestions USING gin (search);

-- The Projects a Suggestion is about: one or more.
CREATE TABLE suggestion_projects (
    suggestion_id bigint NOT NULL REFERENCES suggestions (id) ON DELETE CASCADE,
    project_id uuid NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
    PRIMARY KEY (suggestion_id, project_id)
);
CREATE INDEX suggestion_projects_project ON suggestion_projects (project_id);

-- Revisions (GLOSSARY "Revision"): the version an edit replaced, with who
-- made that edit and when. Projects are kept by name, since a Project may be
-- deleted later. Only Admins see them.
CREATE TABLE suggestion_revisions (
    id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    suggestion_id bigint NOT NULL REFERENCES suggestions (id) ON DELETE CASCADE,
    editor_id uuid NOT NULL REFERENCES members (id),
    title text NOT NULL,
    body text NOT NULL,
    projects text[] NOT NULL DEFAULT '{}',
    edited_at timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX suggestion_revisions_suggestion ON suggestion_revisions (suggestion_id, edited_at DESC);

-- Status history: who set which Status, with its detail, and when.
CREATE TABLE suggestion_status_changes (
    id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    suggestion_id bigint NOT NULL REFERENCES suggestions (id) ON DELETE CASCADE,
    actor_id uuid NOT NULL REFERENCES members (id),
    status text NOT NULL
        CHECK (status IN ('open', 'roadmap', 'shipped', 'duplicate', 'rejected')),
    shipped_version text,
    rejected_reason text,
    duplicate_of bigint REFERENCES suggestions (id),
    changed_at timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX suggestion_status_changes_suggestion ON suggestion_status_changes (suggestion_id, changed_at DESC);

-- Votes (H6 writes them): one per Member per Suggestion. A Vote stays on the
-- Suggestion it was given to, also when that Suggestion becomes a Duplicate.
CREATE TABLE votes (
    suggestion_id bigint NOT NULL REFERENCES suggestions (id) ON DELETE CASCADE,
    member_id uuid NOT NULL REFERENCES members (id),
    created_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (suggestion_id, member_id)
);
CREATE INDEX votes_member ON votes (member_id);

-- The vote count each Suggestion shows and sorts by (Top): the distinct
-- Members who voted for it or for any of its Duplicates, followed down
-- chains of Duplicates. A Member who voted for both counts once. Deleted
-- Duplicates add nothing.
CREATE VIEW suggestion_vote_counts AS
WITH RECURSIVE family (root, member) AS (
    SELECT id, id FROM suggestions
    UNION
    SELECT f.root, d.id
    FROM family f
    JOIN suggestions d ON d.duplicate_of = f.member
                      AND d.status = 'duplicate'
                      AND d.deleted_at IS NULL
)
SELECT f.root AS suggestion_id, count(DISTINCT v.member_id) AS votes
FROM family f
LEFT JOIN votes v ON v.suggestion_id = f.member
GROUP BY f.root;

-- An author edits their Suggestion whatever its Status; deleting still
-- needs it Open and without Comments. Only touches the seeded grant, so an
-- Admin's own change on the Roles screen stays.
UPDATE role_grants g SET rules = '{own}'
FROM roles r
WHERE g.role_id = r.id AND r.key = 'member'
  AND g.permission = 'suggestion.update'
  AND g.rules = '{own,open_without_comments}';

-- Admins write any number of Suggestions, like Contributors.
INSERT INTO role_grants (role_id, permission, rules)
SELECT id, 'suggestion.create', '{}' FROM roles WHERE key = 'admin'
ON CONFLICT (role_id, permission) DO NOTHING;
