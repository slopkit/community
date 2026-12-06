//! Every Operation that should emit an event does, once, with the acting
//! Member as `userId`, through the [`Recorder`] stand-in. Refused or
//! no-op requests emit nothing.

use sqlx::PgPool;
use topcoat::router::{Body, Router, request::Request};
use uuid::Uuid;

use super::{Event, Recorder};
use crate::{
    member,
    testing::{self, ADMIN_EMAIL, clerk_with, signed_in_get, signed_in_multipart, signed_in_post},
    upload::encode::tests::png,
};

struct Hub {
    router: Router,
    recorder: std::sync::Arc<Recorder>,
    pool: PgPool,
}

impl Hub {
    /// mk, jo and an Admin, each signed in once (which emits their
    /// `Member First Seen`), then a clean recorder.
    async fn new(pool: PgPool) -> Self {
        let (router, recorder) = testing::router_recording(
            pool.clone(),
            clerk_with(&[
                ("user_mk", "mk", "mk@mail.example"),
                ("user_jo", "jo", "jo@mail.example"),
                ("user_admin", "boss", ADMIN_EMAIL),
            ]),
        );
        for user in ["user_mk", "user_jo", "user_admin"] {
            testing::send(&router, signed_in_get("/", user)).await;
        }
        assert_eq!(recorder.names(), ["Member First Seen"; 3]);
        recorder.clear();
        Self {
            router,
            recorder,
            pool,
        }
    }

    async fn id(&self, user: &str) -> Uuid {
        member::find_by_clerk_id(&self.pool, user)
            .await
            .unwrap()
            .unwrap()
            .id
    }

    async fn post(&self, path: &str, user: &str, form: &[(&str, &str)]) -> u16 {
        testing::send(&self.router, signed_in_post(path, user, form))
            .await
            .0
    }

    /// Writes a Suggestion about Pot as mk through the form.
    async fn suggestion(&self) -> i64 {
        self.post(
            "/suggestions/new",
            "user_mk",
            &[
                ("title", "Run Pot stacks on macOS"),
                ("body", "Because it would help."),
                ("project", "pot"),
            ],
        )
        .await;
        sqlx::query_scalar("SELECT max(id) FROM suggestions")
            .fetch_one(&self.pool)
            .await
            .unwrap()
    }

    /// The one event tracked since the last `take`, by `user`.
    async fn take(&self, user: &str) -> Event {
        let events = self.recorder.events();
        self.recorder.clear();
        assert_eq!(events.len(), 1, "{events:#?}");
        let (member, event) = events.into_iter().next().unwrap();
        assert_eq!(member, self.id(user).await, "userId is the Member id");
        event
    }

    fn nothing(&self) {
        assert_eq!(self.recorder.names(), Vec::<&str>::new());
    }
}

#[sqlx::test]
async fn member_first_seen_on_the_first_signed_in_request_only(pool: PgPool) {
    let (router, recorder) = testing::router_recording(
        pool.clone(),
        clerk_with(&[("user_mk", "mk", "mk@mail.example")]),
    );
    testing::send(&router, signed_in_get("/", "user_mk")).await;
    testing::send(&router, signed_in_get("/", "user_mk")).await;
    let events = recorder.events();
    assert_eq!(events.len(), 1);
    let mk = member::find_by_clerk_id(&pool, "user_mk")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(events[0].0, mk.id);
    assert_eq!(
        events[0].1.properties(),
        serde_json::json!({ "via": "sign_in" })
    );
}

#[sqlx::test]
async fn member_first_seen_from_the_clerk_webhook(pool: PgPool) {
    let (router, recorder) = testing::router_recording(pool.clone(), clerk_with(&[]));
    let body = r#"{"type":"user.created","object":"event","data":{"id":"user_new","username":"neo","primary_email_address_id":null,"email_addresses":[],"image_url":null,"updated_at":5}}"#;
    let now = testing::now();
    let signature =
        crate::auth::webhook::tests::sign(testing::WEBHOOK_SECRET, "msg_1", now, body.as_bytes());
    let request = crate::app::webhooks::clerk::tests::delivery(body, &signature, now);
    let (status, _, _) = testing::send(&router, request).await;
    assert_eq!(status, 200);
    let neo = member::find_by_clerk_id(&pool, "user_new")
        .await
        .unwrap()
        .unwrap();
    let events = recorder.events();
    assert_eq!(events.len(), 1, "{events:#?}");
    assert_eq!(events[0].0, neo.id);
    assert_eq!(
        events[0].1.properties(),
        serde_json::json!({ "via": "webhook" })
    );
    // The first signed-in request after it is not a second first sighting.
    recorder.clear();
    let (router, recorder) =
        testing::router_recording(pool, clerk_with(&[("user_new", "neo", "neo@mail.example")]));
    testing::send(&router, signed_in_get("/", "user_new")).await;
    assert_eq!(recorder.names(), Vec::<&str>::new());
}

#[sqlx::test]
async fn writing_and_editing_a_suggestion(pool: PgPool) {
    let hub = Hub::new(pool).await;
    let id = hub.suggestion().await;
    let Event::SuggestionCreated(created) = hub.take("user_mk").await else {
        panic!("not Suggestion Created");
    };
    assert_eq!(created.suggestion_id, id);
    assert_eq!(created.projects, ["pot"]);
    assert_eq!(created.nth, 1);
    assert_eq!(created.body_chars, "Because it would help.".len());

    // An edit that changes nothing emits nothing.
    let edit = format!("/suggestions/{id}/edit");
    let same = [
        ("title", "Run Pot stacks on macOS"),
        ("body", "Because it would help."),
        ("project", "pot"),
    ];
    hub.post(&edit, "user_mk", &same).await;
    hub.nothing();

    let changed = [
        ("title", "Run Pot stacks on macOS"),
        ("body", "Because it would help a lot."),
        ("project", "pot"),
        ("project", "rig"),
    ];
    hub.post(&edit, "user_admin", &changed).await;
    let Event::SuggestionEdited(edited) = hub.take("user_admin").await else {
        panic!("not Suggestion Edited");
    };
    assert_eq!(edited.projects, ["pot", "rig"]);
    assert!(edited.body_changed && edited.projects_changed && !edited.title_changed);
    assert!(!edited.by_author);
}

#[sqlx::test]
async fn setting_a_status(pool: PgPool) {
    let hub = Hub::new(pool).await;
    let id = hub.suggestion().await;
    hub.recorder.clear();
    let page = format!("/suggestions/{id}");
    hub.post(
        &page,
        "user_admin",
        &[("status", "shipped"), ("version", "0.4.0")],
    )
    .await;
    let Event::SuggestionStatusChanged(changed) = hub.take("user_admin").await else {
        panic!("not Suggestion Status Changed");
    };
    assert_eq!((changed.from, changed.to), ("open", "shipped"));
    assert_eq!(changed.shipped_version.as_deref(), Some("0.4.0"));

    // A Member may not; nothing is tracked.
    hub.post(&page, "user_jo", &[("status", "open")]).await;
    hub.nothing();
}

#[sqlx::test]
async fn giving_and_revoking_a_vote(pool: PgPool) {
    let hub = Hub::new(pool).await;
    let id = hub.suggestion().await;
    hub.recorder.clear();
    let vote = format!("/suggestions/{id}/vote");

    hub.post(&vote, "user_jo", &[("vote", "up")]).await;
    let Event::SuggestionVoted(given) = hub.take("user_jo").await else {
        panic!("not Suggestion Voted");
    };
    assert_eq!(
        (given.count_after, given.via, given.status),
        (1, "form", "open")
    );

    // Giving it twice changes nothing.
    hub.post(&vote, "user_jo", &[("vote", "up")]).await;
    hub.nothing();

    let mut request = signed_in_post(&vote, "user_jo", &[("vote", "revoke")]);
    request
        .headers_mut()
        .insert("accept", "application/json".parse().unwrap());
    testing::send(&hub.router, request).await;
    let Event::VoteRevoked(revoked) = hub.take("user_jo").await else {
        panic!("not Vote Revoked");
    };
    assert_eq!(
        (revoked.count_after, revoked.removed, revoked.via),
        (0, 1, "js")
    );

    hub.post(&vote, "user_jo", &[("vote", "revoke")]).await;
    hub.nothing();
}

#[sqlx::test]
async fn posting_and_voting_on_a_comment(pool: PgPool) {
    let hub = Hub::new(pool).await;
    let id = hub.suggestion().await;
    hub.recorder.clear();
    hub.post(
        &format!("/suggestions/{id}"),
        "user_jo",
        &[("intent", "comment"), ("body", "I would use it daily.")],
    )
    .await;
    let Event::CommentPosted(posted) = hub.take("user_jo").await else {
        panic!("not Comment Posted");
    };
    assert_eq!(posted.suggestion_id, id);
    assert!(!posted.reply && !posted.by_author);

    let score = format!("/comments/{}/score", posted.comment_id);
    hub.post(&score, "user_mk", &[("score", "up")]).await;
    let Event::CommentVoted(up) = hub.take("user_mk").await else {
        panic!("not Comment Voted");
    };
    assert_eq!((up.value, up.previous, up.score_after), ("up", "none", 1));

    // The same score again changes nothing.
    hub.post(&score, "user_mk", &[("score", "up")]).await;
    hub.nothing();

    hub.post(&score, "user_mk", &[("score", "none")]).await;
    let Event::CommentVoted(revoked) = hub.take("user_mk").await else {
        panic!("not Comment Voted");
    };
    assert_eq!(
        (revoked.value, revoked.previous, revoked.score_after),
        ("none", "up", 0)
    );

    // Nobody votes on their own Comment.
    hub.post(&score, "user_jo", &[("score", "up")]).await;
    hub.nothing();
}

#[sqlx::test]
async fn adding_an_upload(pool: PgPool) {
    let hub = Hub::new(pool).await;
    let image = png(40, 30);
    let (status, _, _) = testing::send(
        &hub.router,
        signed_in_multipart("/uploads", "user_mk", &[], &[("file", "a.png", &image)]),
    )
    .await;
    assert_eq!(status, 201);
    let Event::UploadAdded(added) = hub.take("user_mk").await else {
        panic!("not Upload Added");
    };
    assert_eq!(
        (
            added.content_type.as_str(),
            added.width,
            added.height,
            added.via
        ),
        ("image/png", 40, 30, "editor")
    );
    assert_eq!(added.input_bytes, i64::try_from(image.len()).unwrap());

    // A file that is not an image is refused, and not tracked.
    testing::send(
        &hub.router,
        signed_in_multipart("/uploads", "user_mk", &[], &[("file", "a.png", b"nope")]),
    )
    .await;
    hub.nothing();

    // Without JS the form carries the file: Upload Added, then the
    // Suggestion it went into.
    testing::send(
        &hub.router,
        signed_in_multipart(
            "/suggestions/new",
            "user_mk",
            &[("title", "Pictures"), ("body", "See."), ("project", "pot")],
            &[("images", "b.png", &image)],
        ),
    )
    .await;
    let names = hub.recorder.names();
    assert_eq!(names, ["Upload Added", "Suggestion Created"]);
    let events = hub.recorder.events();
    let (Event::UploadAdded(form), Event::SuggestionCreated(created)) =
        (&events[0].1, &events[1].1)
    else {
        panic!("{events:#?}");
    };
    assert_eq!(form.via, "form");
    assert_eq!(created.images, 1);
}

#[sqlx::test]
async fn reading_pages_emits_nothing(pool: PgPool) {
    let hub = Hub::new(pool).await;
    let id = hub.suggestion().await;
    hub.recorder.clear();
    for path in ["/", "/roadmap", &format!("/suggestions/{id}"), "/mine"] {
        testing::send(&hub.router, signed_in_get(path, "user_jo")).await;
    }
    let guest = Request::get("/").body(Body::default()).unwrap();
    testing::send(&hub.router, guest).await;
    hub.nothing();
}

#[sqlx::test]
async fn pages_load_the_page_view_script_only_with_a_write_key(pool: PgPool) {
    let hub = Hub::new(pool.clone()).await;
    let (_, body) = testing::get(&hub.router, "/").await;
    assert!(body.contains(&format!(r#"data-host="{}""#, testing::ANALYTICS_HOST)));
    assert!(body.contains(&format!(r#"data-write-key="{}""#, testing::ANALYTICS_KEY)));
    assert!(
        body.contains("slopkit-web-analytics"),
        "vendored SDK missing"
    );
    assert!(
        !body.contains("analytics.slopkit.dev/sdk.js"),
        "SDK must come from the hub"
    );

    let (_, body) = testing::get(&testing::router(pool), "/").await;
    assert!(!body.contains("data-write-key"));
    assert!(!body.contains("slopkit-web-analytics"));
}
