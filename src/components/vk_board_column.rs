//! `<vk-board-column>` from SlopKit UI (`packages/components/data-display/vk-board-column.js`).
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

/// One `vk-board` column: a heading (e.g. a status badge with its icon), an optional count, then cards, which are light-DOM `<a href>` links styled as quiet tiles by `slopkit-ui.css` (also without JS) or any element such as `vk-card`.
///
/// Renders `<vk-board-column>`. Typed props cover enum and boolean attributes; pass every
/// other attribute (`name`, `value`, `href`, `aria-*`, `data-*`, …) through `attrs`
/// and content, including named-slot elements (`slot="…"`), as children.
///
/// # Slots
///
/// - `heading` — Column heading element, e.g. `<h2 slot="heading">`
/// - `count` — Number shown at the end of the heading row
/// - `default` — Cards: `<a href>` tiles (an inner `<h3>` is the title) or `vk-card`s
///
/// # Markup
///
/// ```html
/// <vk-board-column><h2 slot="heading"><vk-badge variant="neutral"><vk-icon name="lightbulb" size="13"></vk-icon>Open</vk-badge> Most voted</h2><span slot="count">2</span><a href="#a"><h3>Run stacks on macOS</h3></a><a href="#b"><h3>Show CPU profiles</h3></a></vk-board-column>
/// ```
#[component]
pub async fn vk_board_column(
    cx: &Cx,
    #[default] attrs: Attributes,
    #[default] child: Child<'_>,
) -> Result<impl View> {
    Ok(view! {
        <vk-board-column (attrs)>(child)</vk-board-column>
    })
}
