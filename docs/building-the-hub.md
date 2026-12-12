# Building the hub

For whoever builds the next slices (H5–H11, M2, M3). It covers how the code is laid out and how to add an Operation, a Permission or a page, plus the helpers for auth and Members. GLOSSARY.md defines the words, and the ADRs record why things are built this way.

## Module layout

| Path | What |
| --- | --- |
| `src/app.rs`, `src/app/` | Routes. `module_router!` maps modules to URL segments in kebab case (`app::sign_in` serves `/sign-in`). A module named after a parameter calls `module_param!` (`app/projects/slug.rs` serves `/projects/{slug}`). |
| `src/app/admin.rs`, `src/app/admin/` | Admin sections. Each one gates itself with its own Operation and is listed in `admin::sections`. That list drives the header's "Admin" link and the Roles/Projects switcher. |
| `src/access.rs`, `src/access/` | Access control (ADR 0001): `permission` (factories and `CATALOG`), `rule` (Rules and `Facts`), `engine` (Operations and the decision, with no I/O), `role` (Roles in Postgres and the `ADMIN_EMAILS` bootstrap). |
| `src/auth.rs`, `src/auth/` | Clerk (ADR 0002): session verification and the handshake, webhook signatures, and the Backend API client behind the `ClerkBackend` trait. |
| `src/member.rs` | Members: `current_member(cx)`, the upsert from Clerk, webhooks, and deletion that keeps the row. |
| `src/project.rs` | Projects: queries, validation, order, and "Other". |
| `src/changelog.rs`, `src/changelog/` | Changelogs: fetching and caching sources, `parse` (Keep a Changelog, GitLab Releases), `render` (sanitised HTML). |
| `src/suggestion.rs` | Suggestions: lists (also My suggestions' Written and Voted), writing under the cap, edits with Revisions, soft deletion, Status changes with history, title search. |
| `src/vote.rs` | Votes: give, revoke, where a Member's Votes count, and the count after a vote. |
| `src/comment.rs` | Comments: the thread layout, writing under the hourly limit, edits with Revisions, soft deletion, Comment Votes. |
| `src/analytics.rs`, `src/analytics/` | Product analytics (H10): the events, the sink (`Collector` to analytics.slopkit.dev, `Off`, `Recorder` for tests), and `emitted`, the tests that each Operation emits its event. |
| `src/markdown.rs` | Members' Markdown rendered on the server and sanitised; excerpts. |
| `src/upload.rs`, `src/upload/` | Uploads (H8): `encode` (sniff, check, re-encode), `store` (the `Store` trait: the Push bucket over S3, `Memory` for tests), rows, references in Markdown, the orphan sweep. |
| `src/matrix.rs`, `src/matrix/` | Chat (ADR 0003): `client` (the Client-Server API as the bot), `rooms` (what a hub room looks like, and `ensure`), `fake` (a test homeserver). `Chat` keeps the rooms in step with Projects. |
| `src/chat.rs`, `src/chat/` | Chat as the hub shows it (M3): `event` (untrusted events parsed), `html` (message HTML sanitised), `timeline` (messages with replies, threads, edits, reactions and redactions applied), `sync` (the background `/sync` loop) and `media` (the image proxy). `Timelines` is the cache every page reads. |
| `src/ui/` | Hub-only compositions built from `vk-*` parts (`frame`, `header`, `auth`, `project`, `suggestion`, `comment`, `chat`). |
| `src/components/` | `vk-*` wrappers from `topcoat ui add <name> --registry slopkit-ui` (underscore names, such as `vk_table`). Don't edit them; fix the library in slopkit/ui instead. |
| `src/testing.rs` | Test router, signed-in requests and a Clerk stand-in. |
| `migrations/` | sqlx migrations, applied at start-up. Seeds live in migrations too. |
| `assets/hub.css` | Hub-only styles. `assets/auth.js` drives the Clerk screens; `assets/suggestions.js` adds filter auto-submit, similar-title hints, the Duplicate picker's search and voting without a reload; `assets/comments.js` opens reply forms inline and sends Comment Votes with `fetch`; `assets/uploads.js` checks an image's size and a post's image count before the editor uploads (every form works without them). `assets/chat.js` shows chat times in the reader's time zone and refreshes `[data-live]` regions. |

## Declaring an Operation

Every Operation is a `const` next to the handler that performs it, with exactly one Permission:

```rust
use crate::access::{Facts, Operation, permission::SUGGESTION, require};

pub const EDIT_SUGGESTION: Operation = Operation::new("Edit a suggestion", SUGGESTION.update());
```

In the handler, collect the facts the Rules need and require the Operation:

```rust
let facts = Facts {
    owner: Some(suggestion.author_id),
    open: Some(suggestion.status == Status::Open),
    comments: Some(comment_count),
    ..Facts::default()
};
require(cx, EDIT_SUGGESTION, &facts).await?;   // a Guest goes to sign in, a Member gets 403
```

`can(cx, OP, &facts).await?` answers yes or no instead, for example to decide whether to show an Edit button. `access(cx).await?.may_attempt(OP)` ignores Rules; use it for entry points such as "Write a suggestion".

Fill in every fact the grants' Rules read. A fact left as `None` makes its Rule fail, so a Member's grant stops working while an Admin's unconditional grant still works. The `Facts` fields so far:

- `owner`
- `open`
- `comments`
- `voting_open`
- `suggestions_written` (deleted Suggestions included)
- `comments_last_hour`

## Adding a Permission or a Rule

- **Entity Permission:** add an `Entity::new("thing")` const in `src/access/permission.rs` if the kind is new, then add the Permissions you use to `CATALOG`.
- **Named Permission:** add `Permission::named("thing.verb")` and list it in `CATALOG`.
- **Rule:** add a variant to `Rule` with its `key`, `describe` and `holds`, plus any new `Facts` field, and append it to `Rule::ALL`.
- **Grants for the built-in Roles:** add them in a new migration, not by editing the seed. Admins change grants later on `/admin/roles`.
- **Order:** `CATALOG` order is the Roles screen's order.

The H3 seed already grants, with Rules:

- `suggestion.*`, `suggestion.status`
- `vote.create`, `vote.delete`
- `comment.*`
- `comment_vote.create`, `comment_vote.delete`
- `upload.create`, `revision.read`
- `project.*`, `roles.manage`

H5–H8 only need to declare their Operations.

## Adding a page

1. **Module:** add a module under `src/app/` (`pub mod thing;` in its parent). Write `#[page(with(Metadata::new().title("Thing · Mob")))]`. Its URL comes from the module path.
2. **Form handlers:** a form posts to `#[route(POST "./verb")]` and answers `see_other(...)`. The handler's struct shares the function's name, so don't reuse that name for a local or a parameter. To re-show a form with field errors without JS, make the page `#[page([GET, POST])]` with `Form<HashMap<String, String>>`, and return `Err(see_other(..).into())` on success (see `admin/projects.rs`). Repeated keys such as `vk-sortable`'s `order` need the raw body (`request::Bytes` with `url::form_urlencoded::parse`).
3. **Controls:** use `vk-*` with the native control slotted inside: `vk_input(<label slot="label" for=..>..</label><input ..>)`, and the same for `vk_select`, `vk_textarea` and `vk_checkbox`.
   - Pass errors as `error=(..)`.
   - `vk_page_header`'s `title` attribute renders the h1.
   - Every `vk_button` takes an explicit `variant`; without one it renders as secondary.
   - Icon names use underscores (`arrow_up`, `external`, `edit`, `close`).
4. **Header:** pages that belong in the main navigation join `nav_items` in `src/ui/header.rs`. A section stays current on its sub-pages.
5. **Tests:** `testing::router(pool)` or `router_with(pool, clerk_with(&[(id, username, email)]))`, then `signed_in_get(path, user_id)` / `signed_in_post(path, user_id, &[(k, v)])` and `send` → `(status, location, body)`. A user whose email is `testing::ADMIN_EMAIL` becomes an Admin on first request.
6. **Run:** run `topcoat asset bundle` before `cargo test`. Check the screen at 1440 px and 390 px.

## Auth and Member helpers

- `crate::member::current_member(cx).await? -> Option<&Member>` gives the signed-in Member, or `None` for a Guest or a deleted Member. It's loaded once per request and created on the first sign-in.
- `Member::display_name()` returns "deleted Member" for deleted Members. Content keeps its `member_id` when a Member is deleted.
- `crate::auth::signed_in(cx) -> Option<&Session>` gives the raw Clerk session (`user_id`, `session_id`). Prefer `current_member`.
- `crate::ui::auth::with_next("/sign-in", back, None)` builds a sign-in link that returns to `back`. `safe_next` keeps redirects same-site.
- Webhooks (`/webhooks/clerk`) keep Member rows current. A Member's username, email and avatar change through Clerk (`/account`), never in the hub.

## API keys and the JSON API

- **Keys (`src/api_key.rs`):** a row in `api_keys` (id, Member, name, `scopes`, `expires_at`, `last_used_at`, `revoked_at`) and a JWT signed with `API_KEY_SECRET` (HS256; `iss` the origin, `aud` `mob-api`, `sub` the Member, `jti` the row, `scope` the Permission names). `api_key::SCOPES` is the list a key may carry; anything else (Roles, Projects, keys themselves) cannot be a scope. The token is shown once on `/account/api-keys` (`app::account::api_keys`, Operations `api_key.create`, and `api_key.read`/`api_key.delete` with `own` for Members).
- **Authentication:** `crate::auth::authentication` treats every path under `/api/` apart: cookies are never read there, so the forms' same-site assumption never has to hold. A `Bearer` key is checked by `api_key::verify` (signature, claims, and a live row whose Member is not deleted) and put in the context as `KeyAuth`; a bad one is `401` before any handler runs. No header is a Guest.
- **Access:** `current_member` returns the key's Member, and `access` keeps only the grants whose Permission is one of the key's scopes. A handler under `/api/v1` checks the same Operations as the page that does the same thing, through `app::api::v1::allow`, which answers JSON 401/403 instead of redirecting.
- **Adding a route:** put it under `src/app/api/v1/`, return `Answer` (`(StatusCode, Json<Value>)`), parse the body with `json_body`, and reuse the domain functions the page uses (`suggestion::create`, `comment::create`, `vote::give`) so caps, limits and analytics stay the same. If it needs a Permission a key cannot carry yet, add it to `SCOPES` and `describe`.

## Projects (for H5, H9 and M2)

- **Queries:** `project::list(pool)` returns Projects in display order with "Other" last. `find_by_slug` and `find` fetch one. `Project::is_other()` marks "Other", which can't be deleted.
- **Brand:** each Project has an `accent` (`#rrggbb`) and a `logo` (SVG markup), seeded from its card on slopkit.dev. Show the logo with `ui::project::project_logo(project, size)`. It renders an `<img>` with a `data:` URL, so a stored SVG can't run script, or the Project's initial on its accent when there is no logo. Put `ui::project::accent_style(&project)` in a `style` attribute to set `--accent` for `hub.css`.
- **H9:** `changelog_source` (`changelog`, `releases`, `both`, `none`) with `repo_url` says where a Changelog comes from.
- **Rooms (M2):** the hub sets `matrix_room` (alias) and `matrix_room_id`; nobody types them. `matrix_error` says why the last sync failed. See "Chat rooms" below.

## Suggestions (for H6–H9 and H11)

### Routes and Operations

| Path | Page | Operation |
| --- | --- | --- |
| `/` | the list, with Status and Project filters, Top or New | `READ_SUGGESTIONS` (`suggestion.read`) |
| `/roadmap` | the read-only board | `READ_SUGGESTIONS` |
| `/projects/{slug}` | the Project's list | `READ_PROJECTS` |
| `/suggestions/new` | write | `WRITE_SUGGESTION` (`suggestion.create`) |
| `/suggestions/{id}` | the Suggestion; `POST` sets the Status | `CHANGE_STATUS` (`suggestion.status`) |
| `/suggestions/{id}/edit` | edit | `EDIT_SUGGESTION` (`suggestion.update`) |
| `/suggestions/{id}/delete` | `POST` only | `DELETE_SUGGESTION` (`suggestion.delete`) |
| `/suggestions/{id}/revisions` | Revisions and Status history | `READ_REVISIONS` (`revision.read`) |
| `/suggestions/similar?q=&except=` | JSON hints for the write form | `READ_SUGGESTIONS` |
| `/suggestions/originals?q=&except=` | JSON options for the Duplicate picker | `CHANGE_STATUS` |
| `/suggestions/{id}/vote` | `POST` only: `vote=up` or `vote=revoke` | `GIVE_VOTE` (`vote.create`), `REVOKE_VOTE` (`vote.delete`) |
| `/mine` | My suggestions: `?tab=written`, `?project=`, `?group=none` | a Member; a Guest goes to Sign in |

The Operations live in `app::suggestions`, `app::suggestions::new` and `app::suggestions::id`. Grants as seeded:

- **Member:** `suggestion.create` under the cap, `suggestion.update` with `own` (any Status), and `suggestion.delete` with `own` and `open_without_comments`.
- **Contributor:** `suggestion.create` unconditionally.
- **Admin:** `suggestion.create`, `.update`, `.delete`, `suggestion.status` and `revision.read`, all unconditionally.

`app::suggestions::id::facts(cx, &s)` gathers `owner`, `open` and `comments` for the edit and delete Rules. `app::suggestions::new::written(n)` gives the cap's `suggestions_written`.

### Tables

- **`suggestions`:**
  - `id` (bigint) is the number shown as `#12` and used in URLs.
  - `body` is the Markdown source.
  - `status` is one of `open`, `roadmap`, `shipped`, `duplicate` or `rejected`. Exactly the detail its Status needs is set: `shipped_version`, `rejected_reason` or `duplicate_of`. CHECK constraints enforce this.
  - `deleted_at` marks a deleted Suggestion. Rows are never removed, so deleted ones still count toward the cap. Every query that shows Suggestions filters `deleted_at IS NULL`, and `suggestion::find` does too.
  - `search` is a generated `tsvector` over the title.
- **`suggestion_projects`:** one or more per Suggestion. Deleting a Project moves Suggestions left without one to "Other".
- **`suggestion_revisions`:** the version an edit replaced (title, body, Project names) with `editor_id` and `edited_at`. `suggestion::update` writes it; an edit that changes nothing writes nothing.
- **`suggestion_status_changes`:** who set which Status, with its detail, and when. `suggestion::set_status` writes it.

### Votes and the Duplicate link (H6)

`votes (suggestion_id, member_id, created_at)` holds one Vote per Member per Suggestion. **A Vote stays on the Suggestion it was given to.** Nothing moves when a Suggestion becomes a Duplicate or is unmarked; where a Vote counts is computed:

- **`suggestion_families (suggestion_id, counted_id)`** (view): for every Suggestion, the Suggestions whose Votes count toward it. That is itself, its Duplicates, their Duplicates and so on. Deleted Duplicates are left out. A chain forms only when an original that has Duplicates is marked in turn, because `check_status` refuses a Duplicate as the original. So no chain loops.
- **`suggestion_vote_counts (suggestion_id, votes)`** (view): the distinct Members across a family. A Member who voted for both counts once. `Suggestion::votes` reads it, so the Top sort, every row, tile and page, the Roadmap and the Duplicate picker all show the merged count.
- **Unmarking:** setting any other Status clears `duplicate_of`, and the counts follow on their own.

`src/vote.rs`:

- **`give(pool, id, member)`:** inserts only while the Suggestion is shown and Open or On roadmap, so a Status change racing a vote can't slip one in.
- **`revoke(pool, id, member)`:** deletes every Vote of the Member's that counts toward `id`, including one given to one of its Duplicates. The vote button shows a Member as voted wherever their Vote counts, so "Remove your vote" has to remove that one too. A revoked Vote doesn't come back when the Duplicate is unmarked.
- **`counted_here(cx)`:** the set behind every button's voted state, loaded once per request.
- **`tally(pool, id, member)`:** what the JSON answer carries.

The route is `app::suggestions::id::cast_vote`. `vote_facts(&s, member)` fills `owner` and `voting_open`, and the seeded grants are `vote.create` with `voting_open` and `vote.delete` with `own` and `voting_open`. A form post returns `303` to `next`, which is the page plus `#s-12`, the row's id. A request with `Accept: application/json` gets `{"voted":true,"count":42,"duplicates":{"18":3}}`. `duplicates` lists the new counts of its Duplicates, which a revoke can lower. A Guest's post goes to Sign in and returns to `next`. A Member gets `403` when voting is closed and `400` for any other `vote` value.

The vote button is `ui::suggestion::vote_button`. Its states:

- **Closed:** the lock, for Shipped, Duplicate or Rejected.
- **Guest:** a link to Sign in.
- **Member:** `<form class="vote-form" data-vote="12">` around `vk-vote`, with `<button name="vote" value="up|revoke">`.

`assets/suggestions.js` cancels `vk-vote`'s event, posts with `fetch`, then sets every button for that Suggestion (`form[data-vote]`), every count (`[data-votes-of]`) and its Duplicates' buttons (`vk-vote[data-suggestion]`) from the answer. Don't slot a `disabled` button for an open vote: `vk-vote` reads it as closed.

**My suggestions** (`app::mine`):

- **Written:** `suggestion::written_list`.
- **Voted:** `suggestion::voted_list`. It lists the Suggestions the Member voted for. For a Vote on a Duplicate it also lists the original at the end of the chain, with `vias` naming the Duplicates for the row's "Your vote for #18 … counts here". An original the Member also voted for directly gets no note.
- **Groups and counts:** groups follow `mine::GROUPS` (On roadmap, Open, Shipped, Duplicate, Rejected), and the tab counts honour the Project filter.
- **Deleted Suggestions:** never listed.

#### Vote events (H10)

`cast_vote` tracks `Suggestion Voted` and `Vote Revoked` once a row actually changed (`give` returns `true`, `revoke` returns more than 0), with `countAfter` from `vote::tally` and `removed` (2 or more when a Vote given to a Duplicate went too). See "Analytics (H10)" below.

#### Counting Votes in SQL

```sql
-- The count a Suggestion shows (Duplicates merged, each Member once).
SELECT votes FROM suggestion_vote_counts WHERE suggestion_id = 12;

-- Raw Votes given to it alone, without its Duplicates.
SELECT count(*) FROM votes WHERE suggestion_id = 12;

-- Top 10 shown Suggestions by merged count.
SELECT s.id, s.title, c.votes
FROM suggestions s JOIN suggestion_vote_counts c ON c.suggestion_id = s.id
WHERE s.deleted_at IS NULL AND s.status <> 'duplicate'
ORDER BY c.votes DESC LIMIT 10;

-- Votes given per day.
SELECT date_trunc('day', created_at) AS day, count(*) FROM votes GROUP BY 1 ORDER BY 1;

-- Where a Member's Votes count (what the buttons show as voted).
SELECT DISTINCT f.suggestion_id
FROM votes v JOIN suggestion_families f ON f.counted_id = v.suggestion_id
WHERE v.member_id = $1;
```

Revoked Votes are deleted rows, so `votes` alone can't count revocations; use the `Vote Revoked` events for that. Both views recompute the families over all Suggestions on every query. That is fine at the hub's size (hundreds). If it grows to tens of thousands, materialise `suggestion_families` and refresh it in `set_status` and `delete`.

### Markdown (H7, H8)

Store the source; render with `crate::markdown::render(&source)` and insert it with `topcoat::view::Unescaped::new_unchecked`. It is the only place Unescaped is allowed, apart from the `vk-comment` tags of the thread (see Comments below), whose values `ui::comment::open_tag` escapes, and chat message HTML (`chat::html::clean`).

- **Sanitising:** `ammonia` removes scripts, event handlers and `javascript:` links.
- **Raw HTML:** shown as text.
- **Links:** get `rel="nofollow noopener noreferrer ugc"`.
- **Images:** `![alt](/uploads/<uuid>.<ext>)` renders as an `<img>`; any other address, including this hub's absolute URL, renders as a link to it. An ammonia filter drops any other `img src` as well.
- **Excerpts:** `markdown::excerpt(&source, n)` gives a one-line plain excerpt for lists.

The write form's Preview tab is the client-side `vk-markdown` renderer, which does show images. Only the author sees it.

### Uploads (H8)

Images only (PNG, JPEG, WebP, GIF), added through `vk-markdown-editor`. The `Operation` is `app::uploads::UPLOAD_IMAGE` (`upload.create`, which only the Member Role grants, so Contributors and Admins have it too).

- **Routes:** `POST /uploads` takes multipart field `file` and answers `201 {"url", "type", "width", "height", "animated"}` or `4xx {"error"}` (401 Guest, 403 no grant, 413 over 5 MB, 422 not an image or unreadable, 429 too many unposted, 503 no bucket). `GET /uploads/{uuid}.{ext}` serves the file.
- **Checks (`upload::encode`):** at most 5 MB; the type is sniffed from the bytes. Every image is decoded (at most 12 000 px a side, 192 MiB decoded) and written out again, so EXIF, XMP, ICC and text chunks are gone; a JPEG's EXIF orientation is applied first. Stills are scaled to at most 2560 px on the long side. PNG, JPEG (quality 85) and GIF keep their format; WebP is re-encoded lossless, the only WebP encoder there is. An animated GIF keeps its frames and timing (scaled to 1280 px) up to 300 frames and 256 MiB of decoded frames; past that, and for animated PNG or WebP, only the first frame is kept. At most two images are encoded at once.
- **Per Member:** at most 30 unposted Uploads at a time (`MAX_PENDING`).
- **Per post:** `upload::check_count(body)` refuses more than 10 distinct Uploads shown as images; `suggestion::check` calls it. `assets/uploads.js` checks size and count in the editor first (`data-max-bytes`, `data-max-images`).
- **Attaching:** saving a body calls `upload::attach(executor, body)` in the same transaction, which sets `attached_at` on every Upload it shows. `upload::sweep_orphans` deletes Uploads still unattached after 24 hours (file, then row); `upload::spawn_sweeper` runs it hourly from `main`. An Upload stays once attached, even if an edit removes it, because the Revision still shows it.
- **Storage:** `S3_*` from Push configure `upload::store::S3` (path-style, SigV4 via `rusty_s3`, sent with reqwest). Objects are `uploads/<uuid>.<ext>`; the row in `uploads` holds owner, type, size, dimensions, `animated`, SHA-256 and `created_at`. Without `S3_ENDPOINT` the hub runs without uploads: the editor shows no upload strip.
- **Serving:** `Content-Type` from the row, `X-Content-Type-Options: nosniff`, `Cache-Control: private, max-age=31536000, immutable`, `Cross-Origin-Resource-Policy: same-origin`, `Content-Security-Policy: default-src 'none'; sandbox`, and an `ETag` of the hash.
- **No hotlinking:** `app::uploads::name::same_site` serves a request whose `Sec-Fetch-Site` is `same-origin` or `none`; any other value is 403. Without the header, a `Referer` from another origin is 403 and no `Referer` is served.
- **Without JS:** a form that may upload is `enctype="multipart/form-data"` and has `<input type="file" name="images" multiple>` inside `<noscript>`. `app::uploads::read_form(cx, body)` reads either encoding into `Posted { pairs, files }`; `insert_posted(cx, owner, files, &mut body)` stores each file and appends `![name](url)`, returning the error for the field if any was refused (the accepted ones stay in the text). Give the page `with(form_limit())` so the body may carry ten images. `vk-*` controls show `error` only with JS, so `new::no_js_error` repeats it in `<noscript>`.
- **Tests:** `encode::tests::{png, jpeg}` make images; `testing::signed_in_multipart` posts files; `testing::router_with_all(…, Uploads(Some(memory)))` lets a test look into the `Memory` store. `store::tests::s3_round_trip` runs against Garage in CI (`scripts/garage.sh`, which `scripts/ci.sh test` starts); locally it is skipped unless `S3_TEST_*` are set.

**Comments:** the composer (`ui::comment::composer`, also the reply form `assets/comments.js` clones from `<template id="reply-template">`) and the Comment edit page carry the same editor attributes, multipart `enctype`, `no_js_error` and `image_field` as the Suggestion form, only when `new::may_upload(cx)`. `POST /suggestions/{id}` and `POST /comments/{id}/edit` read the post with `read_form` and `insert_posted`; `comment::check_body` refuses more than 10 images (`upload::check_count`) and `comment::create`/`update` call `upload::attach` in their transaction. A new route that saves Markdown with images does the same.

### Comments (H7)

#### Routes and Operations

| Path | What | Operation |
| --- | --- | --- |
| `/suggestions/{id}` | the thread under the Suggestion; `POST` with `intent=comment` (and `parent`) writes a Comment | `READ_COMMENTS` (`comment.read`), `WRITE_COMMENT` (`comment.create`) |
| `/suggestions/{id}?reply=34#form` | the same page with the reply form open under Comment 34 (Reply without JS) | |
| `/comments/{id}/edit` | edit | `EDIT_COMMENT` (`comment.update`) |
| `/comments/{id}/delete` | `POST` only | `DELETE_COMMENT` (`comment.delete`) |
| `/comments/{id}/score` | `POST score=up\|down\|none`; answers JSON `{"score","value"}` to `Accept: application/json` | `VOTE_ON_COMMENT` (`comment_vote.create`), `REVOKE_COMMENT_VOTE` (`comment_vote.delete`) |
| `/comments/{id}/revisions` | Revisions, and who deleted it | `READ_REVISIONS` (`revision.read`) |

The Operations live in `app::comments`, with `facts(&comment)` (owner) and `rate(n)` (`comments_last_hour`). Grants as seeded (H3, plus `20261205230700_comments.sql`):

- **Guest:** `comment.read`.
- **Member** (Contributors too): `comment.create` with `under_comment_rate` (30 an hour, deleted ones counted), `comment.update` and `comment.delete` with `own`, `comment_vote.create`, `comment_vote.delete` with `own`.
- **Admin:** `comment.create` (no limit), `comment.update`, `comment.delete`, `revision.read`.

A Member never votes on their own Comment (the buttons are disabled; the route answers 403). That is a fixed rule of the hub, not a grant.

#### Decisions

- **Order:** oldest first at every level. Score never reorders a thread: replies read as the conversation happened, and a vote (a full page load without JS) never moves the Comment just voted on. The score is up votes minus down votes.
- **Deleting:** sets `deleted_at` and `deleted_by`. A deleted Comment with replies stays as "This comment was deleted." so the thread keeps its shape; one without replies disappears. Deleted Comments are not counted anywhere a Member sees, but they count toward the hourly limit, and Admins see their body and Revisions on `/comments/{id}/revisions`.
- **Counts:** `suggestion::comment_count` and `Suggestion::comments` count Comments not deleted. The `open_without_comments` Rule reads it: once a Suggestion has a Comment, its author can no longer delete it (and can again if every Comment is deleted). Rows show the count next to the byline.
- **Nesting:** `comment::thread` lays the thread out as a flat list in page order without recursion; the page nests `vk-comment` at most `MAX_NESTING` (3) deep, the same as `vk-comment-thread`'s `max-indent`. Deeper replies stay at that depth, after what they answer, with "Reply to <name>". A recursive view overflowed the stack at four levels in a debug build, so keep rendering flat.

#### Tables

- **`comments`:** `parent_id` (a Comment under the same Suggestion; `comment::create` refuses anything else and replies to deleted Comments), `body` (Markdown, 1–10,000 characters), `edited_at` (shown as "edited"), `deleted_at`, `deleted_by`.
- **`comment_revisions`:** the body an edit replaced, with `editor_id` and `edited_at`. An edit that changes nothing writes nothing.
- **`comment_votes`:** `(comment_id, member_id)` with `value` `1` or `-1`; changing a vote updates the row, revoking deletes it.

#### Uploads in the composer (H8)

Done in H8: see **Comments** under Uploads (H8) above. The composer and the Comment edit page get `upload-url` and the rest only when the viewer may upload (`app::suggestions::new::may_upload`); `markdown::render` shows `/uploads/…` images and turns any other image into a link.

#### Events (H10)

`post_comment` tracks `Comment Posted` on `Ok(id)`, and `score` tracks `Comment Voted` when the value differs from the Member's previous one. See "Analytics (H10)" below.

### The Suggestion row and tile (H6, H7, H11)

`ui::suggestion::suggestion_row(suggestion, via)` is the one row every list uses: the front page, a Project's page, and My suggestions. `via` is optional, and the row's `id` is `s-12`. It holds:

- the vote button;
- the title and a one-line excerpt (hidden on a phone);
- the Status badge (Shipped carries its version);
- the Project tags;
- the author and age;
- "of #12 …" for a Duplicate;
- "Your vote for #18 … counts here" in My suggestions.

H7 added the comment count (`.srow__comments`) to `.srow__meta`.

`roadmap_tile` is the Roadmap card. `status_badge` and `status_note` give every Status its icon (Open lightbulb, On roadmap map, Shipped rocket, Duplicate copy, Rejected ban); never a dot.

The list with its toolbar is `app::suggestions::suggestion_list(base, filter, show, pick_project, title)`, and `filter_from(cx, project)` reads `?sort=&status=&project=&show=`.

## Chat rooms (M2)

- **Config:** `MATRIX_HOMESERVER` (`https://matrix.slopkit.dev`) and `MATRIX_ACCESS_TOKEN` (the `hub` appservice's `as_token`, so the bot is `@hub:slopkit.dev`) come from CI variables through `deploy.nix`. Without them `crate::matrix::chat(cx)` is `None` and the hub runs without rooms.
- **Rooms:** the space `#slopkit:slopkit.dev`, `#community:slopkit.dev`, and `#<slug>:slopkit.dev` per Project, all in the space. "Other" has no room: its `matrix_room` is `#community`. Rooms are room version 12, created by the bot (so it outranks every power level), public, `world_readable`, listed in the directory and not encrypted; events that define a room need level 100 (`rooms::GUARDED_EVENTS`).
- **When:** on start, `Chat::sync_in_background` ensures everything (idempotent: only differing state is sent). Saving a Project on `/admin/projects` syncs its room within 20 s; a failure is stored in `matrix_error`, shown in the table and the form, and retried with "Try again" (`POST /admin/projects/room`) or on the next start. Renaming updates the room name and topic; a new slug adds the new alias and keeps the old one as an `alt_alias`. Deleting a Project leaves its room and history alone.
- **Room IDs:** read `Project::matrix_room_id` (`project::list` gives every Project's; "Other"'s is `#community`'s). The space's ID: `client.resolve_alias("#slopkit:slopkit.dev")`.
- **Messages:** the bot is in every room, so `matrix::Client::messages(room_id, from, limit)` (`GET /rooms/{id}/messages?dir=b`) pages backwards from the newest; pass the returned `end` as `from` for older ones (`None` at the start). Events come back as JSON (`m.room.message` with `body`/`formatted_body`, `m.relates_to` for replies, threads `m.thread` and edits `m.replace`, `m.reaction`); `chat::event` reads them (M3). Keep calls off the request path, since the homeserver can be slow or down. `matrix::fake::FakeHomeserver` is the test stand-in, with `/sync`, `/messages` and media.
- **Links:** `Project::chat_url()` opens the web chat (Cinny 4: `https://chat.slopkit.dev/home/<encoded alias>/`, which offers to join), `Project::matrix_to_url()` any Matrix app.
- **Live check:** `MATRIX_HOMESERVER=… MATRIX_ACCESS_TOKEN=… cargo test live_sync -- --ignored` syncs the real rooms from your local database.

## Chat page and feeds (M3)

`/chat` (the `#community` room) and `/chat/<key>` (a Project's slug) show a room read-only, with "Open in chat" for writing in the web chat. The front page's side column and each Project page show the newest messages. Guests read them: the Operation is `app::chat::READ_CHAT`, the Permission `chat.read`, granted to Guest by a migration.

- **No Matrix on a request:** `chat::sync::Syncer` runs in the background as the bot. It lists the children of `#slopkit` that are public, `world_readable` and not encrypted, loads up to 1,500 events of each, then follows `/sync` (fills gaps after a `limited` sync, drops rooms that leave the space or turn private). It never joins a room or accepts an invite. Pages read `chat::timelines(cx)`; until the first load ends they say so and `chat.js` reloads when it is ready. Without `MATRIX_*` they say chat is not connected.
- **Which rooms:** `app::chat::listed_rooms` takes `#community` and every Project's `matrix_room_id` from the database, keeping those the Syncer has loaded. Paging (`?before=<event>`) and open threads (`?thread=<event>`, no JS needed) come from the cache; older history links to the web chat.
- **Untrusted events:** `chat::event::Event::parse` never fails and caps every string. `formatted_body` goes through `chat::html::clean` (the Matrix HTML subset, no `font`, `mx-reply` removed, `mxc://` images rewritten to the proxy, any other image dropped); the plain `body` is the fallback. Display names lose control and direction characters, and twins get their user ID.
- **Media proxy:** `GET /chat/media/<server>/<id>?size=avatar|thumb|full` serves only pictures a listed room shows, only PNG, JPEG, GIF, WebP or AVIF, up to 8 MB, from a 64 MB in-memory cache, with a `sandbox` CSP. The browser never contacts the homeserver. So `media` is not a room key.
- **Parts:** `ui::chat::room_message` (`vk-room-message` with `vk-reactions`) and `ui::chat::chat_feed`. Use `app::chat::feed(cx, rooms, n, with_room)` for another feed.
- **Tests:** fixture builders are in `chat::timeline::tests` (`ev`, `text`, `member`); `testing::router_with_all` takes a `Timelines` filled by a Syncer against `FakeHomeserver`.
- **Local runs:** `MATRIX_READ_ONLY=1` with the live `MATRIX_*` reads the real rooms without the start-up room sync writing to them. Point your Projects' `matrix_room_id` at the live rooms first.

## Changelogs (H9)

- **Cache only:** pages read `changelog_releases` through `changelog::latest`, `for_project` and `projects_with_releases`. Nothing fetches during a request.
- **Refresh:** `Changelogs::spawn` refreshes every Project at start and every 15 minutes; Admins refresh all or one Project from `/admin/projects` (`changelog.refresh`). Fetches send `If-None-Match` / `If-Modified-Since`. A failed fetch, or a new copy that doesn't parse, keeps the last good copy in `changelog_sources` and stores the error, which the admin table and the Project's edit panel show.
- **Sources:** `CHANGELOG.md` comes from `<repo>/-/raw/HEAD/CHANGELOG.md` (that endpoint sends an ETag), Releases from `/api/v4/projects/<path>/releases`. With `both`, the file's releases win and take the GitLab Release link of the same version.
- **Rendering:** `changelog::render` turns Markdown into HTML through an allowlist (ammonia). Images become links, relative links point into the repository, and headings sit below the release's own `<h3>` sections. The stored HTML is inserted with `Unescaped`, so only ever store what `render` produced.
- **Shipped Suggestions:** `changelog::attach_shipped(pool, &mut entries)` fills each release's `shipped` with the Shipped Suggestions about its Project whose `shipped_version` matches. Both sides go through `parse::normalize_version` (`v0.4.0`, `pot-v0.4.0` → `0.4.0`). `/changelog` shows them in a box on top of the release.
- **Tests:** `changelog::tests::FakeGitLab` stands in for GitLab (`testing::router_with_gitlab`), and `gitlab_with_fixtures()` serves the real files saved in `tests/fixtures/changelog/`.

## Analytics (H10)

Server events go to the SlopKit collector (`ANALYTICS_HOST`, default `https://analytics.slopkit.dev`, instance `slopkit`) through the `slopkit-analytics` crate. Page views come from the browser.

- **Tracking:** after a write succeeds, call `analytics::track(cx, member_id, &Event::…(…))`. It only queues; `analytics::Collector` posts every 5 s from a background task, logs the first failure of an outage, and keeps at most 10 000 events while the collector is down. Without `ANALYTICS_WRITE_KEY` the sink is `Analytics::off()`, so local runs and tests send nothing.
- **Privacy:** `userId` is the Member's id. Properties are ids, Project slugs, Statuses, counts, sizes and `via`; never titles, bodies, names or addresses.
- **Events:**

| Event | Where | Properties |
| --- | --- | --- |
| Suggestion Created | `suggestions::new`, after `create` | `suggestionId`, `projects`, `titleChars`, `bodyChars`, `images`, `nth` |
| Suggestion Edited | `id::edit`, when `update` changed something | `suggestionId`, `projects`, `status`, `titleChanged`, `bodyChanged`, `projectsChanged`, `bodyChars`, `images`, `byAuthor` |
| Suggestion Status Changed | `id::post_status`, after `set_status` | `suggestionId`, `projects`, `from`, `to`, `votes`, `ageDays`, `originalId`, `shippedVersion` |
| Suggestion Voted | `id::cast_vote`, `give` added a row | `suggestionId`, `projects`, `status`, `countAfter`, `removed` (1), `via` (`js`/`form`) |
| Vote Revoked | `id::cast_vote`, `revoke` removed rows | the same, `removed` 1 or more |
| Comment Posted | `id::post_comment`, on `Ok(id)` | `commentId`, `suggestionId`, `projects`, `status`, `reply`, `bodyChars`, `images`, `byAuthor` |
| Comment Voted | `comments::id::score`, value changed | `commentId`, `suggestionId`, `value`, `previous` (`up`/`down`/`none`), `scoreAfter`, `via` |
| Upload Added | `uploads` (`via: editor`) and `insert_posted` (`via: form`) | `contentType`, `bytes`, `inputBytes`, `width`, `height`, `animated` |
| Member First Seen | `member::load_current_member` (`sign_in`) or the Clerk webhook (`webhook`), whichever inserts the row | `via` |

- **Adding an event:** add a variant and its properties struct to `analytics::Event`, track it in the handler, add a test to `analytics::emitted`, and add `catalog/events/<Name>.struct` in slopkit/rig-analytics (see its `/p/community` page).
- **Page views:** with the key set, `ui::frame` loads `assets/vendor/slopkit-web-analytics.js` (the vendored IIFE build of `@slopkit/web-analytics`; its header names the source commit) and `assets/analytics.js`, which calls `slopkit.init({ host, writeKey, instruments: { clicks: false } })`. Clicks are off because a Click carries the clicked text (names, titles). Page views are anonymous (the SDK's cookie id). Without JS nothing is sent.
- **Tests:** `testing::router_recording(pool, clerk)` returns the router and a `Recorder`; `recorder.events()` lists `(member, Event)`.

## Front page, error pages and meta (H11)

- **Front page (`app::home`):** the list with its toolbar, and a side column with Latest changes and the chat feed. A feed the reader may read always shows, with its own empty line on a fresh install; the list's empty state offers "Suggest a feature" to whoever may write (`suggestion_list`'s `write_url`). `.side--offset` lines the side column up with a `vk-page-header` title; the Project page's side column doesn't need it.
- **Error pages (`ui::error`):** `root_layout` wraps every page in an `error_boundary`. `NotFoundError` renders the 404 page, `ForbiddenError` the 403 page, and any error the router has no response of its own for the 500 page (logged). Redirects to Sign in, 400, 413 and 429 pass through untouched. `app::missing` is a root catch-all (`module_param!(*path)`) so an unknown address gets the same 404 page inside the frame; real routes and `/_topcoat/assets` win over it.
- **Meta:** the router carries a `BaseUrl` from `PUBLIC_URL`, so Open Graph URLs, canonicals and the sitemap are absolute. Every page inherits `og:site_name`, the image `assets/meta/og.png` (1200 × 630) and a large-image card. Suggestions (`suggestions::id::title`) and Projects (`projects::slug::project_meta`) set their own title, description, canonical and `og:title`/`og:url` through `Metadata::from_fn`. A new public page sets at least its title; a private one stays out of the sitemap and is listed in `robots_txt`.
- **Icons:** `assets/meta/favicon.svg` is the SK mark drawn as JetBrains Mono outlines (no font needed), with `apple-touch-icon.png` and `/favicon.ico` rendered from it.
- **Crawlers:** `/robots.txt` keeps sign-in, account, admin, write and edit forms, Revisions, Comments' own pages, Uploads and the chat media proxy out; `/sitemap.xml` lists the sections, every Project and every shown Suggestion with its `updated_at`.
