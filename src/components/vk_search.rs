//! `<vk-search>` from SlopKit UI (`packages/components/forms/vk-search.js`).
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

/// Search input with icon, clear button, and debounced vk-search event.
///
/// Renders `<vk-search>`. Typed props cover enum and boolean attributes; pass every
/// other attribute (`name`, `value`, `href`, `aria-*`, `data-*`, …) through `attrs`
/// and content, including named-slot elements (`slot="…"`), as children.
///
/// # Props
///
/// - `disabled: bool` → `disabled`
///
/// # Attributes (through `attrs`)
///
/// `placeholder`, `debounce`, `label`, `value`
///
/// # Slots
///
/// - `default` — Main content
///
/// # Events
///
/// - `vk-search` — { value: string }
///
/// # Markup
///
/// ```html
/// <vk-search placeholder="Filter results…"></vk-search>
/// ```
#[component]
pub async fn vk_search(
    cx: &Cx,
    #[default] disabled: bool,
    #[default] attrs: Attributes,
    #[default] child: Child<'_>,
) -> Result<impl View> {
    Ok(view! {
        <vk-search disabled=(disabled) (attrs)>(child)</vk-search>
    })
}
