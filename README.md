# Mob

Suggest a feature for any SlopKit tool, vote on the ones you want, and follow each one to the Changelog. Its site is [mob.slopkit.dev](https://mob.slopkit.dev/), and SlopKit runs it at [community.slopkit.dev](https://community.slopkit.dev/); sign in there to suggest and vote. This repository is its server, the `community` crate.

[![Mob](https://community.slopkit.dev/_topcoat/assets/og-fa43112ba59c00cc.png)](https://community.slopkit.dev/)

It is a [Topcoat](https://github.com/tokio-rs/topcoat) 0.12 (Rust) app on PostgreSQL, with sign-in through Clerk and pages built from [Clown](https://github.com/slopkit/clown) components.

## Run it locally

Requires rustup (the toolchain is pinned in `rust-toolchain.toml`), the Topcoat CLI, PostgreSQL and the keys of a Clerk development instance.

```console
$ cargo install topcoat-cli --version 0.12.1 --locked
$ devenv up        # Postgres on port 55432 with a `community` database
```

In another terminal, put `CLERK_PUBLISHABLE_KEY` and `CLERK_SECRET_KEY` in `.env`, then:

```console
$ devenv shell     # sets DATABASE_URL
$ set -a; . ./.env; set +a
$ topcoat dev
```

The hub listens on `http://127.0.0.1:3000` and rebuilds on change. It applies the migrations in `migrations/` when it starts, and `GET /health` answers `ok` while the database is reachable.

[docs/guide.md](docs/guide.md#postgres) shows how to run Postgres in a container instead, and how to use Clerk test accounts.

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

## Documentation

- [docs/guide.md](docs/guide.md): tests, the source layout, the [JSON API](docs/guide.md#api), deploys, the release binary and releasing.
- [docs/building-the-hub.md](docs/building-the-hub.md): adding Operations, Permissions and pages.
- [GLOSSARY.md](GLOSSARY.md): Member, Suggestion, Vote, Status and the other terms.
- [docs/adr/](docs/adr/): decisions.

## License

[EUPL-1.2](LICENSE)
