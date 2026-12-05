# Components the design needs from slopkit/ui

The static design (slice D1) marks every part with `data-vk`: the `vk-*` component it becomes, or `new:vk-…` where none fits. This file lists those gaps, so they can go into slopkit/ui before H1–H11 rebuild the screens. Checked against `viber-kit/.cursor/skills/slopkit-ui/` (83 components).

Two kinds of gap:

- **Library**: a general-purpose part other SlopKit apps would use too. Add to slopkit/ui.
- **App**: a composition of existing `vk-*` parts that only this hub needs. Build it in the hub as a topcoat component; listed so nobody looks for it in the library.

Already planned in slice E1 and not repeated here: slotted native controls in `vk-input`, `vk-textarea`, `vk-checkbox`, `vk-select`; `vk-button` `href`, `name`, `value`; `vk-otp`.

## Library: new components

| Component | Used on | Why no existing one fits |
| --- | --- | --- |
| `vk-vote` | every Suggestion list, Suggestion page, Roadmap | A toggle with a count stacked under an arrow, in four states: not voted, voted (filled), closed (dashed, lock, not pressable) and, for a Guest, a link to Sign in. `vk-toggle-button` has `pressed` but no count, no closed state and no `href`; `vk-rating` is stars. Needs a `size=lg` that lays out in a row on a phone. It must post as a form without JS (a `<button name value>` inside a form), like the E1 controls. |
| `vk-score` (up/down) | Comment Votes | Up and down buttons around a score, at most one pressed, either revocable. Two `vk-toggle-button`s cannot express "pressing one releases the other", and the down state needs the danger colour. |
| `vk-markdown-editor` | Write a Suggestion, Comment composer | Write/Preview tabs, a formatting toolbar, drop or paste images with an upload row and progress, and a hint line. `vk-textarea` is a bare field, `vk-file-input` is a separate drop zone, `vk-editable` is inline editing. The preview must use the same renderer as `vk-markdown`. Upload calls go through a hook (`upload-url` attribute or event) so the hub can enforce its own limits. |
| `vk-chip-select` (multi) | Projects on Write a Suggestion | A multi-select shown as toggle chips that posts every chosen value (`name="project"` repeated). `vk-select` and `vk-combobox` hold one value; `vk-tag` is a display chip, not a form control. |
| `vk-room-message` (+ `vk-reactions`) | Chat, side column on the front page | A flat Matrix message: avatar, name, time, formatted body, reply quote, thread link, reactions, "(edited)", day separators. `vk-chat-bubble` is a left/right bubble for a two-party chat, and `vk-chat-history` brings its own input and header. Read-only by design. |
| `vk-comment-thread` (+ `vk-comment`) | Suggestion page | Nested replies with indent rules, author, role tag (Admin), time, "edited", a deleted-Member state, and an actions row (score, Reply). Nothing in the library nests; `vk-chat-bubble` is not threaded. Hub and Roast-style tools would share it. |
| `vk-sortable` (rows) | Admin Projects | Drag to reorder table rows with a grip and keyboard moves (up/down), posting the new order. `vk-kanban` reorders cards between columns, not rows of a table. |

## Library: existing components that fall short

| Component | Used on | What is missing |
| --- | --- | --- |
| `vk-badge` | Status everywhere, stage | An icon slot or `icon` attribute. The design shows each Status with its own icon (Open lightbulb, On roadmap map, Shipped rocket, Duplicate copy, Rejected ban) and no dot; `vk-badge` offers only `dot`. Also needs a dashed `muted` variant for Duplicate. |
| `vk-navbar` | header on every screen | An `actions` slot at the end (Sign in, or My suggestions and the account avatar), the current page marked with `aria-current` and its underline, and a sticky option. Today it has only `brand` and the default slot. |
| `vk-segmented` | Top/New, admin Roles/Projects | Link mode: `<a href aria-current>` children, so a server-rendered page switches sort by URL and works without JS. Today it takes `options` and emits `vk-change`. |
| `vk-tabs` | My suggestions (Written, Voted), Write/Preview | Link mode as above, without panels, and a count next to each label. |
| `vk-callout` | Status note at the top of a Suggestion | Tone variants beyond note/tip/important: accent (On roadmap), success (Shipped), muted (Duplicate), danger (Rejected), with an icon slot. `vk-alert` has the tones but reads as a system message and lacks a muted one. |
| `vk-table` | Admin Roles, Admin Projects | Cells with markup (chips, Rule tags, buttons, avatars). `vk-table` takes `rows` as JSON strings. It should accept a slotted light-DOM `<table>` and style it, like the E1 slotted controls. |
| `vk-combobox` | Duplicate picker in the Admin status panel | An inline (always open) mode with the option list under the search field, and two-part options (number in mono, then title). It is a dropdown today. |
| `vk-kanban` | Roadmap | A read-only mode where cards are links and nothing drags. Check whether `vk-kanban` can do this before building `vk-board`. |
| `vk-sidebar` | Chat room list, Admin Role list | A current item (`aria-current`) with the accent rule on its left, and a horizontal scrolling strip on a phone. Without it, a plain `vk-list` of links needs the same styling in the hub. |
| `vk-file-input` | Write a Suggestion | An inline (one-line) variant with progress per file, used inside `vk-markdown-editor`. |

## App compositions (build in the hub)

| Part | Built from | Notes |
| --- | --- | --- |
| Suggestion row | `vk-vote`, `vk-badge`, `vk-tag`, `vk-link` | Title, one-line excerpt (hidden on a phone), Status, Projects, author and age, comment count, "of #12" for a Duplicate, "Your vote for #18 counts here" in My suggestions. Same row on the front page, Project page and My suggestions. |
| Roadmap tile | `vk-card hoverable`, `vk-tag` | Title, Projects, version for Shipped, vote count. |
| Side feeds | `vk-list` | Latest changes (Project, version, date, first line) and newest chat messages on the front page and the Project page. |
| Changelog release | `vk-markdown prose`, `vk-card` | Version and date column, Keep a Changelog sections from the Project's `CHANGELOG.md`, Shipped Suggestions box on top. |
| Similar suggestions | `vk-list`, `vk-badge` | Live hints under the title field, `aria-live="polite"`. |
| Admin status panel | `vk-card`, `vk-radio`, `vk-combobox`, `vk-button` | Status radios, Duplicate picker, version field for Shipped and reason for Rejected (same slot), Revisions link. |
| Role and Permission editor | `vk-table`, `vk-tag`, `vk-combobox`, `vk-menu` | Permissions with their Rules, inherited ones marked "from Guest"; Members with removable Role chips and the fixed Member Role. |
| Auth screens | `vk-form`, `vk-input`, `vk-button`, `vk-otp` | Clerk headless SDK behind them (ADR 0002). Provider buttons carry the real GitHub, GitLab and MetaMask marks in their own colours. |
