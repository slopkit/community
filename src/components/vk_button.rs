//! `<vk-button>` from SlopKit UI (`packages/components/forms/vk-button.js`).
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

/// Values of the `variant` attribute of [`vk_button`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum VkButtonVariant {
    /// `variant="primary"` (the element's default)
    Primary,
    /// `variant="secondary"`
    Secondary,
    /// `variant="subtle"`
    Subtle,
    /// `variant="ghost"`
    Ghost,
    /// `variant="danger"`
    Danger,
}

impl VkButtonVariant {
    /// The attribute value.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Primary => "primary",
            Self::Secondary => "secondary",
            Self::Subtle => "subtle",
            Self::Ghost => "ghost",
            Self::Danger => "danger",
        }
    }
}

/// Values of the `size` attribute of [`vk_button`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum VkButtonSize {
    /// `size="sm"`
    Sm,
    /// `size="md"` (the element's default)
    Md,
    /// `size="lg"`
    Lg,
}

impl VkButtonSize {
    /// The attribute value.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Sm => "sm",
            Self::Md => "md",
            Self::Lg => "lg",
        }
    }
}

/// Values of the `type` attribute of [`vk_button`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum VkButtonType {
    /// `type="button"` (the element's default)
    Button,
    /// `type="submit"`
    Submit,
    /// `type="reset"`
    Reset,
}

impl VkButtonType {
    /// The attribute value.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Button => "button",
            Self::Submit => "submit",
            Self::Reset => "reset",
        }
    }
}

/// Primary action button with variants and sizes. `href` renders a link; `type="submit"` submits the enclosing form with `name`/`value` as the submitter. Server-rendered forms that must work without JS: slot a native `<button>` or `<a>`.
///
/// Renders `<vk-button>`. Typed props cover enum and boolean attributes; pass every
/// other attribute (`name`, `value`, `href`, `aria-*`, `data-*`, …) through `attrs`
/// and content, including named-slot elements (`slot="…"`), as children.
///
/// # Props
///
/// - `variant: VkButtonVariant` → `variant` (default `primary`)
/// - `size: VkButtonSize` → `size` (default `md`)
/// - `type: VkButtonType` → `type` (default `button`)
/// - `formnovalidate: bool` → `formnovalidate`
/// - `disabled: bool` → `disabled`
/// - `loading: bool` → `loading` — Shows spinner and disables
/// - `block: bool` → `block` — Full width
/// - `icon: bool` → `icon`
///
/// # Attributes (through `attrs`)
///
/// `href`, `target`, `rel`, `download`, `name`, `value`, `form`, `formaction`, `formmethod`
///
/// # Slots
///
/// - `default` — Label content, or a native `<button>` / `<a>` (no-JS path)
///
/// # Markup
///
/// ```html
/// <vk-button variant="primary">Save</vk-button> <vk-button href="/docs" variant="secondary">Docs</vk-button> <form method="post"><vk-button type="submit" name="intent" value="publish">Publish</vk-button></form> <vk-button variant="primary"><button type="submit" name="intent" value="draft">Save draft</button></vk-button>
/// ```
#[component]
pub async fn vk_button(
    cx: &Cx,
    #[default]
    #[into]
    variant: Option<VkButtonVariant>,
    #[default]
    #[into]
    size: Option<VkButtonSize>,
    #[default]
    #[into]
    r#type: Option<VkButtonType>,
    #[default] formnovalidate: bool,
    #[default] disabled: bool,
    #[default] loading: bool,
    #[default] block: bool,
    #[default] icon: bool,
    #[default] attrs: Attributes,
    #[default] child: Child<'_>,
) -> Result<impl View> {
    Ok(view! {
        <vk-button variant=(variant.map(VkButtonVariant::as_str)) size=(size.map(VkButtonSize::as_str)) type=(r#type.map(VkButtonType::as_str)) formnovalidate=(formnovalidate) disabled=(disabled) loading=(loading) block=(block) icon=(icon) (attrs)>(child)</vk-button>
    })
}
