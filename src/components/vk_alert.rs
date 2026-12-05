//! `<vk-alert>` from SlopKit UI (`packages/components/feedback/vk-alert.js`).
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

/// Values of the `variant` attribute of [`vk_alert`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum VkAlertVariant {
    /// `variant="info"` (the element's default)
    Info,
    /// `variant="success"`
    Success,
    /// `variant="warning"`
    Warning,
    /// `variant="danger"`
    Danger,
}

impl VkAlertVariant {
    /// The attribute value.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Info => "info",
            Self::Success => "success",
            Self::Warning => "warning",
            Self::Danger => "danger",
        }
    }
}

/// Inline alert banner with semantic variants.
///
/// Renders `<vk-alert>`. Typed props cover enum and boolean attributes; pass every
/// other attribute (`name`, `value`, `href`, `aria-*`, `data-*`, …) through `attrs`
/// and content, including named-slot elements (`slot="…"`), as children.
///
/// # Props
///
/// - `variant: VkAlertVariant` → `variant` (default `info`)
/// - `dismissible: bool` → `dismissible`
///
/// # Slots
///
/// - `default` — Main content
///
/// # Events
///
/// - `vk-dismiss` — {}
///
/// # Markup
///
/// ```html
/// <vk-alert variant="success" dismissible>Saved successfully.</vk-alert>
/// ```
#[component]
pub async fn vk_alert(
    cx: &Cx,
    #[default]
    #[into]
    variant: Option<VkAlertVariant>,
    #[default] dismissible: bool,
    #[default] attrs: Attributes,
    #[default] child: Child<'_>,
) -> Result<impl View> {
    Ok(view! {
        <vk-alert variant=(variant.map(VkAlertVariant::as_str)) dismissible=(dismissible) (attrs)>(child)</vk-alert>
    })
}
