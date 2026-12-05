//! Votes (GLOSSARY "Vote"): giving and revoking them, and where a Member's
//! Votes count.
//!
//! A Vote stays on the Suggestion it was given to. Where it counts is
//! computed by the `suggestion_families` view (migration
//! `20261205220000_vote_families.sql`): toward that Suggestion and, while it
//! is a Duplicate, toward its original, following chains. So marking or
//! unmarking a Duplicate moves no rows, and `suggestion_vote_counts` counts
//! each Member once per family.
//!
//! Who may vote is decided by the Operations in `app::suggestions::id`;
//! these functions also refuse a Suggestion whose voting is closed or that
//! is deleted, so a Status change racing a vote cannot slip one in.

use std::collections::HashSet;

use sqlx::PgPool;
use topcoat::context::{Cx, memoize};
use uuid::Uuid;

use crate::{db::db, member::current_member};

/// A Member's Vote on one Suggestion as the vote button shows it.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct Tally {
    /// A Vote of theirs counts toward it: given to it, or to one of its
    /// Duplicates.
    pub voted: bool,
    /// Its count: distinct Members across it and its Duplicates.
    pub count: i64,
    /// The new counts of its Duplicates (`"18": 3`), which a revoke can
    /// lower too, so a page showing them can follow.
    pub duplicates: std::collections::BTreeMap<String, i64>,
}

/// Gives `member`'s Vote to `suggestion` while its voting is open. Giving it
/// twice keeps one. Returns whether a Vote was added.
pub async fn give(pool: &PgPool, suggestion: i64, member: Uuid) -> sqlx::Result<bool> {
    let added = sqlx::query(
        "INSERT INTO votes (suggestion_id, member_id)
         SELECT id, $2 FROM suggestions
         WHERE id = $1 AND deleted_at IS NULL AND status IN ('open', 'roadmap')
         ON CONFLICT DO NOTHING",
    )
    .bind(suggestion)
    .bind(member)
    .execute(pool)
    .await?
    .rows_affected();
    Ok(added > 0)
}

/// Revokes `member`'s Vote on `suggestion` while its voting is open: every
/// Vote of theirs that counts there, so one given to one of its Duplicates
/// goes too. Returns how many Votes were removed.
pub async fn revoke(pool: &PgPool, suggestion: i64, member: Uuid) -> sqlx::Result<u64> {
    Ok(sqlx::query(
        "DELETE FROM votes v
         USING suggestion_families f, suggestions s
         WHERE v.member_id = $2 AND v.suggestion_id = f.counted_id
           AND f.suggestion_id = $1
           AND s.id = $1 AND s.deleted_at IS NULL AND s.status IN ('open', 'roadmap')",
    )
    .bind(suggestion)
    .bind(member)
    .execute(pool)
    .await?
    .rows_affected())
}

/// The Suggestions toward which a Vote of `member`'s counts.
pub async fn counted_for(pool: &PgPool, member: Uuid) -> sqlx::Result<HashSet<i64>> {
    let ids: Vec<i64> = sqlx::query_scalar(
        "SELECT DISTINCT f.suggestion_id
         FROM votes v JOIN suggestion_families f ON f.counted_id = v.suggestion_id
         WHERE v.member_id = $1",
    )
    .bind(member)
    .fetch_all(pool)
    .await?;
    Ok(ids.into_iter().collect())
}

/// The Suggestions the signed-in Member's Votes count toward (empty for a
/// Guest), loaded once per request for the vote buttons.
pub async fn counted_here(cx: &Cx) -> topcoat::Result<&HashSet<i64>> {
    match load_counted(cx).await {
        Ok(ids) => Ok(ids),
        Err(error) => Err(topcoat::Error::msg(error.clone())),
    }
}

#[memoize(as_ref)]
async fn load_counted(cx: &Cx) -> Result<HashSet<i64>, String> {
    let member = current_member(cx).await.map_err(|e| e.to_string())?;
    match member {
        Some(member) => counted_for(db(cx), member.id)
            .await
            .map_err(|e| e.to_string()),
        None => Ok(HashSet::new()),
    }
}

/// `member`'s Vote on `suggestion` and its count, after a vote.
pub async fn tally(pool: &PgPool, suggestion: i64, member: Option<Uuid>) -> sqlx::Result<Tally> {
    let duplicates: Vec<(i64, i64)> = sqlx::query_as(
        "SELECT c.suggestion_id, c.votes
         FROM suggestion_families f JOIN suggestion_vote_counts c ON c.suggestion_id = f.counted_id
         WHERE f.suggestion_id = $1 AND f.counted_id <> $1",
    )
    .bind(suggestion)
    .fetch_all(pool)
    .await?;
    let (voted, count): (bool, i64) = sqlx::query_as(
        "SELECT EXISTS (
                    SELECT 1 FROM votes v JOIN suggestion_families f ON f.counted_id = v.suggestion_id
                    WHERE f.suggestion_id = $1 AND v.member_id = $2),
                COALESCE((SELECT votes FROM suggestion_vote_counts WHERE suggestion_id = $1), 0)",
    )
    .bind(suggestion)
    .bind(member)
    .fetch_one(pool)
    .await?;
    Ok(Tally {
        voted,
        count,
        duplicates: duplicates
            .into_iter()
            .map(|(id, n)| (id.to_string(), n))
            .collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        app::suggestions::tests::{member, write},
        suggestion::{self, StatusChange, check_status, set_status},
    };

    async fn count(pool: &PgPool, id: i64) -> i64 {
        tally(pool, id, None).await.unwrap().count
    }

    async fn dup(pool: &PgPool, admin: Uuid, id: i64, of: i64) {
        set_status(pool, id, admin, &StatusChange::Duplicate { of })
            .await
            .unwrap();
    }

    async fn open(pool: &PgPool, admin: Uuid, id: i64) {
        set_status(pool, id, admin, &StatusChange::Open)
            .await
            .unwrap();
    }

    #[sqlx::test]
    async fn a_member_votes_once_and_revokes(pool: PgPool) {
        let mk = member(&pool, "mk").await;
        let jo = member(&pool, "jo").await;
        let id = write(&pool, mk, "Run Pot stacks on macOS", &["pot"]).await;

        assert!(give(&pool, id, jo).await.unwrap());
        assert!(!give(&pool, id, jo).await.unwrap(), "one per Member");
        assert!(give(&pool, id, mk).await.unwrap(), "authors vote too");
        assert_eq!(
            tally(&pool, id, Some(jo)).await.unwrap(),
            Tally {
                voted: true,
                count: 2,
                duplicates: std::collections::BTreeMap::default()
            }
        );

        assert_eq!(revoke(&pool, id, jo).await.unwrap(), 1);
        assert_eq!(revoke(&pool, id, jo).await.unwrap(), 0, "nothing left");
        assert_eq!(
            tally(&pool, id, Some(jo)).await.unwrap(),
            Tally {
                voted: false,
                count: 1,
                duplicates: std::collections::BTreeMap::default()
            }
        );
    }

    #[sqlx::test]
    async fn there_is_no_limit_on_how_many_suggestions_a_member_votes_for(pool: PgPool) {
        let mk = member(&pool, "mk").await;
        let jo = member(&pool, "jo").await;
        let mut ids = Vec::new();
        for n in 0..12 {
            ids.push(write(&pool, mk, &format!("Idea {n}"), &["pot"]).await);
        }
        for id in &ids {
            assert!(give(&pool, *id, jo).await.unwrap());
        }
        assert_eq!(counted_for(&pool, jo).await.unwrap().len(), ids.len());
    }

    #[sqlx::test]
    async fn voting_closes_when_shipped_duplicate_or_rejected(pool: PgPool) {
        let mk = member(&pool, "mk").await;
        let admin = member(&pool, "admin").await;
        let jo = member(&pool, "jo").await;
        let original = write(&pool, mk, "Original", &["pot"]).await;
        let closes = [
            StatusChange::Shipped {
                version: "0.4.0".into(),
            },
            StatusChange::Duplicate { of: original },
            StatusChange::Rejected {
                reason: "Out of scope.".into(),
            },
        ];
        for change in closes {
            let id = write(&pool, mk, "Idea", &["pot"]).await;
            give(&pool, id, jo).await.unwrap();
            set_status(&pool, id, admin, &change).await.unwrap();
            assert!(!give(&pool, id, mk).await.unwrap(), "{change:?}");
            assert_eq!(revoke(&pool, id, jo).await.unwrap(), 0, "{change:?}");
        }

        let roadmap = write(&pool, mk, "Planned", &["pot"]).await;
        set_status(&pool, roadmap, admin, &StatusChange::Roadmap)
            .await
            .unwrap();
        assert!(
            give(&pool, roadmap, jo).await.unwrap(),
            "open on the roadmap"
        );
    }

    #[sqlx::test]
    async fn a_deleted_suggestion_takes_no_votes(pool: PgPool) {
        let mk = member(&pool, "mk").await;
        let id = write(&pool, mk, "Idea", &["pot"]).await;
        suggestion::delete(&pool, id).await.unwrap();
        assert!(!give(&pool, id, mk).await.unwrap());
    }

    #[sqlx::test]
    async fn a_duplicates_votes_count_toward_its_original_once_per_member(pool: PgPool) {
        let mk = member(&pool, "mk").await;
        let admin = member(&pool, "admin").await;
        let (a, b, c) = (
            member(&pool, "a").await,
            member(&pool, "b").await,
            member(&pool, "c").await,
        );
        let original = write(&pool, mk, "Let the host set the theme", &["clown"]).await;
        let copy = write(&pool, mk, "Dark theme for the chat", &["clown"]).await;
        for m in [a, b] {
            give(&pool, original, m).await.unwrap();
        }
        for m in [b, c] {
            give(&pool, copy, m).await.unwrap();
        }
        assert_eq!(
            (count(&pool, original).await, count(&pool, copy).await),
            (2, 2)
        );

        dup(&pool, admin, copy, original).await;
        assert_eq!(count(&pool, original).await, 3, "b counts once");
        assert_eq!(count(&pool, copy).await, 2, "the Duplicate keeps its own");
        assert!(tally(&pool, original, Some(c)).await.unwrap().voted);
        assert_eq!(
            counted_for(&pool, c).await.unwrap(),
            HashSet::from([copy, original])
        );

        open(&pool, admin, copy).await;
        assert_eq!(
            (count(&pool, original).await, count(&pool, copy).await),
            (2, 2),
            "unmarking returns them"
        );
        assert!(!tally(&pool, original, Some(c)).await.unwrap().voted);
    }

    #[sqlx::test]
    async fn revoking_on_the_original_removes_a_vote_given_to_its_duplicate(pool: PgPool) {
        let mk = member(&pool, "mk").await;
        let admin = member(&pool, "admin").await;
        let (both, via) = (member(&pool, "both").await, member(&pool, "via").await);
        let original = write(&pool, mk, "Original", &["pot"]).await;
        let copy = write(&pool, mk, "Copy", &["pot"]).await;
        give(&pool, original, both).await.unwrap();
        give(&pool, copy, both).await.unwrap();
        give(&pool, copy, via).await.unwrap();
        dup(&pool, admin, copy, original).await;
        assert_eq!(count(&pool, original).await, 2);

        assert_eq!(revoke(&pool, original, both).await.unwrap(), 2);
        assert_eq!(revoke(&pool, original, via).await.unwrap(), 1);
        assert_eq!(count(&pool, original).await, 0);
        assert_eq!(revoke(&pool, copy, mk).await.unwrap(), 0);

        open(&pool, admin, copy).await;
        assert_eq!(count(&pool, copy).await, 0, "revoked Votes stay revoked");
    }

    #[sqlx::test]
    async fn a_chain_of_duplicates_counts_toward_the_last_original(pool: PgPool) {
        let mk = member(&pool, "mk").await;
        let admin = member(&pool, "admin").await;
        let (x, y, z) = (
            member(&pool, "x").await,
            member(&pool, "y").await,
            member(&pool, "z").await,
        );
        let a = write(&pool, mk, "A", &["pot"]).await;
        let b = write(&pool, mk, "B", &["pot"]).await;
        let c = write(&pool, mk, "C", &["pot"]).await;
        give(&pool, a, x).await.unwrap();
        give(&pool, b, y).await.unwrap();
        give(&pool, c, z).await.unwrap();
        give(&pool, c, x).await.unwrap();

        // c duplicates b; then b, an original with a Duplicate, duplicates a.
        dup(&pool, admin, c, b).await;
        dup(&pool, admin, b, a).await;
        assert_eq!(
            (
                count(&pool, a).await,
                count(&pool, b).await,
                count(&pool, c).await
            ),
            (3, 3, 2)
        );
        assert!(tally(&pool, a, Some(z)).await.unwrap().voted);

        // Pointing at a Duplicate is refused, so no chain loops: a cannot
        // become a Duplicate of c.
        let form = suggestion::StatusForm {
            status: "duplicate".into(),
            original: c.to_string(),
            ..suggestion::StatusForm::default()
        };
        assert!(check_status(&pool, a, &form).await.unwrap().is_err());

        // Unmarking the middle keeps c's Votes on b, off a.
        open(&pool, admin, b).await;
        assert_eq!((count(&pool, a).await, count(&pool, b).await), (1, 3));
    }

    #[sqlx::test]
    async fn my_votes_list_the_original_of_a_duplicate_i_voted_for(pool: PgPool) {
        use suggestion::{Via, voted_list, written_list};
        let mk = member(&pool, "mk").await;
        let admin = member(&pool, "admin").await;
        let jo = member(&pool, "jo").await;
        let original = write(&pool, mk, "Let the host set the theme", &["clown"]).await;
        let copy = write(&pool, mk, "Dark theme for the chat", &["clown"]).await;
        let both = write(&pool, mk, "Voted twice", &["pot"]).await;
        let both_copy = write(&pool, mk, "Voted twice, again", &["pot"]).await;
        let gone = write(&pool, jo, "Deleted later", &["pot"]).await;
        for id in [copy, both, both_copy, gone] {
            give(&pool, id, jo).await.unwrap();
        }
        dup(&pool, admin, copy, original).await;
        dup(&pool, admin, both_copy, both).await;
        suggestion::delete(&pool, gone).await.unwrap();

        let voted = voted_list(&pool, jo, None).await.unwrap();
        let mut ids: Vec<i64> = voted.rows.iter().map(|s| s.id).collect();
        ids.sort_unstable();
        assert_eq!(ids, [original, copy, both, both_copy], "no deleted ones");
        assert_eq!(
            voted.vias.get(&original),
            Some(&vec![Via {
                id: copy,
                title: "Dark theme for the chat".into()
            }])
        );
        assert_eq!(voted.vias.get(&both), None, "voted there directly");

        let pot = voted_list(&pool, jo, Some("pot")).await.unwrap();
        assert_eq!(pot.rows.len(), 2, "filtered by Project");

        let written: Vec<i64> = written_list(&pool, jo, None)
            .await
            .unwrap()
            .iter()
            .map(|s| s.id)
            .collect();
        assert!(written.is_empty(), "jo's only one is deleted");
        assert_eq!(
            written_list(&pool, mk, Some("clown")).await.unwrap().len(),
            2
        );
    }

    #[sqlx::test]
    async fn a_deleted_duplicate_adds_nothing(pool: PgPool) {
        let mk = member(&pool, "mk").await;
        let admin = member(&pool, "admin").await;
        let jo = member(&pool, "jo").await;
        let original = write(&pool, mk, "Original", &["pot"]).await;
        let copy = write(&pool, mk, "Copy", &["pot"]).await;
        give(&pool, copy, jo).await.unwrap();
        dup(&pool, admin, copy, original).await;
        assert_eq!(count(&pool, original).await, 1);
        suggestion::delete(&pool, copy).await.unwrap();
        assert_eq!(count(&pool, original).await, 0);
    }
}
