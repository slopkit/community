//! `<vk-segmented>` from SlopKit UI (`packages/components/forms/vk-segmented.js`).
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

/// Single-select segmented control. With &lt;a href&gt; children it is a link switcher (sort order, admin section) that works without JS.
///
/// Renders `<vk-segmented>`. Typed props cover enum and boolean attributes; pass every
/// other attribute (`name`, `value`, `href`, `aria-*`, `data-*`, …) through `attrs`
/// and content, including named-slot elements (`slot="…"`), as children.
///
/// # Props
///
/// - `wrap: bool` → `wrap` — Separate chips that wrap onto new lines, for many items
/// - `full: bool` → `full` — Fill the available width; items share it
///
/// # Attributes (through `attrs`)
///
/// `options`, `value`, `label`
///
/// # Slots
///
/// - `default` — Link mode: &lt;a href&gt; items, the current one with aria-current="page"
///
/// # Events
///
/// - `vk-change` — { value: string } (button mode)
///
/// # Markup
///
/// ```html
/// <vk-segmented label="Sort"><a href="?sort=top" aria-current="page">Top</a><a href="?sort=new">New</a></vk-segmented>
/// ```
#[component]
pub async fn vk_segmented(
    cx: &Cx,
    #[default] wrap: bool,
    #[default] full: bool,
    #[default] attrs: Attributes,
    #[default] child: Child<'_>,
) -> Result<impl View> {
    Ok(view! {
        <vk-segmented wrap=(wrap) full=(full) (attrs)>(child)</vk-segmented>
    })
}
