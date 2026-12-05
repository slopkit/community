//! `<vk-textarea>` from SlopKit UI (`packages/components/forms/vk-textarea.js`).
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

/// Values of the `resize` attribute of [`vk_textarea`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum VkTextareaResize {
    /// `resize="none"`
    None,
    /// `resize="vertical"`
    Vertical,
    /// `resize="both"`
    Both,
}

impl VkTextareaResize {
    /// The attribute value.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Vertical => "vertical",
            Self::Both => "both",
        }
    }
}

/// Multi-line text input for prompts, notes, and JSON paste. Server-rendered forms: slot a native `<textarea>`; without one the element is form-associated.
///
/// Renders `<vk-textarea>`. Typed props cover enum and boolean attributes; pass every
/// other attribute (`name`, `value`, `href`, `aria-*`, `data-*`, …) through `attrs`
/// and content, including named-slot elements (`slot="…"`), as children.
///
/// # Props
///
/// - `autofocus: bool` → `autofocus`
/// - `resize: VkTextareaResize` → `resize`
/// - `disabled: bool` → `disabled`
/// - `required: bool` → `required`
///
/// # Attributes (through `attrs`)
///
/// `label`, `name`, `rows`, `minlength`, `maxlength`, `autocomplete`, `hint`, `error`, `placeholder`, `value`
///
/// # Slots
///
/// - `default` — Optional native `<textarea>` (primary path for server-rendered forms)
/// - `label` — Optional `<label>` (otherwise generated from `label`)
///
/// # Events
///
/// - `vk-input` — { value: string }
/// - `vk-change` — { value: string }
///
/// # Markup
///
/// ```html
/// <vk-textarea label="Notes" hint="Markdown is fine"><textarea name="notes" rows="5" maxlength="500"></textarea></vk-textarea> <vk-textarea label="Prompt" name="prompt" rows="3" placeholder="Describe the change…"></vk-textarea>
/// ```
#[component]
pub async fn vk_textarea(
    cx: &Cx,
    #[default] autofocus: bool,
    #[default]
    #[into]
    resize: Option<VkTextareaResize>,
    #[default] disabled: bool,
    #[default] required: bool,
    #[default] attrs: Attributes,
    #[default] child: Child<'_>,
) -> Result<impl View> {
    Ok(view! {
        <vk-textarea autofocus=(autofocus) resize=(resize.map(VkTextareaResize::as_str)) disabled=(disabled) required=(required) (attrs)>(child)</vk-textarea>
    })
}
