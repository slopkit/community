//! `<vk-page-header>` from SlopKit UI (`packages/components/layout/vk-page-header.js`).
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

/// Tool page shell with title, description, breadcrumb, and actions.
///
/// Renders `<vk-page-header>`. Typed props cover enum and boolean attributes; pass every
/// other attribute (`name`, `value`, `href`, `aria-*`, `data-*`, …) through `attrs`
/// and content, including named-slot elements (`slot="…"`), as children.
///
/// # Attributes (through `attrs`)
///
/// `title`, `description`
///
/// # Slots
///
/// - `breadcrumb`
/// - `actions`
///
/// # Markup
///
/// ```html
/// <vk-page-header title="Research Dashboard" description="Compare findings."><vk-button slot="actions" size="sm">Export</vk-button></vk-page-header>
/// ```
#[component]
pub async fn vk_page_header(
    cx: &Cx,
    #[default] attrs: Attributes,
    #[default] child: Child<'_>,
) -> Result<impl View> {
    Ok(view! {
        <vk-page-header (attrs)>(child)</vk-page-header>
    })
}
