//! `<vk-otp>` from SlopKit UI (`packages/components/forms/vk-otp.js`).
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

/// Values of the `mode` attribute of [`vk_otp`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum VkOtpMode {
    /// `mode="numeric"` (the element's default)
    Numeric,
    /// `mode="alphanumeric"`
    Alphanumeric,
}

impl VkOtpMode {
    /// The attribute value.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Numeric => "numeric",
            Self::Alphanumeric => "alphanumeric",
        }
    }
}

/// One-time code entry (e.g. a 6-digit email verification code) drawn as cells over a single real input, so autofill (`autocomplete="one-time-code"`) and pasting the whole code work. Server-rendered forms: slot a native `<input>`; without one the element is form-associated.
///
/// Renders `<vk-otp>`. Typed props cover enum and boolean attributes; pass every
/// other attribute (`name`, `value`, `href`, `aria-*`, `data-*`, …) through `attrs`
/// and content, including named-slot elements (`slot="…"`), as children.
///
/// # Props
///
/// - `mode: VkOtpMode` → `mode` (default `numeric`) — Characters kept on input/paste
/// - `required: bool` → `required`
/// - `disabled: bool` → `disabled`
/// - `autofocus: bool` → `autofocus`
/// - `auto_submit: bool` → `auto-submit` — Submit the enclosing form once the code is complete
///
/// # Attributes (through `attrs`)
///
/// `label`, `length`, `name`, `value`, `hint`, `error`
///
/// # Slots
///
/// - `default` — Optional native `<input autocomplete="one-time-code" inputmode="numeric">` (primary path for server-rendered forms)
/// - `label` — Optional `<label>` (otherwise generated from `label`)
///
/// # Events
///
/// - `vk-input` — { value: string }
/// - `vk-complete` — { value: string } — all cells filled
///
/// # Markup
///
/// ```html
/// <vk-otp label="Verification code" hint="We sent a 6-digit code to your email"><input name="code" autocomplete="one-time-code" inputmode="numeric" pattern="[0-9]{6}" maxlength="6" required></vk-otp>
/// ```
#[component]
pub async fn vk_otp(
    cx: &Cx,
    #[default]
    #[into]
    mode: Option<VkOtpMode>,
    #[default] required: bool,
    #[default] disabled: bool,
    #[default] autofocus: bool,
    #[default] auto_submit: bool,
    #[default] attrs: Attributes,
    #[default] child: Child<'_>,
) -> Result<impl View> {
    Ok(view! {
        <vk-otp mode=(mode.map(VkOtpMode::as_str)) required=(required) disabled=(disabled) autofocus=(autofocus) auto-submit=(auto_submit) (attrs)>(child)</vk-otp>
    })
}
