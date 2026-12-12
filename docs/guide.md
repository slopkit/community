# Mob guide

Suggest a feature for any SlopKit tool, vote on the ones you want, and follow each one to the Changelog. Mob runs at [community.slopkit.dev](https://community.slopkit.dev); sign in there to suggest and vote. Pre-alpha.

This repository is the hub's server (the `community` crate). The words used here (Member, Suggestion, Vote, Status, …) are defined in [GLOSSARY.md](../GLOSSARY.md); decisions are in [docs/adr/](adr/), the delivery plan in [docs/plan.md](plan.md), and how to add Operations, Permissions and pages in [docs/building-the-hub.md](building-the-hub.md). The screens follow the static design in [design/](../design/).

Stack: [Topcoat](https://github.com/tokio-rs/topcoat) 0.12 (Rust), PostgreSQL through sqlx, and Clown (`slopkit-ui`, the `vk-*` components) in the SlopKit theme, with the slopkit.dev header and footer copied from `@slopkit/brand` (`src/ui/brand.rs`, `assets/brand.css`). Deployed with Hurl (SlopKit Push).

## Local development

You need rustup (the toolchain is pinned in `rust-toolchain.toml`), the Topcoat CLI and a Postgres.

```sh
cargo install topcoat-cli --version 0.12.1 --locked
```

### Postgres

With [devenv](https://devenv.sh), `devenv up` starts Postgres on port 55432 with a `community` database, and `devenv shell` sets `DATABASE_URL`.

Without devenv, run it in a container:

```sh
docker run -d --name community-pg -p 55432:5432 \
  -e POSTGRES_USER=community -e POSTGRES_PASSWORD=community -e POSTGRES_DB=community \
  docker.io/library/postgres:17
export DATABASE_URL=postgres://community:community@127.0.0.1:55432/community
```

### Clerk

Sign-in goes through the Clerk development instance (ADR 0002). Put its keys in `.env` (gitignored) and load them before running:

```sh
CLERK_PUBLISHABLE_KEY=pk_test_…
CLERK_SECRET_KEY=sk_test_…
# Optional locally: without it /webhooks/clerk answers 503.
CLERK_WEBHOOK_SECRET=whsec_…
# The origin the browser uses; handshakes return here and session tokens
# must be issued for it (default http://localhost:3000).
PUBLIC_URL=http://localhost:3000
```

Use test addresses like `someone+clerk_test@example.com` (the code is always `424242`). Clerk's bot check (Turnstile) blocks automated browsers; get a testing token with `clerk api /testing_tokens -X POST` and add it as `__clerk_testing_token` to Frontend API requests. To receive webhooks locally, run `clerk webhooks listen --forward-to http://localhost:3000/webhooks/clerk` and use the secret it prints.

### Run

```sh
topcoat dev            # http://127.0.0.1:3000, rebuilds on change
```

The server applies the migrations in `migrations/` when it starts. `GET /health` answers `ok` while the database is reachable.

### Test

```sh
topcoat asset bundle   # page tests render with the dev asset bundle
cargo test             # needs DATABASE_URL; each test gets its own database
cargo clippy --all-targets -- -D warnings
```

## Layout

| Path | What |
| --- | --- |
| `src/main.rs` | Start-up: config, database, migrations, server |
| `src/app.rs`, `src/app/` | Routes. `module_router!` maps modules to paths: a `#[page]` in `app::projects` serves `/projects` |
| `src/auth.rs`, `src/auth/` | Clerk session verification (handshake, JWKS), webhook signatures, the Backend API client |
| `src/access.rs`, `src/access/` | Access control (ADR 0001): Permission factories, Rules, the grant-only engine, Roles in the database; `require(cx, OPERATION, &facts)` in handlers |
| `src/project.rs` | Projects: queries, validation, order, and "Other" |
| `src/member.rs` | Members: `current_member(cx)`, created on first sign-in and kept current by webhooks |
| `src/suggestion.rs` | Suggestions: lists, the three-Suggestion cap, edits with Revisions, Status changes, title search |
| `src/comment.rs` | Comments: threads, the 30-an-hour limit, edits with Revisions, Comment Votes |
| `src/markdown.rs` | Members' Markdown rendered and sanitised on the server; only Uploads show as images, other image addresses as links |
| `src/channel.rs`, `.well-known/cram/` | The hub's own release channel and `/install.sh` (see [Releasing](#releasing)) |
| `src/upload.rs`, `src/upload/` | Uploads: images checked and re-encoded, stored in the Push bucket, served by the hub to its own pages |
| `assets/auth.js` | The sign-in, sign-up, code, reset and account screens, driven by clerk-js |
| `assets/suggestions.js`, `assets/comments.js` | Enhancements for Suggestions and Comments; every form works without them |
| `src/ui/` | Hub compositions built from `vk-*` parts (`frame`, `header`, …) |
| `src/components/` | `vk-*` wrappers installed with `topcoat ui add <name> --registry slopkit-ui`; tracked in `components.toml` |
| `assets/hub.css` | The few hub-only styles; everything else comes from the components and the SlopKit theme |
| `src/ui/brand.rs`, `src/ui/brand/`, `assets/brand.css`, `assets/brand.js` | The SlopKit header pieces, footer, product list, mark and glyphs, copied from `@slopkit/brand` in slopkit/site |
| `migrations/` | sqlx migrations, applied on start |
| `design/` | The D1 static screens |

## Deploy

`main` deploys to community.slopkit.dev through the `slopkit/push/deploy` component (`deploy.nix`): Postgres (`DATABASE_URL`) and an S3 bucket (`S3_*`, where Uploads go) are provisioned by Push; `CLERK_PUBLISHABLE_KEY`, `CLERK_SECRET_KEY`, `CLERK_WEBHOOK_SECRET` and `API_KEY_SECRET` come from the project's CI/CD variables, as does `ADMIN_EMAILS` (Members with these addresses become Admins). `MATRIX_HOMESERVER` and `MATRIX_ACCESS_TOKEN` (the bot `@hub:slopkit.dev`) let the hub create and keep its chat rooms. All of these are required in production (see [Configuration](#configuration)). `ANALYTICS_HOST` and `ANALYTICS_WRITE_KEY` (the `slopkit` instance on analytics.slopkit.dev) carry server events and page views; without the key nothing is sent. The Clerk webhook endpoint (user.created, user.updated, user.deleted) points at `https://community.slopkit.dev/webhooks/clerk`. CI runs on the NixOS shell runners (tag `nix`: discworld, agentix) through `scripts/ci.sh`, which compiles through the mbx cache (mbx-cache.techtailors.net, namespace `slopkit/community`) and takes its toolchain from the runners' Nix store and the Attic cache: clippy, `cargo test` against a Postgres and a Garage (S3) the job starts, and a static musl release build whose binary and asset bundle (`dist/`) the `Dockerfile` packages. To build the image locally: `scripts/ci.sh dist && docker build .`.

## API

A JSON API under `/api/v1` lets a script or an agent use Mob as a Member. Each Member makes API keys on `/account/api-keys`: a key is a JWT signed with `API_KEY_SECRET` whose `scope` claim lists the Permissions it may use (`suggestion.read suggestion.create …`). Send it as `Authorization: Bearer <key>`. A key only narrows what its Member may do: the request keeps the Member's grants that a scope names, so the three-Suggestion cap and the hourly comment limit still apply. Revoking a key, or deleting its Member, stops it at once. The API never reads the session cookie.

| Route | Scope | What |
| --- | --- | --- |
| `GET /api/v1/me` | any | The key's Member and scopes |
| `GET /api/v1/projects` | `project.read` | Project slugs and names |
| `GET /api/v1/suggestions?q=&status=&project=&sort=top\|new&limit=` | `suggestion.read` | A list, or with `q` the five best title matches |
| `POST /api/v1/suggestions` | `suggestion.create` | `{"title", "body", "projects": ["slug"]}` → `201` with the Suggestion |
| `GET /api/v1/suggestions/{id}` | `suggestion.read` (`comment.read` for `thread`) | One Suggestion and its Comments |
| `POST /api/v1/suggestions/{id}/comments` | `comment.create` | `{"body", "parent"?}` → `201` |
| `POST /api/v1/suggestions/{id}/vote` | `vote.create` / `vote.delete` | `{"vote": "up" \| "revoke"}` → the new count |

Without a key a request is a Guest, who may read. Errors are `{"error": "…"}`: `400` bad JSON, `401` no or bad key, `403` the key or its Member may not, `404`, `422` with `fields`, `429` too many Comments this hour.

```sh
curl -H "Authorization: Bearer $MOB_API_KEY" -H 'content-type: application/json' \
  -d '{"title":"…","body":"…","projects":["rig"]}' https://community.slopkit.dev/api/v1/suggestions
```

## Configuration

The server takes no arguments (`community --version`, `community --help`) and reads everything from the environment. At start it lists every missing setting at once and exits with status 2. A release build (the pod and the release binary) needs all of them; a debug build (`topcoat dev`, tests) needs only `DATABASE_URL` and the two Clerk keys, and runs without chat rooms or Uploads when the `MATRIX_*` or `S3_*` group is left out entirely (a group set only in part is still refused).

| Variable | Required | What |
| --- | --- | --- |
| `DATABASE_URL` | always | `postgres://user:password@host:5432/database`. Postgres 17 is what runs in production; it is not bundled. The migrations run at start. |
| `CLERK_PUBLISHABLE_KEY`, `CLERK_SECRET_KEY` | always | The Clerk instance (ADR 0002). |
| `PUBLIC_URL` | release | The origin browsers use, such as `https://community.slopkit.dev` (debug default `http://localhost:3000`). |
| `CLERK_WEBHOOK_SECRET` | release | Signs `/webhooks/clerk`. |
| `API_KEY_SECRET` | release | At least 32 bytes (`openssl rand -hex 32`); signs API keys. Changing it invalidates every key. A debug build without it makes a random one at start. |
| `MATRIX_HOMESERVER`, `MATRIX_ACCESS_TOKEN` | release | The homeserver's client API and the hub bot's token (ADR 0003). |
| `S3_ENDPOINT`, `S3_BUCKET`, `S3_ACCESS_KEY_ID`, `S3_SECRET_ACCESS_KEY` | release | The bucket Uploads go to. `S3_REGION` is optional (default `garage`). |
| `ADMIN_EMAILS` | no | Members with these addresses become Admins. |
| `ANALYTICS_WRITE_KEY`, `ANALYTICS_HOST` | no | Server events and page views go to the SlopKit collector (default host `https://analytics.slopkit.dev`); without the key nothing is sent. |
| `HOST`, `PORT` | no | Where to listen (Topcoat defaults; the image sets `0.0.0.0:8080`). |
| `RUST_LOG` | no | Log filter, default `info,sqlx=warn`. |
| `MATRIX_READ_ONLY` | no | Set to read the rooms without changing them (local development). |

## Release binary

Each release is also published as `community-linux-amd64`: one self-extracting [cram](https://gitlab.techtailors.net/slopkit/cram) file holding the static server and its asset bundle (the Clown components, the hub's CSS and JS, fonts), so it runs on any x86-64 Linux without Nix or this repository. It is signed with minisign.

```sh
curl -fsSL https://community.slopkit.dev/install.sh | sh   # into ~/.local/bin, SHA-256 checked
export DATABASE_URL=postgres://… PUBLIC_URL=… CLERK_PUBLISHABLE_KEY=… # and the rest of Configuration
community
```

The cram runtime adds a few commands of its own: `community info` (the embedded manifest), `community update` (follow the stable channel), `community channel`, `community sbom`, `community notices`. To check a download by hand, verify its signature with the public key in [`cram.pub`](../cram.pub): `cram verify community-linux-amd64 --pubkey cram.pub`.

The channel is `https://community.slopkit.dev/.well-known/cram/`: `channels/stable` and `versions/<version>` each answer one line, the binary's URL in this project's package registry. The release job commits those pointer files to [`.well-known/cram/`](../.well-known/cram/) and `build.rs` embeds them, so the hub serves its own channel once the deploy that commit triggers is done.

## Releasing

Releases are tags `vX.Y.Z`, made the way slopkit/hunt makes them (the `slopkit/cram/release` component):

1. Add the `## [X.Y.Z] - YYYY-MM-DD` section to [`CHANGELOG.md`](../CHANGELOG.md) ([Keep a Changelog](https://keepachangelog.com/en/1.1.0/)); it is also Mob's Changelog on the hub.
2. Either set `version` in [`cram.toml`](../cram.toml), `Cargo.toml` and `Cargo.lock` (`cram bump community patch` does all three), merge, and push the tag `vX.Y.Z` on `main`; or run a pipeline on `main` with `CRAM_BUMP_PART=patch|minor|major` and play `cram:bump`, which bumps, commits, tags and pushes with `CRAM_PUSH_TOKEN`.

The tag pipeline then runs `changelog` (fails without the section), `build` (`scripts/ci.sh dist`, which also copies [`nix/release/flake.nix`](../nix/release/flake.nix) into `dist/`), `cram:release` (checks the tag against `cram.toml` and `version_files`, packs `path:./dist#community`, signs it with `CRAM_SIGN_KEY`, uploads it to `packages/generic/community/X.Y.Z/community-linux-amd64` and commits the pointers to `main` with `CRAM_WEBSITE_TOKEN`) and `gitlab:release` (a GitLab Release with the CHANGELOG section and the binary). To move a channel to another published version, run a pipeline with `CRAM_PROMOTE_VERSION` (and optionally `CRAM_PROMOTE_CHANNEL`) and play `cram:promote`.

CI/CD variables: `CRAM_SIGN_KEY` (file, protected: the minisign secret key; its public half is `cram.pub`), `CRAM_WEBSITE_TOKEN` and `CRAM_PUSH_TOKEN` (protected, masked: the `cram-release` project access token, Maintainer, `write_repository`, expires 2027-12-01; replace it before then). `v*` tags are protected, so only Maintainers can release.
