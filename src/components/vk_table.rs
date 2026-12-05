//! `<vk-table>` from SlopKit UI (`packages/components/data-display/vk-table.js`).
//!
//! Installed from the `slopkit-ui` registry. The element itself is defined by the
//! library's JavaScript, which `slopkit_ui::head` loads; this module only renders
//! its markup on the server.

#![allow(
    dead_code,
    clippy::doc_markdown,
    clippy::similar_names,
    clippy::fn_params_excessive_bools
)]

use topcoat::{
    Result,
    context::Cx,
    view::{Attributes, Child, View, component, view},
};

/// Data table from JSON `columns`/`rows`, or a server-rendered light-DOM `<table>` (direct child) whose cells hold any markup; the slotted table is styled by `slopkit-ui.css` so it also reads right before upgrade and with JS off (it scrolls sideways instead of stacking). `striped`, `striped-cols`, `hover` and `stack-sm` apply to both modes; with `stack-sm`, slotted cells get `data-label` from the `<thead>` text unless set (an empty header gives an unlabeled full-width cell). Rows with `aria-selected="true"` or `aria-current` are highlighted. `sortable`/`vk-sort` are JSON-mode only; the author's rows are never moved, cloned or re-rendered.
///
/// Renders `<vk-table>`. Typed props cover enum and boolean attributes; pass every
/// other attribute (`name`, `value`, `href`, `aria-*`, `data-*`, …) through `attrs`
/// and content, including named-slot elements (`slot="…"`), as children.
///
/// # Props
///
/// - `striped: bool` → `striped` — Alternate row background stripes
/// - `striped_cols: bool` → `striped-cols` — Alternate column background stripes
/// - `hover: bool` → `hover` — Highlight the row under the pointer
/// - `sortable: bool` → `sortable` — Clickable column headers with sort affordance (JSON mode only)
/// - `stack_sm: bool` → `stack-sm` — Stack rows as labeled cards when narrower than --vk-table-stack-bp
///
/// # Attributes (through `attrs`)
///
/// `columns`, `rows`, `caption`
///
/// # Slots
///
/// - `default` — A `<table>` with `<thead>`/`<tbody>` (slotted mode); otherwise fallback content shown when `rows` is empty
///
/// # Events
///
/// - `vk-sort` — { key: string, dir: "asc"|"desc" } (JSON mode)
///
/// # Markup
///
/// ```html
/// <vk-table hover stack-sm><table><thead><tr><th>Member</th><th>Roles</th><th></th></tr></thead><tbody><tr><td>ada</td><td><vk-tag>Admin</vk-tag></td><td><vk-button size="sm" variant="ghost">Edit</vk-button></td></tr></tbody></table></vk-table>
/// ```
#[component]
pub async fn vk_table(
    cx: &Cx,
    #[default] striped: bool,
    #[default] striped_cols: bool,
    #[default] hover: bool,
    #[default] sortable: bool,
    #[default] stack_sm: bool,
    #[default] attrs: Attributes,
    #[default] child: Child<'_>,
) -> Result<impl View> {
    Ok(view! {
        <vk-table striped=(striped) striped-cols=(striped_cols) hover=(hover) sortable=(sortable) stack-sm=(stack_sm) (attrs)>(child)</vk-table>
    })
}
