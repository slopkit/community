//! Chat (GLOSSARY): the hub's rooms on the SlopKit homeserver (ADR 0003).
//!
//! - [`client`]: a small Client-Server API client that speaks as the bot.
//! - [`rooms`]: what a hub room looks like and how to get one into shape.
//! - [`Chat`]: the space, `#community` and the Project rooms, kept in step
//!   with the `projects` table.
//!
//! On start the hub syncs every room in the background ([`Chat::sync_all`]).
//! Saving a Project syncs its room right away; a failure is stored on the
//! Project (`matrix_error`) and never blocks the save. "Other" has no room
//! of its own: its conversation is `#community`.

pub mod client;
#[cfg(test)]
pub mod fake;
pub mod rooms;

use std::{sync::Arc, time::Duration};

use sqlx::PgPool;
use tokio::sync::OnceCell;
use topcoat::context::{Cx, context};
use url::Url;

pub use client::{Client, MatrixError, Retry};
pub use rooms::{RoomError, RoomSpec};

use crate::project::{self, Project};

/// The space every hub room is in.
pub const SPACE_LOCALPART: &str = "slopkit";
/// The room for everything that is not about one Project.
pub const COMMUNITY_LOCALPART: &str = "community";
/// The web chat (Cinny).
pub const WEB_CHAT: &str = "https://chat.slopkit.dev";

/// A link to a room in the web chat. Cinny opens `/home/<alias>/` and offers
/// to join a room the reader is not in yet.
pub fn web_chat_url(alias: &str) -> String {
    format!("{WEB_CHAT}/home/{}/", encode(alias))
}

/// A `matrix.to` link, which opens the room in any Matrix app.
pub fn matrix_to_url(alias: &str) -> String {
    format!("https://matrix.to/#/{}", encode(alias))
}

fn encode(alias: &str) -> String {
    url::form_urlencoded::byte_serialize(alias.as_bytes()).collect()
}

/// Who the bot is and where its rooms live, learned from `whoami`.
#[derive(Clone, Debug)]
struct Identity {
    /// `@hub:slopkit.dev`.
    bot: String,
    /// `slopkit.dev`.
    server: String,
}

/// The space and `#community`, once ensured.
#[derive(Clone, Debug)]
struct Hub {
    space: String,
    community: String,
}

/// The hub's rooms on one homeserver.
pub struct Chat {
    client: Client,
    /// The hub's public origin, for links in room topics.
    public_url: Url,
    identity: OnceCell<Identity>,
    hub: OnceCell<Hub>,
}

/// The chat handle in the request context; `None` when Matrix is not
/// configured (local development, most tests).
#[derive(Clone)]
pub struct Rooms(pub Option<Arc<Chat>>);

/// The request's chat handle.
pub fn chat(cx: &Cx) -> Option<&Arc<Chat>> {
    context::<Rooms>(cx).0.as_ref()
}

/// How long an Admin waits for a room before the save goes on without it.
const REQUEST_BUDGET: Duration = Duration::from_secs(20);

impl Chat {
    pub fn new(client: Client, public_url: Url) -> Self {
        Self {
            client,
            public_url,
            identity: OnceCell::new(),
            hub: OnceCell::new(),
        }
    }

    async fn identity(&self) -> Result<&Identity, MatrixError> {
        self.identity
            .get_or_try_init(|| async {
                let bot = self.client.whoami().await?;
                let server = bot
                    .split_once(':')
                    .map(|(_, server)| server.to_owned())
                    .ok_or_else(|| MatrixError::Malformed(format!("user ID {bot}")))?;
                Ok(Identity { bot, server })
            })
            .await
    }

    /// `#local:slopkit.dev`.
    pub async fn alias(&self, local: &str) -> Result<String, MatrixError> {
        Ok(format!("#{local}:{}", self.identity().await?.server))
    }

    fn topic(&self, about: &str, path: &str) -> String {
        let link = self
            .public_url
            .join(path)
            .map_or_else(|_| path.to_owned(), String::from);
        if about.is_empty() {
            link
        } else {
            format!("{}. {link}", about.trim_end_matches('.'))
        }
    }

    async fn ensure_hub(&self, client: &Client) -> Result<&Hub, RoomError> {
        self.hub
            .get_or_try_init(|| async {
                let Identity { bot, server } = self.identity().await?;
                let space = rooms::ensure(
                    client,
                    bot,
                    server,
                    &RoomSpec {
                        alias: self.alias(SPACE_LOCALPART).await?,
                        name: "SlopKit".into(),
                        topic: self.topic("The SlopKit tools and their community", "/"),
                        space: true,
                    },
                    None,
                    None,
                )
                .await?;
                let community = rooms::ensure(
                    client,
                    bot,
                    server,
                    &RoomSpec {
                        alias: self.alias(COMMUNITY_LOCALPART).await?,
                        name: "SlopKit Community".into(),
                        topic: self.topic("Everything SlopKit that is not about one tool", "/"),
                        space: false,
                    },
                    None,
                    Some(&space),
                )
                .await?;
                Ok(Hub { space, community })
            })
            .await
    }

    /// The alias and ID of `project`'s room, created or fixed as needed.
    async fn ensure_project(
        &self,
        client: &Client,
        project: &Project,
    ) -> Result<(String, String), RoomError> {
        let hub = self.ensure_hub(client).await?;
        if project.is_other() {
            return Ok((
                self.alias(COMMUNITY_LOCALPART).await?,
                hub.community.clone(),
            ));
        }
        let Identity { bot, server } = self.identity().await?;
        let spec = RoomSpec {
            alias: self.alias(&project.slug).await?,
            name: project.name.clone(),
            topic: self.topic(&project.subtitle, &format!("/projects/{}", project.slug)),
            space: false,
        };
        let id = rooms::ensure(
            client,
            bot,
            server,
            &spec,
            project.matrix_room_id.as_deref(),
            Some(&hub.space),
        )
        .await?;
        Ok((spec.alias, id))
    }

    /// Brings `project`'s room in step and stores the outcome on the Project:
    /// its alias and room ID, or why it failed (also returned).
    pub async fn sync_project(
        &self,
        pool: &PgPool,
        project: &Project,
        retry: Retry,
    ) -> sqlx::Result<Result<(), String>> {
        let client = self.client.clone().with_retry(retry);
        let outcome = self.ensure_project(&client, project).await;
        self.record(pool, project, outcome).await
    }

    /// [`sync_project`](Self::sync_project) for a request an Admin waits on:
    /// few retries, and a failure after twenty seconds.
    pub async fn sync_project_now(
        &self,
        pool: &PgPool,
        project: &Project,
    ) -> sqlx::Result<Result<(), String>> {
        let client = self.client.clone().with_retry(Retry::QUICK);
        let outcome = tokio::time::timeout(REQUEST_BUDGET, self.ensure_project(&client, project))
            .await
            .unwrap_or_else(|_| {
                Err(RoomError::Matrix(MatrixError::Unreachable(
                    "no answer in time".into(),
                )))
            });
        self.record(pool, project, outcome).await
    }

    async fn record(
        &self,
        pool: &PgPool,
        project: &Project,
        outcome: Result<(String, String), RoomError>,
    ) -> sqlx::Result<Result<(), String>> {
        match outcome {
            Ok((alias, room_id)) => {
                project::record_room(pool, project.id, &alias, &room_id).await?;
                Ok(Ok(()))
            }
            Err(error) => {
                let message = error.to_string();
                tracing::warn!(project = project.slug, %message, "could not sync the room");
                project::record_room_error(pool, project.id, &message).await?;
                Ok(Err(message))
            }
        }
    }

    /// Syncs the space, `#community` and every Project's room. Fails only
    /// when the space or `#community` cannot be ensured; a Project whose
    /// room fails keeps the error for the admin screen.
    pub async fn sync_all(&self, pool: &PgPool) -> anyhow::Result<()> {
        self.ensure_hub(&self.client).await?;
        let mut failed = 0;
        let all = project::list(pool).await?;
        for p in &all {
            if self.sync_project(pool, p, Retry::PATIENT).await?.is_err() {
                failed += 1;
            }
        }
        tracing::info!(projects = all.len(), failed, "synced the chat rooms");
        Ok(())
    }

    /// Runs [`sync_all`](Self::sync_all) until the space and `#community`
    /// exist, waiting longer after each failure (at most ten minutes).
    pub async fn sync_in_background(self: Arc<Self>, pool: PgPool) {
        let mut wait = Duration::from_secs(10);
        loop {
            match self.sync_all(&pool).await {
                Ok(()) => return,
                Err(error) => {
                    tracing::error!(error = %format!("{error:#}"), ?wait, "chat sync failed; retrying");
                    tokio::time::sleep(wait).await;
                    wait = (wait * 2).min(Duration::from_secs(600));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::matrix::fake::{BOT, FakeHomeserver};

    fn new_chat(hs: &FakeHomeserver) -> Chat {
        Chat::new(
            hs.client(),
            Url::parse("https://community.slopkit.dev").unwrap(),
        )
    }

    #[test]
    fn links_open_the_web_chat_and_matrix_to() {
        assert_eq!(
            web_chat_url("#pot:slopkit.dev"),
            "https://chat.slopkit.dev/home/%23pot%3Aslopkit.dev/"
        );
        assert_eq!(
            matrix_to_url("#pot:slopkit.dev"),
            "https://matrix.to/#/%23pot%3Aslopkit.dev"
        );
    }

    #[sqlx::test]
    async fn the_first_sync_makes_every_room_and_the_second_changes_nothing(pool: PgPool) {
        let hs = FakeHomeserver::start().await;
        let chat = new_chat(&hs);
        chat.sync_all(&pool).await.unwrap();

        let (_, space) = hs.room("#slopkit:slopkit.dev").expect("no space");
        assert_eq!(space.get("m.room.create", "").unwrap()["type"], "m.space");
        let (community_id, community) = hs.room("#community:slopkit.dev").expect("no #community");
        assert!(space.get("m.space.child", &community_id).is_some());
        assert_eq!(
            community.get("m.room.name", "").unwrap()["name"],
            "SlopKit Community"
        );

        let all = project::list(&pool).await.unwrap();
        for p in &all {
            assert_eq!(p.matrix_error, None, "{}", p.slug);
            let id = p.matrix_room_id.clone().expect("no room ID");
            if p.is_other() {
                assert_eq!(p.matrix_room.as_deref(), Some("#community:slopkit.dev"));
                assert_eq!(id, community_id);
                continue;
            }
            let alias = format!("#{}:slopkit.dev", p.slug);
            assert_eq!(p.matrix_room.as_deref(), Some(alias.as_str()));
            let (room_id, room) = hs.room(&alias).unwrap();
            assert_eq!(room_id, id);
            assert_eq!(
                room.get("m.room.name", "").unwrap()["name"],
                p.name.as_str()
            );
            assert!(
                hs.room("#slopkit:slopkit.dev")
                    .unwrap()
                    .1
                    .get("m.space.child", &room_id)
                    .is_some()
            );
            assert_eq!(room.state[&("m.room.create".into(), String::new())].0, BOT);
        }
        let pot = project::find_by_slug(&pool, "pot").await.unwrap().unwrap();
        let (_, room) = hs.room("#pot:slopkit.dev").unwrap();
        assert_eq!(
            room.get("m.room.topic", "").unwrap()["topic"],
            "One task, every repo. https://community.slopkit.dev/projects/pot"
        );
        assert!(pot.matrix_room_id.is_some());
        assert!(
            hs.room("#other:slopkit.dev").is_none(),
            "Other has no room of its own"
        );

        let before = hs.writes().len();
        // A restart: a new Chat that knows nothing yet.
        new_chat(&hs).sync_all(&pool).await.unwrap();
        let writes: Vec<String> = hs.writes()[before..]
            .iter()
            .filter(|w| !w.starts_with("POST join"))
            .cloned()
            .collect();
        assert_eq!(writes, Vec::<String>::new());
    }

    #[sqlx::test]
    async fn a_failure_is_recorded_and_the_next_sync_repairs_it(pool: PgPool) {
        let hs = FakeHomeserver::start().await;
        let chat = new_chat(&hs);
        chat.sync_all(&pool).await.unwrap();
        let rig = project::find_by_slug(&pool, "rig").await.unwrap().unwrap();
        hs.set_down(true);
        let renamed = project::update(
            &pool,
            rig.id,
            &project::ProjectForm {
                name: "Rig Two".into(),
                ..project::ProjectForm::from_project(&rig)
            },
        )
        .await
        .unwrap();
        let outcome = chat.sync_project_now(&pool, &renamed).await.unwrap();
        assert!(outcome.is_err());
        let stored = project::find(&pool, rig.id).await.unwrap().unwrap();
        assert!(
            stored.matrix_error.as_deref().unwrap().contains("502"),
            "{stored:?}"
        );
        assert_eq!(
            stored.matrix_room_id, rig.matrix_room_id,
            "the room is kept"
        );

        hs.set_down(false);
        chat.sync_project_now(&pool, &stored)
            .await
            .unwrap()
            .unwrap();
        let stored = project::find(&pool, rig.id).await.unwrap().unwrap();
        assert_eq!(stored.matrix_error, None);
        let (_, room) = hs.room("#rig:slopkit.dev").unwrap();
        assert_eq!(room.get("m.room.name", "").unwrap()["name"], "Rig Two");
    }

    #[sqlx::test]
    async fn without_a_space_the_whole_sync_fails(pool: PgPool) {
        let hs = FakeHomeserver::start().await;
        hs.set_down(true);
        assert!(new_chat(&hs).sync_all(&pool).await.is_err());
    }

    /// Against a real homeserver, with this database's Projects:
    /// `MATRIX_HOMESERVER=… MATRIX_ACCESS_TOKEN=… cargo test live_sync -- --ignored`.
    /// It creates or fixes the real rooms, as the hub does on start.
    #[ignore = "needs MATRIX_HOMESERVER and MATRIX_ACCESS_TOKEN"]
    #[sqlx::test]
    async fn live_sync(pool: PgPool) {
        let homeserver = Url::parse(&std::env::var("MATRIX_HOMESERVER").unwrap()).unwrap();
        let token = std::env::var("MATRIX_ACCESS_TOKEN").unwrap();
        let start = || {
            Chat::new(
                Client::new(&homeserver, token.clone()),
                Url::parse("https://community.slopkit.dev").unwrap(),
            )
        };
        start().sync_all(&pool).await.unwrap();
        start().sync_all(&pool).await.unwrap();
        for p in project::list(&pool).await.unwrap() {
            assert_eq!(p.matrix_error, None, "{}", p.slug);
            println!("{} {:?} {:?}", p.slug, p.matrix_room, p.matrix_room_id);
        }
    }
}
