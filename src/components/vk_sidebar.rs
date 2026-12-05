//! `<vk-sidebar>` from SlopKit UI (`packages/components/navigation/vk-sidebar.js`).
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

/// Values of the `strip` attribute of [`vk_sidebar`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum VkSidebarStrip {
    /// `strip="sidebar"` (the element's default)
    Sidebar,
    /// `strip="lg"`
    Lg,
    /// `strip="md"`
    Md,
    /// `strip="sm"`
    Sm,
    /// `strip="xs"`
    Xs,
    /// `strip="none"`
    None,
}

impl VkSidebarStrip {
    /// The attribute value.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Sidebar => "sidebar",
            Self::Lg => "lg",
            Self::Md => "md",
            Self::Sm => "sm",
            Self::Xs => "xs",
            Self::None => "none",
        }
    }
}

/// Side navigation: a list of links with the current one marked, collapsible to a rail, and a horizontal scrolling strip on a phone.
///
/// Renders `<vk-sidebar>`. Typed props cover enum and boolean attributes; pass every
/// other attribute (`name`, `value`, `href`, `aria-*`, `data-*`, …) through `attrs`
/// and content, including named-slot elements (`slot="…"`), as children.
///
/// # Props
///
/// - `collapsible: bool` → `collapsible` — Show the collapse button in the header
/// - `collapsed: bool` → `collapsed` — Narrow icon rail
/// - `strip: VkSidebarStrip` → `strip` (default `sidebar`) — Below this --vk-breakpoint-* the list becomes a horizontal scrolling strip; none keeps it vertical
///
/// # Attributes (through `attrs`)
///
/// `heading`, `label`
///
/// # Slots
///
/// - `default` — Links: &lt;a href&gt;, mark the current one with aria-current="page"; &lt;h3&gt; and &lt;hr&gt; group them. For the collapsed rail, lead each link with a vk-icon and wrap its text in a &lt;span&gt; (hidden in the rail)
/// - `brand` — Logo / title in the header
///
/// # Events
///
/// - `vk-toggle` — { collapsed: boolean }
///
/// # Markup
///
/// ```html
/// <vk-sidebar heading="Rooms"> <a href="?room=community">#community</a> <a href="?room=pot" aria-current="page">#pot</a> <a href="?room=rig">#rig</a> </vk-sidebar>
/// ```
#[component]
pub async fn vk_sidebar(
    cx: &Cx,
    #[default] collapsible: bool,
    #[default] collapsed: bool,
    #[default]
    #[into]
    strip: Option<VkSidebarStrip>,
    #[default] attrs: Attributes,
    #[default] child: Child<'_>,
) -> Result<impl View> {
    Ok(view! {
        <vk-sidebar collapsible=(collapsible) collapsed=(collapsed) strip=(strip.map(VkSidebarStrip::as_str)) (attrs)>(child)</vk-sidebar>
    })
}
