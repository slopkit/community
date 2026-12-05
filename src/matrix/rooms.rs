//! The hub's rooms: the `#slopkit` space, `#community`, and one room per
//! Project, kept in the shape the hub needs (ADR 0003):
//!
//! - public, joinable by anyone, listed in the server's room directory;
//! - history readable by anyone (`world_readable`), so the hub can show it;
//! - not encrypted, so the hub can render messages read-only;
//! - the bot is in charge: it creates the rooms, so in room version 12 it is
//!   their creator, with power above every level; in older rooms it needs
//!   level 100. Events that define the room need level 100 to change.
//!
//! [`ensure`] is idempotent: it finds the room by ID or alias, creates it
//! when missing, then sends only the state that differs from what it wants.

use serde_json::{Value, json};

use super::client::{Client, MatrixError, StateEvent};

/// The room the hub wants.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RoomSpec {
    /// `#pot:slopkit.dev`.
    pub alias: String,
    pub name: String,
    pub topic: String,
    /// A space (`#slopkit`) rather than a chat room.
    pub space: bool,
}

impl RoomSpec {
    fn alias_local(&self) -> &str {
        self.alias
            .strip_prefix('#')
            .and_then(|a| a.split_once(':'))
            .map_or(&self.alias, |(local, _)| local)
    }
}

/// Why a room could not be put in shape.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RoomError {
    Matrix(MatrixError),
    /// The room exists but the bot may not manage it.
    NotAdmin {
        room_id: String,
    },
    /// The room is end-to-end encrypted, so the hub could not show it.
    Encrypted {
        room_id: String,
    },
    /// The alias belongs to another room.
    AliasTaken {
        alias: String,
        room_id: String,
    },
}

impl From<MatrixError> for RoomError {
    fn from(error: MatrixError) -> Self {
        Self::Matrix(error)
    }
}

impl std::fmt::Display for RoomError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Matrix(error) => error.fmt(f),
            Self::NotAdmin { room_id } => {
                write!(
                    f,
                    "the bot is not an admin of {room_id}, so it cannot manage it"
                )
            }
            Self::Encrypted { room_id } => {
                write!(
                    f,
                    "{room_id} is end-to-end encrypted, so the hub cannot show it"
                )
            }
            Self::AliasTaken { alias, room_id } => {
                write!(f, "{alias} already points to another room, {room_id}")
            }
        }
    }
}

impl std::error::Error for RoomError {}

/// Events that define a hub room; only level 100 (the bot) may change them.
const GUARDED_EVENTS: [&str; 11] = [
    "m.room.encryption",
    "m.room.power_levels",
    "m.room.join_rules",
    "m.room.history_visibility",
    "m.room.canonical_alias",
    "m.room.name",
    "m.room.topic",
    "m.room.tombstone",
    "m.room.server_acl",
    "m.space.child",
    "m.space.parent",
];

/// The `POST /createRoom` body for `spec`, inside `parent` when given.
pub fn create_body(spec: &RoomSpec, parent: Option<&str>, server: &str) -> Value {
    let mut initial_state = vec![json!({
        "type": "m.room.history_visibility",
        "state_key": "",
        "content": { "history_visibility": "world_readable" },
    })];
    if let Some(parent) = parent {
        initial_state.push(json!({
            "type": "m.space.parent",
            "state_key": parent,
            "content": { "via": [server], "canonical": true },
        }));
    }
    let events: serde_json::Map<String, Value> = GUARDED_EVENTS
        .iter()
        .map(|kind| ((*kind).to_owned(), json!(100)))
        .collect();
    let mut levels = json!({ "events": events });
    let mut body = json!({
        "preset": "public_chat",
        "visibility": "public",
        "room_alias_name": spec.alias_local(),
        "name": spec.name,
        "topic": spec.topic,
        "initial_state": initial_state,
    });
    if spec.space {
        body["creation_content"] = json!({ "type": "m.space" });
        // Only the bot adds rooms to the space or writes in it.
        levels["events_default"] = json!(100);
    }
    body["power_level_content_override"] = levels;
    body
}

/// One state event to send.
#[derive(Clone, Debug, PartialEq)]
pub struct Change {
    pub kind: &'static str,
    pub state_key: String,
    pub content: Value,
}

fn find<'a>(state: &'a [StateEvent], kind: &str, key: &str) -> Option<&'a StateEvent> {
    state.iter().find(|e| e.kind == kind && e.state_key == key)
}

fn content<'a>(state: &'a [StateEvent], kind: &str) -> Option<&'a Value> {
    find(state, kind, "").map(|e| &e.content)
}

/// Whether `user` may manage the room: a creator in room version 12 and
/// later (creators outrank every power level), else level 100.
pub fn is_admin(state: &[StateEvent], user: &str) -> bool {
    if let Some(create) = find(state, "m.room.create", "") {
        let version = create.content["room_version"].as_str().unwrap_or("1");
        let creators_rule = version.parse::<u32>().is_ok_and(|v| v >= 12);
        let is_creator = create.sender == user
            || create.content["additional_creators"]
                .as_array()
                .is_some_and(|c| c.iter().any(|c| c == user));
        if creators_rule && is_creator {
            return true;
        }
    }
    let Some(levels) = content(state, "m.room.power_levels") else {
        return false;
    };
    levels["users"][user]
        .as_i64()
        .or_else(|| levels["users_default"].as_i64())
        .unwrap_or(0)
        >= 100
}

/// What must be sent for `state` to match `spec`, as seen by `bot`, inside
/// the space `parent` when given.
pub fn changes(
    state: &[StateEvent],
    room_id: &str,
    bot: &str,
    spec: &RoomSpec,
    parent: Option<&str>,
    server: &str,
) -> Result<Vec<Change>, RoomError> {
    if !is_admin(state, bot) {
        return Err(RoomError::NotAdmin {
            room_id: room_id.to_owned(),
        });
    }
    if content(state, "m.room.encryption").is_some() {
        return Err(RoomError::Encrypted {
            room_id: room_id.to_owned(),
        });
    }
    let mut out = Vec::new();
    let mut want = |kind: &'static str, field: &str, value: &str| {
        if content(state, kind).and_then(|c| c[field].as_str()) != Some(value) {
            out.push(Change {
                kind,
                state_key: String::new(),
                content: json!({ field: value }),
            });
        }
    };
    want("m.room.join_rules", "join_rule", "public");
    want(
        "m.room.history_visibility",
        "history_visibility",
        "world_readable",
    );
    want("m.room.name", "name", &spec.name);
    want("m.room.topic", "topic", &spec.topic);

    let canonical = content(state, "m.room.canonical_alias");
    let current = canonical.and_then(|c| c["alias"].as_str());
    if current != Some(spec.alias.as_str()) {
        // The old alias still points here, so links to it keep working.
        let mut alt: Vec<String> = canonical
            .and_then(|c| c["alt_aliases"].as_array())
            .into_iter()
            .flatten()
            .filter_map(|a| a.as_str().map(str::to_owned))
            .chain(current.map(str::to_owned))
            .filter(|a| *a != spec.alias)
            .collect();
        alt.dedup();
        let mut content = json!({ "alias": spec.alias });
        if !alt.is_empty() {
            content["alt_aliases"] = json!(alt);
        }
        out.push(Change {
            kind: "m.room.canonical_alias",
            state_key: String::new(),
            content,
        });
    }
    if let Some(parent) = parent {
        let linked = find(state, "m.space.parent", parent)
            .is_some_and(|e| e.content["via"].as_array().is_some_and(|v| !v.is_empty()));
        if !linked {
            out.push(Change {
                kind: "m.space.parent",
                state_key: parent.to_owned(),
                content: json!({ "via": [server], "canonical": true }),
            });
        }
    }
    Ok(out)
}

/// The space's link to `child`, unless it already has one.
pub fn child_change(space_state: &[StateEvent], child: &str, server: &str) -> Option<Change> {
    let linked = find(space_state, "m.space.child", child)
        .is_some_and(|e| e.content["via"].as_array().is_some_and(|v| !v.is_empty()));
    (!linked).then(|| Change {
        kind: "m.space.child",
        state_key: child.to_owned(),
        content: json!({ "via": [server] }),
    })
}

/// Finds or creates the room for `spec` and brings it into shape. `known`
/// is its ID when the hub already has one (so a changed alias moves with
/// the room). Returns the room ID.
pub async fn ensure(
    client: &Client,
    bot: &str,
    server: &str,
    spec: &RoomSpec,
    known: Option<&str>,
    parent: Option<&str>,
) -> Result<String, RoomError> {
    let room_id = match known {
        Some(id) => client.join(id).await?,
        None => match client.resolve_alias(&spec.alias).await? {
            Some(id) => client.join(&id).await?,
            None => match client.create_room(&create_body(spec, parent, server)).await {
                Ok(id) => {
                    tracing::info!(alias = spec.alias, room_id = id, "created a room");
                    id
                }
                // Someone took the alias in between; adopt that room.
                Err(error) if error.errcode() == Some("M_ROOM_IN_USE") => {
                    let id = client
                        .resolve_alias(&spec.alias)
                        .await?
                        .ok_or(RoomError::Matrix(error))?;
                    client.join(&id).await?
                }
                Err(error) => return Err(error.into()),
            },
        },
    };
    match client.resolve_alias(&spec.alias).await? {
        Some(id) if id == room_id => {}
        Some(other) => {
            return Err(RoomError::AliasTaken {
                alias: spec.alias.clone(),
                room_id: other,
            });
        }
        None => client.set_alias(&spec.alias, &room_id).await?,
    }
    let state = client.state(&room_id).await?;
    for change in changes(&state, &room_id, bot, spec, parent, server)? {
        client
            .put_state(&room_id, change.kind, &change.state_key, &change.content)
            .await?;
    }
    if !client.is_published(&room_id).await? {
        client.publish(&room_id).await?;
    }
    if let Some(space) = parent {
        let space_state = client.state(space).await?;
        if let Some(change) = child_change(&space_state, &room_id, server) {
            client
                .put_state(space, change.kind, &change.state_key, &change.content)
                .await?;
        }
    }
    Ok(room_id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::matrix::fake::{BOT, FakeHomeserver, SERVER};

    fn event(kind: &str, key: &str, sender: &str, content: Value) -> StateEvent {
        StateEvent {
            kind: kind.into(),
            state_key: key.into(),
            sender: sender.into(),
            content,
        }
    }

    fn pot() -> RoomSpec {
        RoomSpec {
            alias: "#pot:slopkit.dev".into(),
            name: "Pot".into(),
            topic: "Stack orchestrator".into(),
            space: false,
        }
    }

    #[test]
    fn creators_of_v12_rooms_and_level_100_are_admins() {
        let v12 = [event(
            "m.room.create",
            "",
            BOT,
            json!({ "room_version": "12" }),
        )];
        assert!(is_admin(&v12, BOT));
        let v11 = [
            event("m.room.create", "", BOT, json!({ "room_version": "11" })),
            event(
                "m.room.power_levels",
                "",
                BOT,
                json!({ "users": { BOT: 50 } }),
            ),
        ];
        assert!(!is_admin(&v11, BOT), "a v11 creator at 50 cannot manage it");
        let v11_admin = [
            event("m.room.create", "", "@x:y", json!({ "room_version": "11" })),
            event(
                "m.room.power_levels",
                "",
                "@x:y",
                json!({ "users": { BOT: 100 } }),
            ),
        ];
        assert!(is_admin(&v11_admin, BOT));
        let other_creator = [event(
            "m.room.create",
            "",
            "@x:y",
            json!({ "room_version": "12", "additional_creators": [BOT] }),
        )];
        assert!(is_admin(&other_creator, BOT));
    }

    #[test]
    fn a_room_in_shape_needs_nothing() {
        let state = [
            event("m.room.create", "", BOT, json!({ "room_version": "12" })),
            event(
                "m.room.join_rules",
                "",
                BOT,
                json!({ "join_rule": "public" }),
            ),
            event(
                "m.room.history_visibility",
                "",
                BOT,
                json!({ "history_visibility": "world_readable" }),
            ),
            event("m.room.name", "", BOT, json!({ "name": "Pot" })),
            event(
                "m.room.topic",
                "",
                BOT,
                json!({ "topic": "Stack orchestrator" }),
            ),
            event(
                "m.room.canonical_alias",
                "",
                BOT,
                json!({ "alias": "#pot:slopkit.dev" }),
            ),
            event("m.space.parent", "!space", BOT, json!({ "via": [SERVER] })),
        ];
        assert_eq!(
            changes(&state, "!pot", BOT, &pot(), Some("!space"), SERVER).unwrap(),
            []
        );
    }

    #[test]
    fn renames_and_new_aliases_become_changes() {
        let state = [
            event("m.room.create", "", BOT, json!({ "room_version": "12" })),
            event(
                "m.room.join_rules",
                "",
                BOT,
                json!({ "join_rule": "public" }),
            ),
            event(
                "m.room.history_visibility",
                "",
                BOT,
                json!({ "history_visibility": "world_readable" }),
            ),
            event("m.room.name", "", BOT, json!({ "name": "Pott" })),
            event(
                "m.room.topic",
                "",
                BOT,
                json!({ "topic": "Stack orchestrator" }),
            ),
            event(
                "m.room.canonical_alias",
                "",
                BOT,
                json!({ "alias": "#pott:slopkit.dev" }),
            ),
        ];
        let out = changes(&state, "!pot", BOT, &pot(), None, SERVER).unwrap();
        assert_eq!(
            out,
            [
                Change {
                    kind: "m.room.name",
                    state_key: String::new(),
                    content: json!({ "name": "Pot" })
                },
                Change {
                    kind: "m.room.canonical_alias",
                    state_key: String::new(),
                    content: json!({ "alias": "#pot:slopkit.dev", "alt_aliases": ["#pott:slopkit.dev"] })
                },
            ]
        );
    }

    #[test]
    fn encrypted_rooms_and_rooms_the_bot_does_not_run_are_refused() {
        let encrypted = [
            event("m.room.create", "", BOT, json!({ "room_version": "12" })),
            event(
                "m.room.encryption",
                "",
                BOT,
                json!({ "algorithm": "m.megolm.v1.aes-sha2" }),
            ),
        ];
        assert!(matches!(
            changes(&encrypted, "!pot", BOT, &pot(), None, SERVER),
            Err(RoomError::Encrypted { .. })
        ));
        let foreign = [event(
            "m.room.create",
            "",
            "@x:y",
            json!({ "room_version": "12" }),
        )];
        assert!(matches!(
            changes(&foreign, "!pot", BOT, &pot(), None, SERVER),
            Err(RoomError::NotAdmin { .. })
        ));
    }

    #[test]
    fn the_create_body_makes_a_public_readable_room_with_guarded_events() {
        let body = create_body(&pot(), Some("!space"), SERVER);
        assert_eq!(body["preset"], "public_chat");
        assert_eq!(body["visibility"], "public");
        assert_eq!(body["room_alias_name"], "pot");
        assert_eq!(
            body["initial_state"][0]["content"]["history_visibility"],
            "world_readable"
        );
        assert_eq!(body["initial_state"][1]["state_key"], "!space");
        let levels = &body["power_level_content_override"];
        assert_eq!(levels["events"]["m.room.encryption"], 100);
        assert!(levels["users"].is_null(), "v12 creators must not be listed");
        assert!(body.get("creation_content").is_none());
        let space = create_body(
            &RoomSpec {
                space: true,
                ..pot()
            },
            None,
            SERVER,
        );
        assert_eq!(space["creation_content"]["type"], "m.space");
        assert_eq!(space["power_level_content_override"]["events_default"], 100);
    }

    #[tokio::test]
    async fn ensure_creates_once_then_changes_nothing() {
        let hs = FakeHomeserver::start().await;
        let client = hs.client();
        let space = RoomSpec {
            alias: "#slopkit:slopkit.dev".into(),
            name: "SlopKit".into(),
            topic: "t".into(),
            space: true,
        };
        let space_id = ensure(&client, BOT, SERVER, &space, None, None)
            .await
            .unwrap();
        let pot_id = ensure(&client, BOT, SERVER, &pot(), None, Some(&space_id))
            .await
            .unwrap();
        let (id, room) = hs.room("#pot:slopkit.dev").unwrap();
        assert_eq!(id, pot_id);
        assert_eq!(
            room.get("m.room.history_visibility", "").unwrap()["history_visibility"],
            "world_readable"
        );
        assert_eq!(
            room.get("m.room.join_rules", "").unwrap()["join_rule"],
            "public"
        );
        assert!(room.get("m.space.parent", &space_id).is_some());
        assert!(room.get("m.room.encryption", "").is_none());
        assert!(hs.is_published(&pot_id));
        let (_, space_room) = hs.room("#slopkit:slopkit.dev").unwrap();
        assert!(space_room.get("m.space.child", &pot_id).is_some());

        let before = hs.writes().len();
        let again = ensure(&client, BOT, SERVER, &pot(), Some(&pot_id), Some(&space_id))
            .await
            .unwrap();
        assert_eq!(again, pot_id);
        let after: Vec<String> = hs.writes()[before..]
            .iter()
            .filter(|w| !w.starts_with("POST join"))
            .cloned()
            .collect();
        assert_eq!(after, Vec::<String>::new(), "a second run only joins");
    }

    #[tokio::test]
    async fn a_moved_alias_follows_the_known_room() {
        let hs = FakeHomeserver::start().await;
        let client = hs.client();
        let id = ensure(&client, BOT, SERVER, &pot(), None, None)
            .await
            .unwrap();
        let renamed = RoomSpec {
            alias: "#pot-stacks:slopkit.dev".into(),
            name: "Pot Stacks".into(),
            ..pot()
        };
        let same = ensure(&client, BOT, SERVER, &renamed, Some(&id), None)
            .await
            .unwrap();
        assert_eq!(same, id);
        let (by_new, room) = hs.room("#pot-stacks:slopkit.dev").unwrap();
        assert_eq!(by_new, id);
        assert_eq!(
            hs.room("#pot:slopkit.dev").unwrap().0,
            id,
            "old links keep working"
        );
        assert_eq!(room.get("m.room.name", "").unwrap()["name"], "Pot Stacks");
        assert_eq!(
            room.get("m.room.canonical_alias", "").unwrap()["alt_aliases"],
            json!(["#pot:slopkit.dev"])
        );
    }

    #[tokio::test]
    async fn someone_elses_room_on_the_alias_is_reported() {
        let hs = FakeHomeserver::start().await;
        hs.add_foreign_room("#pot:slopkit.dev", &[]);
        let error = ensure(&hs.client(), BOT, SERVER, &pot(), None, None)
            .await
            .unwrap_err();
        assert!(matches!(error, RoomError::NotAdmin { .. }), "{error:?}");

        let id = ensure(
            &hs.client(),
            BOT,
            SERVER,
            &RoomSpec {
                alias: "#rig:slopkit.dev".into(),
                ..pot()
            },
            None,
            None,
        )
        .await
        .unwrap();
        let taken = ensure(&hs.client(), BOT, SERVER, &pot(), Some(&id), None)
            .await
            .unwrap_err();
        assert!(matches!(taken, RoomError::AliasTaken { .. }), "{taken:?}");
    }
}
