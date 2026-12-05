//! `<vk-sortable>` from SlopKit UI (`packages/components/data-display/vk-sortable.js`).
//!
//! Installed from the `slopkit-ui` registry. The element itself is defined by the
//! library's JavaScript, which `slopkit_ui::head` loads; this module only renders
//! its markup on the server.

#![allow(dead_code, clippy::doc_markdown, clippy::similar_names)]

use topcoat::{
    Result,
    context::Cx,
    view::{Attributes, Child, View, component, view},
};

/// Reorder rows by dragging a grip (mouse, pen or touch) or from the keyboard, and post the new order. Wraps light-DOM markup it does not move into Shadow DOM: a `<table>` (its `<tbody>` rows), a `<ul>`/`<ol>` (its items), or direct children. Put a hidden `<input name="order" value="id">` in each row and the order posts in DOM order with the enclosing form. Without JS, author-provided `<button name="move" value="id:up">` fallbacks marked `data-sort-fallback` let the server reorder; once defined they are hidden. Keyboard on a grip: Space/Enter picks up, ArrowUp/ArrowDown (Home/End) move, Space/Enter drops, Escape cancels; Alt+ArrowUp/ArrowDown moves directly. Moves are announced.
///
/// Renders `<vk-sortable>`. Typed props cover enum and boolean attributes; pass every
/// other attribute (`name`, `value`, `href`, `aria-*`, `data-*`, …) through `attrs`
/// and content, including named-slot elements (`slot="…"`), as children.
///
/// # Props
///
/// - `auto_submit: bool` → `auto-submit` — Submit the enclosing form after each completed move
/// - `disabled: bool` → `disabled` — Grips stop working
///
/// # Attributes (through `attrs`)
///
/// `items`, `label`
///
/// # Slots
///
/// - `default` — The sortable markup. Per row: optional `[data-sort-handle]` (else a grip button is added to the `[data-sort-grip]` cell, or the first cell), `data-id` or a hidden input for the id, `data-label` for announcements, `data-sort-locked` to pin the row
///
/// # Events
///
/// - `vk-reorder` — { order: string[], id: string, from: number, to: number } — a move was completed (0-based indexes)
///
/// # Markup
///
/// ```html
/// <form method="post" action="/admin/projects/order"><vk-sortable label="project"><table><thead><tr><th></th><th>Project</th><th data-sort-fallback>Move</th></tr></thead><tbody><tr data-label="Clown"><td data-sort-grip><input type="hidden" name="order" value="clown"></td><td>Clown</td><td data-sort-fallback><button name="move" value="clown:down">Down</button></td></tr><tr data-label="Pot"><td data-sort-grip><input type="hidden" name="order" value="pot"></td><td>Pot</td><td data-sort-fallback><button name="move" value="pot:up">Up</button></td></tr></tbody></table></vk-sortable><button>Save order</button></form>
/// ```
#[component]
pub async fn vk_sortable(
    cx: &Cx,
    #[default] auto_submit: bool,
    #[default] disabled: bool,
    #[default] attrs: Attributes,
    #[default] child: Child<'_>,
) -> Result<impl View> {
    Ok(view! {
        <vk-sortable auto-submit=(auto_submit) disabled=(disabled) (attrs)>(child)</vk-sortable>
    })
}
