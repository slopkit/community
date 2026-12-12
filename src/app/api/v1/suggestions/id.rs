//! `/api/v1/suggestions/{id}`: one Suggestion with its Comments (`GET`),
//! `./comments` to write a Comment and `./vote` to vote (`POST`).

use serde::Deserialize;
use serde_json::{Value, json};
use topcoat::{
    Result,
    context::Cx,
    router::{StatusCode, content::Json, module_param, request::Bytes, route},
};

use super::super::{Answer, allow, error, json_body, member, ok, try_answer};
use super::suggestion_json;
use crate::{
    access::{Facts, access},
    analytics::{self, CommentPosted, Event, SuggestionVote},
    app::{
        comments::{READ_COMMENTS, WRITE_COMMENT, rate},
        suggestions::{
            READ_SUGGESTIONS,
            id::{GIVE_VOTE, REVOKE_VOTE, vote_facts},
        },
    },
    comment::{self, Refused},
    db::db,
    member::current_member,
    suggestion::{self, Suggestion},
    vote,
};

module_param!(pub id);

/// The Suggestion this request is about, or a 404 answer.
async fn current(cx: &Cx) -> Result<std::result::Result<Suggestion, Answer>> {
    let not_found = || error(StatusCode::NOT_FOUND, "No such suggestion.");
    let Ok(id) = id(cx).parse::<i64>() else {
        return Ok(Err(not_found()));
    };
    Ok(suggestion::find(db(cx), id).await?.ok_or_else(not_found))
}

#[route(GET)]
async fn show(cx: &Cx) -> Result<Answer> {
    try_answer!(allow(cx, READ_SUGGESTIONS, &Facts::default()).await?);
    let s = try_answer!(current(cx).await?);
    let mut value = suggestion_json(cx, &s);
    if access(cx).await?.allows(READ_COMMENTS, &Facts::default()) {
        let viewer = current_member(cx).await?.map(|m| m.id);
        let comments: Vec<Value> = comment::for_suggestion(db(cx), s.id, viewer)
            .await?
            .into_iter()
            .filter(|c| c.deleted_at.is_none())
            .map(|c| {
                json!({
                    "id": c.id,
                    "parent": c.parent_id,
                    "author": c.author_name,
                    "body": c.body,
                    "score": c.score,
                    "created_at": c.created_at,
                })
            })
            .collect();
        value["thread"] = Value::Array(comments);
    }
    Ok(ok(value))
}

#[derive(Deserialize)]
struct NewComment {
    body: String,
    /// The Comment this one answers.
    parent: Option<i64>,
}

#[route(POST "./comments")]
async fn post_comment(cx: &Cx, bytes: Bytes) -> Result<Answer> {
    let me = try_answer!(member(cx).await?);
    let s = try_answer!(current(cx).await?);
    let input: NewComment = try_answer!(json_body(&bytes));
    // The hourly limit is checked with the real count when the Comment is
    // stored; this only refuses a key or Member without the grant at all.
    if !access(cx).await?.may_attempt(WRITE_COMMENT) {
        try_answer!(allow(cx, WRITE_COMMENT, &rate(0)).await?);
    }
    let valid = match comment::check_body(&input.body) {
        Ok(valid) => valid,
        Err(message) => {
            return Ok((
                StatusCode::UNPROCESSABLE_ENTITY,
                Json(
                    json!({ "error": "The comment was not saved.", "fields": { "body": message } }),
                ),
            ));
        }
    };
    let access = access(cx).await?;
    let decide = |n| access.allows(WRITE_COMMENT, &rate(n));
    match comment::create(db(cx), s.id, input.parent, me.id, &valid, decide).await? {
        Ok(id) => {
            let posted = CommentPosted {
                comment_id: id,
                suggestion_id: s.id,
                projects: s.project_slugs.clone(),
                status: s.status().as_str(),
                reply: input.parent.is_some(),
                body_chars: analytics::chars(&valid),
                images: analytics::images(&valid),
                by_author: s.author_id == me.id,
            };
            analytics::track(cx, me.id, &Event::CommentPosted(posted));
            tracing::info!(
                suggestion = s.id,
                comment = id,
                "comment written through the API"
            );
            Ok((
                StatusCode::CREATED,
                Json(
                    json!({ "id": id, "suggestion": s.id, "parent": input.parent, "body": valid }),
                ),
            ))
        }
        Err(Refused::Limit) => Ok(error(
            StatusCode::TOO_MANY_REQUESTS,
            "Too many comments in the last hour. Try again later.",
        )),
        Err(Refused::Parent) => Ok(error(
            StatusCode::UNPROCESSABLE_ENTITY,
            "parent is not a comment under this suggestion.",
        )),
    }
}

#[derive(Deserialize)]
struct CastVote {
    /// `up` gives the Vote, `revoke` takes it back.
    vote: String,
}

#[route(POST "./vote")]
async fn cast_vote(cx: &Cx, bytes: Bytes) -> Result<Answer> {
    let me = try_answer!(member(cx).await?);
    let s = try_answer!(current(cx).await?);
    let input: CastVote = try_answer!(json_body(&bytes));
    let facts = vote_facts(&s, me.id);
    let pool = db(cx);
    let changed = match input.vote.as_str() {
        "up" => {
            try_answer!(allow(cx, GIVE_VOTE, &facts).await?);
            vote::give(pool, s.id, me.id).await?.then_some((true, 1))
        }
        "revoke" => {
            try_answer!(allow(cx, REVOKE_VOTE, &facts).await?);
            let removed = vote::revoke(pool, s.id, me.id).await?;
            (removed > 0).then_some((false, removed))
        }
        _ => return Ok(error(StatusCode::BAD_REQUEST, "vote is up or revoke")),
    };
    let tally = vote::tally(pool, s.id, Some(me.id)).await?;
    if let Some((given, removed)) = changed {
        let event = SuggestionVote {
            suggestion_id: s.id,
            projects: s.project_slugs.clone(),
            status: s.status().as_str(),
            count_after: tally.count,
            removed,
            via: "api",
        };
        let event = if given {
            Event::SuggestionVoted(event)
        } else {
            Event::VoteRevoked(event)
        };
        analytics::track(cx, me.id, &event);
    }
    Ok(ok(
        serde_json::to_value(&tally).map_err(|e| topcoat::Error::msg(e.to_string()))?
    ))
}
