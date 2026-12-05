//! `<vk-callout>` from SlopKit UI (`packages/components/feedback/vk-callout.js`).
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

/// Values of the `variant` attribute of [`vk_callout`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum VkCalloutVariant {
    /// `variant="note"` (the element's default)
    Note,
    /// `variant="tip"`
    Tip,
    /// `variant="important"`
    Important,
    /// `variant="neutral"`
    Neutral,
    /// `variant="accent"`
    Accent,
    /// `variant="success"`
    Success,
    /// `variant="muted"`
    Muted,
    /// `variant="danger"`
    Danger,
}

impl VkCalloutVariant {
    /// The attribute value.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Note => "note",
            Self::Tip => "tip",
            Self::Important => "important",
            Self::Neutral => "neutral",
            Self::Accent => "accent",
            Self::Success => "success",
            Self::Muted => "muted",
            Self::Danger => "danger",
        }
    }
}

/// Aside box for research notes and status notes, with an optional leading icon.
///
/// Renders `<vk-callout>`. Typed props cover enum and boolean attributes; pass every
/// other attribute (`name`, `value`, `href`, `aria-*`, `data-*`, …) through `attrs`
/// and content, including named-slot elements (`slot="…"`), as children.
///
/// # Props
///
/// - `variant: VkCalloutVariant` → `variant` (default `note`) — Research tones are tinted; status tones (neutral, accent, success, muted, danger) sit on the surface with a coloured left rule
///
/// # Attributes (through `attrs`)
///
/// `title`, `icon`
///
/// # Slots
///
/// - `default` — Main content
/// - `title` — Rich heading (used when the title attribute is absent)
/// - `icon` — Custom leading icon (overrides the icon attribute)
///
/// # Markup
///
/// ```html
/// <vk-callout variant="accent" icon="map"><b>On roadmap.</b> Accepted and planned. Voting stays open until it ships.</vk-callout>
/// ```
#[component]
pub async fn vk_callout(
    cx: &Cx,
    #[default]
    #[into]
    variant: Option<VkCalloutVariant>,
    #[default] attrs: Attributes,
    #[default] child: Child<'_>,
) -> Result<impl View> {
    Ok(view! {
        <vk-callout variant=(variant.map(VkCalloutVariant::as_str)) (attrs)>(child)</vk-callout>
    })
}
