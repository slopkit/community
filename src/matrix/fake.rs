//! A homeserver stand-in for tests: a wiremock server answering the calls
//! [`Client`] makes from an in-memory world of aliases and room state, so
//! tests can run a sync twice and see what the second one changed.

use std::{
    collections::{BTreeMap, HashMap, HashSet},
    sync::{Arc, Mutex},
    time::Duration,
};

use serde_json::{Value, json};
use url::Url;
use wiremock::{Mock, MockServer, Request, Respond, ResponseTemplate, matchers::any};

use super::client::{Client, Retry};

pub const BOT: &str = "@hub:slopkit.dev";
pub const SERVER: &str = "slopkit.dev";

#[derive(Clone, Debug, Default)]
pub struct Room {
    /// `(type, state_key)` → (sender, content).
    pub state: BTreeMap<(String, String), (String, Value)>,
    pub members: HashSet<String>,
    /// Timeline events, oldest first (`post`, `set_state`).
    pub timeline: Vec<Value>,
}

impl Room {
    pub fn get(&self, kind: &str, key: &str) -> Option<&Value> {
        self.state
            .get(&(kind.to_owned(), key.to_owned()))
            .map(|(_, content)| content)
    }

    fn set(&mut self, sender: &str, kind: &str, key: &str, content: Value) {
        self.state.insert(
            (kind.to_owned(), key.to_owned()),
            (sender.to_owned(), content),
        );
    }
}

#[derive(Debug, Default)]
pub struct World {
    next: u32,
    pub aliases: HashMap<String, String>,
    pub rooms: HashMap<String, Room>,
    pub published: HashSet<String>,
    /// Every call that changed something, as `METHOD path`.
    pub writes: Vec<String>,
    /// While set, every call answers 502.
    pub down: bool,
    /// Every timeline event in order, as (room ID, index in its timeline):
    /// what `/sync` reports.
    pub stream: Vec<(String, usize)>,
    /// Media by ID: (content type, bytes).
    pub media: HashMap<String, (String, Vec<u8>)>,
}

pub struct FakeHomeserver {
    pub server: MockServer,
    pub world: Arc<Mutex<World>>,
}

impl FakeHomeserver {
    pub async fn start() -> Self {
        let server = MockServer::start().await;
        let world = Arc::new(Mutex::new(World::default()));
        Mock::given(any())
            .respond_with(Responder(world.clone()))
            .mount(&server)
            .await;
        Self { server, world }
    }

    /// A client for this server that retries quickly.
    pub fn client(&self) -> Client {
        Client::new(&Url::parse(&self.server.uri()).unwrap(), "as_token").with_retry(Retry {
            attempts: 2,
            delay: Duration::from_millis(1),
        })
    }

    pub fn url(&self) -> Url {
        Url::parse(&self.server.uri()).unwrap()
    }

    pub fn set_down(&self, down: bool) {
        self.world.lock().unwrap().down = down;
    }

    pub fn room(&self, alias: &str) -> Option<(String, Room)> {
        let world = self.world.lock().unwrap();
        let id = world.aliases.get(alias)?.clone();
        Some((id.clone(), world.rooms.get(&id)?.clone()))
    }

    pub fn writes(&self) -> Vec<String> {
        self.world.lock().unwrap().writes.clone()
    }

    pub fn is_published(&self, room_id: &str) -> bool {
        self.world.lock().unwrap().published.contains(room_id)
    }

    /// Makes a room created by someone else, with `state` on top of a
    /// public, shared-history room where the bot is not privileged.
    pub fn add_foreign_room(&self, alias: &str, extra: &[(&str, &str, Value)]) -> String {
        let mut world = self.world.lock().unwrap();
        world.next += 1;
        let id = format!("!foreign{}:{SERVER}", world.next);
        let mut room = Room::default();
        let owner = "@someone:slopkit.dev";
        room.set(owner, "m.room.create", "", json!({ "room_version": "12" }));
        room.set(
            owner,
            "m.room.join_rules",
            "",
            json!({ "join_rule": "public" }),
        );
        room.set(owner, "m.room.power_levels", "", json!({ "users": {} }));
        for (kind, key, content) in extra {
            room.set(owner, kind, key, content.clone());
        }
        room.members.insert(owner.into());
        world.rooms.insert(id.clone(), room);
        world.aliases.insert(alias.into(), id.clone());
        id
    }
}

impl FakeHomeserver {
    /// A room made by the bot under `alias`, public and world-readable or
    /// invite-only, and a child of `space` when given. A `None` space with
    /// `#slopkit` in the alias makes a space.
    pub fn add_room(&self, alias: &str, public: bool, space: Option<&str>) -> String {
        let mut world = self.world.lock().unwrap();
        world.next += 1;
        let id = format!("!room{}:{SERVER}", world.next);
        let mut room = Room::default();
        let local = alias[1..].split(':').next().unwrap_or_default();
        room.set(BOT, "m.room.create", "", json!({ "room_version": "12" }));
        room.set(BOT, "m.room.name", "", json!({ "name": local }));
        room.set(BOT, "m.room.canonical_alias", "", json!({ "alias": alias }));
        room.set(
            BOT,
            "m.room.join_rules",
            "",
            json!({ "join_rule": if public { "public" } else { "invite" } }),
        );
        room.set(
            BOT,
            "m.room.history_visibility",
            "",
            json!({ "history_visibility": if public { "world_readable" } else { "shared" } }),
        );
        room.members.insert(BOT.into());
        world.rooms.insert(id.clone(), room);
        world.aliases.insert(alias.into(), id.clone());
        drop(world);
        if let Some(space) = space {
            self.set_state_key(space, "m.space.child", &id, &json!({ "via": [SERVER] }));
        }
        id
    }

    /// Appends an event to a room's timeline. A member event also joins
    /// its user.
    pub fn post(&self, room_id: &str, mut event: Value) {
        let mut world = self.world.lock().unwrap();
        event["room_id"] = json!(room_id);
        let room = world.rooms.get_mut(room_id).expect("no such room");
        if event["type"] == "m.room.member"
            && let Some(user) = event["state_key"].as_str()
        {
            room.members.insert(user.to_owned());
            room.set(user, "m.room.member", user, event["content"].clone());
        }
        room.timeline.push(event);
        let at = room.timeline.len() - 1;
        world.stream.push((room_id.to_owned(), at));
    }

    pub fn set_state(&self, room_id: &str, kind: &str, content: &Value) {
        self.set_state_key(room_id, kind, "", content);
    }

    pub fn set_state_key(&self, room_id: &str, kind: &str, key: &str, content: &Value) {
        let n = {
            let mut world = self.world.lock().unwrap();
            let room = world.rooms.get_mut(room_id).expect("no such room");
            room.set(BOT, kind, key, content.clone());
            world.stream.len()
        };
        self.post(
            room_id,
            json!({
                "event_id": format!("$state{n}"), "sender": BOT, "origin_server_ts": 0,
                "type": kind, "state_key": key, "content": content
            }),
        );
    }

    /// Stores a media file under `mxc://slopkit.dev/<id>`.
    pub fn add_media(&self, id: &str, content_type: &str, bytes: &[u8]) {
        self.world
            .lock()
            .unwrap()
            .media
            .insert(id.to_owned(), (content_type.to_owned(), bytes.to_vec()));
    }
}

/// `GET /sync`: everything in the stream after `since` (an index), at most
/// 50 events per room (then `limited`, with a `prev_batch` that
/// `/messages` understands). Without `since`, only the position.
fn sync(world: &World, request: &Request) -> ResponseTemplate {
    let since = query(request, "since").and_then(|s| s.parse::<usize>().ok());
    let next = world.stream.len();
    let Some(since) = since else {
        return ok(json!({ "next_batch": next.to_string() }));
    };
    let mut by_room: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
    for (room, at) in world.stream.iter().skip(since) {
        by_room.entry(room).or_default().push(*at);
    }
    let mut join = serde_json::Map::new();
    for (room_id, ats) in by_room {
        let Some(room) = world.rooms.get(room_id) else {
            continue;
        };
        if !room.members.contains(BOT) {
            continue;
        }
        let limited = ats.len() > 50;
        let shown = &ats[ats.len().saturating_sub(50)..];
        join.insert(
            room_id.to_owned(),
            json!({
                "timeline": {
                    "events": shown.iter().map(|at| room.timeline[*at].clone()).collect::<Vec<_>>(),
                    "limited": limited,
                    "prev_batch": shown[0].to_string(),
                },
                "state": { "events": [] }
            }),
        );
    }
    ok(json!({ "next_batch": next.to_string(), "rooms": { "join": join } }))
}

/// `GET /rooms/{id}/messages?dir=b`: `from` is an index into the room's
/// timeline (its end by default).
fn messages(world: &World, request: &Request, room_id: &str) -> ResponseTemplate {
    let Some(room) = world.rooms.get(room_id) else {
        return error(404, "M_NOT_FOUND");
    };
    if !room.members.contains(BOT) {
        return error(403, "M_FORBIDDEN");
    }
    let from = query(request, "from")
        .and_then(|s| s.parse::<usize>().ok())
        .unwrap_or(room.timeline.len())
        .min(room.timeline.len());
    let limit = query(request, "limit")
        .and_then(|s| s.parse::<usize>().ok())
        .unwrap_or(10);
    let start = from.saturating_sub(limit);
    let chunk: Vec<Value> = room.timeline[start..from].iter().rev().cloned().collect();
    let mut body = json!({ "chunk": chunk, "start": from.to_string() });
    if start > 0 {
        body["end"] = json!(start.to_string());
    }
    ok(body)
}

fn query(request: &Request, name: &str) -> Option<String> {
    request
        .url
        .query_pairs()
        .find(|(k, _)| k == name)
        .map(|(_, v)| v.into_owned())
}

struct Responder(Arc<Mutex<World>>);

fn error(status: u16, errcode: &str) -> ResponseTemplate {
    ResponseTemplate::new(status).set_body_json(json!({ "errcode": errcode, "error": errcode }))
}

fn ok(body: Value) -> ResponseTemplate {
    ResponseTemplate::new(200).set_body_json(body)
}

impl Respond for Responder {
    fn respond(&self, request: &Request) -> ResponseTemplate {
        let mut world = self.0.lock().unwrap();
        if world.down {
            return ResponseTemplate::new(502);
        }
        if let Some(rest) = request.url.path().strip_prefix("/_matrix/client/v1/media/") {
            let parts: Vec<&str> = rest.split('/').collect();
            return match parts.as_slice() {
                ["download" | "thumbnail", SERVER, id] => match world.media.get(*id) {
                    Some((content_type, bytes)) => {
                        ResponseTemplate::new(200).set_body_raw(bytes.clone(), content_type)
                    }
                    None => error(404, "M_NOT_FOUND"),
                },
                _ => error(404, "M_NOT_FOUND"),
            };
        }
        let Some(rest) = request.url.path().strip_prefix("/_matrix/client/v3/") else {
            return error(404, "M_UNRECOGNIZED");
        };
        let segments: Vec<String> = rest.split('/').map(percent_decode).collect();
        let segments: Vec<&str> = segments.iter().map(String::as_str).collect();
        let body: Value = serde_json::from_slice(&request.body).unwrap_or(Value::Null);
        let method = request.method.as_str();
        if method != "GET" {
            world.writes.push(format!("{method} {rest}"));
        }
        match (method, segments.as_slice()) {
            ("GET", ["account", "whoami"]) => ok(json!({ "user_id": BOT })),
            ("GET", ["sync"]) => sync(&world, request),
            ("GET", ["rooms", id, "messages"]) => messages(&world, request, id),
            ("GET", ["directory", "room", alias]) => match world.aliases.get(*alias) {
                Some(id) => ok(json!({ "room_id": id, "servers": [SERVER] })),
                None => error(404, "M_NOT_FOUND"),
            },
            ("PUT", ["directory", "room", alias]) => {
                if world.aliases.contains_key(*alias) {
                    return error(409, "M_UNKNOWN");
                }
                let id = body["room_id"].as_str().unwrap_or_default().to_owned();
                world.aliases.insert((*alias).to_owned(), id);
                ok(json!({}))
            }
            ("POST", ["createRoom"]) => create_room(&mut world, &body),
            ("POST", ["join", room]) => {
                let id = if room.starts_with('#') {
                    world.aliases.get(*room).cloned()
                } else {
                    Some((*room).to_owned())
                };
                let Some(room) = id.as_ref().and_then(|id| world.rooms.get_mut(id)) else {
                    return error(404, "M_NOT_FOUND");
                };
                room.members.insert(BOT.into());
                ok(json!({ "room_id": id }))
            }
            ("GET", ["rooms", id, "state"]) => match world.rooms.get(*id) {
                Some(room) if room.members.contains(BOT) => ok(Value::Array(
                    room.state
                        .iter()
                        .map(|((kind, key), (sender, content))| {
                            json!({ "type": kind, "state_key": key, "sender": sender, "content": content })
                        })
                        .collect(),
                )),
                Some(_) => error(403, "M_FORBIDDEN"),
                None => error(404, "M_NOT_FOUND"),
            },
            ("PUT", ["rooms", id, "state", kind, key]) => {
                let Some(room) = world.rooms.get_mut(*id) else {
                    return error(404, "M_NOT_FOUND");
                };
                if !bot_is_privileged(room) {
                    return error(403, "M_FORBIDDEN");
                }
                room.set(BOT, kind, key, body);
                ok(json!({ "event_id": format!("$e{}", room.state.len()) }))
            }
            ("GET", ["directory", "list", "room", id]) => ok(json!({
                "visibility": if world.published.contains(*id) { "public" } else { "private" }
            })),
            ("PUT", ["directory", "list", "room", id]) => {
                world.published.insert((*id).to_owned());
                ok(json!({}))
            }
            _ => error(404, "M_UNRECOGNIZED"),
        }
    }
}

fn bot_is_privileged(room: &Room) -> bool {
    let creator = room
        .state
        .get(&("m.room.create".to_owned(), String::new()))
        .is_some_and(|(sender, _)| sender == BOT);
    creator
        || room
            .get("m.room.power_levels", "")
            .and_then(|pl| pl["users"][BOT].as_i64())
            .is_some_and(|level| level >= 100)
}

fn create_room(world: &mut World, body: &Value) -> ResponseTemplate {
    let alias = body["room_alias_name"]
        .as_str()
        .map(|local| format!("#{local}:{SERVER}"));
    if alias
        .as_ref()
        .is_some_and(|a| world.aliases.contains_key(a))
    {
        return error(400, "M_ROOM_IN_USE");
    }
    world.next += 1;
    let id = format!("!room{}:{SERVER}", world.next);
    let mut room = Room::default();
    let mut create = body["creation_content"].clone();
    if create.is_null() {
        create = json!({});
    }
    create["room_version"] = json!("12");
    room.set(BOT, "m.room.create", "", create);
    let mut levels = json!({ "users": {}, "events": {}, "state_default": 50 });
    if let Some(over) = body["power_level_content_override"].as_object() {
        for (k, v) in over {
            levels[k] = v.clone();
        }
    }
    room.set(BOT, "m.room.power_levels", "", levels);
    let public = body["preset"] == "public_chat";
    room.set(
        BOT,
        "m.room.join_rules",
        "",
        json!({ "join_rule": if public { "public" } else { "invite" } }),
    );
    room.set(
        BOT,
        "m.room.history_visibility",
        "",
        json!({ "history_visibility": "shared" }),
    );
    if let Some(name) = body["name"].as_str() {
        room.set(BOT, "m.room.name", "", json!({ "name": name }));
    }
    if let Some(topic) = body["topic"].as_str() {
        room.set(BOT, "m.room.topic", "", json!({ "topic": topic }));
    }
    if let Some(alias) = &alias {
        room.set(BOT, "m.room.canonical_alias", "", json!({ "alias": alias }));
        world.aliases.insert(alias.clone(), id.clone());
    }
    for event in body["initial_state"].as_array().into_iter().flatten() {
        room.set(
            BOT,
            event["type"].as_str().unwrap_or_default(),
            event["state_key"].as_str().unwrap_or_default(),
            event["content"].clone(),
        );
    }
    room.members.insert(BOT.into());
    world.rooms.insert(id.clone(), room);
    if body["visibility"] == "public" {
        world.published.insert(id.clone());
    }
    ok(json!({ "room_id": id }))
}

fn percent_decode(segment: &str) -> String {
    url::form_urlencoded::parse(format!("x={}", segment.replace('+', "%2B")).as_bytes())
        .next()
        .map(|(_, v)| v.into_owned())
        .unwrap_or_default()
}
