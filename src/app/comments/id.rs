//! `/comments/{id}`: delete a Comment, and give, change or revoke a Comment
//! Vote. Both answer with the Comment on its Suggestion's page; the score
//! answers JSON when asked (`assets/comments.js`).

pub mod edit;
pub mod revisions;

use serde::Serialize;
use topcoat::{
    Result,
    context::Cx,
    router::{
        content::Json,
        error::{bad_request, forbidden, not_found, see_other},
        module_param,
        request::Bytes,
        response::{IntoResponse, Response},
        route,
    },
};

use crate::{
    access::{Facts, require},
    analytics::{self, CommentVoted, Event},
    app::{
        comments::{
            DELETE_COMMENT, READ_COMMENTS, REVOKE_COMMENT_VOTE, VOTE_ON_COMMENT, facts, wants_json,
        },
        suggestions::new::pairs,
    },
    comment::{self, Comment, Score},
    db::db,
    member::current_member,
    ui::{comment::comment_url, suggestion::suggestion_url},
};

module_param!(pub id);

/// The Comment this request is about, under a Suggestion that is shown, or
/// 404. A deleted Comment is 404 too.
pub async fn current(cx: &Cx) -> Result<Comment> {
    let id = id(cx)
        .parse::<i64>()
        .map_err(|_| topcoat::Error::from(not_found()))?;
    let viewer = current_member(cx).await?.map(|m| m.id);
    comment::find(db(cx), id, viewer)
        .await?
        .filter(|c| !c.is_deleted())
        .ok_or_else(|| not_found().into())
}

/// Deletes the Comment. Replies keep it as a placeholder.
#[route(POST "./delete")]
pub async fn delete(cx: &Cx) -> Result<Response> {
    let c = current(cx).await?;
    require(cx, DELETE_COMMENT, &facts(&c)).await?;
    let me = current_member(cx).await?.ok_or_else(forbidden)?;
    comment::delete(db(cx), c.id, me.id).await?;
    see_other(format!(
        "{}?notice=comment-deleted#comments",
        suggestion_url(c.suggestion_id)
    ))
    .into_response(cx)
}

/// The new state of a score, for `assets/comments.js`.
#[derive(Debug, Serialize)]
pub struct ScoreState {
    pub score: i64,
    /// `up`, `down` or `null`.
    pub value: Option<&'static str>,
}

/// Gives (`up`, `down`), changes or revokes (`none`) the Member's Comment
/// Vote. A Member does not vote on their own Comment.
#[route(POST "./score")]
pub async fn score(cx: &Cx, body: Bytes) -> Result<Response> {
    require(cx, READ_COMMENTS, &Facts::default()).await?;
    let c = current(cx).await?;
    let Some(me) = current_member(cx).await? else {
        // Sends a Guest to sign in.
        require(cx, VOTE_ON_COMMENT, &Facts::default()).await?;
        return Err(forbidden().into());
    };
    let wanted = pairs(&body)
        .into_iter()
        .find(|(k, _)| k == "score")
        .and_then(|(_, v)| Score::parse(&v))
        .ok_or_else(|| bad_request("score must be up, down or none"))?;
    if c.author_id == me.id {
        return Err(forbidden().into());
    }
    match wanted {
        Score::Up | Score::Down => require(cx, VOTE_ON_COMMENT, &Facts::default()).await?,
        Score::None => {
            let given = Facts {
                owner: c.my_vote.map(|_| me.id),
                ..Facts::default()
            };
            if c.my_vote.is_some() {
                require(cx, REVOKE_COMMENT_VOTE, &given).await?;
            }
        }
    }
    let new = comment::vote(db(cx), c.id, me.id, wanted).await?;
    let previous = match c.my_vote {
        Some(1) => Score::Up,
        Some(_) => Score::Down,
        None => Score::None,
    };
    if previous != wanted {
        let voted = CommentVoted {
            comment_id: c.id,
            suggestion_id: c.suggestion_id,
            value: score_name(wanted),
            previous: score_name(previous),
            score_after: new,
            via: analytics::via(cx),
        };
        analytics::track(cx, me.id, &Event::CommentVoted(voted));
    }
    if wants_json(cx) {
        let value = match wanted {
            Score::Up => Some("up"),
            Score::Down => Some("down"),
            Score::None => None,
        };
        Json(ScoreState { score: new, value }).into_response(cx)
    } else {
        see_other(comment_url(c.suggestion_id, c.id)).into_response(cx)
    }
}

const fn score_name(value: Score) -> &'static str {
    match value {
        Score::Up => "up",
        Score::Down => "down",
        Score::None => "none",
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use sqlx::PgPool;
    use topcoat::router::{Body, Router, request::Request};

    use crate::{
        app::suggestions::tests::write,
        comment, member,
        testing::{self, ADMIN_EMAIL, clerk_with, signed_in_get, signed_in_post},
    };

    pub(crate) fn hub(pool: PgPool) -> Router {
        testing::router_with(
            pool,
            clerk_with(&[
                ("user_mk", "mk", "mk@mail.example"),
                ("user_jo", "jo", "jo@mail.example"),
                ("user_ann", "ann", "ann@mail.example"),
                ("user_admin", "boss", ADMIN_EMAIL),
            ]),
        )
    }

    pub(crate) async fn id_of(pool: &PgPool, user: &str) -> uuid::Uuid {
        member::find_by_clerk_id(pool, user)
            .await
            .unwrap()
            .unwrap()
            .id
    }

    /// Signs everyone in, writes a Suggestion by mk and a Comment on it by jo.
    pub(crate) async fn setup(pool: &PgPool, router: &Router) -> (i64, i64) {
        for user in ["user_mk", "user_jo", "user_ann", "user_admin"] {
            testing::send(router, signed_in_get("/", user)).await;
        }
        let mk = id_of(pool, "user_mk").await;
        let jo = id_of(pool, "user_jo").await;
        let s = write(pool, mk, "Run Pot stacks on macOS", &["pot"]).await;
        let c = comment::create(pool, s, None, jo, "I would use it **daily**.", |_| true)
            .await
            .unwrap()
            .unwrap();
        (s, c)
    }

    #[sqlx::test]
    async fn the_author_deletes_their_comment_and_others_cannot(pool: PgPool) {
        let router = hub(pool.clone());
        let (s, c) = setup(&pool, &router).await;
        let url = format!("/comments/{c}/delete");
        let (status, _, _) = testing::send(&router, signed_in_post(&url, "user_mk", &[])).await;
        assert_eq!(status, 403, "not the author");
        let (status, location, _) =
            testing::send(&router, signed_in_post(&url, "user_jo", &[])).await;
        assert_eq!(
            (status, location),
            (
                303,
                Some(format!("/suggestions/{s}?notice=comment-deleted#comments"))
            )
        );
        let (status, _, _) = testing::send(&router, signed_in_post(&url, "user_jo", &[])).await;
        assert_eq!(status, 404, "already deleted");
    }

    #[sqlx::test]
    async fn an_admin_deletes_anyones_comment(pool: PgPool) {
        let router = hub(pool.clone());
        let (_, c) = setup(&pool, &router).await;
        let (status, _, _) = testing::send(
            &router,
            signed_in_post(&format!("/comments/{c}/delete"), "user_admin", &[]),
        )
        .await;
        assert_eq!(status, 303);
        let deleted = comment::find(&pool, c, None).await.unwrap().unwrap();
        assert!(deleted.is_deleted());
    }

    #[sqlx::test]
    async fn a_guest_is_sent_to_sign_in(pool: PgPool) {
        let router = hub(pool.clone());
        let (_, c) = setup(&pool, &router).await;
        let request = Request::post(format!("/comments/{c}/score"))
            .header("content-type", "application/x-www-form-urlencoded")
            .body(Body::from("score=up"))
            .unwrap();
        let (status, location, _) = testing::send(&router, request).await;
        assert!((300..400).contains(&status), "{status}");
        assert!(location.unwrap().starts_with("/sign-in"));
    }

    #[sqlx::test]
    async fn votes_go_up_change_and_are_revoked(pool: PgPool) {
        let router = hub(pool.clone());
        let (s, c) = setup(&pool, &router).await;
        let url = format!("/comments/{c}/score");
        let (status, location, _) =
            testing::send(&router, signed_in_post(&url, "user_mk", &[("score", "up")])).await;
        assert_eq!(
            (status, location),
            (303, Some(format!("/suggestions/{s}#comment-{c}")))
        );
        testing::send(
            &router,
            signed_in_post(&url, "user_ann", &[("score", "up")]),
        )
        .await;
        let score = |pool: PgPool| async move {
            comment::find(&pool, c, None).await.unwrap().unwrap().score
        };
        assert_eq!(score(pool.clone()).await, 2);
        testing::send(
            &router,
            signed_in_post(&url, "user_mk", &[("score", "down")]),
        )
        .await;
        assert_eq!(score(pool.clone()).await, 0);
        testing::send(
            &router,
            signed_in_post(&url, "user_ann", &[("score", "none")]),
        )
        .await;
        assert_eq!(score(pool.clone()).await, -1);

        let (status, _, _) = testing::send(
            &router,
            signed_in_post(&url, "user_mk", &[("score", "sideways")]),
        )
        .await;
        assert_eq!(status, 400);
    }

    #[sqlx::test]
    async fn nobody_votes_on_their_own_comment(pool: PgPool) {
        let router = hub(pool.clone());
        let (_, c) = setup(&pool, &router).await;
        let (status, _, _) = testing::send(
            &router,
            signed_in_post(
                &format!("/comments/{c}/score"),
                "user_jo",
                &[("score", "up")],
            ),
        )
        .await;
        assert_eq!(status, 403);
    }

    #[sqlx::test]
    async fn the_score_answers_json_when_asked(pool: PgPool) {
        let router = hub(pool.clone());
        let (_, c) = setup(&pool, &router).await;
        let mut request = signed_in_post(
            &format!("/comments/{c}/score"),
            "user_mk",
            &[("score", "down")],
        );
        request
            .headers_mut()
            .insert("accept", "application/json".parse().unwrap());
        let (status, _, body) = testing::send(&router, request).await;
        assert_eq!(status, 200);
        assert_eq!(body, r#"{"score":-1,"value":"down"}"#);
    }

    #[sqlx::test]
    async fn a_deleted_comment_takes_no_votes(pool: PgPool) {
        let router = hub(pool.clone());
        let (_, c) = setup(&pool, &router).await;
        let jo = id_of(&pool, "user_jo").await;
        comment::delete(&pool, c, jo).await.unwrap();
        let (status, _, _) = testing::send(
            &router,
            signed_in_post(
                &format!("/comments/{c}/score"),
                "user_mk",
                &[("score", "up")],
            ),
        )
        .await;
        assert_eq!(status, 404);
    }
}
