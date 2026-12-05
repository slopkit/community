//! `<vk-badge>` from SlopKit UI (`packages/components/feedback/vk-badge.js`).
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

/// Values of the `variant` attribute of [`vk_badge`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum VkBadgeVariant {
    /// `variant="primary"` (the element's default)
    Primary,
    /// `variant="success"`
    Success,
    /// `variant="warning"`
    Warning,
    /// `variant="danger"`
    Danger,
    /// `variant="info"`
    Info,
    /// `variant="neutral"`
    Neutral,
    /// `variant="muted"`
    Muted,
}

impl VkBadgeVariant {
    /// The attribute value.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Primary => "primary",
            Self::Success => "success",
            Self::Warning => "warning",
            Self::Danger => "danger",
            Self::Info => "info",
            Self::Neutral => "neutral",
            Self::Muted => "muted",
        }
    }
}

/// Values of the `size` attribute of [`vk_badge`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum VkBadgeSize {
    /// `size="sm"`
    Sm,
    /// `size="md"` (the element's default)
    Md,
    /// `size="lg"`
    Lg,
}

impl VkBadgeSize {
    /// The attribute value.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Sm => "sm",
            Self::Md => "md",
            Self::Lg => "lg",
        }
    }
}

/// Small status label or count, optionally led by an icon.
///
/// Renders `<vk-badge>`. Typed props cover enum and boolean attributes; pass every
/// other attribute (`name`, `value`, `href`, `aria-*`, `data-*`, …) through `attrs`
/// and content, including named-slot elements (`slot="…"`), as children.
///
/// # Props
///
/// - `variant: VkBadgeVariant` → `variant` (default `primary`) — Tone; muted is quiet and dashed (e.g. a Duplicate)
/// - `size: VkBadgeSize` → `size` (default `md`)
/// - `solid: bool` → `solid` — Solid background
/// - `dot: bool` → `dot` — Legacy status dot; prefer icon
///
/// # Attributes (through `attrs`)
///
/// `icon`
///
/// # Slots
///
/// - `default` — Label
/// - `icon` — Custom leading icon (overrides the icon attribute)
///
/// # Markup
///
/// ```html
/// <vk-badge variant="primary" icon="map">On roadmap</vk-badge>
/// ```
#[component]
pub async fn vk_badge(
    cx: &Cx,
    #[default]
    #[into]
    variant: Option<VkBadgeVariant>,
    #[default]
    #[into]
    size: Option<VkBadgeSize>,
    #[default] solid: bool,
    #[default] dot: bool,
    #[default] attrs: Attributes,
    #[default] child: Child<'_>,
) -> Result<impl View> {
    Ok(view! {
        <vk-badge variant=(variant.map(VkBadgeVariant::as_str)) size=(size.map(VkBadgeSize::as_str)) solid=(solid) dot=(dot) (attrs)>(child)</vk-badge>
    })
}
