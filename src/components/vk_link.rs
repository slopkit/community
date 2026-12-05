//! `<vk-link>` from SlopKit UI (`packages/components/typography/vk-link.js`).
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

/// Values of the `variant` attribute of [`vk_link`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum VkLinkVariant {
    /// `variant="default"`
    Default,
    /// `variant="muted"`
    Muted,
}

impl VkLinkVariant {
    /// The attribute value.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::Muted => "muted",
        }
    }
}

/// Styled link with optional external indicator.
///
/// Renders `<vk-link>`. Typed props cover enum and boolean attributes; pass every
/// other attribute (`name`, `value`, `href`, `aria-*`, `data-*`, …) through `attrs`
/// and content, including named-slot elements (`slot="…"`), as children.
///
/// # Props
///
/// - `external: bool` → `external`
/// - `variant: VkLinkVariant` → `variant`
///
/// # Attributes (through `attrs`)
///
/// `href`, `target`
///
/// # Slots
///
/// - `default` — Main content
///
/// # Markup
///
/// ```html
/// <vk-link href="https://example.com" external>Documentation</vk-link>
/// ```
#[component]
pub async fn vk_link(
    cx: &Cx,
    #[default] external: bool,
    #[default]
    #[into]
    variant: Option<VkLinkVariant>,
    #[default] attrs: Attributes,
    #[default] child: Child<'_>,
) -> Result<impl View> {
    Ok(view! {
        <vk-link external=(external) variant=(variant.map(VkLinkVariant::as_str)) (attrs)>(child)</vk-link>
    })
}
