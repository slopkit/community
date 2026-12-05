//! `<vk-card>` from SlopKit UI (`packages/components/data-display/vk-card.js`).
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

/// Values of the `variant` attribute of [`vk_card`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum VkCardVariant {
    /// `variant="outlined"`
    Outlined,
    /// `variant="elevated"`
    Elevated,
    /// `variant="filled"`
    Filled,
}

impl VkCardVariant {
    /// The attribute value.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Outlined => "outlined",
            Self::Elevated => "elevated",
            Self::Filled => "filled",
        }
    }
}

/// Values of the `padding` attribute of [`vk_card`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum VkCardPadding {
    /// `padding="none"`
    None,
    /// `padding="sm"`
    Sm,
    /// `padding="md"` (the element's default)
    Md,
    /// `padding="lg"`
    Lg,
}

impl VkCardPadding {
    /// The attribute value.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Sm => "sm",
            Self::Md => "md",
            Self::Lg => "lg",
        }
    }
}

/// Content card with header, body, and footer slots.
///
/// Renders `<vk-card>`. Typed props cover enum and boolean attributes; pass every
/// other attribute (`name`, `value`, `href`, `aria-*`, `data-*`, …) through `attrs`
/// and content, including named-slot elements (`slot="…"`), as children.
///
/// # Props
///
/// - `variant: VkCardVariant` → `variant`
/// - `padding: VkCardPadding` → `padding` (default `md`)
/// - `hoverable: bool` → `hoverable` — Lift on hover
/// - `fill: bool` → `fill` — Stretch body to fill available card height
///
/// # Slots
///
/// - `default` — Body
/// - `header` — Card title area
/// - `footer` — Actions area
///
/// # Markup
///
/// ```html
/// <vk-card variant="elevated" hoverable> <span slot="header">Title</span> Card body content. <span slot="footer"><vk-button size="sm">Action</vk-button></span> </vk-card>
/// ```
#[component]
pub async fn vk_card(
    cx: &Cx,
    #[default]
    #[into]
    variant: Option<VkCardVariant>,
    #[default]
    #[into]
    padding: Option<VkCardPadding>,
    #[default] hoverable: bool,
    #[default] fill: bool,
    #[default] attrs: Attributes,
    #[default] child: Child<'_>,
) -> Result<impl View> {
    Ok(view! {
        <vk-card variant=(variant.map(VkCardVariant::as_str)) padding=(padding.map(VkCardPadding::as_str)) hoverable=(hoverable) fill=(fill) (attrs)>(child)</vk-card>
    })
}
