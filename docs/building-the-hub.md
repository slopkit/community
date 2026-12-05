# Building the hub

For whoever builds the next slices (H5–H11, M2). It covers how the code is laid out and how to add an Operation, a Permission or a page, plus the helpers for auth and Members. GLOSSARY.md defines the words, and the ADRs record why things are built this way.

## Module layout

| Path | What |
| --- | --- |
| `src/app.rs`, `src/app/` | Routes. `module_router!` maps modules to URL segments in kebab case (`app::sign_in` serves `/sign-in`). A module named after a parameter calls `module_param!` (`app/projects/slug.rs` serves `/projects/{slug}`). |
| `src/app/admin.rs`, `src/app/admin/` | Admin sections. Each one gates itself with its own Operation and is listed in `admin::sections`. That list drives the header's "Admin" link and the Roles/Projects switcher. |
| `src/access.rs`, `src/access/` | Access control (ADR 0001): `permission` (factories and `CATALOG`), `rule` (Rules and `Facts`), `engine` (Operations and the decision, with no I/O), `role` (Roles in Postgres and the `ADMIN_EMAILS` bootstrap). |
| `src/auth.rs`, `src/auth/` | Clerk (ADR 0002): session verification and the handshake, webhook signatures, and the Backend API client behind the `ClerkBackend` trait. |
| `src/member.rs` | Members: `current_member(cx)`, the upsert from Clerk, webhooks, and deletion that keeps the row. |
| `src/project.rs` | Projects: queries, validation, order, and "Other". |
| `src/suggestion.rs` | Suggestions: lists, writing under the cap, edits with Revisions, soft deletion, Status changes with history, title search. |
| `src/markdown.rs` | Members' Markdown rendered on the server and sanitised; excerpts. |
| `src/matrix.rs`, `src/matrix/` | Chat (ADR 0003): `client` (the Client-Server API as the bot), `rooms` (what a hub room looks like, and `ensure`), `fake` (a test homeserver). `Chat` keeps the rooms in step with Projects. |
| `src/ui/` | Hub-only compositions built from `vk-*` parts (`frame`, `header`, `auth`, `project`, `suggestion`). |
| `src/components/` | `vk-*` wrappers from `topcoat ui add <name> --registry slopkit-ui` (underscore names, such as `vk_table`). Don't edit them; fix the library in slopkit/ui instead. |
| `src/testing.rs` | Test router, signed-in requests and a Clerk stand-in. |
| `migrations/` | sqlx migrations, applied at start-up. Seeds live in migrations too. |
| `assets/hub.css` | Hub-only styles. `assets/auth.js` drives the Clerk screens; `assets/suggestions.js` adds filter auto-submit, similar-title hints and the Duplicate picker's search (every form works without it). |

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

1. **Module:** add a module under `src/app/` (`pub mod thing;` in its parent). Write `#[page(with(Metadata::new().title("Thing · SlopKit Community")))]`. Its URL comes from the module path.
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

`votes (suggestion_id, member_id, created_at)` exists and is empty; its primary key is one Vote per Member per Suggestion. **A Vote stays on the Suggestion it was given to.** Nothing moves when a Suggestion becomes a Duplicate:

- the view `suggestion_vote_counts (suggestion_id, votes)` counts the distinct Members who voted for a Suggestion or for any of its Duplicates, following chains;
- `Suggestion::votes` reads that view, and the Top sort orders by it;
- unmarking a Duplicate (setting any other Status) clears `duplicate_of`, and the original's count drops back on its own.

So H6 only inserts and deletes `votes` rows. Voting closes for Shipped, Duplicate and Rejected (`Status::voting_open`); fill the `voting_open` fact from it. My suggestions' "Your vote for #18 counts here" is a Vote whose Suggestion has `duplicate_of = 18`.

The vote button is `ui::suggestion::vote_button`. Until H6 a Guest's button links to Sign in and a Member's links to the Suggestion; H6 swaps the Member's link for the form (`<button name="vote" value="up">` inside `vk-vote`). Don't slot a `disabled` button: `vk-vote` reads it as closed and shows the lock.

### Markdown (H7, H8)

Store the source; render with `crate::markdown::render(&source)` and insert it with `topcoat::view::Unescaped::new_unchecked`. It is the only place Unescaped is allowed.

- **Sanitising:** `ammonia` removes scripts, event handlers and `javascript:` links.
- **Raw HTML:** shown as text.
- **Links:** get `rel="nofollow noopener noreferrer ugc"`.
- **Images:** `![alt](url)` renders as a link to `url`, never an `<img>`. H8 should let its own Upload URLs through as images and keep every other address a link.
- **Excerpts:** `markdown::excerpt(&source, n)` gives a one-line plain excerpt for lists.

The write form's Preview tab is the client-side `vk-markdown` renderer, which does show images. Only the author sees it.

### Comments (H7)

`suggestion::comment_count` returns 0 until Comments exist. Replace its body with a count from the Comments table. The `open_without_comments` delete Rule and the delete button already read it.

### The Suggestion row and tile (H6, H7, H11)

`ui::suggestion::suggestion_row(suggestion)` is the one row every list uses: the front page, a Project's page, and My suggestions in H6. It holds:

- the vote button;
- the title and a one-line excerpt (hidden on a phone);
- the Status badge (Shipped carries its version);
- the Project tags;
- the author and age;
- "of #12 …" for a Duplicate.

H7 adds the comment count to `.srow__meta`. H6 can add "Your vote for #18 counts here" the same way.

`roadmap_tile` is the Roadmap card. `status_badge` and `status_note` give every Status its icon (Open lightbulb, On roadmap map, Shipped rocket, Duplicate copy, Rejected ban); never a dot.

The list with its toolbar is `app::suggestions::suggestion_list(base, filter, show, pick_project, title)`, and `filter_from(cx, project)` reads `?sort=&status=&project=&show=`.

## Chat rooms (M2, for M3)

- **Config:** `MATRIX_HOMESERVER` (`https://matrix.slopkit.dev`) and `MATRIX_ACCESS_TOKEN` (the `hub` appservice's `as_token`, so the bot is `@hub:slopkit.dev`) come from CI variables through `deploy.nix`. Without them `crate::matrix::chat(cx)` is `None` and the hub runs without rooms.
- **Rooms:** the space `#slopkit:slopkit.dev`, `#community:slopkit.dev`, and `#<slug>:slopkit.dev` per Project, all in the space. "Other" has no room: its `matrix_room` is `#community`. Rooms are room version 12, created by the bot (so it outranks every power level), public, `world_readable`, listed in the directory and not encrypted; events that define a room need level 100 (`rooms::GUARDED_EVENTS`).
- **When:** on start, `Chat::sync_in_background` ensures everything (idempotent: only differing state is sent). Saving a Project on `/admin/projects` syncs its room within 20 s; a failure is stored in `matrix_error`, shown in the table and the form, and retried with "Try again" (`POST /admin/projects/room`) or on the next start. Renaming updates the room name and topic; a new slug adds the new alias and keeps the old one as an `alt_alias`. Deleting a Project leaves its room and history alone.
- **Room IDs:** read `Project::matrix_room_id` (`project::list` gives every Project's; "Other"'s is `#community`'s). The space's ID: `client.resolve_alias("#slopkit:slopkit.dev")`.
- **Messages:** the bot is in every room, so `matrix::Client::messages(room_id, from, limit)` (`GET /rooms/{id}/messages?dir=b`) pages backwards from the newest; pass the returned `end` as `from` for older ones (`None` at the start). Events come back as JSON (`m.room.message` with `body`/`formatted_body`, `m.relates_to` for replies, threads `m.thread` and edits `m.replace`, `m.reaction`); M3 picks what to render. Build a client as `main.rs` does; keep calls off the request path or cache them, since the homeserver can be slow or down. `matrix::fake::FakeHomeserver` is the test stand-in; extend it with `/messages` when M3 needs it.
- **Links:** `Project::chat_url()` opens the web chat (Cinny 4: `https://chat.slopkit.dev/home/<encoded alias>/`, which offers to join), `Project::matrix_to_url()` any Matrix app.
- **Live check:** `MATRIX_HOMESERVER=… MATRIX_ACCESS_TOKEN=… cargo test live_sync -- --ignored` syncs the real rooms from your local database.
