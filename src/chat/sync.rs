//! Keeps [`Timelines`] current. The bot reads its rooms through `/sync`
//! (long polling) and pages `/messages` backwards to load history and to
//! fill gaps.
//!
//! Only rooms that are children of the `#slopkit` space, public,
//! `world_readable` and unencrypted are listed. The loop never joins a room
//! and ignores invites, so a private room never reaches a page.

use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
    time::Duration,
};

use serde_json::{Value, json};

use super::{
    Room, Timelines,
    event::{Event, Kind},
    timeline::{Profile, Timeline},
};
use crate::matrix::{Client, MatrixError, SPACE_LOCALPART, client::StateEvent};

/// How many events a room keeps; older ones are dropped.
pub const MAX_EVENTS: usize = 1500;
/// How long one `/sync` waits for news.
const POLL: Duration = Duration::from_secs(30);
/// Events per `/messages` page.
const PAGE: u32 = 100;
/// Pages read to fill one gap before giving up on it.
const GAP_PAGES: usize = 5;

/// Only the parts of `/sync` the loop uses.
fn sync_filter() -> Value {
    json!({
        "presence": { "types": [] },
        "account_data": { "types": [] },
        "room": {
            "timeline": { "limit": 50 },
            "state": { "lazy_load_members": false },
            "ephemeral": { "types": [] },
            "account_data": { "types": [] }
        }
    })
}

/// A first `/sync` that only fetches the position to continue from.
fn token_filter() -> Value {
    json!({
        "presence": { "types": [] },
        "account_data": { "types": [] },
        "room": { "rooms": [] }
    })
}

/// What decides whether a room is listed, and how it is shown.
#[derive(Clone, Debug, Default)]
struct RoomState {
    name: String,
    topic: String,
    alias: Option<String>,
    join_rule: String,
    history: String,
    encrypted: bool,
    members: HashMap<String, Profile>,
}

impl RoomState {
    fn apply(&mut self, kind: &str, key: &str, content: &Value) {
        let text = |field: &str| {
            content
                .get(field)
                .and_then(Value::as_str)
                .map(str::to_owned)
        };
        match (kind, key) {
            ("m.room.name", "") => self.name = text("name").unwrap_or_default(),
            ("m.room.topic", "") => self.topic = text("topic").unwrap_or_default(),
            ("m.room.canonical_alias", "") => self.alias = text("alias"),
            ("m.room.join_rules", "") => self.join_rule = text("join_rule").unwrap_or_default(),
            ("m.room.history_visibility", "") => {
                self.history = text("history_visibility").unwrap_or_default();
            }
            ("m.room.encryption", "") => self.encrypted = true,
            ("m.room.member", user) => {
                if let Some(Event {
                    kind: Kind::Member { name, avatar, .. },
                    ..
                }) = Event::parse(&json!({
                    "event_id": "$state", "sender": user, "type": kind,
                    "state_key": user, "content": content
                })) {
                    self.members
                        .insert(user.to_owned(), Profile { name, avatar });
                }
            }
            _ => {}
        }
    }

    fn apply_event(&mut self, event: &Event) {
        match &event.kind {
            Kind::State { kind, key, content } => self.apply(kind, key, content),
            Kind::Member {
                user, name, avatar, ..
            } => {
                self.members.insert(
                    user.clone(),
                    Profile {
                        name: name.clone(),
                        avatar: avatar.clone(),
                    },
                );
            }
            _ => {}
        }
    }

    /// Readable by anyone and not encrypted: safe to show on the hub.
    fn is_public(&self) -> bool {
        self.join_rule == "public" && self.history == "world_readable" && !self.encrypted
    }
}

/// A room's events as loaded, oldest first.
#[derive(Default)]
struct Loaded {
    state: RoomState,
    events: Vec<Event>,
    ids: HashSet<String>,
    complete: bool,
}

impl Loaded {
    /// Adds events not seen yet; returns whether any of `raw` was known.
    fn merge(&mut self, raw: &[Value]) -> bool {
        let mut overlap = false;
        for event in raw.iter().filter_map(Event::parse) {
            if !self.ids.insert(event.id.clone()) {
                overlap = true;
                continue;
            }
            self.events.push(event);
        }
        self.events.sort_by_key(|e| e.ts);
        if self.events.len() > MAX_EVENTS {
            let drop = self.events.len() - MAX_EVENTS;
            for old in self.events.drain(..drop) {
                self.ids.remove(&old.id);
            }
            self.complete = false;
        }
        overlap
    }

    fn snapshot(&self, id: &str) -> Room {
        Room {
            id: id.to_owned(),
            alias: self.state.alias.clone(),
            name: self.state.name.clone(),
            topic: self.state.topic.clone(),
            timeline: Timeline::build(&self.events, &self.state.members),
            complete: self.complete,
        }
    }
}

/// The loop's own view of the rooms; [`Timelines`] gets snapshots.
pub struct Syncer {
    client: Client,
    store: Arc<Timelines>,
    space: Option<String>,
    children: HashSet<String>,
    rooms: HashMap<String, Loaded>,
}

impl Syncer {
    pub fn new(client: Client, store: Arc<Timelines>) -> Self {
        Self {
            client,
            store,
            space: None,
            children: HashSet::new(),
            rooms: HashMap::new(),
        }
    }

    /// Runs forever: a first load, then `/sync` after `/sync`, starting over
    /// after a failure with a growing wait (at most five minutes).
    pub async fn run(mut self) {
        let mut wait = Duration::from_secs(5);
        loop {
            let error = match self.start().await {
                Ok(mut since) => loop {
                    match self.step(&since, POLL).await {
                        Ok(next) => {
                            since = next;
                            wait = Duration::from_secs(5);
                        }
                        Err(error) => break error,
                    }
                },
                Err(error) => error,
            };
            tracing::warn!(%error, ?wait, "chat sync failed; starting over");
            tokio::time::sleep(wait).await;
            wait = (wait * 2).min(Duration::from_secs(300));
        }
    }

    /// Loads every listed room and returns the `/sync` position to go on
    /// from. Taken first, so nothing sent during the load is missed.
    pub async fn start(&mut self) -> Result<String, MatrixError> {
        let since = next_batch(
            &self
                .client
                .sync(None, &token_filter(), Duration::ZERO)
                .await?,
        )?;
        let me = self.client.whoami().await?;
        let server = me.split_once(':').map_or("", |(_, s)| s);
        let space = self
            .client
            .resolve_alias(&format!("#{SPACE_LOCALPART}:{server}"))
            .await?
            .ok_or_else(|| {
                MatrixError::Malformed("the #slopkit space does not exist yet".into())
            })?;
        let state = self.client.state(&space).await?;
        self.space = Some(space);
        self.children = children(&state);
        self.rooms.clear();
        for id in self.children.clone() {
            self.load(&id).await?;
        }
        self.publish_all();
        self.store.set_ready();
        tracing::info!(rooms = self.children.len(), "chat timelines loaded");
        Ok(since)
    }

    /// One `/sync` from `since`, waiting up to `wait`; returns the next
    /// position.
    pub async fn step(&mut self, since: &str, wait: Duration) -> Result<String, MatrixError> {
        let response = self.client.sync(Some(since), &sync_filter(), wait).await?;
        let joined = response
            .pointer("/rooms/join")
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default();

        // The space first: it decides which rooms are listed.
        if let Some(space) = self.space.clone()
            && let Some(update) = joined.get(&space)
        {
            let mut changed = false;
            for raw in events(update, "/state/events")
                .iter()
                .chain(events(update, "/timeline/events").iter())
            {
                if raw.get("type").and_then(Value::as_str) == Some("m.space.child") {
                    changed = true;
                }
            }
            if changed {
                let state = self.client.state(&space).await?;
                let now = children(&state);
                for added in now.difference(&self.children).cloned().collect::<Vec<_>>() {
                    self.children.insert(added.clone());
                    self.load(&added).await?;
                }
                self.children = now;
                self.rooms.retain(|id, _| self.children.contains(id));
            }
        }

        for (id, update) in &joined {
            if !self.children.contains(id) {
                continue;
            }
            let Some(room) = self.rooms.get_mut(id) else {
                // A child that was not public: look again, it may be now.
                self.load(id).await?;
                continue;
            };
            for raw in events(update, "/state/events") {
                if let Some(event) = Event::parse(&raw) {
                    room.state.apply_event(&event);
                }
            }
            let timeline = events(update, "/timeline/events");
            for event in timeline.iter().filter_map(Event::parse) {
                room.state.apply_event(&event);
            }
            let overlap = room.merge(&timeline);
            let limited = update
                .pointer("/timeline/limited")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            if limited && !overlap {
                let from = update
                    .pointer("/timeline/prev_batch")
                    .and_then(Value::as_str)
                    .map(str::to_owned);
                self.fill(id, from).await?;
            }
        }
        if let Some(left) = response.pointer("/rooms/leave").and_then(Value::as_object) {
            for id in left.keys() {
                self.children.remove(id);
                self.rooms.remove(id);
            }
        }
        self.publish_all();
        next_batch(&response)
    }

    /// Loads a room's state and its history, newest first, up to
    /// [`MAX_EVENTS`].
    async fn load(&mut self, id: &str) -> Result<(), MatrixError> {
        let mut room = Loaded::default();
        match self.client.state(id).await {
            Ok(state) => {
                for e in &state {
                    room.state.apply(&e.kind, &e.state_key, &e.content);
                }
            }
            // A child the bot is not in: never joined, never listed.
            Err(error) if error.errcode() == Some("M_FORBIDDEN") => return Ok(()),
            Err(error) => return Err(error),
        }
        if !room.state.is_public() {
            tracing::info!(room = id, "not listed: the room is not public");
            return Ok(());
        }
        let mut from: Option<String> = None;
        loop {
            let page = self.client.messages(id, from.as_deref(), PAGE).await?;
            room.merge(&page.chunk);
            match page.end {
                Some(end) if room.events.len() < MAX_EVENTS && !page.chunk.is_empty() => {
                    from = Some(end);
                }
                Some(_) => break,
                None => {
                    room.complete = room.events.len() < MAX_EVENTS;
                    break;
                }
            }
        }
        self.rooms.insert(id.to_owned(), room);
        Ok(())
    }

    /// Fills the gap before a limited `/sync` timeline: pages back from
    /// `from` until it meets a known event.
    async fn fill(&mut self, id: &str, mut from: Option<String>) -> Result<(), MatrixError> {
        for _ in 0..GAP_PAGES {
            let page = self.client.messages(id, from.as_deref(), PAGE).await?;
            let Some(room) = self.rooms.get_mut(id) else {
                return Ok(());
            };
            if room.merge(&page.chunk) || page.chunk.is_empty() {
                return Ok(());
            }
            match page.end {
                Some(end) => from = Some(end),
                None => return Ok(()),
            }
        }
        Ok(())
    }

    fn publish_all(&self) {
        for (id, room) in &self.rooms {
            if self.children.contains(id) && room.state.is_public() {
                self.store.put(room.snapshot(id));
            }
        }
        self.store.retain(&|id| {
            self.children.contains(id) && self.rooms.get(id).is_some_and(|r| r.state.is_public())
        });
    }
}

/// The rooms a space lists: `m.space.child` events whose content has a
/// `via` (an empty content removes a child).
fn children(state: &[StateEvent]) -> HashSet<String> {
    state
        .iter()
        .filter(|e| e.kind == "m.space.child")
        .filter(|e| {
            e.content
                .get("via")
                .and_then(Value::as_array)
                .is_some_and(|v| !v.is_empty())
        })
        .map(|e| e.state_key.clone())
        .collect()
}

fn events(update: &Value, pointer: &str) -> Vec<Value> {
    update
        .pointer(pointer)
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
}

fn next_batch(response: &Value) -> Result<String, MatrixError> {
    response
        .get("next_batch")
        .and_then(Value::as_str)
        .map(str::to_owned)
        .ok_or_else(|| MatrixError::Malformed("no next_batch in /sync".into()))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::chat::{Readiness, timeline::tests::text};
    use crate::matrix::fake::{BOT, FakeHomeserver};

    #[test]
    fn merging_skips_known_events_and_keeps_the_newest() {
        let mut room = Loaded::default();
        assert!(!room.merge(&[text("$b", BOT, 2, "b"), text("$a", BOT, 1, "a")]));
        assert!(room.merge(&[text("$b", BOT, 2, "b"), text("$c", BOT, 3, "c")]));
        assert_eq!(
            room.events
                .iter()
                .map(|e| e.id.as_str())
                .collect::<Vec<_>>(),
            ["$a", "$b", "$c"]
        );
        let many: Vec<Value> = (0..MAX_EVENTS + 10)
            .map(|i| text(&format!("$n{i}"), BOT, 10 + i64::try_from(i).unwrap(), "x"))
            .collect();
        room.complete = true;
        room.merge(&many);
        assert_eq!(room.events.len(), MAX_EVENTS);
        assert!(!room.complete);
        assert!(!room.ids.contains("$a"));
    }

    /// The space with `#community`, a listed room with history, a public
    /// room outside the space and a private child.
    async fn world() -> (FakeHomeserver, String, String) {
        let hs = FakeHomeserver::start().await;
        let space = hs.add_room("#slopkit:slopkit.dev", true, None);
        let community = hs.add_room("#community:slopkit.dev", true, Some(&space));
        let private = hs.add_room("#secret:slopkit.dev", false, Some(&space));
        let outside = hs.add_room("#elsewhere:slopkit.dev", true, None);
        for i in 0..250 {
            hs.post(
                &community,
                text(
                    &format!("$c{i}"),
                    "@kuba:slopkit.dev",
                    i,
                    &format!("hello {i}"),
                ),
            );
        }
        hs.post(
            &private,
            text("$p", "@kuba:slopkit.dev", 1, "private words"),
        );
        hs.post(
            &outside,
            text("$o", "@kuba:slopkit.dev", 1, "outside words"),
        );
        (hs, community, private)
    }

    #[tokio::test]
    async fn only_public_children_of_the_space_are_loaded_and_kept_current() {
        let (hs, community, private) = world().await;
        let store = Arc::new(Timelines::new(Some(hs.client())));
        assert_eq!(store.readiness(), Readiness::Loading);
        let mut syncer = Syncer::new(hs.client(), store.clone());
        let since = syncer.start().await.unwrap();
        assert_eq!(store.readiness(), Readiness::Ready);
        let room = store.room(&community).expect("community is listed");
        assert_eq!(room.name, "community");
        assert_eq!(room.timeline.messages.len(), 250, "all pages loaded");
        assert!(room.complete);
        assert!(store.room(&private).is_none());
        assert_eq!(
            store.rooms.read().unwrap().len(),
            1,
            "nothing outside the space"
        );
        assert!(
            !hs.writes().iter().any(|w| w.contains("join")),
            "the loop never joins"
        );

        hs.post(
            &community,
            text("$new", "@devlin:slopkit.dev", 1000, "fresh"),
        );
        hs.post(
            &private,
            text("$p2", "@kuba:slopkit.dev", 1000, "still private"),
        );
        let since = syncer.step(&since, Duration::ZERO).await.unwrap();
        let room = store.room(&community).unwrap();
        assert_eq!(room.timeline.messages.last().unwrap().id, "$new");
        assert_eq!(room.timeline.messages.last().unwrap().sender.name, "devlin");

        // Opening the private room up lists it on the next sync.
        hs.set_state(
            &private,
            "m.room.join_rules",
            &json!({ "join_rule": "public" }),
        );
        hs.set_state(
            &private,
            "m.room.history_visibility",
            &json!({ "history_visibility": "world_readable" }),
        );
        syncer.step(&since, Duration::ZERO).await.unwrap();
        assert!(store.room(&private).is_some());
    }

    #[tokio::test]
    async fn a_gap_is_filled_from_messages() {
        let (hs, community, _) = world().await;
        let store = Arc::new(Timelines::new(Some(hs.client())));
        let mut syncer = Syncer::new(hs.client(), store.clone());
        let since = syncer.start().await.unwrap();
        for i in 0..120 {
            hs.post(
                &community,
                text(&format!("$g{i}"), "@kuba:slopkit.dev", 2000 + i, "burst"),
            );
        }
        syncer.step(&since, Duration::ZERO).await.unwrap();
        let room = store.room(&community).unwrap();
        assert!(
            room.timeline.position("$g0").is_some(),
            "the gap was filled"
        );
        assert_eq!(room.timeline.messages.len(), 370);
    }
}
