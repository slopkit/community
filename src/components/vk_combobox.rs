//! `<vk-combobox>` from SlopKit UI (`packages/components/forms/vk-combobox.js`).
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

/// Values of the `filter` attribute of [`vk_combobox`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum VkComboboxFilter {
    /// `filter="local"` (the element's default)
    Local,
    /// `filter="remote"`
    Remote,
}

impl VkComboboxFilter {
    /// The attribute value.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Local => "local",
            Self::Remote => "remote",
        }
    }
}

/// Searchable combobox with local or remote filtering and keyboard navigation (arrow keys, Enter, Escape; `aria-activedescendant` on a listbox). `inline` keeps the list always shown under the search field instead of a popup. Options may be two-part: a short mono `meta` key (e.g. `#4`) before the title. Form-associated: set `name` and the chosen value posts with the form. Server-rendered forms: slot a native `<select>` or radio `<label>`s as the no-JS fallback; once defined they become the options and are disabled so only the combobox posts.
///
/// Renders `<vk-combobox>`. Typed props cover enum and boolean attributes; pass every
/// other attribute (`name`, `value`, `href`, `aria-*`, `data-*`, …) through `attrs`
/// and content, including named-slot elements (`slot="…"`), as children.
///
/// # Props
///
/// - `inline: bool` → `inline` — Always open: the option list is rendered under the search field, not in a popup
/// - `required: bool` → `required`
/// - `disabled: bool` → `disabled`
/// - `loading: bool` → `loading`
/// - `clearable: bool` → `clearable` (default `true`; `false` renders `clearable="false"`)
/// - `filter: VkComboboxFilter` → `filter` (default `local`) — `remote`: no local filtering; listen to `vk-search` and set `options`
///
/// # Attributes (through `attrs`)
///
/// `label`, `name`, `value`, `placeholder`, `options`, `debounce`
///
/// # Slots
///
/// - `default` — No-JS fallback: a native `<select name>` (`<option data-meta="#4">`) or `<label><input type="radio" name value data-meta="#4"> Title</label>` per option
///
/// # Events
///
/// - `vk-change` — { value: string, option?: object }
/// - `vk-search` — { value: string } — the query changed (debounced); fetch and set `options` in remote mode
/// - `vk-open` — {}
/// - `vk-close` — {}
///
/// # Markup
///
/// ```html
/// <vk-combobox label="Assignee" options='[{"value":"a","label":"Alex","initials":"AL"}]'></vk-combobox> <vk-combobox inline filter="remote" name="duplicate_of" label="Original suggestion" options='[{"value":"4","meta":"#4","label":"Attach a Roast review to a line"}]'></vk-combobox>
/// ```
#[component]
pub async fn vk_combobox(
    cx: &Cx,
    #[default] inline: bool,
    #[default] required: bool,
    #[default] disabled: bool,
    #[default] loading: bool,
    #[default(true)] clearable: bool,
    #[default]
    #[into]
    filter: Option<VkComboboxFilter>,
    #[default] attrs: Attributes,
    #[default] child: Child<'_>,
) -> Result<impl View> {
    Ok(view! {
        <vk-combobox inline=(inline) required=(required) disabled=(disabled) loading=(loading) clearable=((!clearable).then_some("false")) filter=(filter.map(VkComboboxFilter::as_str)) (attrs)>(child)</vk-combobox>
    })
}
