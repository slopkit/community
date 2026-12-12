//! `/api/v1`: the JSON API, version 1 (README "API").
//!
//! Send an API key as `Authorization: Bearer <key>`; without one a request is
//! a Guest, who may read. Every route checks the same Operations as the page
//! that does the same thing, so a key may do what its Member may do on the
//! hub, narrowed to its scopes ([`crate::api_key`]). Errors are
//! `{"error": "…"}` with 400, 401 (no key where one is needed), 403 (the key
//! or its Member may not), 404, 422 (with `fields` for a refused form) or 429.

pub mod me;
pub mod projects;
pub mod suggestions;

use serde_json::{Value, json};
use topcoat::{
    context::Cx,
    router::{StatusCode, content::Json},
};

use crate::{
    access::{Facts, Operation, access},
    member::{Member, current_member},
};

/// What every API route answers: a status and a JSON body.
pub type Answer = (StatusCode, Json<Value>);

pub fn ok(value: Value) -> Answer {
    (StatusCode::OK, Json(value))
}

pub fn error(status: StatusCode, message: impl std::fmt::Display) -> Answer {
    (status, Json(json!({ "error": message.to_string() })))
}

/// The key's Member, or the 401 a request without a key gets.
pub async fn member(cx: &Cx) -> topcoat::Result<Result<&Member, Answer>> {
    Ok(current_member(cx).await?.ok_or_else(|| {
        error(
            StatusCode::UNAUTHORIZED,
            "Send an API key as Authorization: Bearer <key>.",
        )
    }))
}

/// `Ok` when the actor may perform `operation` on a thing described by
/// `facts`; otherwise 401 for a Guest and 403 for a key, naming the
/// Operation.
pub async fn allow(
    cx: &Cx,
    operation: Operation,
    facts: &Facts,
) -> topcoat::Result<Result<(), Answer>> {
    let access = access(cx).await?;
    if access.allows(operation, facts) {
        return Ok(Ok(()));
    }
    if access.actor.is_none() {
        return Ok(Err(error(
            StatusCode::UNAUTHORIZED,
            format!("{} needs an API key.", operation.name),
        )));
    }
    Ok(Err(error(
        StatusCode::FORBIDDEN,
        format!(
            "This API key may not do this: {} ({}).",
            operation.name.to_lowercase(),
            operation.permission
        ),
    )))
}

/// Parses a JSON request body.
pub fn json_body<T: serde::de::DeserializeOwned>(bytes: &[u8]) -> Result<T, Answer> {
    serde_json::from_slice(bytes).map_err(|e| {
        error(
            StatusCode::BAD_REQUEST,
            format!("The body is not the JSON this route takes: {e}"),
        )
    })
}

/// Returns early from a route with the `Err` answer.
macro_rules! try_answer {
    ($result:expr) => {
        match $result {
            Ok(value) => value,
            Err(answer) => return Ok(answer),
        }
    };
}
pub(crate) use try_answer;

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use serde_json::Value;
    use sqlx::PgPool;
    use topcoat::router::{Body, Router, request::Request};
    use uuid::Uuid;

    use crate::{
        access::Permission,
        api_key::{self, Lifetime, Signer, tests::SECRET},
        auth::{backend::ClerkUser, session::tests::ORIGIN},
        member, testing,
    };

    async fn member_named(pool: &PgPool, name: &str) -> Uuid {
        member::upsert(
            pool,
            &ClerkUser {
                id: format!("user_{name}"),
                username: Some(name.into()),
                email: Some(format!("{name}@mail.example")),
                image_url: None,
                updated_at: 1,
            },
        )
        .await
        .unwrap()
        .id
    }

    async fn key_for(pool: &PgPool, member: Uuid, scopes: &[&str]) -> (Uuid, String) {
        let scopes: BTreeSet<Permission> = api_key::parse_scopes(scopes.iter().copied()).unwrap();
        let signer = Signer::new(SECRET, ORIGIN);
        let (key, token) = api_key::create(pool, &signer, member, "bot", &scopes, Lifetime::Never)
            .await
            .unwrap();
        (key.id, token)
    }

    fn call(method: &str, path: &str, token: Option<&str>, body: Option<&str>) -> Request {
        let mut request = Request::builder().method(method).uri(path);
        if let Some(token) = token {
            request = request.header("authorization", format!("Bearer {token}"));
        }
        if body.is_some() {
            request = request.header("content-type", "application/json");
        }
        request
            .body(body.map_or_else(Body::default, |b| Body::from(b.to_owned())))
            .unwrap()
    }

    async fn send(router: &Router, request: Request) -> (u16, Value) {
        let (status, _, body) = testing::send(router, request).await;
        let json = serde_json::from_str(&body).unwrap_or(Value::String(body));
        (status, json)
    }

    const WRITE: &str = r#"{"title":"Relay retries timed-out webhooks","body":"It **drops** them.","projects":["pot"]}"#;

    #[sqlx::test]
    async fn a_guest_reads_but_does_not_write(pool: PgPool) {
        let router = testing::router(pool);
        let (status, json) = send(&router, call("GET", "/api/v1/suggestions", None, None)).await;
        assert_eq!(status, 200, "{json}");
        assert_eq!(json["total"], 0);
        let (status, json) = send(
            &router,
            call("POST", "/api/v1/suggestions", None, Some(WRITE)),
        )
        .await;
        assert_eq!(status, 401, "{json}");
        let (status, _) = send(&router, call("GET", "/api/v1/me", None, None)).await;
        assert_eq!(status, 401);
    }

    #[sqlx::test]
    async fn a_key_writes_reads_comments_and_votes_as_its_member(pool: PgPool) {
        let mk = member_named(&pool, "mk").await;
        let (_, token) = key_for(
            &pool,
            mk,
            &[
                "suggestion.read",
                "suggestion.create",
                "comment.create",
                "vote.create",
                "comment.read",
            ],
        )
        .await;
        let router = testing::router(pool.clone());

        let (status, json) = send(&router, call("GET", "/api/v1/me", Some(&token), None)).await;
        assert_eq!(status, 200, "{json}");
        assert_eq!(json["member"]["username"], "mk");
        assert_eq!(json["scopes"].as_array().unwrap().len(), 5);

        let (status, json) = send(
            &router,
            call("POST", "/api/v1/suggestions", Some(&token), Some(WRITE)),
        )
        .await;
        assert_eq!(status, 201, "{json}");
        let id = json["id"].as_i64().unwrap();
        assert_eq!(json["author"], "mk");
        assert_eq!(json["projects"][0], "pot");
        assert!(
            json["url"]
                .as_str()
                .unwrap()
                .ends_with(&format!("/suggestions/{id}"))
        );

        let path = format!("/api/v1/suggestions/{id}/comments");
        let (status, json) = send(
            &router,
            call(
                "POST",
                &path,
                Some(&token),
                Some(r#"{"body":"Seen again in !12."}"#),
            ),
        )
        .await;
        assert_eq!(status, 201, "{json}");

        let path = format!("/api/v1/suggestions/{id}/vote");
        let (status, json) = send(
            &router,
            call("POST", &path, Some(&token), Some(r#"{"vote":"up"}"#)),
        )
        .await;
        assert_eq!(status, 200, "{json}");
        assert_eq!(json["voted"], true);
        assert_eq!(json["count"], 1);

        let (status, json) = send(
            &router,
            call(
                "GET",
                &format!("/api/v1/suggestions/{id}"),
                Some(&token),
                None,
            ),
        )
        .await;
        assert_eq!(status, 200, "{json}");
        assert_eq!(json["thread"][0]["body"], "Seen again in !12.");
        assert_eq!(json["votes"], 1);

        let (status, json) = send(
            &router,
            call("GET", "/api/v1/suggestions?q=relay", Some(&token), None),
        )
        .await;
        assert_eq!(status, 200, "{json}");
        assert_eq!(json["suggestions"][0]["id"], id);
    }

    #[sqlx::test]
    async fn a_key_does_only_what_its_scopes_name(pool: PgPool) {
        let mk = member_named(&pool, "mk").await;
        let (_, reader) = key_for(&pool, mk, &["suggestion.read"]).await;
        let router = testing::router(pool.clone());
        let (status, json) = send(
            &router,
            call("POST", "/api/v1/suggestions", Some(&reader), Some(WRITE)),
        )
        .await;
        assert_eq!(status, 403, "{json}");
        assert!(
            json["error"]
                .as_str()
                .unwrap()
                .contains("suggestion.create"),
            "{json}"
        );

        // Projects are readable by a Guest, but not through a key without the scope.
        let (status, _) = send(&router, call("GET", "/api/v1/projects", None, None)).await;
        assert_eq!(status, 200);
        let (status, _) = send(
            &router,
            call("GET", "/api/v1/projects", Some(&reader), None),
        )
        .await;
        assert_eq!(status, 403);

        let (_, writer) = key_for(&pool, mk, &["suggestion.create"]).await;
        let (status, json) = send(
            &router,
            call("POST", "/api/v1/suggestions", Some(&writer), Some(WRITE)),
        )
        .await;
        assert_eq!(status, 201, "{json}");
        let id = json["id"].as_i64().unwrap();
        let path = format!("/api/v1/suggestions/{id}/vote");
        let (status, _) = send(
            &router,
            call("POST", &path, Some(&writer), Some(r#"{"vote":"up"}"#)),
        )
        .await;
        assert_eq!(status, 403);
    }

    #[sqlx::test]
    async fn a_key_never_widens_its_members_roles(pool: PgPool) {
        let mk = member_named(&pool, "mk").await;
        let (_, token) = key_for(&pool, mk, &["suggestion.create"]).await;
        let router = testing::router(pool.clone());
        for _ in 0..3 {
            let (status, json) = send(
                &router,
                call("POST", "/api/v1/suggestions", Some(&token), Some(WRITE)),
            )
            .await;
            assert_eq!(status, 201, "{json}");
        }
        // A Member writes at most three; the key does not change that.
        let (status, json) = send(
            &router,
            call("POST", "/api/v1/suggestions", Some(&token), Some(WRITE)),
        )
        .await;
        assert_eq!(status, 403, "{json}");
    }

    #[sqlx::test]
    async fn revoked_forged_and_foreign_keys_are_refused(pool: PgPool) {
        let mk = member_named(&pool, "mk").await;
        let (id, token) = key_for(&pool, mk, &["suggestion.read", "suggestion.create"]).await;
        let router = testing::router(pool.clone());

        let forged = Signer::new("another secret that is long enough!!", ORIGIN);
        let scopes = api_key::parse_scopes(["suggestion.create"]).unwrap();
        let (_, other) = api_key::create(&pool, &forged, mk, "forged", &scopes, Lifetime::Never)
            .await
            .unwrap();
        let (status, json) = send(&router, call("GET", "/api/v1/me", Some(&other), None)).await;
        assert_eq!(status, 401, "{json}");

        let (status, _) = send(&router, call("GET", "/api/v1/me", Some("not-a-key"), None)).await;
        assert_eq!(status, 401);
        let basic = Request::get("/api/v1/me")
            .header("authorization", "Basic abc")
            .body(Body::default())
            .unwrap();
        let (status, _) = send(&router, basic).await;
        assert_eq!(status, 401);

        assert!(api_key::revoke(&pool, id).await.unwrap());
        let (status, json) = send(&router, call("GET", "/api/v1/me", Some(&token), None)).await;
        assert_eq!(status, 401, "{json}");
        assert_eq!(json["error"], "The API key has been revoked.");
    }

    #[sqlx::test]
    async fn a_browser_session_does_not_act_on_the_api(pool: PgPool) {
        member_named(&pool, "mk").await;
        let router = testing::router(pool);
        let mut request = testing::signed_in_post("/api/v1/suggestions", "user_mk", &[]);
        *request.body_mut() = Body::from(WRITE);
        request
            .headers_mut()
            .insert("content-type", "application/json".parse().unwrap());
        let (status, json) = send(&router, request).await;
        assert_eq!(status, 401, "{json}");
    }

    #[sqlx::test]
    async fn a_refused_form_names_its_fields(pool: PgPool) {
        let mk = member_named(&pool, "mk").await;
        let (_, token) = key_for(&pool, mk, &["suggestion.create"]).await;
        let router = testing::router(pool);
        let (status, json) = send(
            &router,
            call(
                "POST",
                "/api/v1/suggestions",
                Some(&token),
                Some(r#"{"title":""}"#),
            ),
        )
        .await;
        assert_eq!(status, 422, "{json}");
        assert!(json["fields"]["title"].is_string(), "{json}");
        let (status, _) = send(
            &router,
            call("POST", "/api/v1/suggestions", Some(&token), Some("{")),
        )
        .await;
        assert_eq!(status, 400);
    }
}
