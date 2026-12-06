-- Mob, the hub itself, as a Project (R1): Suggestions about the hub go here
-- rather than to "Other", it gets its own room (#mob, apart from the
-- hub-wide #community), and its Changelog is this repository's
-- CHANGELOG.md, which every release (`vX.Y.Z` tags) adds a section to.
INSERT INTO projects (slug, name, subtitle, description, stage, site_url, repo_url,
                      changelog_source, accent, logo, position)
VALUES ('mob', 'Mob', 'Feature requests, voted on',
        'This hub: suggest features for the SlopKit tools, vote for them and follow what ships.',
        'pre-alpha', 'https://community.slopkit.dev/',
        'https://gitlab.techtailors.net/slopkit/community', 'changelog', '#dc2626',
        $svg$<svg viewBox="0 0 80 80" fill="none" xmlns="http://www.w3.org/2000/svg"><rect width="80" height="80" rx="20" fill="url(#mob-bg)"/><path d="M67 13v38" stroke="#fff" stroke-opacity="0.9" stroke-width="2.5" stroke-linecap="round"/><path d="M61.5 13v5a5.5 5.5 0 0 0 11 0v-5" stroke="#fff" stroke-opacity="0.9" stroke-width="2.5" stroke-linecap="round"/><circle cx="22" cy="40" r="6.5" fill="#fff" fill-opacity="0.65"/><path d="M10 64c0-7 5.4-12 12-12s12 5 12 12z" fill="#fff" fill-opacity="0.65"/><circle cx="58" cy="40" r="6.5" fill="#fff" fill-opacity="0.65"/><path d="M46 64c0-7 5.4-12 12-12s12 5 12 12z" fill="#fff" fill-opacity="0.65"/><circle cx="40" cy="36" r="8" fill="#fff"/><path d="M25 66c0-8.5 6.7-15 15-15s15 6.5 15 15z" fill="#fff"/><defs><linearGradient id="mob-bg" x1="10" y1="10" x2="70" y2="70" gradientUnits="userSpaceOnUse"><stop stop-color="#dc2626"/><stop offset="1" stop-color="#991b1b"/></linearGradient></defs></svg>$svg$,
        (SELECT COALESCE(max(position), 0) + 1 FROM projects WHERE key IS NULL))
ON CONFLICT (slug) DO UPDATE
SET repo_url = EXCLUDED.repo_url, changelog_source = 'changelog', updated_at = now();
