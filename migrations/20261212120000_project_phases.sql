-- Projects as slopkit.dev shows them (@slopkit/brand 0.2.1): each in its
-- phase of the pipeline, with the brand's accent and its flat logo (the
-- product glyph in its accent on the ink tile, as on its favicon). Adds the
-- products the hub did not list yet. "Other" wears the SlopKit mark.
-- Generated from slopkit/site packages/brand (src/registry.ts, glyphs/).

ALTER TABLE projects
    ADD COLUMN phase text CHECK (phase IN ('build', 'review', 'test', 'ship', 'monitor'));

UPDATE projects SET phase = 'build', accent = '#6366f1', updated_at = now(),
    logo = $svg$<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32"><rect width="32" height="32" rx="7" fill="#0a0d14"/><g transform="translate(4 4)" fill="none" stroke="#6366f1" stroke-width="2.25" stroke-linecap="round" stroke-linejoin="round"><rect x="4" y="5" width="5" height="5" rx="1"/><path d="M17.5 5 20 10h-5z"/><circle cx="12" cy="12.5" r="2" fill="#6366f1"/><path d="M5 16.5c2 2.5 4.5 3.5 7 3.5s5-1 7-3.5"/></g></svg>$svg$
    WHERE slug = 'clown';

UPDATE projects SET phase = 'review', accent = '#ea580c', updated_at = now(),
    logo = $svg$<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32"><rect width="32" height="32" rx="7" fill="#0a0d14"/><g transform="translate(4 4)" fill="none" stroke="#ea580c" stroke-width="2.25" stroke-linecap="round" stroke-linejoin="round"><path d="M5 21v-7c0-3.5 2.5-5.5 4-8.5.5 1.5 1.5 2.5 3 3 0-2.5 1-4.5 2.5-5.5 1 3 4.5 5.5 4.5 11a7 7 0 0 1-7 7z"/></g></svg>$svg$
    WHERE slug = 'roast';

UPDATE projects SET phase = 'build', accent = '#d946ef', updated_at = now(),
    logo = $svg$<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32"><rect width="32" height="32" rx="7" fill="#0a0d14"/><g transform="translate(4 4)" fill="none" stroke="#d946ef" stroke-width="2.25" stroke-linecap="round" stroke-linejoin="round"><path d="M3 10h18"/><path d="M5 10v4a6 6 0 0 0 6 6h2a6 6 0 0 0 6-6v-4"/><path d="M9 4v3M12 3v4M15 4v3"/></g></svg>$svg$
    WHERE slug = 'pot';

UPDATE projects SET phase = 'build', accent = '#10b981', updated_at = now(),
    logo = $svg$<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32"><rect width="32" height="32" rx="7" fill="#0a0d14"/><g transform="translate(4 4)" fill="none" stroke="#10b981" stroke-width="2.25" stroke-linecap="round" stroke-linejoin="round"><path d="M9.5 3h5l-1 4h-3z"/><path d="M10.5 7 6.5 17l5.5 4 5.5-4-4-10"/></g></svg>$svg$
    WHERE slug = 'agency';

UPDATE projects SET phase = 'build', accent = '#84cc16', updated_at = now(),
    logo = $svg$<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32"><rect width="32" height="32" rx="7" fill="#0a0d14"/><g transform="translate(4 4)" fill="none" stroke="#84cc16" stroke-width="2.25" stroke-linecap="round" stroke-linejoin="round"><path d="M12 3 6 21M12 3l6 18M4 21h16"/><path d="M10 9h4M8 15l10 6M16 15 6 21"/></g></svg>$svg$
    WHERE slug = 'rig';

UPDATE projects SET phase = 'monitor', accent = '#f59e0b', updated_at = now(),
    logo = $svg$<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32"><rect width="32" height="32" rx="7" fill="#0a0d14"/><g transform="translate(4 4)" fill="none" stroke="#f59e0b" stroke-width="2.25" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="13" width="4.5" height="8" rx="1.5"/><rect x="9.75" y="8" width="4.5" height="13" rx="1.5"/><rect x="16.5" y="3" width="4.5" height="18" rx="1.5" fill="#f59e0b"/></g></svg>$svg$
    WHERE slug = 'analytics';

UPDATE projects SET phase = 'ship', accent = '#0891b2', updated_at = now(),
    logo = $svg$<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32"><rect width="32" height="32" rx="7" fill="#0a0d14"/><g transform="translate(4 4)" fill="none" stroke="#0891b2" stroke-width="2.25" stroke-linecap="round" stroke-linejoin="round"><path d="M9 9 18 6l3 9-9 3z"/><path d="M3 12h3M4 16h3"/></g></svg>$svg$
    WHERE slug = 'hurl';

UPDATE projects SET phase = 'build', accent = '#e11d48', updated_at = now(),
    logo = $svg$<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32"><rect width="32" height="32" rx="7" fill="#0a0d14"/><g transform="translate(4 4)" fill="none" stroke="#e11d48" stroke-width="2.25" stroke-linecap="round" stroke-linejoin="round"><path d="M5 17V5a2 2 0 0 1 2-2h7"/><rect x="9" y="7" width="10" height="14" rx="2"/><path d="M14 11.5l2 2.5-2 2.5-2-2.5z" fill="#e11d48"/></g></svg>$svg$
    WHERE slug = 'skills';

UPDATE projects SET phase = 'test', accent = '#eab308', updated_at = now(),
    logo = $svg$<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32"><rect width="32" height="32" rx="7" fill="#0a0d14"/><g transform="translate(4 4)" fill="none" stroke="#eab308" stroke-width="2.25" stroke-linecap="round" stroke-linejoin="round"><path d="M4 20 20 4"/><path d="M14 4h6v6"/><path d="M4 17h3v3M7 14h3v3"/></g></svg>$svg$
    WHERE slug = 'hunt';

UPDATE projects SET phase = 'test', accent = '#60a5fa', updated_at = now(),
    logo = $svg$<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32"><rect width="32" height="32" rx="7" fill="#0a0d14"/><g transform="translate(4 4)" fill="none" stroke="#60a5fa" stroke-width="2.25" stroke-linecap="round" stroke-linejoin="round"><path d="M20 13a8 8 0 1 1-8-8"/><path d="M10 3l2 2-2 2"/><path d="M12 9v4l3 2"/></g></svg>$svg$
    WHERE slug = 'jetlag';

UPDATE projects SET phase = 'test', accent = '#fb7185', updated_at = now(),
    logo = $svg$<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32"><rect width="32" height="32" rx="7" fill="#0a0d14"/><g transform="translate(4 4)" fill="none" stroke="#fb7185" stroke-width="2.25" stroke-linecap="round" stroke-linejoin="round"><circle cx="9" cy="6.5" r="3"/><path d="M6 7H3.5"/><path d="M8 10.5C5 11 3 13 3 15.5 3 18.5 5.5 20 9 20h6c4 0 6-2.5 6-6.5-2.5 1-5.5.5-8-1.5"/></g></svg>$svg$
    WHERE slug = 'decoy';

UPDATE projects SET phase = 'monitor', accent = '#22d3ee', updated_at = now(),
    logo = $svg$<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32"><rect width="32" height="32" rx="7" fill="#0a0d14"/><g transform="translate(4 4)" fill="none" stroke="#22d3ee" stroke-width="2.25" stroke-linecap="round" stroke-linejoin="round"><path d="M2 12c2.5-4.5 6-7 10-7s7.5 2.5 10 7c-2.5 4.5-6 7-10 7s-7.5-2.5-10-7z"/><path d="M15 12a3 3 0 1 1-3-3"/></g></svg>$svg$
    WHERE slug = 'stalker';

INSERT INTO projects (slug, name, subtitle, description, stage, site_url, repo_url, changelog_source, position)
VALUES ('cram', 'Cram', 'A whole environment in one file', 'Pack a Nix flake output or a devenv environment into one Linux executable that runs on machines without Nix.', 'pre-alpha', 'https://cram.slopkit.dev/', 'https://gitlab.techtailors.net/slopkit/cram', 'changelog',
        (SELECT COALESCE(max(position), 0) + 1 FROM projects WHERE key IS NULL))
ON CONFLICT (slug) DO NOTHING;

UPDATE projects SET phase = 'ship', accent = '#a78bfa', updated_at = now(),
    logo = $svg$<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32"><rect width="32" height="32" rx="7" fill="#0a0d14"/><g transform="translate(4 4)" fill="none" stroke="#a78bfa" stroke-width="2.25" stroke-linecap="round" stroke-linejoin="round"><path d="M12 3 16.5 5.5v12L12 20l-4.5-2.5v-12L12 3z"/><path d="M7.5 5.5 12 8l4.5-2.5M12 8v12M9.75 4.25l4.5 2.5"/><path d="M2.5 9 5 12.5 2.5 16M21.5 9 19 12.5l2.5 3.5"/></g></svg>$svg$
    WHERE slug = 'cram';

INSERT INTO projects (slug, name, subtitle, description, stage, site_url, repo_url, changelog_source, position)
VALUES ('narc', 'Narc', 'One quality policy, every gate', 'Run one code-quality policy locally and in CI, composed from versioned bundles in git.', 'pre-alpha', 'https://narc.slopkit.dev/', 'https://gitlab.techtailors.net/slopkit/protector', 'none',
        (SELECT COALESCE(max(position), 0) + 1 FROM projects WHERE key IS NULL))
ON CONFLICT (slug) DO NOTHING;

UPDATE projects SET phase = 'test', accent = '#dc2626', updated_at = now(),
    logo = $svg$<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32"><rect width="32" height="32" rx="7" fill="#0a0d14"/><g transform="translate(4 4)" fill="none" stroke="#dc2626" stroke-width="2.25" stroke-linecap="round" stroke-linejoin="round"><path d="M7 18v-5a5 5 0 0 1 10 0v5"/><path d="M4 21h16M5 18h14"/><path d="M12 3v2M4.2 6.2l1.4 1.4M19.8 6.2l-1.4 1.4"/></g></svg>$svg$
    WHERE slug = 'narc';

INSERT INTO projects (slug, name, subtitle, description, stage, site_url, repo_url, changelog_source, position)
VALUES ('hoard', 'Hoard', 'Buckets and keys from a manifest', 'A Kubernetes operator that makes Garage buckets and access keys from S3Bucket resources and publishes the credentials as a Secret.', 'pre-alpha', 'https://hoard.slopkit.dev/', 'https://gitlab.techtailors.net/slopkit/s3-operator', 'none',
        (SELECT COALESCE(max(position), 0) + 1 FROM projects WHERE key IS NULL))
ON CONFLICT (slug) DO NOTHING;

UPDATE projects SET phase = 'ship', accent = '#ca8a04', updated_at = now(),
    logo = $svg$<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32"><rect width="32" height="32" rx="7" fill="#0a0d14"/><g transform="translate(4 4)" fill="none" stroke="#ca8a04" stroke-width="2.25" stroke-linecap="round" stroke-linejoin="round"><path d="M3 11h18v8a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1z"/><path d="M3 11a6 6 0 0 1 6-6h6a6 6 0 0 1 6 6"/><path d="M10.5 11v3h3v-3"/></g></svg>$svg$
    WHERE slug = 'hoard';

INSERT INTO projects (slug, name, subtitle, description, stage, site_url, repo_url, changelog_source, position)
VALUES ('gawk', 'Gawk', 'Dashboards over the data you have', 'Dashboards written as MDX pages and SQL queries in git, over data that providers keep in DuckDB.', 'pre-alpha', 'https://gawk.slopkit.dev/', 'https://gitlab.techtailors.net/slopkit/gawk', 'changelog',
        (SELECT COALESCE(max(position), 0) + 1 FROM projects WHERE key IS NULL))
ON CONFLICT (slug) DO NOTHING;

UPDATE projects SET phase = 'monitor', accent = '#14b8a6', updated_at = now(),
    logo = $svg$<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32"><rect width="32" height="32" rx="7" fill="#0a0d14"/><g transform="translate(4 4)" fill="none" stroke="#14b8a6" stroke-width="2.25" stroke-linecap="round" stroke-linejoin="round"><circle cx="7" cy="15" r="4"/><circle cx="17" cy="15" r="4"/><path d="M11 15h2M4 12l2-7h3M20 12l-2-7h-3"/></g></svg>$svg$
    WHERE slug = 'gawk';

INSERT INTO projects (slug, name, subtitle, description, stage, site_url, repo_url, changelog_source, position)
VALUES ('mem', 'Mem', 'Memory for coding agents', 'A memory log for each coding-agent session, and memory systems served to agents over MCP.', 'pre-alpha', 'https://mem.slopkit.dev/', 'https://gitlab.techtailors.net/slopkit/mem', 'changelog',
        (SELECT COALESCE(max(position), 0) + 1 FROM projects WHERE key IS NULL))
ON CONFLICT (slug) DO NOTHING;

UPDATE projects SET phase = 'build', accent = '#f472b6', updated_at = now(),
    logo = $svg$<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32"><rect width="32" height="32" rx="7" fill="#0a0d14"/><g transform="translate(4 4)" fill="none" stroke="#f472b6" stroke-width="2.25" stroke-linecap="round" stroke-linejoin="round"><path d="M6 3h12v18l-6-4-6 4z"/><path d="M10 8h4"/></g></svg>$svg$
    WHERE slug = 'mem';

INSERT INTO projects (slug, name, subtitle, description, stage, site_url, repo_url, changelog_source, position)
VALUES ('reftag', 'Reftag', 'Identifiers that cost a few tokens', 'Short identifiers that cost two to eight tokens and keep their creation order. A Rust crate, a CLI and a C library.', 'pre-alpha', 'https://reftag.slopkit.dev/', 'https://gitlab.techtailors.net/slopkit/reftag', 'none',
        (SELECT COALESCE(max(position), 0) + 1 FROM projects WHERE key IS NULL))
ON CONFLICT (slug) DO NOTHING;

UPDATE projects SET phase = 'build', accent = '#4ade80', updated_at = now(),
    logo = $svg$<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32"><rect width="32" height="32" rx="7" fill="#0a0d14"/><g transform="translate(4 4)" fill="none" stroke="#4ade80" stroke-width="2.25" stroke-linecap="round" stroke-linejoin="round"><path d="M3 11.5V4a1 1 0 0 1 1-1h7.5l9 9-8.5 8.5z"/><circle cx="8" cy="8" r="1.5"/></g></svg>$svg$
    WHERE slug = 'reftag';

UPDATE projects SET phase = 'monitor', accent = '#a5f3fc', updated_at = now(),
    logo = $svg$<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32"><rect width="32" height="32" rx="7" fill="#0a0d14"/><g transform="translate(4 4)" fill="none" stroke="#a5f3fc" stroke-width="2.25" stroke-linecap="round" stroke-linejoin="round"><path d="M3 7a3 3 0 0 1 3-3h12a3 3 0 0 1 3 3v7a3 3 0 0 1-3 3h-8l-4 4v-4a3 3 0 0 1-3-3z"/><path d="m9 12 3-3 3 3"/></g></svg>$svg$
    WHERE slug = 'mob';

UPDATE projects SET accent = '#a5f3fc', updated_at = now(),
    logo = $svg$<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 96 96"><defs><clipPath id="c"><rect width="96" height="96" rx="22"/></clipPath></defs><g clip-path="url(#c)"><rect width="96" height="96" fill="#0a0d14"/><path d="M36.8 75.52Q31.2 75.52 27 74.24Q22.8 72.96 20 70.56Q17.2 68.16 15.88 64.76Q14.56 61.36 14.72 57.2L26.72 54.56Q26.88 58.24 28.28 60.52Q29.68 62.8 32.08 63.88Q34.48 64.96 37.44 64.96Q39.84 64.96 41.68 64.36Q43.52 63.76 44.6 62.68Q45.68 61.6 45.68 60.16Q45.68 58.24 44.24 57Q42.8 55.76 40.28 54.88Q37.76 54 34.56 53.12Q31.12 52.16 27.72 51Q24.32 49.84 21.52 48.08Q18.72 46.32 17 43.52Q15.28 40.72 15.28 36.56Q15.28 31.44 17.88 27.84Q20.48 24.24 25.08 22.36Q29.68 20.48 35.6 20.48Q41.84 20.48 46.72 22.6Q51.6 24.72 54.24 28.8Q56.88 32.88 56.32 38.8L44.48 40.72Q44.56 38.32 44 36.48Q43.44 34.64 42.28 33.36Q41.12 32.08 39.36 31.4Q37.6 30.72 35.2 30.72Q32.72 30.72 31.08 31.36Q29.44 32 28.6 33.12Q27.76 34.24 27.76 35.68Q27.76 37.36 29.04 38.48Q30.32 39.6 32.72 40.44Q35.12 41.28 38.4 42.16Q41.84 43.12 45.32 44.28Q48.8 45.44 51.76 47.32Q54.72 49.2 56.52 52.16Q58.32 55.12 58.32 59.68Q58.32 64.96 55.56 68.48Q52.8 72 47.96 73.76Q43.12 75.52 36.8 75.52Z" fill="#fdba74"/><path d="M56.48 74.4V21.6H69.44V44.16Q73.28 42.88 76.2 40.52Q79.12 38.16 81.2 35.12Q83.28 32.08 84.64 28.6Q86 25.12 86.72 21.6H101.28Q100.32 26.16 98.52 30.2Q96.72 34.24 94 37.6Q91.28 40.96 87.68 43.56Q84.08 46.16 79.52 47.84V48.48Q84.4 48.08 87.6 49.08Q90.8 50.08 92.8 52Q94.8 53.92 95.96 56.36Q97.12 58.8 97.92 61.28L102.16 74.4H87.76L84.72 62.64Q84 59.76 82.68 57.96Q81.36 56.16 79.28 55.36Q77.2 54.56 74 54.56H69.44V74.4Z" fill="#a5f3fc"/></g><rect x="0.75" y="0.75" width="94.5" height="94.5" rx="21.25" fill="none" stroke="#2a3140" stroke-width="1.5"/></svg>$svg$
    WHERE key = 'other';

-- Mob's own site is mob.slopkit.dev; community.slopkit.dev is SlopKit's hub.
UPDATE projects SET site_url = 'https://mob.slopkit.dev/', updated_at = now()
    WHERE slug = 'mob' AND site_url = 'https://community.slopkit.dev/';

-- The subtitle is the brand's tagline, where it is still the one the hub seeded.
UPDATE projects p SET subtitle = v.tagline, updated_at = now()
FROM (VALUES
    ('clown', 'Powerful UI components', 'Web components for static pages'),
    ('roast', 'Web review overlay', 'Review comments pinned to live previews'),
    ('pot', 'Stack orchestrator', 'One task, every repo'),
    ('agency', 'Agentic development team', 'Agents that work your merge requests'),
    ('rig', 'Agents builder and runtime', 'Build agents from layers'),
    ('analytics', 'Flexible product analytics', 'Events, commands and metrics in one place'),
    ('hurl', 'Fast deployment system', 'Deploys from one deploy.nix'),
    ('skills', 'Workflows for using slopkit', 'Workflows for coding agents'),
    ('hunt', 'End-to-end product tests', 'Tests for the product you deployed'),
    ('stalker', 'Zero-code service tracing', 'Tracing without touching the code'),
    ('mob', 'Feature requests, voted on', 'Feature requests, votes and changelogs in one place')
) AS v (slug, seeded, tagline)
WHERE p.slug = v.slug AND p.subtitle = v.seeded;
