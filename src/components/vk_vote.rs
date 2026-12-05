//! `<vk-vote>` from SlopKit UI (`packages/components/forms/vk-vote.js`).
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

/// Values of the `size` attribute of [`vk_vote`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum VkVoteSize {
    /// `size="md"` (the element's default)
    Md,
    /// `size="lg"`
    Lg,
}

impl VkVoteSize {
    /// The attribute value.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Md => "md",
            Self::Lg => "lg",
        }
    }
}

/// Upvote for a suggestion: an arrow stacked over the vote count. Four states: not voted, voted (filled, `aria-pressed="true"`), closed (dashed, lock, not pressable) and guest (a link, e.g. to Sign in). Server-rendered first: slot a native `<button name="vote" value="up">` inside your `<form method="post">` (or an `<a href>` for guests) and it posts or navigates with JS off. With JS, clicking fires a cancellable `vk-vote` before the form submits; call `preventDefault()` to stop the post, and the element toggles optimistically (pressed + count) so you can `fetch()` instead. Set `voted` / `count` back if the request fails. The button's accessible name is `label` plus the count ("Vote for X, 37 votes").
///
/// Renders `<vk-vote>`. Typed props cover enum and boolean attributes; pass every
/// other attribute (`name`, `value`, `href`, `aria-*`, `data-*`, …) through `attrs`
/// and content, including named-slot elements (`slot="…"`), as children.
///
/// # Props
///
/// - `voted: bool` → `voted` — The viewer has voted (filled, aria-pressed=true)
/// - `closed: bool` → `closed` — Voting closed: dashed, lock icon, not pressable, count still shown
/// - `size: VkVoteSize` → `size` (default `md`) — lg for the Suggestion page; lays out as a row on a phone
///
/// # Attributes (through `attrs`)
///
/// `count`, `href`, `label`
///
/// # Slots
///
/// - `default` — Native `<button name="vote" value="up">` (inside a form) or `<a href>` for guests; its text is the no-JS count
///
/// # Events
///
/// - `vk-vote` — { voted: boolean, count: number } — cancellable, fired before the form submits; preventDefault() keeps the page and toggles optimistically
///
/// # Markup
///
/// ```html
/// <form method="post" action="/suggestions/12/vote"><vk-vote count="37" label="Vote for Dark theme"><button name="vote" value="up" aria-pressed="false">37</button></vk-vote></form>
/// ```
#[component]
pub async fn vk_vote(
    cx: &Cx,
    #[default] voted: bool,
    #[default] closed: bool,
    #[default]
    #[into]
    size: Option<VkVoteSize>,
    #[default] attrs: Attributes,
    #[default] child: Child<'_>,
) -> Result<impl View> {
    Ok(view! {
        <vk-vote voted=(voted) closed=(closed) size=(size.map(VkVoteSize::as_str)) (attrs)>(child)</vk-vote>
    })
}
