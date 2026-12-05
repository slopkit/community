-- Changelogs (H9): each Project's release notes, cached from its repository.
-- Pages read only these tables; a background task fills them.

-- One row per source a Project reads: its last good copy, the validators for
-- the next conditional request, and what went wrong last time, if anything.
CREATE TABLE changelog_sources (
    project_id uuid NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
    kind text NOT NULL CHECK (kind IN ('changelog', 'releases')),
    url text NOT NULL,
    etag text,
    last_modified text,
    body text,
    -- The last fetch that worked (200 or 304).
    fetched_at timestamptz,
    -- The last attempt, whatever its outcome.
    checked_at timestamptz NOT NULL DEFAULT now(),
    -- Why the last attempt failed; NULL when it worked.
    error text,
    PRIMARY KEY (project_id, kind)
);

-- The releases built from the cached sources, rendered and sanitised.
-- `position` is the Project's own order; a NULL version is Unreleased.
CREATE TABLE changelog_releases (
    project_id uuid NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
    position integer NOT NULL,
    version text,
    released_on date,
    url text,
    html text NOT NULL,
    summary text NOT NULL,
    PRIMARY KEY (project_id, position)
);
CREATE INDEX changelog_releases_released_on ON changelog_releases (released_on DESC NULLS LAST);

-- Reading Changelogs is for everyone; refreshing them is for Admins.
INSERT INTO role_grants (role_id, permission, rules)
SELECT r.id, g.permission, '{}'
FROM (VALUES
    ('guest', 'changelog.read'),
    ('admin', 'changelog.refresh')
) AS g (role, permission)
JOIN roles r ON r.key = g.role
ON CONFLICT DO NOTHING;

-- Where each Changelog really is (checked against the repositories on
-- 2026-12-05). Hurl lives in slopkit/push and Agency moved to slopkit/agency.
-- Rows an Admin has already changed are left alone.
UPDATE projects SET repo_url = 'https://gitlab.techtailors.net/slopkit/push'
WHERE slug = 'hurl' AND repo_url = 'https://gitlab.techtailors.net/slopkit/hurl';
UPDATE projects SET repo_url = 'https://gitlab.techtailors.net/slopkit/agency'
WHERE slug = 'agency' AND repo_url = 'https://gitlab.techtailors.net/dev-agency/gitlab-agency';

UPDATE projects SET changelog_source = 'changelog'
WHERE slug IN ('clown', 'rig', 'pot', 'analytics', 'agency') AND changelog_source = 'both';
UPDATE projects SET changelog_source = 'releases'
WHERE slug IN ('hurl', 'hunt', 'jetlag', 'decoy', 'stalker', 'skills', 'roast') AND changelog_source = 'both';
