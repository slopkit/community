//! `<vk-input>` from SlopKit UI (`packages/components/forms/vk-input.js`).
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

/// Values of the `variant` attribute of [`vk_input`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum VkInputVariant {
    /// `variant="outlined"` (the element's default)
    Outlined,
    /// `variant="filled"`
    Filled,
}

impl VkInputVariant {
    /// The attribute value.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Outlined => "outlined",
            Self::Filled => "filled",
        }
    }
}

/// Text input with label, hint, and validation. Server-rendered forms: slot a native `<input>` (posts without JS, autofill works); without one the element is form-associated.
///
/// Renders `<vk-input>`. Typed props cover enum and boolean attributes; pass every
/// other attribute (`name`, `value`, `href`, `aria-*`, `data-*`, …) through `attrs`
/// and content, including named-slot elements (`slot="…"`), as children.
///
/// # Props
///
/// - `autofocus: bool` → `autofocus`
/// - `required: bool` → `required`
/// - `disabled: bool` → `disabled`
/// - `variant: VkInputVariant` → `variant` (default `outlined`)
///
/// # Attributes (through `attrs`)
///
/// `label`, `type`, `placeholder`, `value`, `name`, `autocomplete`, `minlength`, `maxlength`, `pattern`, `inputmode`, `hint`, `error`
///
/// # Slots
///
/// - `default` — Optional native `<input>` (primary path for server-rendered forms)
/// - `label` — Optional `<label>` (otherwise generated from `label`)
/// - `prefix` — Content before the input
/// - `suffix` — Content after the input
///
/// # Events
///
/// - `vk-input` — { value: string }
/// - `vk-change` — { value: string }
///
/// # Markup
///
/// ```html
/// <form method="post"> <vk-input label="Email" hint="We never share your email"><input name="email" type="email" autocomplete="email" required></vk-input> </form> <vk-input label="Search" name="q" placeholder="Search…"></vk-input>
/// ```
#[component]
pub async fn vk_input(
    cx: &Cx,
    #[default] autofocus: bool,
    #[default] required: bool,
    #[default] disabled: bool,
    #[default]
    #[into]
    variant: Option<VkInputVariant>,
    #[default] attrs: Attributes,
    #[default] child: Child<'_>,
) -> Result<impl View> {
    Ok(view! {
        <vk-input autofocus=(autofocus) required=(required) disabled=(disabled) variant=(variant.map(VkInputVariant::as_str)) (attrs)>(child)</vk-input>
    })
}
