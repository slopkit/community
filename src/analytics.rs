//! Product analytics: what Members do in the hub, sent to the SlopKit
//! collector (`ANALYTICS_HOST`, instance `slopkit`) through
//! `slopkit-analytics`.
//!
//! - **Events:** [`Event`] lists every one with its properties. A handler
//!   calls [`track`] once the write has succeeded. The `userId` is always
//!   the Member's id, never a name or an address, and no property carries
//!   what a Member wrote: only ids, Project slugs, Statuses, counts and
//!   sizes.
//! - **Never in the way:** [`track`] only queues; [`Collector`] posts the
//!   queue every few seconds from a background task and logs a failure.
//!   Without `ANALYTICS_WRITE_KEY` the sink is [`Analytics::off`], so local
//!   runs and tests send nothing.
//! - **Catalog:** each event's schema is `catalog/events/<Event Name>.struct`
//!   in slopkit/rig-analytics; change both together.
//! - **Tests:** `testing::router_recording` gives a [`Recorder`] to look
//!   into.

use std::{
    sync::{Arc, Mutex},
    time::Duration,
};

use serde::Serialize;
use serde_json::Value;
use topcoat::context::{Cx, context};
use uuid::Uuid;

/// How often [`Collector`] posts what was queued.
pub const FLUSH_EVERY: Duration = Duration::from_secs(5);

/// One thing a Member did. The variant names the event (`name`); its struct
/// holds the properties, serialised in camelCase.
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    SuggestionCreated(SuggestionCreated),
    SuggestionEdited(SuggestionEdited),
    SuggestionStatusChanged(SuggestionStatusChanged),
    SuggestionVoted(SuggestionVote),
    VoteRevoked(SuggestionVote),
    CommentPosted(CommentPosted),
    CommentVoted(CommentVoted),
    UploadAdded(UploadAdded),
    MemberFirstSeen(MemberFirstSeen),
}

impl Event {
    /// The event name as the collector and the catalog know it.
    pub const fn name(&self) -> &'static str {
        match self {
            Self::SuggestionCreated(_) => "Suggestion Created",
            Self::SuggestionEdited(_) => "Suggestion Edited",
            Self::SuggestionStatusChanged(_) => "Suggestion Status Changed",
            Self::SuggestionVoted(_) => "Suggestion Voted",
            Self::VoteRevoked(_) => "Vote Revoked",
            Self::CommentPosted(_) => "Comment Posted",
            Self::CommentVoted(_) => "Comment Voted",
            Self::UploadAdded(_) => "Upload Added",
            Self::MemberFirstSeen(_) => "Member First Seen",
        }
    }

    /// The Segment `properties`.
    pub fn properties(&self) -> Value {
        let value = match self {
            Self::SuggestionCreated(p) => serde_json::to_value(p),
            Self::SuggestionEdited(p) => serde_json::to_value(p),
            Self::SuggestionStatusChanged(p) => serde_json::to_value(p),
            Self::SuggestionVoted(p) | Self::VoteRevoked(p) => serde_json::to_value(p),
            Self::CommentPosted(p) => serde_json::to_value(p),
            Self::CommentVoted(p) => serde_json::to_value(p),
            Self::UploadAdded(p) => serde_json::to_value(p),
            Self::MemberFirstSeen(p) => serde_json::to_value(p),
        };
        value.unwrap_or(Value::Null)
    }
}

/// A Suggestion was written (`app::suggestions::new`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SuggestionCreated {
    pub suggestion_id: i64,
    /// Project slugs, "other" included.
    pub projects: Vec<String>,
    pub title_chars: usize,
    pub body_chars: usize,
    /// Uploads the description shows.
    pub images: usize,
    /// Which of the author's Suggestions this is (1 for the first),
    /// deleted ones counted, as the cap counts them.
    pub nth: i64,
}

/// A Suggestion's edit changed something (`app::suggestions::id::edit`).
#[allow(clippy::struct_excessive_bools, reason = "a flat property bag")]
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SuggestionEdited {
    pub suggestion_id: i64,
    /// The Project slugs after the edit.
    pub projects: Vec<String>,
    pub status: &'static str,
    pub title_changed: bool,
    pub body_changed: bool,
    pub projects_changed: bool,
    pub body_chars: usize,
    pub images: usize,
    /// False when an Admin edited someone else's Suggestion.
    pub by_author: bool,
}

/// An Admin set a Status (`app::suggestions::id`, the Status form).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SuggestionStatusChanged {
    pub suggestion_id: i64,
    pub projects: Vec<String>,
    pub from: &'static str,
    pub to: &'static str,
    /// Its merged Vote count when the Status changed.
    pub votes: i64,
    /// Days since it was written.
    pub age_days: i64,
    /// The original, when marked a Duplicate.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub original_id: Option<i64>,
    /// The version, when Shipped.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shipped_version: Option<String>,
}

/// A Vote given (`Suggestion Voted`) or revoked (`Vote Revoked`), from
/// `app::suggestions::id::cast_vote`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SuggestionVote {
    pub suggestion_id: i64,
    pub projects: Vec<String>,
    /// `open` or `roadmap`: voting is closed otherwise.
    pub status: &'static str,
    /// The merged count the button shows afterwards.
    pub count_after: i64,
    /// Votes removed: 2 or more when one given to a Duplicate went too.
    /// Always 1 for a Vote given.
    pub removed: u64,
    /// `js` when the button posted with `fetch`, `form` without JS.
    pub via: &'static str,
}

/// A Comment was written (`app::suggestions::id::post_comment`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CommentPosted {
    pub comment_id: i64,
    pub suggestion_id: i64,
    pub projects: Vec<String>,
    /// The Suggestion's Status.
    pub status: &'static str,
    /// An answer to another Comment.
    pub reply: bool,
    pub body_chars: usize,
    pub images: usize,
    /// The commenter wrote the Suggestion.
    pub by_author: bool,
}

/// A Comment Vote was given, changed or revoked (`app::comments::id::score`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CommentVoted {
    pub comment_id: i64,
    pub suggestion_id: i64,
    /// `up`, `down`, or `none` for a revoke.
    pub value: &'static str,
    /// What it was before: `up`, `down` or `none`.
    pub previous: &'static str,
    pub score_after: i64,
    pub via: &'static str,
}

/// An image was stored (`app::uploads`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UploadAdded {
    /// `image/png`, `image/jpeg`, `image/webp` or `image/gif`.
    pub content_type: String,
    /// Stored size, after re-encoding.
    pub bytes: i64,
    /// Size as sent.
    pub input_bytes: i64,
    pub width: i32,
    pub height: i32,
    pub animated: bool,
    /// `editor` (the editor's upload, with JS) or `form` (a file field
    /// posted with the form, without JS).
    pub via: &'static str,
}

/// A Member row was created (`member`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MemberFirstSeen {
    /// `sign_in` (their first signed-in request) or `webhook` (Clerk's
    /// `user.created`, when it arrived first).
    pub via: &'static str,
}

/// Where events go.
pub trait Sink: Send + Sync {
    /// Queues `event` as done by `member`. Must return at once.
    fn track(&self, member: Uuid, event: &Event);
}

/// The hub's sink, shared through the router context.
#[derive(Clone)]
pub struct Analytics(Arc<dyn Sink>);

impl Analytics {
    pub fn new(sink: Arc<dyn Sink>) -> Self {
        Self(sink)
    }

    /// Sends nothing: no write key, local runs and tests.
    pub fn off() -> Self {
        Self(Arc::new(Off))
    }

    pub fn track(&self, member: Uuid, event: &Event) {
        self.0.track(member, event);
    }
}

/// Queues `event` for `member` on the request's sink.
pub fn track(cx: &Cx, member: Uuid, event: &Event) {
    context::<Analytics>(cx).track(member, event);
}

/// `"js"` when the request asked for JSON (the scripts' `fetch`), else
/// `"form"`.
pub fn via(cx: &Cx) -> &'static str {
    let json = topcoat::router::request::headers(cx)
        .get("accept")
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.contains("application/json"));
    if json { "js" } else { "form" }
}

struct Off;

impl Sink for Off {
    fn track(&self, _: Uuid, _: &Event) {}
}

/// Posts to the collector. `track` only queues (a lock and a push);
/// [`Collector::start`] spawns the task that flushes every [`FLUSH_EVERY`].
pub struct Collector {
    client: slopkit_analytics::Analytics,
}

impl Collector {
    /// Starts sending to `host` with `write_key`; call inside the runtime.
    pub fn start(host: &str, write_key: &str) -> Arc<Self> {
        let client = slopkit_analytics::create_analytics(slopkit_analytics::AnalyticsOptions {
            host: host.to_owned(),
            write_key: Some(write_key.to_owned()),
            ..Default::default()
        });
        let collector = Arc::new(Self { client });
        let flusher = collector.client.clone();
        tokio::spawn(async move {
            let mut every = tokio::time::interval(FLUSH_EVERY);
            every.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
            let mut failing = false;
            loop {
                every.tick().await;
                match flusher.flush().await {
                    Ok(()) => {
                        if failing {
                            failing = false;
                            tracing::info!("analytics: the collector answers again");
                        }
                    }
                    // Logged once per outage; the client keeps the events
                    // (up to its limit) and retries on the next tick.
                    Err(error) => {
                        if !failing {
                            failing = true;
                            tracing::warn!(%error, queued = flusher.queued(), "analytics: could not send events");
                        }
                    }
                }
            }
        });
        collector
    }
}

impl Sink for Collector {
    fn track(&self, member: Uuid, event: &Event) {
        self.client.events_track(slopkit_analytics::EventCall {
            user_id: Some(member.to_string()),
            event: Some(event.name().to_owned()),
            properties: Some(event.properties()),
            context: Some(serde_json::json!({ "app": { "name": "community" } })),
            ..Default::default()
        });
    }
}

/// Keeps every event, for tests.
#[derive(Default)]
pub struct Recorder(Mutex<Vec<(Uuid, Event)>>);

impl Recorder {
    /// Everything tracked so far, oldest first.
    pub fn events(&self) -> Vec<(Uuid, Event)> {
        self.0.lock().expect("recorder").clone()
    }

    /// The names tracked so far, oldest first.
    pub fn names(&self) -> Vec<&'static str> {
        self.0
            .lock()
            .expect("recorder")
            .iter()
            .map(|(_, e)| e.name())
            .collect()
    }

    /// Forgets what was tracked.
    pub fn clear(&self) {
        self.0.lock().expect("recorder").clear();
    }
}

impl Sink for Recorder {
    fn track(&self, member: Uuid, event: &Event) {
        self.0
            .lock()
            .expect("recorder")
            .push((member, event.clone()));
    }
}

/// Suggestion `id`'s Project slugs in display order. A failure is logged
/// and gives none: analytics never fail a request.
pub async fn project_slugs(pool: &sqlx::PgPool, id: i64) -> Vec<String> {
    sqlx::query_scalar(
        "SELECT p.slug FROM suggestion_projects sp JOIN projects p ON p.id = sp.project_id
         WHERE sp.suggestion_id = $1
         ORDER BY p.key IS NOT DISTINCT FROM 'other', p.position, p.name",
    )
    .bind(id)
    .fetch_all(pool)
    .await
    .unwrap_or_else(|error| {
        tracing::warn!(%error, suggestion = id, "analytics: could not read Project slugs");
        Vec::new()
    })
}

/// Characters, as a Member would count them.
pub fn chars(text: &str) -> usize {
    text.chars().count()
}

/// Distinct Uploads `body` shows.
pub fn images(body: &str) -> usize {
    let mut ids = crate::upload::referenced(body);
    ids.sort_unstable();
    ids.dedup();
    ids.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn properties_are_camel_case_and_skip_what_is_unset() {
        let event = Event::SuggestionStatusChanged(SuggestionStatusChanged {
            suggestion_id: 12,
            projects: vec!["pot".into()],
            from: "open",
            to: "roadmap",
            votes: 3,
            age_days: 2,
            original_id: None,
            shipped_version: None,
        });
        assert_eq!(event.name(), "Suggestion Status Changed");
        assert_eq!(
            event.properties(),
            serde_json::json!({
                "suggestionId": 12, "projects": ["pot"], "from": "open",
                "to": "roadmap", "votes": 3, "ageDays": 2
            })
        );
    }

    #[tokio::test]
    async fn a_collector_that_is_down_never_blocks_track() {
        // Nothing listens on port 1.
        let collector = Collector::start("http://127.0.0.1:1", "wk");
        let started = std::time::Instant::now();
        for _ in 0..1000 {
            collector.track(
                Uuid::nil(),
                &Event::MemberFirstSeen(MemberFirstSeen { via: "sign_in" }),
            );
        }
        assert!(started.elapsed() < Duration::from_secs(1));
    }
}

#[cfg(test)]
mod emitted;
