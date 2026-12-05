//! `<vk-tag>` from SlopKit UI (`packages/components/feedback/vk-tag.js`).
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

/// Values of the `variant` attribute of [`vk_tag`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum VkTagVariant {
    /// `variant="neutral"`
    Neutral,
    /// `variant="primary"`
    Primary,
    /// `variant="success"`
    Success,
    /// `variant="warning"`
    Warning,
    /// `variant="danger"`
    Danger,
}

impl VkTagVariant {
    /// The attribute value.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Neutral => "neutral",
            Self::Primary => "primary",
            Self::Success => "success",
            Self::Warning => "warning",
            Self::Danger => "danger",
        }
    }
}

/// Filter chip with optional remove and click events.
///
/// Renders `<vk-tag>`. Typed props cover enum and boolean attributes; pass every
/// other attribute (`name`, `value`, `href`, `aria-*`, `data-*`, …) through `attrs`
/// and content, including named-slot elements (`slot="…"`), as children.
///
/// # Props
///
/// - `variant: VkTagVariant` → `variant`
/// - `removable: bool` → `removable`
/// - `clickable: bool` → `clickable`
///
/// # Attributes (through `attrs`)
///
/// `value`
///
/// # Slots
///
/// - `default` — Main content
///
/// # Events
///
/// - `vk-remove` — { value: string }
/// - `vk-click` — { value: string }
///
/// # Markup
///
/// ```html
/// <vk-tag removable value="draft">Draft</vk-tag>
/// ```
#[component]
pub async fn vk_tag(
    cx: &Cx,
    #[default]
    #[into]
    variant: Option<VkTagVariant>,
    #[default] removable: bool,
    #[default] clickable: bool,
    #[default] attrs: Attributes,
    #[default] child: Child<'_>,
) -> Result<impl View> {
    Ok(view! {
        <vk-tag variant=(variant.map(VkTagVariant::as_str)) removable=(removable) clickable=(clickable) (attrs)>(child)</vk-tag>
    })
}
