//! `<vk-comment-thread>` from SlopKit UI (`packages/components/communication/vk-comment-thread.js`).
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

/// Nested comment thread: a list of vk-comment elements whose replies nest as child vk-comment elements, with guide lines, capped indent depth and optional collapsible reply subtrees.
///
/// Renders `<vk-comment-thread>`. Typed props cover enum and boolean attributes; pass every
/// other attribute (`name`, `value`, `href`, `aria-*`, `data-*`, …) through `attrs`
/// and content, including named-slot elements (`slot="…"`), as children.
///
/// # Props
///
/// - `collapsible: bool` → `collapsible` — Comments with replies get a Hide/Show replies toggle
///
/// # Attributes (through `attrs`)
///
/// `max-indent`, `label`
///
/// # Slots
///
/// - `default` — vk-comment elements (top-level comments)
///
/// # Markup
///
/// ```html
/// <vk-comment-thread collapsible><vk-comment author="jules_r" time="2 weeks ago"><p>Top-level comment.</p><vk-comment author="slopkit" role-tag="Admin" time="12 days ago" edited><p>A reply.</p></vk-comment></vk-comment></vk-comment-thread>
/// ```
#[component]
pub async fn vk_comment_thread(
    cx: &Cx,
    #[default] collapsible: bool,
    #[default] attrs: Attributes,
    #[default] child: Child<'_>,
) -> Result<impl View> {
    Ok(view! {
        <vk-comment-thread collapsible=(collapsible) (attrs)>(child)</vk-comment-thread>
    })
}
