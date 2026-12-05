//! `<vk-chip-select>` from SlopKit UI (`packages/components/forms/vk-chip-select.js`).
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

/// Multi-select drawn as toggle chips. Each chip is a native checkbox inside a `<label>` in light DOM, so a server-rendered `<form>` posts every chosen value under the same name (`project=pot&project=rig`) with JS on or off, and keyboard focus and Space toggling stay native. `slopkit-ui.css` styles the chips before the element is defined. Without slotted labels, `name` + `options` generate them.
///
/// Renders `<vk-chip-select>`. Typed props cover enum and boolean attributes; pass every
/// other attribute (`name`, `value`, `href`, `aria-*`, `data-*`, …) through `attrs`
/// and content, including named-slot elements (`slot="…"`), as children.
///
/// # Props
///
/// - `required: bool` → `required` — At least one chip must be on (validated on the first checkbox)
/// - `disabled: bool` → `disabled` — Disables every checkbox
///
/// # Attributes (through `attrs`)
///
/// `label`, `hint`, `error`, `max`, `name`, `options`
///
/// # Slots
///
/// - `default` — `<label><input type="checkbox" name="…" value="…"> Text</label>` per chip (primary path for server-rendered forms)
///
/// # Events
///
/// - `vk-change` — { values: string[], value: string, checked: boolean } — a chip was toggled
///
/// # Markup
///
/// ```html
/// <vk-chip-select label="Projects" hint="Pick every Project it changes." max="3"><label><input type="checkbox" name="project" value="clown"> Clown</label><label><input type="checkbox" name="project" value="pot" checked> Pot</label><label><input type="checkbox" name="project" value="rig"> Rig</label></vk-chip-select>
/// ```
#[component]
pub async fn vk_chip_select(
    cx: &Cx,
    #[default] required: bool,
    #[default] disabled: bool,
    #[default] attrs: Attributes,
    #[default] child: Child<'_>,
) -> Result<impl View> {
    Ok(view! {
        <vk-chip-select required=(required) disabled=(disabled) (attrs)>(child)</vk-chip-select>
    })
}
