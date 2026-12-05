//! `<vk-text>` from SlopKit UI (`packages/components/typography/vk-text.js`).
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

/// Values of the `size` attribute of [`vk_text`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum VkTextSize {
    /// `size="xs"`
    Xs,
    /// `size="sm"`
    Sm,
    /// `size="base"`
    Base,
    /// `size="lg"`
    Lg,
    /// `size="xl"`
    Xl,
}

impl VkTextSize {
    /// The attribute value.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Xs => "xs",
            Self::Sm => "sm",
            Self::Base => "base",
            Self::Lg => "lg",
            Self::Xl => "xl",
        }
    }
}

/// Values of the `weight` attribute of [`vk_text`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum VkTextWeight {
    /// `weight="normal"`
    Normal,
    /// `weight="medium"`
    Medium,
    /// `weight="semibold"`
    Semibold,
    /// `weight="bold"`
    Bold,
}

impl VkTextWeight {
    /// The attribute value.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Normal => "normal",
            Self::Medium => "medium",
            Self::Semibold => "semibold",
            Self::Bold => "bold",
        }
    }
}

/// Values of the `color` attribute of [`vk_text`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum VkTextColor {
    /// `color="default"`
    Default,
    /// `color="secondary"`
    Secondary,
    /// `color="muted"`
    Muted,
    /// `color="primary"`
    Primary,
    /// `color="danger"`
    Danger,
    /// `color="success"`
    Success,
}

impl VkTextColor {
    /// The attribute value.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::Secondary => "secondary",
            Self::Muted => "muted",
            Self::Primary => "primary",
            Self::Danger => "danger",
            Self::Success => "success",
        }
    }
}

/// Values of the `align` attribute of [`vk_text`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum VkTextAlign {
    /// `align="left"`
    Left,
    /// `align="center"`
    Center,
    /// `align="right"`
    Right,
}

impl VkTextAlign {
    /// The attribute value.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Left => "left",
            Self::Center => "center",
            Self::Right => "right",
        }
    }
}

/// Styled inline or block text.
///
/// Renders `<vk-text>`. Typed props cover enum and boolean attributes; pass every
/// other attribute (`name`, `value`, `href`, `aria-*`, `data-*`, …) through `attrs`
/// and content, including named-slot elements (`slot="…"`), as children.
///
/// # Props
///
/// - `size: VkTextSize` → `size`
/// - `weight: VkTextWeight` → `weight`
/// - `color: VkTextColor` → `color`
/// - `truncate: bool` → `truncate` — Single-line ellipsis
/// - `align: VkTextAlign` → `align`
///
/// # Attributes (through `attrs`)
///
/// `as`
///
/// # Slots
///
/// - `default` — Main content
///
/// # Markup
///
/// ```html
/// <vk-text size="lg" weight="medium">Lead paragraph</vk-text>
/// ```
#[component]
pub async fn vk_text(
    cx: &Cx,
    #[default]
    #[into]
    size: Option<VkTextSize>,
    #[default]
    #[into]
    weight: Option<VkTextWeight>,
    #[default]
    #[into]
    color: Option<VkTextColor>,
    #[default] truncate: bool,
    #[default]
    #[into]
    align: Option<VkTextAlign>,
    #[default] attrs: Attributes,
    #[default] child: Child<'_>,
) -> Result<impl View> {
    Ok(view! {
        <vk-text size=(size.map(VkTextSize::as_str)) weight=(weight.map(VkTextWeight::as_str)) color=(color.map(VkTextColor::as_str)) truncate=(truncate) align=(align.map(VkTextAlign::as_str)) (attrs)>(child)</vk-text>
    })
}
