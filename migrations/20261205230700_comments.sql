-- Comments (GLOSSARY "Comment"), their Revisions and Comment Votes.
--
-- A Comment is never removed: deleting one sets deleted_at, so a thread
-- whose Comment had replies keeps its shape ("This comment was deleted")
-- and Admins still see its Revisions. A deleted Comment without visible
-- replies is not shown at all, and deleted Comments do not count toward a
-- Suggestion's comment count. They do count toward the author's hourly
-- limit, so deleting does not make room for more.

CREATE TABLE comments (
    -- Shown in the address /suggestions/12#comment-34.
    id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    suggestion_id bigint NOT NULL REFERENCES suggestions (id) ON DELETE CASCADE,
    -- The Comment this one answers; NULL for a Comment on the Suggestion.
    -- Always a Comment under the same Suggestion (src/comment.rs checks).
    parent_id bigint REFERENCES comments (id),
    -- Stays when the Member is deleted; the thread shows a deleted Member.
    author_id uuid NOT NULL REFERENCES members (id),
    -- Markdown source; rendered and sanitised on the server (src/markdown.rs).
    body text NOT NULL CHECK (char_length(body) BETWEEN 1 AND 10000),
    created_at timestamptz NOT NULL DEFAULT now(),
    -- Set by every edit that changed the body: the thread shows "edited".
    edited_at timestamptz,
    deleted_at timestamptz,
    -- Who deleted it: the author or an Admin.
    deleted_by uuid REFERENCES members (id),
    CONSTRAINT comments_not_own_parent CHECK (parent_id <> id),
    CONSTRAINT comments_deleted_by CHECK ((deleted_at IS NULL) = (deleted_by IS NULL))
);
CREATE INDEX comments_suggestion ON comments (suggestion_id, created_at);
CREATE INDEX comments_parent ON comments (parent_id) WHERE parent_id IS NOT NULL;
-- The hourly limit counts a Member's recent Comments.
CREATE INDEX comments_author_recent ON comments (author_id, created_at DESC);

-- Revisions (GLOSSARY "Revision"): the body an edit replaced, with who made
-- that edit and when. Only Admins see them.
CREATE TABLE comment_revisions (
    id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    comment_id bigint NOT NULL REFERENCES comments (id) ON DELETE CASCADE,
    editor_id uuid NOT NULL REFERENCES members (id),
    body text NOT NULL,
    edited_at timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX comment_revisions_comment ON comment_revisions (comment_id, edited_at DESC);

-- Comment Votes (GLOSSARY "Comment Vote"): up (+1) or down (-1), at most one
-- per Member per Comment. Changing it updates the row; revoking deletes it.
-- A Comment's score is the sum of its values.
CREATE TABLE comment_votes (
    comment_id bigint NOT NULL REFERENCES comments (id) ON DELETE CASCADE,
    member_id uuid NOT NULL REFERENCES members (id),
    value smallint NOT NULL CHECK (value IN (-1, 1)),
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (comment_id, member_id)
);
CREATE INDEX comment_votes_member ON comment_votes (member_id);

-- Admins comment without the hourly limit; Members (Contributors too) keep
-- the H3 grant `comment.create` with `under_comment_rate`.
INSERT INTO role_grants (role_id, permission, rules)
SELECT id, 'comment.create', '{}' FROM roles WHERE key = 'admin'
ON CONFLICT (role_id, permission) DO NOTHING;

-- An author deletes their own Comment; Admins already delete any.
INSERT INTO role_grants (role_id, permission, rules)
SELECT id, 'comment.delete', '{own}' FROM roles WHERE key = 'member'
ON CONFLICT (role_id, permission) DO NOTHING;
