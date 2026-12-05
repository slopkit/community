//! `<vk-avatar>` from SlopKit UI (`packages/components/media/vk-avatar.js`).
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

/// Values of the `size` attribute of [`vk_avatar`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum VkAvatarSize {
    /// `size="sm"`
    Sm,
    /// `size="md"`
    Md,
    /// `size="lg"`
    Lg,
}

impl VkAvatarSize {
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

/// Values of the `status` attribute of [`vk_avatar`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum VkAvatarStatus {
    /// `status="online"`
    Online,
    /// `status="away"`
    Away,
    /// `status="offline"`
    Offline,
    /// `status="busy"`
    Busy,
}

impl VkAvatarStatus {
    /// The attribute value.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Online => "online",
            Self::Away => "away",
            Self::Offline => "offline",
            Self::Busy => "busy",
        }
    }
}

/// User avatar with initials, image, or status.
///
/// Renders `<vk-avatar>`. Typed props cover enum and boolean attributes; pass every
/// other attribute (`name`, `value`, `href`, `aria-*`, `data-*`, …) through `attrs`
/// and content, including named-slot elements (`slot="…"`), as children.
///
/// # Props
///
/// - `size: VkAvatarSize` → `size`
/// - `square: bool` → `square`
/// - `status: VkAvatarStatus` → `status`
///
/// # Attributes (through `attrs`)
///
/// `src`, `initials`, `alt`
///
/// # Slots
///
/// - `default` — Main content
///
/// # Markup
///
/// ```html
/// <vk-avatar initials="AB" status="online"></vk-avatar>
/// ```
#[component]
pub async fn vk_avatar(
    cx: &Cx,
    #[default]
    #[into]
    size: Option<VkAvatarSize>,
    #[default] square: bool,
    #[default]
    #[into]
    status: Option<VkAvatarStatus>,
    #[default] attrs: Attributes,
    #[default] child: Child<'_>,
) -> Result<impl View> {
    Ok(view! {
        <vk-avatar size=(size.map(VkAvatarSize::as_str)) square=(square) status=(status.map(VkAvatarStatus::as_str)) (attrs)>(child)</vk-avatar>
    })
}
