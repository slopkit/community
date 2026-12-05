//! `/comments/{id}/…`: what is done to one Comment once it exists: edit
//! (`id::edit`), delete and Comment Votes (`id`), and its Revisions
//! (`id::revisions`). Comments are written on their Suggestion's page
//! (`app::suggestions::id`), so a failed post re-shows the page in place.
//!
//! Every Comment Operation is declared here.

pub mod id;

use crate::{
    access::{
        Facts, Operation,
        permission::{COMMENT, COMMENT_VOTE},
    },
    comment::Comment,
};

/// See Comments. Guests.
pub const READ_COMMENTS: Operation = Operation::new("Read comments", COMMENT.read());
/// Write a Comment. Members (Contributors too) under the hourly limit (Rule
/// `under_comment_rate`); Admins without it.
pub const WRITE_COMMENT: Operation = Operation::new("Write a comment", COMMENT.create());
/// Edit a Comment: its author (Rule `own`) or an Admin. Every edit keeps a
/// Revision.
pub const EDIT_COMMENT: Operation = Operation::new("Edit a comment", COMMENT.update());
/// Delete a Comment: its author (Rule `own`) or an Admin.
pub const DELETE_COMMENT: Operation = Operation::new("Delete a comment", COMMENT.delete());
/// Give or change a Comment Vote. Members.
pub const VOTE_ON_COMMENT: Operation = Operation::new("Vote on a comment", COMMENT_VOTE.create());
/// Revoke one's own Comment Vote (Rule `own`: the Member gave it).
pub const REVOKE_COMMENT_VOTE: Operation =
    Operation::new("Revoke a comment vote", COMMENT_VOTE.delete());

/// What the edit and delete Rules read about `comment`.
pub fn facts(comment: &Comment) -> Facts {
    Facts {
        owner: Some(comment.author_id),
        ..Facts::default()
    }
}

/// What the hourly-limit Rule reads: `n` Comments in the last hour.
pub fn rate(n: i64) -> Facts {
    Facts {
        comments_last_hour: Some(n),
        ..Facts::default()
    }
}

/// Whether the request asked for JSON (the enhanced score buttons do).
pub fn wants_json(cx: &topcoat::context::Cx) -> bool {
    topcoat::router::request::headers(cx)
        .get("accept")
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.contains("application/json"))
}

#[cfg(test)]
mod tests {
    use sqlx::PgPool;
    use uuid::Uuid;

    use super::*;
    use crate::{
        access::{Access, role, rule::COMMENTS_PER_HOUR},
        app::suggestions::tests::member,
    };

    async fn access_of(pool: &PgPool, who: Option<Uuid>) -> Access {
        Access::new(who, role::grants_for(pool, who).await.unwrap())
    }

    async fn with_role(pool: &PgPool, name: &str, key: &str) -> Uuid {
        let id = member(pool, name).await;
        let r = role::by_key(pool, key).await.unwrap().unwrap();
        role::assign(pool, id, r.id).await.unwrap();
        id
    }

    fn by(author: Uuid) -> Facts {
        Facts {
            owner: Some(author),
            ..Facts::default()
        }
    }

    #[sqlx::test]
    async fn a_guest_reads_comments_and_nothing_more(pool: PgPool) {
        let guest = access_of(&pool, None).await;
        let someone = Uuid::from_u128(9);
        assert!(guest.allows(READ_COMMENTS, &Facts::default()));
        assert!(!guest.allows(WRITE_COMMENT, &rate(0)));
        assert!(!guest.allows(EDIT_COMMENT, &by(someone)));
        assert!(!guest.allows(DELETE_COMMENT, &by(someone)));
        assert!(!guest.allows(VOTE_ON_COMMENT, &Facts::default()));
        assert!(!guest.may_attempt(WRITE_COMMENT));
    }

    #[sqlx::test]
    async fn a_member_writes_up_to_thirty_an_hour(pool: PgPool) {
        let mk = member(&pool, "mk").await;
        let mk = access_of(&pool, Some(mk)).await;
        assert!(mk.allows(WRITE_COMMENT, &rate(0)));
        assert!(mk.allows(WRITE_COMMENT, &rate(COMMENTS_PER_HOUR - 1)));
        assert!(!mk.allows(WRITE_COMMENT, &rate(COMMENTS_PER_HOUR)));
        assert!(
            !mk.allows(WRITE_COMMENT, &Facts::default()),
            "count unknown"
        );
    }

    #[sqlx::test]
    async fn a_contributor_has_the_same_limit(pool: PgPool) {
        let ann = with_role(&pool, "ann", role::CONTRIBUTOR).await;
        let ann = access_of(&pool, Some(ann)).await;
        assert!(!ann.allows(WRITE_COMMENT, &rate(COMMENTS_PER_HOUR)));
    }

    #[sqlx::test]
    async fn an_admin_is_exempt_from_the_limit(pool: PgPool) {
        let boss = with_role(&pool, "boss", role::ADMIN).await;
        let boss = access_of(&pool, Some(boss)).await;
        assert!(boss.allows(WRITE_COMMENT, &rate(COMMENTS_PER_HOUR * 10)));
    }

    #[sqlx::test]
    async fn the_author_edits_and_deletes_their_own_only(pool: PgPool) {
        let mk = member(&pool, "mk").await;
        let jo = member(&pool, "jo").await;
        let access = access_of(&pool, Some(mk)).await;
        assert!(access.allows(EDIT_COMMENT, &by(mk)));
        assert!(access.allows(DELETE_COMMENT, &by(mk)));
        assert!(!access.allows(EDIT_COMMENT, &by(jo)));
        assert!(!access.allows(DELETE_COMMENT, &by(jo)));
        assert!(
            !access.allows(EDIT_COMMENT, &Facts::default()),
            "owner unknown"
        );
    }

    #[sqlx::test]
    async fn an_admin_edits_and_deletes_anyones(pool: PgPool) {
        let jo = member(&pool, "jo").await;
        let boss = with_role(&pool, "boss", role::ADMIN).await;
        let boss = access_of(&pool, Some(boss)).await;
        assert!(boss.allows(EDIT_COMMENT, &by(jo)));
        assert!(boss.allows(DELETE_COMMENT, &by(jo)));
    }

    #[sqlx::test]
    async fn a_member_votes_and_revokes_only_their_own_vote(pool: PgPool) {
        let mk = member(&pool, "mk").await;
        let jo = member(&pool, "jo").await;
        let access = access_of(&pool, Some(mk)).await;
        assert!(access.allows(VOTE_ON_COMMENT, &Facts::default()));
        assert!(access.allows(REVOKE_COMMENT_VOTE, &by(mk)));
        assert!(!access.allows(REVOKE_COMMENT_VOTE, &by(jo)));
    }
}
