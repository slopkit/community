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
| `src/ui/` | Hub-only compositions built from `vk-*` parts (`frame`, `header`, `auth`, `project`). |
| `src/components/` | `vk-*` wrappers from `topcoat ui add <name> --registry slopkit-ui` (underscore names, such as `vk_table`). Don't edit them; fix the library in slopkit/ui instead. |
| `src/testing.rs` | Test router, signed-in requests and a Clerk stand-in. |
| `migrations/` | sqlx migrations, applied at start-up. Seeds live in migrations too. |
| `assets/hub.css` | Hub-only styles. `assets/auth.js` drives the Clerk screens. |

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
- **M2:** `matrix_room` holds the room alias, empty until the room exists. When M2 creates a Project's room, it stores the alias there; the Project page then links to it, and the admin table shows it.
