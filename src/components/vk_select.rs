//! `<vk-select>` from SlopKit UI (`packages/components/forms/vk-select.js`).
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

/// Dropdown select with JSON or CSV options. Server-rendered forms: slot a native `<select>` with `<option>`s; without one the element is form-associated.
///
/// Renders `<vk-select>`. Typed props cover enum and boolean attributes; pass every
/// other attribute (`name`, `value`, `href`, `aria-*`, `data-*`, …) through `attrs`
/// and content, including named-slot elements (`slot="…"`), as children.
///
/// # Props
///
/// - `required: bool` → `required`
/// - `disabled: bool` → `disabled`
///
/// # Attributes (through `attrs`)
///
/// `label`, `name`, `value`, `options`, `autocomplete`, `hint`, `error`
///
/// # Slots
///
/// - `default` — Optional native `<select>` (primary path for server-rendered forms)
/// - `label` — Optional `<label>` (otherwise generated from `label`)
///
/// # Events
///
/// - `vk-change` — { value: string }
///
/// # Markup
///
/// ```html
/// <vk-select label="Country"><select name="country" autocomplete="country"><option value="pl">Poland</option><option value="de">Germany</option></select></vk-select> <vk-select label="Role" name="role" options='[{"label":"Engineer","value":"eng"},{"label":"Designer","value":"des"}]'></vk-select>
/// ```
#[component]
pub async fn vk_select(
    cx: &Cx,
    #[default] required: bool,
    #[default] disabled: bool,
    #[default] attrs: Attributes,
    #[default] child: Child<'_>,
) -> Result<impl View> {
    Ok(view! {
        <vk-select required=(required) disabled=(disabled) (attrs)>(child)</vk-select>
    })
}
