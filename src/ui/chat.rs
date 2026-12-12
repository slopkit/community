//! Parts that show Chat: a room's messages (`vk-room-message` with
//! `vk-reactions`), the room list (`vk-sidebar`) and the short feeds on the
//! front page and a Project's page (design/chat.html, design/index.html).

use chrono::{DateTime, Datelike, Duration, Utc};
use topcoat::{
    Result,
    context::Cx,
    view::{Unescaped, View, attributes, component, view},
};

use crate::{
    chat::{
        media::Size,
        timeline::{Body, Message},
    },
    components::{
        vk_avatar::{VkAvatarSize, vk_avatar},
        vk_reactions::vk_reactions,
        vk_room_message::vk_room_message,
    },
    matrix::web_chat_url,
    ui::{
        header::initials,
        project::{NameStyle, project_name},
    },
};

/// A listed room.
#[derive(Clone, Debug, PartialEq)]
pub struct RoomLink {
    /// The URL segment: `community` or the Project's slug.
    pub key: String,
    /// `#pot`.
    pub label: String,
    pub room_id: String,
    /// `#pot:slopkit.dev`.
    pub alias: String,
    /// The Project's name, or "SlopKit Community".
    pub name: String,
}

impl RoomLink {
    /// The slug of the Project the room belongs to: `#community` is
    /// "Other"'s room.
    pub fn project_slug(&self) -> &str {
        if self.key == "community" {
            crate::project::OTHER
        } else {
            &self.key
        }
    }

    pub fn url(&self) -> String {
        room_url(&self.key)
    }

    pub fn web_chat_url(&self) -> String {
        web_chat_url(&self.alias)
    }
}

/// The hub's page of the room `key`.
pub fn room_url(key: &str) -> String {
    format!("/chat/{key}")
}

/// The element ID of a message: its event ID without characters that need
/// escaping in a URL fragment.
pub fn anchor(event_id: &str) -> String {
    let safe: String = event_id
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'))
        .take(80)
        .collect();
    format!("m-{safe}")
}

/// "Today", "Yesterday", "Thursday 4 December", with the year when it is
/// not this one. Days are UTC on the server; `chat.js` relabels them in the
/// reader's time zone.
pub fn day_label(at: DateTime<Utc>, now: DateTime<Utc>) -> String {
    let day = at.date_naive();
    let today = now.date_naive();
    if day == today {
        "Today".into()
    } else if day == today - Duration::days(1) {
        "Yesterday".into()
    } else if day.year() == today.year() {
        at.format("%A %-d %B").to_string()
    } else {
        at.format("%A %-d %B %Y").to_string()
    }
}

/// Fits an image into 400 × 300 for its placeholder size.
fn fit(width: Option<u32>, height: Option<u32>) -> Option<(u32, u32)> {
    let (w, h) = (f64::from(width?), f64::from(height?));
    let scale = (400.0 / w).min(300.0 / h).min(1.0);
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    Some(((w * scale).round() as u32, (h * scale).round() as u32))
}

/// How one message sits in its list.
#[derive(Clone, Debug, Default)]
pub struct Placement {
    /// The day separator above it, on the first message of a day.
    pub day: Option<String>,
    /// Same sender as the message before, shortly after: no avatar or name.
    pub continuation: bool,
    /// Where "N replies" leads, for a thread's root.
    pub thread_url: Option<String>,
    /// Whether this root's thread is open below it.
    pub thread_open: bool,
}

/// Day separators and continuations for `messages`, oldest first.
pub fn placements(messages: &[Message], now: DateTime<Utc>) -> Vec<Placement> {
    let mut out = Vec::with_capacity(messages.len());
    let mut previous: Option<&Message> = None;
    for m in messages {
        let new_day = previous.is_none_or(|p| p.at.date_naive() != m.at.date_naive());
        let continuation = !new_day
            && m.reply.is_none()
            && previous
                .is_some_and(|p| p.sender.id == m.sender.id && m.at - p.at < Duration::minutes(5));
        out.push(Placement {
            day: new_day.then(|| day_label(m.at, now)),
            continuation,
            ..Placement::default()
        });
        previous = Some(m);
    }
    out
}

/// One message (`vk-room-message`). The body is HTML that
/// [`crate::chat::html`] cleaned.
#[component]
pub async fn room_message(
    cx: &Cx,
    message: Message,
    place: Placement,
    alias: String,
) -> Result<impl View> {
    let avatar = message.sender.avatar.as_ref().map(|a| a.url(Size::Avatar));
    let permalink = format!("{}{}", web_chat_url(&alias), message.id);
    let reply_label = message.reply.as_ref().map(|q| {
        (
            q.author.clone().unwrap_or_default(),
            q.text.clone(),
            format!("#{}", anchor(&q.id)),
        )
    });
    let replies = match message.replies {
        0 => None,
        1 => Some("1 reply".to_owned()),
        n => Some(format!("{n} replies")),
    };
    Ok(view! {
        vk_room_message(edited: message.edited, continuation: place.continuation, attrs: attributes! {
            id=(anchor(&message.id))
            author=(message.sender.name.as_str())
            avatar=(avatar.as_deref())
            time=(message.at.format("%H:%M").to_string())
            datetime=(message.at.to_rfc3339_opts(chrono::SecondsFormat::Secs, true))
            href=(permalink.as_str())
            day=(place.day.as_deref())
            data-sender=(message.sender.id.as_str())
        },
            if let Some((author, text, href)) = reply_label {
                <a slot="reply" class="chat-quote" href=(href)>
                    if author.is_empty() {
                        "Reply to " (text)
                    } else {
                        "Reply to " <b>(author)</b> ": " (text)
                    }
                </a>
            }
            match &message.body {
                Body::Html(html) => {
                    (Unescaped::new_unchecked(html.clone()))
                }
                Body::Image { thumb, full, width, height, alt } => {
                    <a class="chat-image" href=(full.url(Size::Full))>
                        if let Some((w, h)) = fit(*width, *height) {
                            <img src=(thumb.url(Size::Thumb)) alt=(alt.as_str()) loading="lazy"
                                width=(w.to_string()) height=(h.to_string())>
                        } else {
                            <img src=(thumb.url(Size::Thumb)) alt=(alt.as_str()) loading="lazy">
                        }
                    </a>
                }
                Body::Removed => {
                    <p class="chat-removed">"Message removed"</p>
                }
            }
            if let (Some(label), Some(url)) = (replies, place.thread_url.as_deref()) {
                <a slot="thread" href=(url) aria-expanded=(if place.thread_open { "true" } else { "false" })>(label)</a>
            }
            if !message.reactions.is_empty() {
                vk_reactions(attrs: attributes! { slot="reactions" },
                    for r in &message.reactions {
                        <span data-count=(r.count().to_string()) title=(r.who.join(", "))>
                            if let Some(image) = &r.image {
                                <img src=(image.url(Size::Avatar)) alt=(r.key.as_str())>
                            } else {
                                (r.key.as_str())
                            }
                        </span>
                    }
                )
            }
        )
    })
}

/// A feed entry: a message and, on the front page, its room.
#[derive(Clone, Debug)]
pub struct FeedItem {
    pub message: Message,
    pub room: Option<RoomLink>,
    /// The message on the hub's chat page.
    pub url: String,
}

/// The newest messages as a short list (design: "Chat" in the side column).
#[component]
pub async fn chat_feed(cx: &Cx, items: Vec<FeedItem>, empty: String) -> Result<impl View> {
    Ok(view! {
        if items.is_empty() {
            <p class="muted feed-empty">(empty)</p>
        } else {
            <ul class="feed chat-feed">
                for item in &items {
                    <li>
                        <div class="feed__head">
                            if let Some(src) = item.message.sender.avatar.as_ref().map(|a| a.url(Size::Avatar)) {
                                vk_avatar(size: VkAvatarSize::Sm, attrs: attributes! { src=(src) alt="" initials=(initials(&item.message.sender.name)) })
                            } else {
                                vk_avatar(size: VkAvatarSize::Sm, attrs: attributes! { initials=(initials(&item.message.sender.name)) })
                            }
                            <b>(item.message.sender.name.as_str())</b>
                            if let Some(room) = &item.room {
                                project_name(slug: room.project_slug().to_owned(), name: room.label.clone(), href: Some(room.url()), style: NameStyle::Chip)
                            }
                            <time class="mono feed__time" datetime=(item.message.at.to_rfc3339_opts(chrono::SecondsFormat::Secs, true))>
                                (item.message.at.format("%H:%M").to_string())
                            </time>
                        </div>
                        <a class="feed__link" href=(item.url.as_str())>(item.message.text.as_str())</a>
                    </li>
                }
            </ul>
        }
    })
}

#[cfg(test)]
mod tests {
    use chrono::TimeZone;

    use super::*;

    #[test]
    fn days_read_naturally() {
        let now = Utc.with_ymd_and_hms(2026, 12, 5, 12, 0, 0).unwrap();
        assert_eq!(day_label(now, now), "Today");
        assert_eq!(day_label(now - Duration::days(1), now), "Yesterday");
        assert_eq!(
            day_label(Utc.with_ymd_and_hms(2026, 12, 3, 9, 0, 0).unwrap(), now),
            "Thursday 3 December"
        );
        assert_eq!(
            day_label(Utc.with_ymd_and_hms(2025, 12, 31, 9, 0, 0).unwrap(), now),
            "Wednesday 31 December 2025"
        );
    }

    #[test]
    fn anchors_are_safe_in_a_fragment() {
        assert_eq!(anchor("$abc_DEF-1/\"><script>"), "m-abc_DEF-1script");
    }

    #[test]
    fn images_fit_their_box() {
        assert_eq!(fit(Some(1280), Some(720)), Some((400, 225)));
        assert_eq!(fit(Some(100), Some(50)), Some((100, 50)));
        assert_eq!(fit(None, Some(50)), None);
    }
}
