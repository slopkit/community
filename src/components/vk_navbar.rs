//! `<vk-navbar>` from SlopKit UI (`packages/components/navigation/vk-navbar.js`).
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

/// Top navigation bar: brand, page links with the current one underlined, an actions area, and a menu button on narrow widths.
///
/// Renders `<vk-navbar>`. Typed props cover enum and boolean attributes; pass every
/// other attribute (`name`, `value`, `href`, `aria-*`, `data-*`, …) through `attrs`
/// and content, including named-slot elements (`slot="…"`), as children.
///
/// # Props
///
/// - `sticky: bool` → `sticky` — Stick to the top of the viewport while scrolling
/// - `mobile_open: bool` → `mobile-open` — Narrow widths: show the link list as a panel under the bar (set by the menu button)
///
/// # Attributes (through `attrs`)
///
/// `brand-href`, `label`
///
/// # Slots
///
/// - `brand` — Logo / brand (an &lt;a href&gt; here is used as the brand link)
/// - `default` — Page links: &lt;a href&gt;, mark the current page with aria-current="page"
/// - `actions` — End of the bar, always visible: sign-in button, account avatar
///
/// # Events
///
/// - `vk-toggle` — { open: boolean } when the menu button opens or closes the panel
///
/// # Markup
///
/// ```html
/// <vk-navbar sticky> <a slot="brand" href="/">App</a> <a href="/" aria-current="page">Home</a> <a href="/docs">Docs</a> <vk-button slot="actions" size="sm"><a href="/sign-in">Sign in</a></vk-button> </vk-navbar>
/// ```
#[component]
pub async fn vk_navbar(
    cx: &Cx,
    #[default] sticky: bool,
    #[default] mobile_open: bool,
    #[default] attrs: Attributes,
    #[default] child: Child<'_>,
) -> Result<impl View> {
    Ok(view! {
        <vk-navbar sticky=(sticky) mobile-open=(mobile_open) (attrs)>(child)</vk-navbar>
    })
}
