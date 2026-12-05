//! `<vk-board>` from SlopKit UI (`packages/components/data-display/vk-board.js`).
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

/// Values of the `layout` attribute of [`vk_board`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum VkBoardLayout {
    /// `layout="stack"` (the element's default)
    Stack,
    /// `layout="scroll"`
    Scroll,
}

impl VkBoardLayout {
    /// The attribute value.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Stack => "stack",
            Self::Scroll => "scroll",
        }
    }
}

/// Read-only board of server-rendered `vk-board-column`s (heading, count, card links); nothing drags (use `vk-kanban` for that). Columns sit side by side and scroll sideways when they don't fit; below --vk-breakpoint-sm they stack, or keep scrolling with `layout="scroll"`. Without JS, `slopkit-ui.css` lays the columns out in a wrapping row.
///
/// Renders `<vk-board>`. Typed props cover enum and boolean attributes; pass every
/// other attribute (`name`, `value`, `href`, `aria-*`, `data-*`, …) through `attrs`
/// and content, including named-slot elements (`slot="…"`), as children.
///
/// # Props
///
/// - `layout: VkBoardLayout` → `layout` (default `stack`) — Narrow-width behavior: stack columns, or keep them in a sideways-scrolling row
///
/// # Slots
///
/// - `default` — `vk-board-column` elements (give the board an `aria-label` to make it a named region)
///
/// # Markup
///
/// ```html
/// <vk-board aria-label="Roadmap"><vk-board-column><h2 slot="heading"><vk-badge variant="primary"><vk-icon name="map" size="13"></vk-icon>On roadmap</vk-badge></h2><span slot="count">1</span><a href="#s1"><h3>Pin a comment to a line of the diff</h3></a></vk-board-column><vk-board-column><h2 slot="heading"><vk-badge variant="success"><vk-icon name="rocket" size="13"></vk-icon>Shipped</vk-badge></h2><span slot="count">1</span><a href="#s2"><h3>Manage worktrees with plain git</h3></a></vk-board-column></vk-board>
/// ```
#[component]
pub async fn vk_board(
    cx: &Cx,
    #[default]
    #[into]
    layout: Option<VkBoardLayout>,
    #[default] attrs: Attributes,
    #[default] child: Child<'_>,
) -> Result<impl View> {
    Ok(view! {
        <vk-board layout=(layout.map(VkBoardLayout::as_str)) (attrs)>(child)</vk-board>
    })
}
