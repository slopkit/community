//! `<vk-reactions>` from SlopKit UI (`packages/components/communication/vk-reactions.js`).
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

/// Read-only reaction chips (emoji + count) under a chat message or post; each child element is one reaction: its text (or a custom-emoji img alt) is the key, data-count the count, data-mine marks that the viewer reacted, title lists who.
///
/// Renders `<vk-reactions>`. Typed props cover enum and boolean attributes; pass every
/// other attribute (`name`, `value`, `href`, `aria-*`, `data-*`, …) through `attrs`
/// and content, including named-slot elements (`slot="…"`), as children.
///
/// # Attributes (through `attrs`)
///
/// `label`
///
/// # Slots
///
/// - `default` — One element per reaction, e.g. `<span data-count="3" data-mine title="kuba, devlin and you">👍</span>`; custom emoji as `<span data-count="1"><img src="…" alt=":blobcat:"></span>`
///
/// # Markup
///
/// ```html
/// <vk-reactions><span data-count="3" data-mine>👍</span><span data-count="2">👀</span><span data-count="1">🎉</span></vk-reactions>
/// ```
#[component]
pub async fn vk_reactions(
    cx: &Cx,
    #[default] attrs: Attributes,
    #[default] child: Child<'_>,
) -> Result<impl View> {
    Ok(view! {
        <vk-reactions (attrs)>(child)</vk-reactions>
    })
}
