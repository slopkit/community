# SlopKit Community

The hub at [community.slopkit.dev](https://community.slopkit.dev): Members suggest features for the SlopKit Projects, vote for them and follow what ships. The words used here (Member, Suggestion, Vote, Status, …) are defined in [GLOSSARY.md](GLOSSARY.md); decisions are in [docs/adr/](docs/adr/), the delivery plan in [docs/plan.md](docs/plan.md), and how to add Operations, Permissions and pages in [docs/building-the-hub.md](docs/building-the-hub.md). The screens follow the static design in [design/](design/).

Stack: [Topcoat](https://github.com/tokio-rs/topcoat) 0.12 (Rust), PostgreSQL through sqlx, and Clown (`slopkit-ui`, the `vk-*` components) in the Community theme. Deployed with Hurl (SlopKit Push).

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
| `src/upload.rs`, `src/upload/` | Uploads: images checked and re-encoded, stored in the Push bucket, served by the hub to its own pages |
| `assets/auth.js` | The sign-in, sign-up, code, reset and account screens, driven by clerk-js |
| `assets/suggestions.js`, `assets/comments.js` | Enhancements for Suggestions and Comments; every form works without them |
| `src/ui/` | Hub compositions built from `vk-*` parts (`frame`, `header`, …) |
| `src/components/` | `vk-*` wrappers installed with `topcoat ui add <name> --registry slopkit-ui`; tracked in `components.toml` |
| `assets/hub.css` | The few hub-only styles; everything else comes from the components and the Community theme |
| `migrations/` | sqlx migrations, applied on start |
| `design/` | The D1 static screens |

## Deploy

`main` deploys to community.slopkit.dev through the `slopkit/push/deploy` component (`deploy.nix`): Postgres (`DATABASE_URL`) and an S3 bucket (`S3_*`, where Uploads go) are provisioned by Push; `CLERK_PUBLISHABLE_KEY`, `CLERK_SECRET_KEY` and `CLERK_WEBHOOK_SECRET` come from the project's CI/CD variables, as does `ADMIN_EMAILS` (Members with these addresses become Admins). `MATRIX_HOMESERVER` and `MATRIX_ACCESS_TOKEN` (the bot `@hub:slopkit.dev`) let the hub create and keep its chat rooms; without them it runs without rooms. `ANALYTICS_HOST` and `ANALYTICS_WRITE_KEY` (the `slopkit` instance on analytics.slopkit.dev) carry server events and page views; without the key nothing is sent. The Clerk webhook endpoint (user.created, user.updated, user.deleted) points at `https://community.slopkit.dev/webhooks/clerk`. CI runs on the NixOS shell runners (tag `nix`: discworld, agentix) through `scripts/ci.sh`, which compiles through the mbx cache (mbx-cache.techtailors.net, namespace `slopkit/community`) and takes its toolchain from the runners' Nix store and the Attic cache: clippy, `cargo test` against a Postgres and a Garage (S3) the job starts, and a static musl release build whose binary and asset bundle (`dist/`) the `Dockerfile` packages. To build the image locally: `scripts/ci.sh dist && docker build .`.
