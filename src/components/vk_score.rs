//! `<vk-score>` from SlopKit UI (`packages/components/forms/vk-score.js`).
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

/// Values of the `value` attribute of [`vk_score`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum VkScoreValue {
    /// `value="up"`
    Up,
    /// `value="down"`
    Down,
}

impl VkScoreValue {
    /// The attribute value.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Up => "up",
            Self::Down => "down",
        }
    }
}

/// Up/down score for a comment: up button, score, down button. At most one is pressed; pressing the pressed one revokes it; the down state uses the danger colour. Server-rendered first: put two native `<button name="score">` in light DOM with `slot="up"` / `slot="down"` inside your `<form method="post">`, so it posts with JS off. Recommended values: render the pressed button with the revoke value (`value="none"`) and the other with its direction (`up` / `down`), and `aria-pressed` on each. With JS, a click fires a cancellable `vk-score` first; `preventDefault()` stops the post and updates the score optimistically so you can `fetch()` instead.
///
/// Renders `<vk-score>`. Typed props cover enum and boolean attributes; pass every
/// other attribute (`name`, `value`, `href`, `aria-*`, `data-*`, …) through `attrs`
/// and content, including named-slot elements (`slot="…"`), as children.
///
/// # Props
///
/// - `value: VkScoreValue` → `value` — The viewer's vote; absent when none (read from the buttons' aria-pressed if not set)
/// - `disabled: bool` → `disabled` — Not pressable (e.g. your own comment)
///
/// # Attributes (through `attrs`)
///
/// `score`, `label`, `label-up`, `label-down`
///
/// # Slots
///
/// - `up` — Native `<button name="score" value="up|none" aria-pressed>`
/// - `down` — Native `<button name="score" value="down|none" aria-pressed>`
///
/// # Events
///
/// - `vk-score` — { value: "up"|"down"|null, score: number } — cancellable, fired before the form submits; preventDefault() keeps the page and updates optimistically
///
/// # Markup
///
/// ```html
/// <form method="post" action="/comments/5/score"><vk-score score="14" value="up"><button slot="up" name="score" value="none" aria-pressed="true">Vote up</button><button slot="down" name="score" value="down" aria-pressed="false">Vote down</button></vk-score></form>
/// ```
#[component]
pub async fn vk_score(
    cx: &Cx,
    #[default]
    #[into]
    value: Option<VkScoreValue>,
    #[default] disabled: bool,
    #[default] attrs: Attributes,
    #[default] child: Child<'_>,
) -> Result<impl View> {
    Ok(view! {
        <vk-score value=(value.map(VkScoreValue::as_str)) disabled=(disabled) (attrs)>(child)</vk-score>
    })
}
