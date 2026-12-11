-- The GitLab project moved from slopkit/community to slopkit/mob. The old
-- path redirects for the web UI, but point the hub's Changelog fetch at the
-- new one directly.
UPDATE projects
SET repo_url = 'https://gitlab.techtailors.net/slopkit/mob', updated_at = now()
WHERE slug = 'mob' AND repo_url = 'https://gitlab.techtailors.net/slopkit/community';
