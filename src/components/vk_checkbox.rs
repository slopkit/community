//! `<vk-checkbox>` from SlopKit UI (`packages/components/forms/vk-checkbox.js`).
//!
//! Installed from the `slopkit-ui` registry. The element itself is defined by the
//! library's JavaScript, which `slopkit_ui::head` loads; this module only renders
//! its markup on the server.

#![allow(
    dead_code,
    clippy::doc_markdown,
    clippy::similar_names,
    clippy::fn_params_excessive_bools
)]

use topcoat::{
    Result,
    context::Cx,
    view::{Attributes, Child, View, component, view},
};

/// Toggle checkbox with optional indeterminate state. Server-rendered forms: slot a native `<input type="checkbox">` plus its label text; without one the element is form-associated.
///
/// Renders `<vk-checkbox>`. Typed props cover enum and boolean attributes; pass every
/// other attribute (`name`, `value`, `href`, `aria-*`, `data-*`, …) through `attrs`
/// and content, including named-slot elements (`slot="…"`), as children.
///
/// # Props
///
/// - `checked: bool` → `checked`
/// - `indeterminate: bool` → `indeterminate`
/// - `disabled: bool` → `disabled`
/// - `required: bool` → `required`
///
/// # Attributes (through `attrs`)
///
/// `name`, `value`
///
/// # Slots
///
/// - `default` — Label text, and optionally a native `<input type="checkbox">` (primary path for server-rendered forms)
///
/// # Events
///
/// - `vk-change` — { checked: boolean }
///
/// # Markup
///
/// ```html
/// <vk-checkbox><input type="checkbox" name="newsletter" value="yes"> Subscribe to newsletter</vk-checkbox> <vk-checkbox name="terms" required>I accept the terms</vk-checkbox>
/// ```
#[component]
pub async fn vk_checkbox(
    cx: &Cx,
    #[default] checked: bool,
    #[default] indeterminate: bool,
    #[default] disabled: bool,
    #[default] required: bool,
    #[default] attrs: Attributes,
    #[default] child: Child<'_>,
) -> Result<impl View> {
    Ok(view! {
        <vk-checkbox checked=(checked) indeterminate=(indeterminate) disabled=(disabled) required=(required) (attrs)>(child)</vk-checkbox>
    })
}
