//! Comments (GLOSSARY "Comment"): the threaded discussion under a
//! Suggestion, with edits kept as Revisions, soft deletion, Comment Votes
//! and the hourly limit.
//!
//! Who may do what is decided by the Operations in `app::comments`; this
//! module only stores and checks data. [`create`] takes the decision as a
//! closure, like `suggestion::create`, so the count behind the hourly limit
//! and the insert happen under one lock.
//!
//! Order: oldest first, at every level. Score does not reorder a thread, so
//! a reply stays under what it answers in the order the conversation
//! happened, and voting (a full page load without JavaScript) never moves
//! the Comment the Member just voted on.

use std::collections::HashMap;

use chrono::{DateTime, Duration, Utc};
use sqlx::{FromRow, PgPool};
use uuid::Uuid;

use crate::{access::rule::COMMENTS_PER_HOUR, member::DELETED_MEMBER, upload};

/// The longest Comment, in characters.
pub const BODY_MAX: usize = 10_000;

/// A Comment with what the thread shows.
#[derive(Clone, Debug, PartialEq, Eq, FromRow)]
pub struct Comment {
    pub id: i64,
    pub suggestion_id: i64,
    /// The Comment it answers; `None` for a Comment on the Suggestion.
    pub parent_id: Option<i64>,
    pub author_id: Uuid,
    /// `None` once the author is deleted.
    pub author_name: Option<String>,
    pub author_image: Option<String>,
    /// The author holds the Admin Role (shown as a role tag).
    pub author_admin: bool,
    /// Markdown source; show it through [`crate::markdown::render`].
    pub body: String,
    /// Up votes minus down votes.
    pub score: i64,
    /// The viewer's Comment Vote: `1` up, `-1` down.
    pub my_vote: Option<i16>,
    pub created_at: DateTime<Utc>,
    pub edited_at: Option<DateTime<Utc>>,
    pub deleted_at: Option<DateTime<Utc>>,
}

impl Comment {
    pub fn author(&self) -> &str {
        self.author_name.as_deref().unwrap_or(DELETED_MEMBER)
    }

    pub fn is_deleted(&self) -> bool {
        self.deleted_at.is_some()
    }
}

/// How deep replies nest in the page. Deeper replies are shown at this
/// depth, after what they answer, with a line naming the Comment they
/// answer. `vk-comment-thread` stops indenting here too (`max-indent`).
pub const MAX_NESTING: usize = 3;

/// One Comment in a thread, in page order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub comment: Comment,
    /// How many `vk-comment`s it is nested in on the page, at most
    /// [`MAX_NESTING`].
    pub depth: usize,
    /// How many `vk-comment`s to close before this one opens.
    pub close_before: usize,
    /// The Comment it answers, `(id, author)`, when nesting does not show it
    /// (deeper than [`MAX_NESTING`]).
    pub reply_to: Option<(i64, String)>,
    /// Whether any reply to it is shown.
    pub has_replies: bool,
}

/// A thread laid out for the page: the Comments in order, and how many
/// `vk-comment`s are still open after the last one.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Thread {
    pub entries: Vec<Entry>,
    pub close_after: usize,
}

impl Thread {
    /// How many Comments are shown, placeholders of deleted ones not
    /// counted.
    pub fn count(&self) -> usize {
        self.entries
            .iter()
            .filter(|e| !e.comment.is_deleted())
            .count()
    }
}

/// Lays a Suggestion's Comments out as a thread, oldest first at every
/// level. A deleted Comment stays as a placeholder while it has replies to
/// show, and disappears once it has none. A Comment whose parent is not
/// among `comments` is shown at the top level.
///
/// Nothing here recurses, and the page nests at most [`MAX_NESTING`] deep,
/// so however long a chain of replies grows, rendering it takes the same
/// stack.
pub fn thread(mut comments: Vec<Comment>) -> Thread {
    comments.sort_by_key(|c| (c.created_at, c.id));
    let index: HashMap<i64, usize> = comments
        .iter()
        .enumerate()
        .map(|(i, c)| (c.id, i))
        .collect();
    let parent_of = |c: &Comment| {
        c.parent_id
            .filter(|p| *p != c.id)
            .and_then(|p| index.get(&p).copied())
    };
    let mut children: Vec<Vec<usize>> = vec![Vec::new(); comments.len()];
    let mut roots = Vec::new();
    for (i, c) in comments.iter().enumerate() {
        match parent_of(c) {
            Some(p) => children[p].push(i),
            None => roots.push(i),
        }
    }
    // Shown: not deleted, or with a shown reply. A reply is written after
    // its parent, so walking newest first settles every reply before its
    // parent; a parent seen first (clock skew) is settled by a later pass.
    let mut shown: Vec<bool> = comments.iter().map(|c| !c.is_deleted()).collect();
    loop {
        let mut changed = false;
        for i in (0..comments.len()).rev() {
            if !shown[i] && children[i].iter().any(|&k| shown[k]) {
                shown[i] = true;
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    // Page order: depth first, oldest first, with an explicit stack.
    let mut entries = Vec::new();
    let mut open = 0;
    let mut stack: Vec<(usize, usize)> = roots.iter().rev().map(|&i| (i, 0)).collect();
    let mut seen = vec![false; comments.len()];
    while let Some((i, depth)) = stack.pop() {
        if !shown[i] || std::mem::replace(&mut seen[i], true) {
            continue;
        }
        let nest = depth.min(MAX_NESTING);
        let reply_to = (depth > MAX_NESTING)
            .then(|| parent_of(&comments[i]))
            .flatten()
            .map(|p| (comments[p].id, comments[p].author().to_owned()));
        let replies: Vec<usize> = children[i].iter().copied().filter(|&k| shown[k]).collect();
        entries.push(Entry {
            comment: comments[i].clone(),
            depth: nest,
            close_before: open - nest,
            reply_to,
            has_replies: !replies.is_empty(),
        });
        open = nest + 1;
        stack.extend(replies.into_iter().rev().map(|k| (k, depth + 1)));
    }
    Thread {
        entries,
        close_after: open,
    }
}

/// The trimmed body, or why it cannot be posted.
pub fn check_body(body: &str) -> Result<String, String> {
    let body = body.trim();
    if body.is_empty() {
        return Err("Write something first.".into());
    }
    if body.chars().count() > BODY_MAX {
        return Err(format!(
            "Keep it under {} characters; this is {}.",
            thousands(BODY_MAX),
            thousands(body.chars().count())
        ));
    }
    if let Some(error) = upload::check_count(body) {
        return Err(error);
    }
    Ok(body.to_owned())
}

fn thousands(n: usize) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, ch) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

const SELECT: &str = "
    SELECT c.id, c.suggestion_id, c.parent_id, c.author_id,
           CASE WHEN m.deleted_at IS NULL THEN m.username END AS author_name,
           CASE WHEN m.deleted_at IS NULL THEN m.image_url END AS author_image,
           EXISTS (SELECT 1 FROM member_roles mr JOIN roles r ON r.id = mr.role_id
                   WHERE mr.member_id = c.author_id AND r.key = 'admin') AS author_admin,
           c.body,
           COALESCE((SELECT sum(v.value) FROM comment_votes v WHERE v.comment_id = c.id), 0)::bigint AS score,
           (SELECT v.value FROM comment_votes v WHERE v.comment_id = c.id AND v.member_id = $1) AS my_vote,
           c.created_at, c.edited_at, c.deleted_at
    FROM comments c
    JOIN members m ON m.id = c.author_id
    JOIN suggestions s ON s.id = c.suggestion_id AND s.deleted_at IS NULL";

/// Every Comment under Suggestion `suggestion`, deleted ones included (for
/// [`thread`]), with `viewer`'s Comment Votes.
pub async fn for_suggestion(
    pool: &PgPool,
    suggestion: i64,
    viewer: Option<Uuid>,
) -> sqlx::Result<Vec<Comment>> {
    sqlx::query_as(&format!(
        "{SELECT} WHERE c.suggestion_id = $2 ORDER BY c.created_at, c.id"
    ))
    .bind(viewer)
    .bind(suggestion)
    .fetch_all(pool)
    .await
}

/// One Comment under a Suggestion that is not deleted; the Comment itself
/// may be deleted (check [`Comment::is_deleted`]).
pub async fn find(pool: &PgPool, id: i64, viewer: Option<Uuid>) -> sqlx::Result<Option<Comment>> {
    sqlx::query_as(&format!("{SELECT} WHERE c.id = $2"))
        .bind(viewer)
        .bind(id)
        .fetch_optional(pool)
        .await
}

/// How many Comments `author` wrote in the last hour, deleted ones included.
pub async fn written_last_hour(pool: &PgPool, author: Uuid) -> sqlx::Result<i64> {
    sqlx::query_scalar(
        "SELECT count(*) FROM comments
         WHERE author_id = $1 AND created_at > now() - interval '1 hour'",
    )
    .bind(author)
    .fetch_one(pool)
    .await
}

/// When `author` may comment again under the hourly limit: the moment the
/// oldest of their last [`COMMENTS_PER_HOUR`] Comments turns an hour old.
/// `None` while they are under the limit.
pub async fn next_allowed_at(pool: &PgPool, author: Uuid) -> sqlx::Result<Option<DateTime<Utc>>> {
    let oldest: Option<DateTime<Utc>> = sqlx::query_scalar(
        "SELECT created_at FROM comments WHERE author_id = $1
         ORDER BY created_at DESC OFFSET $2 LIMIT 1",
    )
    .bind(author)
    .bind(COMMENTS_PER_HOUR - 1)
    .fetch_optional(pool)
    .await?;
    Ok(oldest
        .map(|at| at + Duration::hours(1))
        .filter(|at| *at > Utc::now()))
}

/// Why a Comment was not stored.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    /// `allowed` said no for the author's count in the last hour.
    Limit,
    /// The parent is not a Comment shown under this Suggestion.
    Parent,
}

/// Stores a Comment by `author` under `suggestion`, in reply to `parent`,
/// if `allowed(written_last_hour)` says yes. The count and the insert run
/// under a lock on the author, so two posts at once cannot both pass the
/// limit. `body` must have passed [`check_body`].
pub async fn create(
    pool: &PgPool,
    suggestion: i64,
    parent: Option<i64>,
    author: Uuid,
    body: &str,
    allowed: impl FnOnce(i64) -> bool,
) -> sqlx::Result<Result<i64, Refused>> {
    let mut tx = pool.begin().await?;
    sqlx::query("SELECT 1 FROM members WHERE id = $1 FOR UPDATE")
        .bind(author)
        .execute(&mut *tx)
        .await?;
    if let Some(parent) = parent {
        let ok: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM comments
                            WHERE id = $1 AND suggestion_id = $2 AND deleted_at IS NULL)",
        )
        .bind(parent)
        .bind(suggestion)
        .fetch_one(&mut *tx)
        .await?;
        if !ok {
            return Ok(Err(Refused::Parent));
        }
    }
    let written: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM comments
         WHERE author_id = $1 AND created_at > now() - interval '1 hour'",
    )
    .bind(author)
    .fetch_one(&mut *tx)
    .await?;
    if !allowed(written) {
        return Ok(Err(Refused::Limit));
    }
    let id: i64 = sqlx::query_scalar(
        "INSERT INTO comments (suggestion_id, parent_id, author_id, body)
         VALUES ($1, $2, $3, $4) RETURNING id",
    )
    .bind(suggestion)
    .bind(parent)
    .bind(author)
    .bind(body)
    .fetch_one(&mut *tx)
    .await?;
    upload::attach(&mut *tx, body).await?;
    tx.commit().await?;
    Ok(Ok(id))
}

/// Saves an edit by `editor`, keeping the body it replaces as a Revision.
/// An edit that changes nothing stores nothing. Returns whether it changed.
pub async fn update(pool: &PgPool, id: i64, editor: Uuid, body: &str) -> sqlx::Result<bool> {
    let mut tx = pool.begin().await?;
    let current: Option<String> = sqlx::query_scalar(
        "SELECT body FROM comments WHERE id = $1 AND deleted_at IS NULL FOR UPDATE",
    )
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?;
    let Some(current) = current else {
        return Ok(false);
    };
    if current == body {
        return Ok(false);
    }
    sqlx::query("INSERT INTO comment_revisions (comment_id, editor_id, body) VALUES ($1, $2, $3)")
        .bind(id)
        .bind(editor)
        .bind(&current)
        .execute(&mut *tx)
        .await?;
    sqlx::query("UPDATE comments SET body = $2, edited_at = now() WHERE id = $1")
        .bind(id)
        .bind(body)
        .execute(&mut *tx)
        .await?;
    upload::attach(&mut *tx, body).await?;
    tx.commit().await?;
    Ok(true)
}

/// Marks the Comment deleted by `by`. Its replies stay; its body, Votes and
/// Revisions are kept for Admins.
pub async fn delete(pool: &PgPool, id: i64, by: Uuid) -> sqlx::Result<()> {
    sqlx::query(
        "UPDATE comments SET deleted_at = now(), deleted_by = $2
         WHERE id = $1 AND deleted_at IS NULL",
    )
    .bind(id)
    .bind(by)
    .execute(pool)
    .await?;
    Ok(())
}

/// A Comment Vote as posted: `up`, `down`, or `none` to revoke.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Score {
    Up,
    Down,
    None,
}

impl Score {
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "up" => Some(Self::Up),
            "down" => Some(Self::Down),
            "none" => Some(Self::None),
            _ => None,
        }
    }

    /// The stored value; `None` for no vote.
    pub const fn value(self) -> Option<i16> {
        match self {
            Self::Up => Some(1),
            Self::Down => Some(-1),
            Self::None => None,
        }
    }
}

/// Sets `member`'s Comment Vote on Comment `id` (or revokes it) and returns
/// the new score.
pub async fn vote(pool: &PgPool, id: i64, member: Uuid, score: Score) -> sqlx::Result<i64> {
    match score.value() {
        Some(value) => {
            sqlx::query(
                "INSERT INTO comment_votes (comment_id, member_id, value) VALUES ($1, $2, $3)
                 ON CONFLICT (comment_id, member_id)
                 DO UPDATE SET value = EXCLUDED.value, updated_at = now()",
            )
            .bind(id)
            .bind(member)
            .bind(value)
            .execute(pool)
            .await?;
        }
        None => {
            sqlx::query("DELETE FROM comment_votes WHERE comment_id = $1 AND member_id = $2")
                .bind(id)
                .bind(member)
                .execute(pool)
                .await?;
        }
    }
    sqlx::query_scalar(
        "SELECT COALESCE(sum(value), 0)::bigint FROM comment_votes WHERE comment_id = $1",
    )
    .bind(id)
    .fetch_one(pool)
    .await
}

/// The body an edit replaced, with who made the edit and when.
#[derive(Clone, Debug, PartialEq, Eq, FromRow)]
pub struct Revision {
    pub editor_name: Option<String>,
    pub body: String,
    pub edited_at: DateTime<Utc>,
}

impl Revision {
    pub fn editor(&self) -> &str {
        self.editor_name.as_deref().unwrap_or(DELETED_MEMBER)
    }
}

/// Newest first.
pub async fn revisions(pool: &PgPool, id: i64) -> sqlx::Result<Vec<Revision>> {
    sqlx::query_as(
        "SELECT CASE WHEN m.deleted_at IS NULL THEN m.username END AS editor_name,
                r.body, r.edited_at
         FROM comment_revisions r JOIN members m ON m.id = r.editor_id
         WHERE r.comment_id = $1
         ORDER BY r.edited_at DESC, r.id DESC",
    )
    .bind(id)
    .fetch_all(pool)
    .await
}

/// Who deleted Comment `id`, if it is deleted (`None` inside for a deleted
/// Member).
pub async fn deleted_by(pool: &PgPool, id: i64) -> sqlx::Result<Option<Option<String>>> {
    sqlx::query_scalar(
        "SELECT CASE WHEN m.deleted_at IS NULL THEN m.username END
         FROM comments c JOIN members m ON m.id = c.deleted_by WHERE c.id = $1",
    )
    .bind(id)
    .fetch_optional(pool)
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::suggestions::tests::{member, write};

    fn comment(id: i64, parent: Option<i64>, minute: i64, deleted: bool) -> Comment {
        let at = DateTime::from_timestamp(1_800_000_000 + minute * 60, 0).unwrap();
        Comment {
            id,
            suggestion_id: 1,
            parent_id: parent,
            author_id: Uuid::from_u128(1),
            author_name: Some("mk".into()),
            author_image: None,
            author_admin: false,
            body: format!("comment {id}"),
            score: 0,
            my_vote: None,
            created_at: at,
            edited_at: None,
            deleted_at: deleted.then_some(at),
        }
    }

    /// The thread as the page nests it: `<id>` opens a vk-comment (`x`
    /// when deleted, `^p` when it names the Comment it answers), `/`
    /// closes one.
    fn shape(t: &Thread) -> String {
        let mut out = Vec::new();
        for e in &t.entries {
            out.extend(std::iter::repeat_n("/".to_owned(), e.close_before));
            let mut tag = e.comment.id.to_string();
            if e.comment.is_deleted() {
                tag.push('x');
            }
            if let Some((p, _)) = &e.reply_to {
                tag.push('^');
                tag.push_str(&p.to_string());
            }
            out.push(tag);
        }
        out.extend(std::iter::repeat_n("/".to_owned(), t.close_after));
        out.join(" ")
    }

    #[test]
    fn replies_nest_under_their_parent_oldest_first() {
        let comments = vec![
            comment(4, Some(1), 4, false),
            comment(1, None, 1, false),
            comment(2, None, 2, false),
            comment(3, Some(1), 3, false),
            comment(5, Some(3), 5, false),
        ];
        assert_eq!(shape(&thread(comments)), "1 3 5 / / 4 / / 2 /");
    }

    #[test]
    fn equal_times_fall_back_to_the_id() {
        let comments = vec![comment(2, None, 1, false), comment(1, None, 1, false)];
        assert_eq!(shape(&thread(comments)), "1 / 2 /");
    }

    #[test]
    fn a_deleted_comment_with_replies_stays_as_a_placeholder() {
        let comments = vec![
            comment(1, None, 1, true),
            comment(2, Some(1), 2, false),
            comment(3, None, 3, true),
        ];
        assert_eq!(shape(&thread(comments)), "1x 2 / /");
    }

    #[test]
    fn a_deleted_chain_without_live_replies_disappears() {
        let comments = vec![
            comment(1, None, 1, false),
            comment(2, Some(1), 2, true),
            comment(3, Some(2), 3, true),
            comment(4, None, 4, true),
            comment(5, Some(4), 5, true),
            comment(6, Some(5), 6, false),
        ];
        assert_eq!(shape(&thread(comments)), "1 / 4x 5x 6 / / /");
    }

    #[test]
    fn an_orphan_is_shown_at_the_top_level() {
        let comments = vec![comment(1, None, 1, false), comment(2, Some(99), 2, false)];
        assert_eq!(shape(&thread(comments)), "1 / 2 /");
    }

    #[test]
    fn deep_replies_stop_nesting_and_name_what_they_answer() {
        let mut comments: Vec<Comment> = (1..=7)
            .map(|n| comment(n, (n > 1).then(|| n - 1), n, false))
            .collect();
        // A second reply to #4, after the chain below it.
        comments.push(comment(8, Some(4), 8, false));
        let t = thread(comments);
        assert_eq!(shape(&t), "1 2 3 4 / 5^4 / 6^5 / 7^6 / 8^4 / / / /");
        assert!(t.entries.iter().all(|e| e.depth <= MAX_NESTING));
        assert_eq!(t.entries[4].reply_to, Some((4, "mk".into())));
    }

    #[test]
    fn a_very_long_chain_lays_out_without_recursion() {
        let comments: Vec<Comment> = (1..=50_000)
            .map(|n| comment(n, (n > 1).then(|| n - 1), n, false))
            .collect();
        let t = std::thread::Builder::new()
            .stack_size(64 * 1024)
            .spawn(move || thread(comments))
            .unwrap()
            .join()
            .unwrap();
        assert_eq!(t.count(), 50_000);
        let opened = t.entries.len();
        let closed: usize = t.entries.iter().map(|e| e.close_before).sum::<usize>() + t.close_after;
        assert_eq!(opened, closed);
    }

    #[test]
    fn the_count_skips_placeholders() {
        let comments = vec![
            comment(1, None, 1, true),
            comment(2, Some(1), 2, false),
            comment(3, Some(2), 3, false),
        ];
        assert_eq!(thread(comments).count(), 2);
    }

    #[test]
    fn bodies_are_trimmed_and_bounded() {
        assert_eq!(check_body("  hi \n"), Ok("hi".into()));
        assert_eq!(check_body(" \n "), Err("Write something first.".into()));
        assert!(check_body(&"x".repeat(BODY_MAX)).is_ok());
        assert_eq!(
            check_body(&"é".repeat(BODY_MAX + 1)),
            Err("Keep it under 10,000 characters; this is 10,001.".into())
        );
    }

    #[test]
    fn scores_parse_from_the_form() {
        assert_eq!(Score::parse("up").and_then(Score::value), Some(1));
        assert_eq!(Score::parse("down").and_then(Score::value), Some(-1));
        assert_eq!(Score::parse("none"), Some(Score::None));
        assert_eq!(Score::parse("sideways"), None);
    }

    async fn setup(pool: &PgPool) -> (i64, Uuid, Uuid) {
        let mk = member(pool, "mk").await;
        let jo = member(pool, "jo").await;
        let s = write(pool, mk, "Run Pot on macOS", &["pot"]).await;
        (s, mk, jo)
    }

    #[sqlx::test]
    async fn comments_are_stored_and_threaded(pool: PgPool) {
        let (s, mk, jo) = setup(&pool).await;
        let first = create(&pool, s, None, jo, "First", |_| true)
            .await
            .unwrap()
            .unwrap();
        let reply = create(&pool, s, Some(first), mk, "Reply", |_| true)
            .await
            .unwrap()
            .unwrap();
        let all = for_suggestion(&pool, s, None).await.unwrap();
        assert_eq!(all.len(), 2);
        assert_eq!(all[1].parent_id, Some(first));
        assert_eq!(all[0].author(), "jo");
        let t = thread(all);
        assert_eq!(t.entries[1].comment.id, reply);
        assert_eq!(t.entries[1].depth, 1);
        assert_eq!(crate::suggestion::comment_count(&pool, s).await.unwrap(), 2);
    }

    #[sqlx::test]
    async fn a_reply_must_answer_a_live_comment_under_the_same_suggestion(pool: PgPool) {
        let (s, mk, jo) = setup(&pool).await;
        let other = write(&pool, mk, "Another", &["rig"]).await;
        let elsewhere = create(&pool, other, None, jo, "Elsewhere", |_| true)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(
            create(&pool, s, Some(elsewhere), jo, "x", |_| true)
                .await
                .unwrap(),
            Err(Refused::Parent)
        );
        assert_eq!(
            create(&pool, s, Some(12_345), jo, "x", |_| true)
                .await
                .unwrap(),
            Err(Refused::Parent)
        );
        let here = create(&pool, s, None, jo, "Here", |_| true)
            .await
            .unwrap()
            .unwrap();
        delete(&pool, here, jo).await.unwrap();
        assert_eq!(
            create(&pool, s, Some(here), mk, "x", |_| true)
                .await
                .unwrap(),
            Err(Refused::Parent),
            "no replies to a deleted Comment"
        );
    }

    #[sqlx::test]
    async fn the_limit_sees_the_count_of_the_last_hour(pool: PgPool) {
        let (s, _, jo) = setup(&pool).await;
        for n in 0..3 {
            let seen = std::sync::Mutex::new(None);
            create(&pool, s, None, jo, "x", |count| {
                *seen.lock().unwrap() = Some(count);
                true
            })
            .await
            .unwrap()
            .unwrap();
            assert_eq!(*seen.lock().unwrap(), Some(n));
        }
        // An old Comment falls out of the window.
        sqlx::query("UPDATE comments SET created_at = now() - interval '61 minutes' WHERE id = (SELECT min(id) FROM comments)")
            .execute(&pool)
            .await
            .unwrap();
        assert_eq!(written_last_hour(&pool, jo).await.unwrap(), 2);
        assert_eq!(
            create(&pool, s, None, jo, "x", |_| false).await.unwrap(),
            Err(Refused::Limit)
        );
        assert_eq!(written_last_hour(&pool, jo).await.unwrap(), 2);
    }

    #[sqlx::test]
    async fn deleting_does_not_make_room_under_the_limit(pool: PgPool) {
        let (s, _, jo) = setup(&pool).await;
        let id = create(&pool, s, None, jo, "x", |_| true)
            .await
            .unwrap()
            .unwrap();
        delete(&pool, id, jo).await.unwrap();
        assert_eq!(written_last_hour(&pool, jo).await.unwrap(), 1);
        assert_eq!(crate::suggestion::comment_count(&pool, s).await.unwrap(), 0);
    }

    #[sqlx::test]
    async fn the_next_slot_is_an_hour_after_the_thirtieth_newest(pool: PgPool) {
        let (s, _, jo) = setup(&pool).await;
        assert_eq!(next_allowed_at(&pool, jo).await.unwrap(), None);
        for _ in 0..COMMENTS_PER_HOUR {
            create(&pool, s, None, jo, "x", |_| true)
                .await
                .unwrap()
                .unwrap();
        }
        // Spread them over the last 50 minutes, the oldest 50 minutes ago.
        sqlx::query(
            "UPDATE comments SET created_at = now() - make_interval(mins => 50 - (id - (SELECT min(id) FROM comments))::int)",
        )
        .execute(&pool)
        .await
        .unwrap();
        let oldest: DateTime<Utc> = sqlx::query_scalar("SELECT min(created_at) FROM comments")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(
            next_allowed_at(&pool, jo).await.unwrap(),
            Some(oldest + Duration::hours(1))
        );
        // One more now: the thirtieth newest is then the second oldest.
        create(&pool, s, None, jo, "x", |_| true)
            .await
            .unwrap()
            .unwrap();
        let newest: DateTime<Utc> = sqlx::query_scalar("SELECT max(created_at) FROM comments")
            .fetch_one(&pool)
            .await
            .unwrap();
        let second_oldest: DateTime<Utc> = sqlx::query_scalar(
            "SELECT created_at FROM comments ORDER BY created_at OFFSET 1 LIMIT 1",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert!(newest > second_oldest);
        assert_eq!(
            next_allowed_at(&pool, jo).await.unwrap(),
            Some(second_oldest + Duration::hours(1)),
            "the 31st pushes the window to the next-oldest"
        );
    }

    #[sqlx::test]
    async fn edits_keep_revisions_and_mark_the_comment_edited(pool: PgPool) {
        let (s, mk, jo) = setup(&pool).await;
        let id = create(&pool, s, None, jo, "Frist", |_| true)
            .await
            .unwrap()
            .unwrap();
        assert!(!update(&pool, id, jo, "Frist").await.unwrap(), "no change");
        assert!(update(&pool, id, jo, "First").await.unwrap());
        assert!(update(&pool, id, mk, "First!").await.unwrap());
        let c = find(&pool, id, None).await.unwrap().unwrap();
        assert_eq!(c.body, "First!");
        assert!(c.edited_at.is_some());
        let revisions = revisions(&pool, id).await.unwrap();
        assert_eq!(
            revisions
                .iter()
                .map(|r| (r.editor(), r.body.as_str()))
                .collect::<Vec<_>>(),
            [("mk", "First"), ("jo", "Frist")]
        );
        delete(&pool, id, mk).await.unwrap();
        assert!(!update(&pool, id, jo, "Back").await.unwrap(), "deleted");
        assert_eq!(
            deleted_by(&pool, id).await.unwrap(),
            Some(Some("mk".into()))
        );
    }

    #[sqlx::test]
    async fn the_score_is_ups_minus_downs(pool: PgPool) {
        let (s, mk, jo) = setup(&pool).await;
        let ann = member(&pool, "ann").await;
        let id = create(&pool, s, None, jo, "x", |_| true)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(vote(&pool, id, mk, Score::Up).await.unwrap(), 1);
        assert_eq!(vote(&pool, id, ann, Score::Up).await.unwrap(), 2);
        assert_eq!(
            vote(&pool, id, mk, Score::Up).await.unwrap(),
            2,
            "one per Member"
        );
        assert_eq!(
            vote(&pool, id, mk, Score::Down).await.unwrap(),
            0,
            "changing up to down moves it by two"
        );
        assert_eq!(vote(&pool, id, ann, Score::None).await.unwrap(), -1);
        assert_eq!(
            vote(&pool, id, ann, Score::None).await.unwrap(),
            -1,
            "revoking twice"
        );
        let seen_by_mk = find(&pool, id, Some(mk)).await.unwrap().unwrap();
        assert_eq!((seen_by_mk.score, seen_by_mk.my_vote), (-1, Some(-1)));
        let seen_by_ann = find(&pool, id, Some(ann)).await.unwrap().unwrap();
        assert_eq!(seen_by_ann.my_vote, None);
    }

    #[sqlx::test]
    async fn comments_of_a_deleted_suggestion_are_gone(pool: PgPool) {
        let (s, _, jo) = setup(&pool).await;
        let id = create(&pool, s, None, jo, "x", |_| true)
            .await
            .unwrap()
            .unwrap();
        crate::suggestion::delete(&pool, s).await.unwrap();
        assert_eq!(find(&pool, id, None).await.unwrap(), None);
        assert_eq!(for_suggestion(&pool, s, None).await.unwrap(), []);
    }
}
