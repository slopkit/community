//! `<vk-tabs>` from SlopKit UI (`packages/components/navigation/vk-tabs.js`).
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

/// Values of the `variant` attribute of [`vk_tabs`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum VkTabsVariant {
    /// `variant="underline"` (the element's default)
    Underline,
    /// `variant="pills"`
    Pills,
}

impl VkTabsVariant {
    /// The attribute value.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Underline => "underline",
            Self::Pills => "pills",
        }
    }
}

/// Tabbed panels with underline or pill variant. With only &lt;a href&gt; children it is link navigation instead (no panels): each tab is a page, the current one has aria-current="page", and a data-count attribute shows a count after the label.
///
/// Renders `<vk-tabs>`. Typed props cover enum and boolean attributes; pass every
/// other attribute (`name`, `value`, `href`, `aria-*`, `data-*`, …) through `attrs`
/// and content, including named-slot elements (`slot="…"`), as children.
///
/// # Props
///
/// - `variant: VkTabsVariant` → `variant` (default `underline`)
/// - `embedded: bool` → `embedded` — Panel-style chrome when nested in vk-panel
///
/// # Attributes (through `attrs`)
///
/// `labels`, `active`, `label`
///
/// # Slots
///
/// - `default` — Panel mode: one element per panel. Link mode: &lt;a href&gt; tabs, the current one with aria-current="page", optional data-count="7"
///
/// # Events
///
/// - `vk-change` — { index: number } (panel mode)
///
/// # Markup
///
/// ```html
/// <vk-tabs label="My suggestions"><a href="?tab=written" data-count="2">Written</a><a href="?tab=voted" aria-current="page" data-count="7">Voted</a></vk-tabs>
/// <vk-panel fill="sunken" padding="none"><vk-tabs embedded labels="Primary,Secondary"><div>...</div><div>...</div></vk-tabs></vk-panel>
/// ```
#[component]
pub async fn vk_tabs(
    cx: &Cx,
    #[default]
    #[into]
    variant: Option<VkTabsVariant>,
    #[default] embedded: bool,
    #[default] attrs: Attributes,
    #[default] child: Child<'_>,
) -> Result<impl View> {
    Ok(view! {
        <vk-tabs variant=(variant.map(VkTabsVariant::as_str)) embedded=(embedded) (attrs)>(child)</vk-tabs>
    })
}
