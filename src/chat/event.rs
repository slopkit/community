//! Room events as the hub reads them. Everything in an event is untrusted:
//! any field may be missing, of the wrong type, huge or hostile, so parsing
//! never fails. An event the hub cannot use becomes [`Kind::Other`], and
//! text is cut to a sane length.

use serde_json::Value;

use super::media::Mxc;

/// The longest plain `body` kept, in characters.
const MAX_BODY: usize = 16_000;
/// The longest `formatted_body` kept, in bytes, before sanitising.
const MAX_FORMATTED: usize = 64_000;
/// The longest display name kept, in characters.
const MAX_NAME: usize = 64;

/// One timeline event.
#[derive(Clone, Debug, PartialEq)]
pub struct Event {
    pub id: String,
    pub sender: String,
    /// `origin_server_ts`, in milliseconds.
    pub ts: i64,
    pub kind: Kind,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    /// `m.room.message` or `m.sticker`. Redacted ones have `redacted` set
    /// and no content.
    Message(Box<Message>),
    /// `m.reaction`: `key` on `target`.
    Reaction { target: String, key: String },
    /// `m.room.redaction` of `target`.
    Redaction { target: String },
    /// `m.room.member` for `user`.
    Member {
        user: String,
        membership: String,
        name: Option<String>,
        avatar: Option<Mxc>,
    },
    /// A state event the room view uses (`m.room.name`, `m.room.topic`,
    /// `m.room.join_rules`, `m.room.history_visibility`,
    /// `m.room.encryption`, `m.room.canonical_alias`, `m.space.child`).
    State {
        kind: String,
        key: String,
        content: Value,
    },
    /// Anything else, hidden.
    Other,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Message {
    pub content: Content,
    pub relation: Relation,
    /// The new content of an edit (`m.new_content`).
    pub replacement: Option<Content>,
    /// Redacted by the server: the content is gone.
    pub redacted: bool,
}

/// What a message says.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Content {
    /// `m.text`, `m.notice`, `m.emote`, `m.image`, `m.file`, … (`m.image`
    /// for a sticker).
    pub msgtype: String,
    pub body: String,
    /// `formatted_body` when its `format` is `org.matrix.custom.html`.
    pub html: Option<String>,
    /// An image's file: unencrypted media only.
    pub image: Option<Image>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Image {
    pub url: Mxc,
    pub thumbnail: Option<Mxc>,
    pub width: Option<u32>,
    pub height: Option<u32>,
}

/// How a message relates to another event.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Relation {
    #[default]
    None,
    /// A reply (`m.in_reply_to`) to the event.
    Reply(String),
    /// In the thread under `root`. `reply` is the event it quotes, unless
    /// that is only the thread's fallback.
    Thread { root: String, reply: Option<String> },
    /// An edit (`m.replace`) of the event.
    Replace(String),
}

impl Event {
    /// Reads an event from the Client-Server API, or `None` when it lacks an
    /// ID, a sender or a type.
    pub fn parse(raw: &Value) -> Option<Self> {
        let id = string(raw, "event_id")?;
        let sender = string(raw, "sender")?;
        let kind_name = raw.get("type")?.as_str()?;
        let ts = raw
            .get("origin_server_ts")
            .and_then(Value::as_i64)
            .unwrap_or(0);
        let content = raw.get("content").unwrap_or(&Value::Null);
        let redacted = raw
            .get("unsigned")
            .and_then(|u| u.get("redacted_because"))
            .is_some();
        let state_key = raw.get("state_key").and_then(Value::as_str);
        let kind = match kind_name {
            "m.room.message" | "m.sticker" if state_key.is_none() => {
                if redacted || content.as_object().is_none_or(serde_json::Map::is_empty) {
                    Kind::Message(Box::new(Message {
                        redacted: true,
                        ..Message::default()
                    }))
                } else {
                    Kind::Message(Box::new(message(content, kind_name == "m.sticker")))
                }
            }
            "m.reaction" if !redacted => match relates_to(content) {
                Some(rel)
                    if rel.get("rel_type").and_then(Value::as_str) == Some("m.annotation") =>
                {
                    match (string(rel, "event_id"), string(rel, "key")) {
                        (Some(target), Some(key)) if !key.trim().is_empty() => Kind::Reaction {
                            target,
                            key: truncate(&key, 32),
                        },
                        _ => Kind::Other,
                    }
                }
                _ => Kind::Other,
            },
            // Room version 11 and later carry `redacts` in the content.
            "m.room.redaction" => string(content, "redacts")
                .or_else(|| string(raw, "redacts"))
                .map_or(Kind::Other, |target| Kind::Redaction { target }),
            "m.room.member" => match state_key {
                Some(user) => Kind::Member {
                    user: user.to_owned(),
                    membership: string(content, "membership").unwrap_or_default(),
                    name: string(content, "displayname")
                        .map(|n| clean_name(&n))
                        .filter(|n| !n.is_empty()),
                    avatar: string(content, "avatar_url").and_then(|u| Mxc::parse(&u)),
                },
                None => Kind::Other,
            },
            "m.room.name"
            | "m.room.topic"
            | "m.room.join_rules"
            | "m.room.history_visibility"
            | "m.room.encryption"
            | "m.room.canonical_alias"
            | "m.space.child" => match state_key {
                Some(key) => Kind::State {
                    kind: kind_name.to_owned(),
                    key: key.to_owned(),
                    content: content.clone(),
                },
                None => Kind::Other,
            },
            _ => Kind::Other,
        };
        Some(Self {
            id,
            sender,
            ts,
            kind,
        })
    }

    /// Whether this is a message (not an edit) that shows in a timeline.
    pub fn is_shown_message(&self) -> bool {
        matches!(&self.kind, Kind::Message(m) if !matches!(m.relation, Relation::Replace(_)))
    }
}

fn message(content: &Value, sticker: bool) -> Message {
    let relation = relates_to(content).map_or(Relation::None, relation);
    let replacement = match &relation {
        Relation::Replace(_) => content
            .get("m.new_content")
            .filter(|c| c.is_object())
            .map(|c| parse_content(c, false)),
        _ => None,
    };
    Message {
        content: parse_content(content, sticker),
        relation,
        replacement,
        redacted: false,
    }
}

fn parse_content(content: &Value, sticker: bool) -> Content {
    let msgtype = if sticker {
        "m.image".to_owned()
    } else {
        string(content, "msgtype").unwrap_or_default()
    };
    let html = (content.get("format").and_then(Value::as_str) == Some("org.matrix.custom.html"))
        .then(|| string(content, "formatted_body"))
        .flatten()
        .filter(|h| h.len() <= MAX_FORMATTED);
    let image = (msgtype == "m.image")
        .then(|| {
            let url = Mxc::parse(&string(content, "url")?)?;
            let info = content.get("info");
            let dimension = |key: &str| {
                info.and_then(|i| i.get(key))
                    .and_then(Value::as_u64)
                    .and_then(|n| u32::try_from(n).ok())
                    .filter(|n| *n > 0 && *n <= 100_000)
            };
            Some(Image {
                url,
                thumbnail: info
                    .and_then(|i| string(i, "thumbnail_url"))
                    .and_then(|u| Mxc::parse(&u)),
                width: dimension("w"),
                height: dimension("h"),
            })
        })
        .flatten();
    Content {
        msgtype,
        body: truncate(&string(content, "body").unwrap_or_default(), MAX_BODY),
        html,
        image,
    }
}

fn relates_to(content: &Value) -> Option<&Value> {
    content.get("m.relates_to").filter(|r| r.is_object())
}

fn relation(rel: &Value) -> Relation {
    let in_reply_to = rel.get("m.in_reply_to").and_then(|r| string(r, "event_id"));
    match rel.get("rel_type").and_then(Value::as_str) {
        Some("m.replace") => string(rel, "event_id").map_or(Relation::None, Relation::Replace),
        Some("m.thread") => match string(rel, "event_id") {
            Some(root) => {
                let falling_back = rel
                    .get("is_falling_back")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                Relation::Thread {
                    root,
                    reply: in_reply_to.filter(|_| !falling_back),
                }
            }
            None => Relation::None,
        },
        _ => in_reply_to.map_or(Relation::None, Relation::Reply),
    }
}

fn string(value: &Value, key: &str) -> Option<String> {
    value.get(key).and_then(Value::as_str).map(str::to_owned)
}

fn truncate(text: &str, max: usize) -> String {
    match text.char_indices().nth(max) {
        Some((end, _)) => format!("{}…", &text[..end]),
        None => text.to_owned(),
    }
}

/// A display name fit to show: no control or direction-changing
/// characters (which could disguise one name as another), whitespace
/// collapsed, at most 64 characters.
pub fn clean_name(name: &str) -> String {
    let kept: String = name
        .chars()
        .filter(|c| {
            !c.is_control()
                && !matches!(c,
                    '\u{200B}'..='\u{200F}'
                    | '\u{202A}'..='\u{202E}'
                    | '\u{2066}'..='\u{2069}'
                    | '\u{FEFF}')
        })
        .collect();
    truncate(
        &kept.split_whitespace().collect::<Vec<_>>().join(" "),
        MAX_NAME,
    )
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn junk_never_panics_and_is_hidden() {
        for raw in [
            json!(null),
            json!({}),
            json!({ "event_id": 1, "sender": "@a:x", "type": "m.room.message" }),
            json!({ "event_id": "$a", "sender": "@a:x", "type": "m.room.message", "content": "nope" }),
            json!({ "event_id": "$a", "sender": "@a:x", "type": "m.reaction", "content": { "m.relates_to": "x" } }),
            json!({ "event_id": "$a", "sender": "@a:x", "type": "m.room.member", "content": {} }),
        ] {
            if let Some(event) = Event::parse(&raw) {
                assert!(
                    !event.is_shown_message()
                        || matches!(event.kind, Kind::Message(ref m) if m.redacted),
                    "{raw}"
                );
            }
        }
    }

    #[test]
    fn names_lose_control_and_direction_characters() {
        assert_eq!(clean_name("  ad\u{202E}min \n\t x "), "admin x");
        assert_eq!(clean_name(&"a".repeat(100)).chars().count(), 65);
    }

    #[test]
    fn thread_fallbacks_are_not_replies() {
        let rel = json!({
            "rel_type": "m.thread", "event_id": "$root",
            "is_falling_back": true, "m.in_reply_to": { "event_id": "$last" }
        });
        assert_eq!(
            relation(&rel),
            Relation::Thread {
                root: "$root".into(),
                reply: None
            }
        );
    }
}
