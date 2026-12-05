//! `<vk-empty>` from SlopKit UI (`packages/components/data-display/vk-empty.js`).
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

/// Placeholder when lists or tables have no data.
///
/// Renders `<vk-empty>`. Typed props cover enum and boolean attributes; pass every
/// other attribute (`name`, `value`, `href`, `aria-*`, `data-*`, …) through `attrs`
/// and content, including named-slot elements (`slot="…"`), as children.
///
/// # Attributes (through `attrs`)
///
/// `title`, `description`
///
/// # Slots
///
/// - `icon`
/// - `actions` — CTA buttons
///
/// # Markup
///
/// ```html
/// <vk-empty title="No results" description="Try adjusting your filters."></vk-empty>
/// ```
#[component]
pub async fn vk_empty(
    cx: &Cx,
    #[default] attrs: Attributes,
    #[default] child: Child<'_>,
) -> Result<impl View> {
    Ok(view! {
        <vk-empty (attrs)>(child)</vk-empty>
    })
}
