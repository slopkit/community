//! A room's events turned into what the page shows: messages in order, with
//! edits applied, redactions shown as removed, replies quoted, thread
//! replies gathered under their root and reactions counted per key.

use std::collections::{HashMap, HashSet};

use chrono::{DateTime, Utc};

use super::{
    event::{Content, Event, Kind, Relation},
    html,
    media::Mxc,
};

/// How a member appears.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Profile {
    pub name: Option<String>,
    pub avatar: Option<Mxc>,
}

/// Who sent a message.
#[derive(Clone, Debug, PartialEq)]
pub struct Sender {
    /// `@alice:slopkit.dev`.
    pub id: String,
    /// The display name, or the localpart; with the user ID added when two
    /// members share a name.
    pub name: String,
    pub avatar: Option<Mxc>,
}

/// A message as shown.
#[derive(Clone, Debug, PartialEq)]
pub struct Message {
    pub id: String,
    pub sender: Sender,
    pub at: DateTime<Utc>,
    pub body: Body,
    /// One line of plain text, for feeds.
    pub text: String,
    pub edited: bool,
    pub reply: Option<Quote>,
    /// For a thread's root: how many replies it has.
    pub replies: usize,
    pub reactions: Vec<Reaction>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Body {
    /// Sanitised HTML.
    Html(String),
    /// An image, through the media proxy.
    Image {
        thumb: Mxc,
        full: Mxc,
        width: Option<u32>,
        height: Option<u32>,
        alt: String,
    },
    /// Redacted.
    Removed,
}

/// The message a reply answers.
#[derive(Clone, Debug, PartialEq)]
pub struct Quote {
    pub id: String,
    /// `None` when the message is older than what the hub has loaded.
    pub author: Option<String>,
    pub text: String,
}

/// One reaction key and who used it.
#[derive(Clone, Debug, PartialEq)]
pub struct Reaction {
    /// The emoji, or the alt text of a custom one.
    pub key: String,
    /// A custom emoji's picture.
    pub image: Option<Mxc>,
    /// Display names, in the order they reacted.
    pub who: Vec<String>,
}

impl Reaction {
    pub fn count(&self) -> usize {
        self.who.len()
    }
}

/// A room's messages.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Timeline {
    /// The main timeline, oldest first.
    pub messages: Vec<Message>,
    /// Thread replies by root ID, oldest first.
    pub threads: HashMap<String, Vec<Message>>,
    /// Every picture the room's messages and senders show.
    pub media: HashSet<Mxc>,
}

impl Timeline {
    /// Builds the timeline from `events` (oldest first) and the room's
    /// current member state.
    pub fn build(events: &[Event], current: &HashMap<String, Profile>) -> Self {
        Builder::new(events, current).build()
    }

    /// Where the message `id` is in the main timeline.
    pub fn position(&self, id: &str) -> Option<usize> {
        self.messages.iter().position(|m| m.id == id)
    }
}

struct Builder<'a> {
    events: &'a [Event],
    by_id: HashMap<&'a str, &'a Event>,
    redacted: HashSet<&'a str>,
    /// Original ID → its latest valid edit's new content.
    edits: HashMap<&'a str, &'a Content>,
    /// Target ID → (key, senders) in first-use order.
    reactions: HashMap<&'a str, Vec<(&'a str, Vec<&'a str>)>>,
    names: HashMap<String, String>,
    profiles: HashMap<String, Profile>,
    media: HashSet<Mxc>,
}

impl<'a> Builder<'a> {
    fn new(events: &'a [Event], current: &HashMap<String, Profile>) -> Self {
        let by_id: HashMap<&str, &Event> = events.iter().map(|e| (e.id.as_str(), e)).collect();
        let redacted: HashSet<&str> = events
            .iter()
            .filter_map(|e| match &e.kind {
                Kind::Redaction { target } => Some(target.as_str()),
                Kind::Message(m) if m.redacted => Some(e.id.as_str()),
                _ => None,
            })
            .collect();

        // Edits count only from the original's sender; the latest wins.
        let mut edits: HashMap<&str, (&Event, &Content)> = HashMap::new();
        for e in events {
            let Kind::Message(m) = &e.kind else { continue };
            let (Relation::Replace(target), Some(new)) = (&m.relation, &m.replacement) else {
                continue;
            };
            let original_sender = by_id.get(target.as_str()).map(|o| o.sender.as_str());
            if redacted.contains(e.id.as_str()) || original_sender != Some(e.sender.as_str()) {
                continue;
            }
            if edits
                .get(target.as_str())
                .is_none_or(|(prev, _)| prev.ts <= e.ts)
            {
                edits.insert(target, (e, new));
            }
        }

        let mut reactions: HashMap<&str, Vec<(&str, Vec<&str>)>> = HashMap::new();
        for e in events {
            let Kind::Reaction { target, key } = &e.kind else {
                continue;
            };
            if redacted.contains(e.id.as_str()) {
                continue;
            }
            let keys = reactions.entry(target).or_default();
            match keys.iter_mut().find(|(k, _)| k == key) {
                Some((_, who)) if !who.contains(&e.sender.as_str()) => who.push(&e.sender),
                Some(_) => {}
                None => keys.push((key, vec![&e.sender])),
            }
        }

        // Names: what the timeline shows, then the current state on top.
        let mut profiles: HashMap<String, Profile> = HashMap::new();
        for e in events {
            if let Kind::Member {
                user, name, avatar, ..
            } = &e.kind
            {
                let p = profiles.entry(user.clone()).or_default();
                if name.is_some() {
                    p.name.clone_from(name);
                    p.avatar.clone_from(avatar);
                }
            }
        }
        for (user, current) in current {
            if current.name.is_some() {
                profiles.insert(user.clone(), current.clone());
            }
        }
        let mut uses: HashMap<&str, usize> = HashMap::new();
        for p in profiles.values() {
            if let Some(name) = &p.name {
                *uses.entry(name).or_default() += 1;
            }
        }
        let names = profiles
            .iter()
            .filter_map(|(user, p)| {
                let name = p.name.as_ref()?;
                Some((
                    user.clone(),
                    if uses.get(name.as_str()).copied().unwrap_or(0) > 1 {
                        format!("{name} ({user})")
                    } else {
                        name.clone()
                    },
                ))
            })
            .collect();

        Self {
            events,
            by_id,
            redacted,
            edits: edits.into_iter().map(|(k, (_, c))| (k, c)).collect(),
            reactions,
            names,
            profiles,
            media: HashSet::new(),
        }
    }

    fn name(&self, user: &str) -> String {
        self.names.get(user).cloned().unwrap_or_else(|| {
            user.strip_prefix('@')
                .and_then(|u| u.split(':').next())
                .unwrap_or(user)
                .to_owned()
        })
    }

    fn sender(&mut self, user: &str) -> Sender {
        let avatar = self.profiles.get(user).and_then(|p| p.avatar.clone());
        if let Some(avatar) = &avatar {
            self.media.insert(avatar.clone());
        }
        Sender {
            id: user.to_owned(),
            name: self.name(user),
            avatar,
        }
    }

    /// The content `id` shows: its latest edit, or its own.
    fn content(&self, event: &'a Event) -> Option<&'a Content> {
        let Kind::Message(m) = &event.kind else {
            return None;
        };
        Some(
            self.edits
                .get(event.id.as_str())
                .copied()
                .unwrap_or(&m.content),
        )
    }

    fn body(&mut self, event: &'a Event, content: &Content) -> Body {
        if self.redacted.contains(event.id.as_str()) {
            return Body::Removed;
        }
        let quoted =
            matches!(&event.kind, Kind::Message(m) if !matches!(m.relation, Relation::None));
        if let Some(image) = &content.image {
            let thumb = image.thumbnail.clone().unwrap_or_else(|| image.url.clone());
            self.media.insert(thumb.clone());
            self.media.insert(image.url.clone());
            return Body::Image {
                thumb,
                full: image.url.clone(),
                width: image.width,
                height: image.height,
                alt: html::excerpt(&content.body, 200),
            };
        }
        let mut out = match (&content.html, content.msgtype.as_str()) {
            (_, "m.file" | "m.audio" | "m.video" | "m.location") => format!(
                r#"<p class="chat-attachment">{} <span>{}</span></p>"#,
                match content.msgtype.as_str() {
                    "m.audio" => "Sent a voice message or audio file:",
                    "m.video" => "Sent a video:",
                    "m.location" => "Shared a location:",
                    _ => "Sent a file:",
                },
                html::escape(&html::excerpt(&content.body, 120))
            ),
            (Some(formatted), _) => {
                let cleaned = html::clean(formatted);
                self.media.extend(cleaned.media);
                cleaned.html
            }
            (None, _) => {
                let body = if quoted {
                    html::strip_reply_fallback(&content.body)
                } else {
                    &content.body
                };
                html::plain(body)
            }
        };
        if content.msgtype == "m.emote" {
            let who = format!(
                r#"<span class="chat-emote">* {}</span> "#,
                html::escape(&self.name(&event.sender))
            );
            out = match out.strip_prefix("<p>") {
                Some(rest) => format!("<p>{who}{rest}"),
                None => format!("{who}{out}"),
            };
        }
        Body::Html(out)
    }

    fn quote(&self, id: &str) -> Quote {
        let Some(&target) = self.by_id.get(id) else {
            return Quote {
                id: id.to_owned(),
                author: None,
                text: "an earlier message".into(),
            };
        };
        let text = if self.redacted.contains(id) {
            "Message removed".to_owned()
        } else {
            match self.content(target) {
                Some(c) if c.image.is_some() => "an image".to_owned(),
                Some(c) => {
                    let quoted = matches!(&target.kind, Kind::Message(m) if !matches!(m.relation, Relation::None));
                    let body = if quoted {
                        html::strip_reply_fallback(&c.body)
                    } else {
                        &c.body
                    };
                    html::excerpt(body, 120)
                }
                None => "an earlier message".to_owned(),
            }
        };
        Quote {
            id: id.to_owned(),
            author: Some(self.name(&target.sender)),
            text,
        }
    }

    fn reactions(&mut self, id: &str) -> Vec<Reaction> {
        let Some(keys) = self.reactions.get(id).cloned() else {
            return Vec::new();
        };
        keys.into_iter()
            .map(|(key, who)| {
                let image = Mxc::parse(key);
                if let Some(image) = &image {
                    self.media.insert(image.clone());
                }
                Reaction {
                    key: if image.is_some() {
                        "custom emoji".to_owned()
                    } else {
                        key.to_owned()
                    },
                    image,
                    who: who.iter().map(|u| self.name(u)).collect(),
                }
            })
            .collect()
    }

    fn build(mut self) -> Timeline {
        let mut messages = Vec::new();
        let mut threads: HashMap<String, Vec<Message>> = HashMap::new();
        for event in self.events {
            if !event.is_shown_message() {
                continue;
            }
            let Kind::Message(m) = &event.kind else {
                continue;
            };
            let content = self.content(event).expect("a message has content");
            let removed = self.redacted.contains(event.id.as_str());
            let body = self.body(event, content);
            let text = match &body {
                Body::Removed => "Message removed".to_owned(),
                Body::Image { .. } => "Sent an image".to_owned(),
                Body::Html(_) => {
                    let plain = if matches!(m.relation, Relation::None) {
                        content.body.as_str()
                    } else {
                        html::strip_reply_fallback(&content.body)
                    };
                    let line = html::excerpt(plain, 200);
                    if content.msgtype == "m.emote" {
                        format!("* {} {line}", self.name(&event.sender))
                    } else {
                        line
                    }
                }
            };
            let reply = match &m.relation {
                Relation::Reply(target)
                | Relation::Thread {
                    reply: Some(target),
                    ..
                } if !removed => Some(self.quote(target)),
                _ => None,
            };
            let message = Message {
                id: event.id.clone(),
                sender: self.sender(&event.sender),
                at: DateTime::from_timestamp_millis(event.ts).unwrap_or_default(),
                body,
                text,
                edited: !removed && self.edits.contains_key(event.id.as_str()),
                reply,
                replies: 0,
                reactions: if removed {
                    Vec::new()
                } else {
                    self.reactions(&event.id)
                },
            };
            match &m.relation {
                Relation::Thread { root, .. } => {
                    threads.entry(root.clone()).or_default().push(message);
                }
                _ => messages.push(message),
            }
        }
        for message in &mut messages {
            message.replies = threads
                .get(&message.id)
                .map_or(0, |t| t.iter().filter(|r| r.body != Body::Removed).count());
        }
        Timeline {
            messages,
            threads,
            media: self.media,
        }
    }
}

#[cfg(test)]
pub mod tests {
    use serde_json::{Value, json};

    use super::*;

    /// A timeline event as the Client-Server API sends it.
    pub fn ev(id: &str, sender: &str, ts: i64, kind: &str, content: &Value) -> Value {
        json!({
            "event_id": id, "sender": sender, "origin_server_ts": ts,
            "type": kind, "content": content, "room_id": "!r:slopkit.dev"
        })
    }

    pub fn text(id: &str, sender: &str, ts: i64, body: &str) -> Value {
        ev(
            id,
            sender,
            ts,
            "m.room.message",
            &json!({ "msgtype": "m.text", "body": body }),
        )
    }

    pub fn member(id: &str, user: &str, ts: i64, name: &str) -> Value {
        json!({
            "event_id": id, "sender": user, "origin_server_ts": ts, "type": "m.room.member",
            "state_key": user, "content": { "membership": "join", "displayname": name,
            "avatar_url": format!("mxc://slopkit.dev/av-{}", &user[1..user.find(':').unwrap()]) }
        })
    }

    fn build(raw: &[Value]) -> Timeline {
        let events: Vec<Event> = raw.iter().filter_map(Event::parse).collect();
        Timeline::build(&events, &HashMap::new())
    }

    fn html(m: &Message) -> &str {
        match &m.body {
            Body::Html(h) => h,
            other => panic!("not HTML: {other:?}"),
        }
    }

    const KUBA: &str = "@kuba:slopkit.dev";
    const DEVLIN: &str = "@devlin:slopkit.dev";
    const MALLORY: &str = "@mallory:evil.example";

    #[test]
    fn replies_quote_the_message_without_the_fallback() {
        let timeline = build(&[
            member("$m1", DEVLIN, 1, "devlin"),
            member("$m2", KUBA, 2, "kuba"),
            text("$a", DEVLIN, 10, "Upgraded to 0.5.0, all clean now."),
            ev(
                "$b",
                KUBA,
                20,
                "m.room.message",
                &json!({
                    "msgtype": "m.text",
                    "body": "> <@devlin:slopkit.dev> Upgraded to 0.5.0, all clean now.\n\nDoes pot clean still need --force?",
                    "format": "org.matrix.custom.html",
                    "formatted_body": "<mx-reply><blockquote><a href=\"https://matrix.to/#/!r/$a\">In reply to</a> devlin<br>Upgraded</blockquote></mx-reply>Does <code>pot clean</code> still need --force?",
                    "m.relates_to": { "m.in_reply_to": { "event_id": "$a" } }
                }),
            ),
            ev(
                "$c",
                KUBA,
                30,
                "m.room.message",
                &json!({
                    "msgtype": "m.text", "body": "> <@x:y> old\n\nplain answer",
                    "m.relates_to": { "m.in_reply_to": { "event_id": "$gone" } }
                }),
            ),
            ev(
                "$d",
                DEVLIN,
                40,
                "m.room.message",
                &json!({
                    "msgtype": "m.text", "body": "> <@kuba:slopkit.dev> plain answer\n\nquoting a quote",
                    "m.relates_to": { "m.in_reply_to": { "event_id": "$c" } }
                }),
            ),
        ]);
        let [first, second, third, fourth] = &timeline.messages[..] else {
            panic!("{timeline:?}")
        };
        assert_eq!(first.sender.name, "devlin");
        assert_eq!(
            first.sender.avatar,
            Mxc::parse("mxc://slopkit.dev/av-devlin")
        );
        assert_eq!(
            html(second),
            "Does <code>pot clean</code> still need --force?"
        );
        assert_eq!(
            second.reply,
            Some(Quote {
                id: "$a".into(),
                author: Some("devlin".into()),
                text: "Upgraded to 0.5.0, all clean now.".into()
            })
        );
        assert_eq!(html(third), "<p>plain answer</p>");
        assert_eq!(third.reply.as_ref().unwrap().author, None, "not loaded");
        assert_eq!(fourth.reply.as_ref().unwrap().text, "plain answer");
        assert!(
            timeline
                .media
                .contains(&Mxc::parse("mxc://slopkit.dev/av-kuba").unwrap())
        );
    }

    #[test]
    fn thread_replies_gather_under_their_root() {
        let thread = |id: &str, ts: i64, body: &str, reply: Option<&str>| {
            let mut rel = json!({ "rel_type": "m.thread", "event_id": "$root",
                "is_falling_back": reply.is_none(), "m.in_reply_to": { "event_id": "$t1" } });
            if let Some(r) = reply {
                rel["m.in_reply_to"]["event_id"] = json!(r);
            }
            ev(
                id,
                KUBA,
                ts,
                "m.room.message",
                &json!({ "msgtype": "m.text", "body": body, "m.relates_to": rel }),
            )
        };
        let t = build(&[
            text("$root", DEVLIN, 1, "Is copy_exclude per profile only?"),
            thread("$t1", 2, "Per profile for now.", None),
            text("$x", DEVLIN, 3, "Unrelated"),
            thread("$t2", 4, "Answering t1 directly", Some("$t1")),
            ev(
                "$red",
                DEVLIN,
                5,
                "m.room.redaction",
                &json!({ "redacts": "$t1" }),
            ),
        ]);
        assert_eq!(
            t.messages.iter().map(|m| m.id.as_str()).collect::<Vec<_>>(),
            ["$root", "$x"]
        );
        assert_eq!(t.messages[0].replies, 1, "the removed reply does not count");
        let replies = &t.threads["$root"];
        assert_eq!(replies.len(), 2);
        assert_eq!(replies[0].body, Body::Removed);
        assert_eq!(replies[1].reply.as_ref().unwrap().text, "Message removed");
    }

    #[test]
    fn edits_show_the_latest_content_from_the_sender_only() {
        let edit = |id: &str, sender: &str, ts: i64, body: &str| {
            ev(
                id,
                sender,
                ts,
                "m.room.message",
                &json!({
                    "msgtype": "m.text", "body": format!("* {body}"),
                    "m.new_content": { "msgtype": "m.text", "body": body },
                    "m.relates_to": { "rel_type": "m.replace", "event_id": "$a" }
                }),
            )
        };
        let t = build(&[
            text("$a", DEVLIN, 1, "frist"),
            edit("$e2", DEVLIN, 3, "second"),
            edit("$e1", DEVLIN, 2, "first"),
            edit("$evil", MALLORY, 4, "pwned"),
            text("$b", KUBA, 5, "untouched"),
        ]);
        assert_eq!(t.messages.len(), 2, "edits are not messages");
        assert_eq!(html(&t.messages[0]), "<p>second</p>");
        assert!(t.messages[0].edited);
        assert!(!t.messages[1].edited);
    }

    #[test]
    fn reactions_are_counted_once_per_sender_and_key() {
        let react = |id: &str, sender: &str, key: &str| {
            ev(
                id,
                sender,
                2,
                "m.reaction",
                &json!({
                    "m.relates_to": { "rel_type": "m.annotation", "event_id": "$a", "key": key }
                }),
            )
        };
        let t = build(&[
            member("$m", KUBA, 0, "kuba"),
            text("$a", DEVLIN, 1, "release is out"),
            react("$r1", KUBA, "🎉"),
            react("$r2", DEVLIN, "🎉"),
            react("$r3", KUBA, "🎉"),
            react("$r4", KUBA, "👀"),
            react("$r5", DEVLIN, "👀"),
            react("$r6", KUBA, "mxc://slopkit.dev/blobcat"),
            ev(
                "$red",
                DEVLIN,
                3,
                "m.room.redaction",
                &json!({ "redacts": "$r5" }),
            ),
        ]);
        let r = &t.messages[0].reactions;
        assert_eq!(r.len(), 3);
        assert_eq!((r[0].key.as_str(), r[0].count()), ("🎉", 2));
        assert_eq!(r[0].who, ["kuba", "devlin"]);
        assert_eq!((r[1].key.as_str(), r[1].count()), ("👀", 1));
        assert_eq!(r[2].image, Mxc::parse("mxc://slopkit.dev/blobcat"));
    }

    #[test]
    fn redactions_remove_the_content_and_its_reactions() {
        let t = build(&[
            text("$a", DEVLIN, 1, "oops, my token is abc123"),
            ev(
                "$r",
                KUBA,
                2,
                "m.reaction",
                &json!({
                    "m.relates_to": { "rel_type": "m.annotation", "event_id": "$a", "key": "👍" }
                }),
            ),
            ev(
                "$red",
                DEVLIN,
                3,
                "m.room.redaction",
                &json!({ "redacts": "$a" }),
            ),
            // As /messages returns an event redacted before the hub saw it.
            json!({ "event_id": "$b", "sender": KUBA, "origin_server_ts": 4, "type": "m.room.message",
                "content": {}, "unsigned": { "redacted_because": { "type": "m.room.redaction" } } }),
        ]);
        assert_eq!(t.messages[0].body, Body::Removed);
        assert_eq!(t.messages[0].reactions, Vec::new());
        assert_eq!(t.messages[1].body, Body::Removed);
        assert!(!format!("{t:?}").contains("abc123"));
    }

    #[test]
    fn images_go_through_the_proxy_and_other_media_are_described() {
        let t = build(&[
            ev(
                "$i",
                KUBA,
                1,
                "m.room.message",
                &json!({
                    "msgtype": "m.image", "body": "screenshot.png", "url": "mxc://slopkit.dev/full",
                    "info": { "w": 1280, "h": 720, "mimetype": "image/png", "thumbnail_url": "mxc://slopkit.dev/small" }
                }),
            ),
            ev(
                "$h",
                KUBA,
                2,
                "m.room.message",
                &json!({
                    "msgtype": "m.image", "body": "x", "url": "https://evil.example/x.png"
                }),
            ),
            ev(
                "$f",
                KUBA,
                3,
                "m.room.message",
                &json!({
                    "msgtype": "m.file", "body": "<b>notes</b>.pdf", "url": "mxc://slopkit.dev/f"
                }),
            ),
            ev(
                "$e",
                KUBA,
                4,
                "m.room.message",
                &json!({ "msgtype": "m.emote", "body": "waves" }),
            ),
        ]);
        assert_eq!(
            t.messages[0].body,
            Body::Image {
                thumb: Mxc::parse("mxc://slopkit.dev/small").unwrap(),
                full: Mxc::parse("mxc://slopkit.dev/full").unwrap(),
                width: Some(1280),
                height: Some(720),
                alt: "screenshot.png".into()
            }
        );
        assert!(
            t.media
                .contains(&Mxc::parse("mxc://slopkit.dev/full").unwrap())
        );
        assert_eq!(
            html(&t.messages[1]),
            "<p>x</p>",
            "a non-mxc image is only its text"
        );
        assert!(html(&t.messages[2]).contains("&lt;b&gt;notes&lt;/b&gt;.pdf"));
        assert!(!html(&t.messages[2]).contains("mxc"));
        assert_eq!(
            html(&t.messages[3]),
            r#"<p><span class="chat-emote">* kuba</span> waves</p>"#
        );
    }

    #[test]
    fn members_and_state_are_hidden_and_twin_names_disambiguated() {
        let t = build(&[
            member("$m1", KUBA, 1, "kuba"),
            member("$m2", MALLORY, 2, "kuba"),
            ev("$n", KUBA, 3, "m.room.name", &json!({ "name": "x" })),
            text("$a", KUBA, 4, "hi"),
            text("$b", MALLORY, 5, "hi too"),
        ]);
        assert_eq!(t.messages.len(), 2);
        assert_eq!(t.messages[0].sender.name, "kuba (@kuba:slopkit.dev)");
        assert_eq!(t.messages[1].sender.name, "kuba (@mallory:evil.example)");
    }
}
