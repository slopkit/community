//! Chat (GLOSSARY) as the hub shows it: the rooms of the `#slopkit` space,
//! read-only (M3).
//!
//! - [`event`]: room events parsed defensively; every field is untrusted.
//! - [`html`]: message bodies cleaned to the Matrix HTML subset.
//! - [`timeline`]: events turned into messages with replies, threads,
//!   edits, reactions and redactions applied.
//! - [`sync`]: the background loop that keeps [`Timelines`] current through
//!   `/sync`, as the bot.
//! - [`media`]: the authenticated media proxy behind `/chat/media/…`.
//!
//! Pages read [`Timelines`] only; nothing on the request path talks to the
//! homeserver except the media proxy on a cache miss.

pub mod event;
pub mod html;
pub mod media;
pub mod sync;
pub mod timeline;

use std::{
    collections::HashMap,
    sync::{Arc, RwLock},
};

use topcoat::context::{Cx, context};

use crate::matrix::Client;
use media::{MediaCache, Mxc};
use timeline::{Message, Timeline};

/// A listed room as the page shows it.
#[derive(Clone, Debug, Default)]
pub struct Room {
    pub id: String,
    /// `#pot:slopkit.dev`.
    pub alias: Option<String>,
    pub name: String,
    pub topic: String,
    pub timeline: Timeline,
    /// Whether the room's whole history is loaded. When not, the oldest
    /// messages are only in the web chat.
    pub complete: bool,
}

/// Whether the timelines can be shown yet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Readiness {
    /// Matrix is not configured.
    Off,
    /// The first load has not finished.
    Loading,
    Ready,
}

/// The cached timelines of the listed rooms, shared by every request.
pub struct Timelines {
    rooms: RwLock<HashMap<String, Arc<Room>>>,
    readiness: RwLock<Readiness>,
    pub media: MediaCache,
}

impl Timelines {
    /// The store for `client`, or one that stays [`Readiness::Off`].
    pub fn new(client: Option<Client>) -> Self {
        Self {
            rooms: RwLock::new(HashMap::new()),
            readiness: RwLock::new(if client.is_some() {
                Readiness::Loading
            } else {
                Readiness::Off
            }),
            media: MediaCache::new(client),
        }
    }

    pub fn readiness(&self) -> Readiness {
        *self.readiness.read().expect("not poisoned")
    }

    pub(crate) fn set_ready(&self) {
        *self.readiness.write().expect("not poisoned") = Readiness::Ready;
    }

    /// The listed room with this ID.
    pub fn room(&self, id: &str) -> Option<Arc<Room>> {
        self.rooms.read().expect("not poisoned").get(id).cloned()
    }

    /// Replaces a room's snapshot.
    pub(crate) fn put(&self, room: Room) {
        self.rooms
            .write()
            .expect("not poisoned")
            .insert(room.id.clone(), Arc::new(room));
    }

    /// Forgets every room not in `keep`.
    pub(crate) fn retain(&self, keep: &dyn Fn(&str) -> bool) {
        self.rooms
            .write()
            .expect("not poisoned")
            .retain(|id, _| keep(id));
    }

    /// Whether a listed room shows `mxc`, so the proxy may serve it.
    pub fn shows(&self, mxc: &Mxc) -> bool {
        self.rooms
            .read()
            .expect("not poisoned")
            .values()
            .any(|r| r.timeline.media.contains(mxc))
    }

    /// The newest `n` messages across `rooms` (removed ones skipped), newest
    /// first, each with its room.
    pub fn latest(&self, rooms: &[&str], n: usize) -> Vec<(Arc<Room>, Message)> {
        let mut all: Vec<(Arc<Room>, Message)> = rooms
            .iter()
            .filter_map(|id| self.room(id))
            .flat_map(|room| {
                room.timeline
                    .messages
                    .iter()
                    .rev()
                    .filter(|m| m.body != timeline::Body::Removed)
                    .take(n)
                    .map(|m| (room.clone(), m.clone()))
                    .collect::<Vec<_>>()
            })
            .collect();
        all.sort_by_key(|(_, m)| std::cmp::Reverse(m.at));
        all.truncate(n);
        all
    }
}

/// The timelines in the request context.
pub fn timelines(cx: &Cx) -> &Arc<Timelines> {
    context::<Arc<Timelines>>(cx)
}
