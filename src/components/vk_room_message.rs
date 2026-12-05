//! `<vk-room-message>` from SlopKit UI (`packages/components/communication/vk-room-message.js`).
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

/// Flat, read-only Matrix room message (avatar, name, time, formatted body, reply quote, thread link, reactions, edited, day separator); the body is the server's ALREADY-SANITISED formatted_body HTML in light DOM and is never sanitised again.
///
/// Renders `<vk-room-message>`. Typed props cover enum and boolean attributes; pass every
/// other attribute (`name`, `value`, `href`, `aria-*`, `data-*`, …) through `attrs`
/// and content, including named-slot elements (`slot="…"`), as children.
///
/// # Props
///
/// - `edited: bool` → `edited` — Shows "(edited)" after the body
/// - `continuation: bool` → `continuation` — Same sender as the previous message: hides avatar and name (still announced to screen readers); time shows in the gutter on hover
///
/// # Attributes (through `attrs`)
///
/// `author`, `avatar`, `time`, `datetime`, `href`, `day`
///
/// # Slots
///
/// - `default` — Message body: pre-sanitised Matrix formatted_body HTML (p, a, code, pre, blockquote, ul/ol, img, del, strong/em, h1-h6); mx-reply is hidden
/// - `avatar` — Custom avatar element
/// - `author` — Custom author markup, e.g. a profile link
/// - `reply` — Reply quote, e.g. `<span slot="reply">Reply to <b>devlin</b>: Upgraded to 0.5.0…</span>`
/// - `thread` — Thread link, e.g. `<a slot="thread" href="…">3 replies in thread</a>`
/// - `reactions` — A vk-reactions element
///
/// # Markup
///
/// ```html
/// <vk-room-message author="kuba" time="14:52" datetime="2026-12-05T14:52:00Z" day="Today"><span slot="reply">Reply to <b>devlin</b>: Upgraded to 0.5.0…</span><p>Does <code>pot clean</code> still need <code>--force</code>?</p><vk-reactions slot="reactions"><span data-count="2">👀</span></vk-reactions></vk-room-message>
/// ```
#[component]
pub async fn vk_room_message(
    cx: &Cx,
    #[default] edited: bool,
    #[default] continuation: bool,
    #[default] attrs: Attributes,
    #[default] child: Child<'_>,
) -> Result<impl View> {
    Ok(view! {
        <vk-room-message edited=(edited) continuation=(continuation) (attrs)>(child)</vk-room-message>
    })
}
