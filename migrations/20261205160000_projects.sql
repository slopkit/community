-- Projects: the SlopKit products Suggestions are about, plus "Other"
-- (GLOSSARY "Project"). Admins manage the list; "Other" (key 'other') always
-- exists, cannot be deleted and always lists last.

CREATE TABLE projects (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    key text UNIQUE,
    slug text NOT NULL UNIQUE CHECK (slug ~ '^[a-z0-9][a-z0-9-]*$'),
    name text NOT NULL,
    subtitle text NOT NULL DEFAULT '',
    description text NOT NULL DEFAULT '',
    stage text CHECK (stage IN ('pre-alpha', 'alpha', 'beta', 'stable')),
    site_url text,
    repo_url text,
    -- Where the Changelog comes from (H9): the repository's CHANGELOG.md,
    -- its GitLab Releases, both, or nowhere.
    changelog_source text NOT NULL DEFAULT 'both'
        CHECK (changelog_source IN ('changelog', 'releases', 'both', 'none')),
    -- The Matrix room alias, such as #pot:slopkit.dev, once it exists (M2).
    matrix_room text,
    position integer NOT NULL DEFAULT 0,
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now()
);
CREATE UNIQUE INDEX projects_name ON projects (lower(name));

-- The products listed on slopkit.dev, in its order.
INSERT INTO projects (slug, name, subtitle, description, stage, site_url, repo_url, position) VALUES
    ('clown', 'Clown', 'Powerful UI components', 'Web components for static HTML — shadow DOM, no build step, import only what you need.', 'pre-alpha', 'https://clown.slopkit.dev/', 'https://gitlab.techtailors.net/slopkit/ui', 1),
    ('roast', 'Roast', 'Web review overlay', 'Pin feedback on live previews and submit comments straight into GitLab merge requests.', 'pre-alpha', 'https://roast.slopkit.dev/', 'https://gitlab.techtailors.net/slopkit/roast', 2),
    ('hurl', 'Hurl', 'Fast deployment system', 'Nix + Kubenix + k3s deploy scaffold. Declare deploy.nix, wire up GitLab CI, hurl apps onto the cluster.', 'pre-alpha', 'https://hurl.slopkit.dev/', 'https://gitlab.techtailors.net/slopkit/hurl', 3),
    ('pot', 'Pot', 'Stack orchestrator', 'One manifest for a stack of repos. Each task gets its own worktrees, devenv project, and ports. Run the three-repo demo.', 'pre-alpha', 'https://pot.slopkit.dev/', 'https://gitlab.techtailors.net/slopkit/pot', 4),
    ('agency', 'Agency', 'Agentic development team', 'Flue agents plus GitLab CI: specs in, shipped features out, plan to deploy without the busywork.', 'pre-alpha', 'https://agency.slopkit.dev/', 'https://gitlab.techtailors.net/dev-agency/gitlab-agency', 5),
    ('rig', 'Rig', 'Agents builder and runtime', 'Compose layers into an agent, publish a Nix cache, attach a remote session.', 'pre-alpha', 'https://rig.slopkit.dev/', 'https://gitlab.techtailors.net/slopkit/rig', 6),
    ('skills', 'Skills', 'Workflows for using slopkit', 'Writing skills and SlopKit Push for .agents/skills. Name the document type so the agent writes that.', 'pre-alpha', 'https://skills.slopkit.dev/', 'https://gitlab.techtailors.net/slopkit/skills', 7),
    ('analytics', 'Analytics', 'Flexible product analytics', 'Track website events, CLI commands, and product metrics in one place. Write the reports yourself.', 'pre-alpha', 'https://rat.slopkit.dev/', 'https://gitlab.techtailors.net/slopkit/analytics', 8),
    ('hunt', 'Hunt', 'End-to-end product tests', 'Write what a user does as Scenarios, run them against staging or production, and see every screen they reach in one map.', 'pre-alpha', 'https://hunt.slopkit.dev/', 'https://gitlab.techtailors.net/slopkit/hunt', 9),
    ('jetlag', 'Jetlag', 'Time travel for deployments', 'Run deployed software weeks ahead without restarting it, so you can see what a trial, an expiry or a scheduled job does without waiting for the day.', 'pre-alpha', 'https://jetlag.slopkit.dev/', 'https://gitlab.techtailors.net/slopkit/jetlag', 10),
    ('decoy', 'Decoy', 'Stand-ins for third-party APIs', 'Answer the calls your application makes to payment providers and other outside services with responses you define, and check what was sent.', 'pre-alpha', 'https://decoy.slopkit.dev/', 'https://gitlab.techtailors.net/slopkit/decoy', 11),
    ('stalker', 'Stalker', 'Zero-code service tracing', 'See what a running service did: traces, logs, CPU profiles and the functions each request ran, all sent to Analytics.', 'pre-alpha', 'https://stalker.slopkit.dev/', 'https://gitlab.techtailors.net/slopkit/stalker', 12);

INSERT INTO projects (key, slug, name, subtitle, description, changelog_source, position)
VALUES ('other', 'other', 'Other', 'Anything outside the SlopKit tools',
        'Suggestions about SlopKit as a whole, this hub, or something that is not a product yet.',
        'none', 1000);
