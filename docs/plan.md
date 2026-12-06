# SlopKit Community: delivery plan

Language: [GLOSSARY.md](../GLOSSARY.md). Decisions: [docs/adr/](adr/).

Each slice ships (merged, and deployed where it deploys) before anything that depends on it starts. Slices on one line of the same wave run in parallel, each in its own thread and worktree.

## Wave 0: credentials (first, so nothing waits on them)

- **C0.1** Clerk application, development instance (Claude in Chrome): email + password, email verification, username required, GitHub and GitLab (shared dev credentials), Web3/MetaMask, public sign-up. No Pro features: no TOTP, passkeys or second factor. Keys go into CI variables `CLERK_PUBLISHABLE_KEY`, `CLERK_SECRET_KEY`, `CLERK_WEBHOOK_SECRET`.
- **C0.2** GitLab project `slopkit/community` (public) on gitlab.techtailors.net, allowlisted on the `slopkit/push` job token. Registry pull token as for the other apps.
- **C0.3** Analytics: the existing `slopkit` instance write key goes into hub CI variable `ANALYTICS_WRITE_KEY`, and `ANALYTICS_HOST=https://analytics.slopkit.dev`.
- **C0.4** `ADMIN_EMAILS=slopkit@wito.dev`.

## Wave 1: outside projects (parallel threads)

| Slice | Repo | Contents | Depends on |
| --- | --- | --- | --- |
| **E1** ui forms | slopkit/ui | `vk-input`, `vk-textarea`, `vk-checkbox`, `vk-select` take a slotted native control (light DOM, posts without JS, password managers see it) and are form-associated otherwise; `vk-button` `href`, `name`, `value`; new `vk-otp` (for email verification codes). Docs, demos, skill files. | none |
| **E2** ui theme | slopkit/ui | A theme from the dealt palette and type (near-black `#0a0d14`, sky `#5ab9fc`, Schibsted Grotesk + JetBrains Mono), selectable like the other palettes. | none |
| **E3** push postgres | slopkit/push | `postgres.instance` option; `DATABASE_URL` credentials template; secret injected into every component. e2e on the VM. | none |
| **E4** push object storage | slopkit/push | `objectStorage.enable` → `S3Bucket` CR; `S3_ENDPOINT`, `S3_BUCKET`, `S3_ACCESS_KEY_ID`, `S3_SECRET_ACCESS_KEY`, `S3_REGION` injected; `S3Instance` on the e2e VM. | E3 (same repo and VM; runs after it in the same thread) |
| **M1** homeserver | nix-configs | see wave 4; started early because it needs only C0.1 | C0.1 |
| **D1** design | this repo, `design/` | Static design of the front page and the key screens (list, Suggestion with Comments, write form, sign-in, My suggestions, Changelog, Project) with the design skill's type, colour, copy and motion rules. No hero; content first. | none |

## Wave 2: the topcoat module

| Slice | Repo | Contents | Depends on |
| --- | --- | --- | --- |
| **E5** ui topcoat crate | slopkit/ui `packages/topcoat` | Crate `slopkit-ui`: a topcoat UI registry (`registry.toml`) of `#[component]` wrappers over `vk-*` with enum props and `attrs`, generated from the library's component metadata so new components get wrappers on `node rebuild.js`, its themes, and a `head()` component that serves the bundled library files through topcoat's asset bundler (no ui.slopkit.dev at runtime). Example app. | E1, E2 |
| **E6** ui components for the hub | slopkit/ui | The library gaps in [design/COMPONENTS.md](../design/COMPONENTS.md): new `vk-vote`, `vk-score`, `vk-markdown-editor`, `vk-chip-select`, `vk-room-message` + `vk-reactions`, `vk-comment-thread` + `vk-comment`, `vk-sortable`; fixes to `vk-badge`, `vk-navbar`, `vk-segmented`, `vk-tabs`, `vk-callout`, `vk-table`, `vk-combobox`, `vk-kanban`, `vk-sidebar`, `vk-file-input`. Runs beside E5. | E1, E2, D1 |

## Wave 3: the hub, in slices

| Slice | Contents | Depends on |
| --- | --- | --- |
| **H1** skeleton | topcoat app, sqlx + Postgres migrations, layout with `slopkit-ui` head and theme, Dockerfile, `deploy.nix` (postgres, objectStorage), CI, deployed to `community.slopkit.dev` | E3, E4, E5, C0.2 |
| **H2** sign-in | Clerk session verification (JWKS), Member row on first request plus webhooks (created, updated, deleted), custom sign-in and sign-up screens in `vk-*` (email/password, email codes, GitHub, GitLab, MetaMask, reset), `<UserProfile/>` page themed | H1, C0.1 |
| **H3** access control | ABAC engine (ADR 0001): entity and named Permission factories, Rules, the four Roles seeded, `ADMIN_EMAILS` bootstrap, Roles screen | H2 |
| **H4** Projects | Admin-managed Projects with the agreed fields, seeded from the hub's list, "Other" | H3 |
| **H5** Suggestions | write (three-total cap with the Contributor exemption), edit with Revisions, list with Status and Project filters, Top and New, Status changes with version, reason and the Duplicate picker, similar-title hints | H4 |
| **H6** Votes | Votes, Duplicate vote merging and unmarking, My suggestions (Written, Voted; grouped by Status, filtered by Project) | H5 |
| **H7** Comments | threaded Comments, Markdown, Comment Votes, Revisions, 30-an-hour limit | H5 |
| **H8** Uploads | images into the bucket, re-encoded, limits, `upload.create`, no external images, no hotlinking | H5 |
| **H9** Changelogs | `CHANGELOG.md` and GitLab Releases per Project, cached, with Shipped Suggestions inline | H4 |
| **H10** analytics | server events and page views; catalog and panel page in `rig-analytics` | H6, H7, H8 |
| **H11** front page | the D1 front page on real data, and a final design pass over every screen | H6, H9, D1 |

H5 onward uses the E6 components; H1–H4 need only E5.

H6, H7, H8 and H9 run in parallel.

## Wave 4: chat

| Slice | Repo | Contents | Depends on |
| --- | --- | --- | --- |
| **M1** homeserver | nix-configs | second tuwunel, server name `slopkit.dev`, API at `matrix.slopkit.dev`, federation, Clerk OIDC login only, apex `/.well-known/matrix/*` route; Cinny at `chat.slopkit.dev` | C0.1 (Clerk OAuth app for OIDC) |
| **M2** rooms | this repo | hub bot: `#slopkit` space, `#community`, a room per Project created with the Project | M1, H4 |
| **M3** read-only view | this repo | rendering of room messages (formatted body, replies, threads, reactions, edits, images) | M2 |

## Wave 5: release

- **R1** cram release of the `community` server binary, signed, channel at `community.slopkit.dev/.well-known/cram/`, as in `slopkit/hunt`.
- **P1** Clerk production instance on `slopkit.dev` (portal at `accounts.slopkit.dev`), DNS, GitHub and gitlab.com OAuth apps. Done: instance `ins_3N4FjYQeN7wspKv7JFScTy4pOwE`, DNS in Cloudflare, OAuth credentials. Cutover after H10 and H11:
  - The production keys (`CLERK_PUBLISHABLE_KEY`, `CLERK_SECRET_KEY`, `CLERK_WEBHOOK_SECRET` for a production webhook) are added as CI variables scoped to the `production` environment. The development keys stay at scope `*`, so preview (`review/*`) environments and local runs keep using the development instance. Never move the development keys off `*`.
  - The "SlopKit Chat" OAuth app is recreated on production, and tuwunel's OIDC issuer moves to `clerk.slopkit.dev` (nix-configs).
  - Development Members don't exist in production: clear the test data; `ADMIN_EMAILS` restores the Admin on first sign-in.
