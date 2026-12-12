//! Helpers for tests that drive the router in-process.

use http_body_util::BodyExt as _;
use sqlx::PgPool;
use topcoat::{
    asset::AssetBundle,
    router::{Body, Router, request::Request, response::Response},
};

use std::sync::Arc;

use url::Url;

pub(crate) use crate::auth::session::tests::{FakeClerk, now, token};
pub(crate) use crate::changelog::tests::FakeGitLab;
use crate::{
    analytics::{Analytics, Recorder},
    app,
    auth::{
        clerk::ClerkConfig,
        session::tests::{DEV_KEY, ORIGIN},
    },
    changelog::Changelogs,
    chat::Timelines,
    config::{AnalyticsConfig, Config},
    matrix::Rooms,
    upload::{Store, Uploads, store::Memory},
};

/// Members with this address become Admins in the test router.
pub(crate) const ADMIN_EMAIL: &str = "admin@mail.example";

/// The webhook signing secret the test router uses.
pub(crate) use crate::auth::webhook::tests::SECRET as WEBHOOK_SECRET;

/// The router over `pool`, with the asset bundle that `topcoat asset bundle`
/// wrote for the dev profile: `$COMMUNITY_TEST_ASSETS`, else
/// `$CARGO_TARGET_DIR/debug/assets`, else `target/debug/assets`.
pub(crate) fn router(pool: PgPool) -> Router {
    router_with(pool, FakeClerk::default())
}

/// The router over `pool`, with `clerk` standing in for Clerk's servers.
pub(crate) fn router_with(pool: PgPool, clerk: FakeClerk) -> Router {
    router_with_rooms(pool, clerk, Rooms(None))
}

/// The router over `pool`, with `clerk` for Clerk and `rooms` for Matrix
/// (`matrix::fake::FakeHomeserver` in tests).
pub(crate) fn router_with_rooms(pool: PgPool, clerk: FakeClerk, rooms: Rooms) -> Router {
    router_with_all(pool, clerk, rooms, Arc::new(Timelines::new(None)))
}

/// The router with the chat timelines given too.
pub(crate) fn router_with_all(
    pool: PgPool,
    clerk: FakeClerk,
    rooms: Rooms,
    timelines: Arc<Timelines>,
) -> Router {
    let store: Arc<dyn Store> = Arc::new(Memory::default());
    router_with_everything(
        pool,
        clerk,
        rooms,
        timelines,
        Uploads(Some(store)),
        FakeGitLab::default(),
    )
}

/// The router with the Upload store given: `uploads` is usually
/// `Uploads(Some(Arc::new(Memory::default())))`, kept to look inside.
pub(crate) fn router_with_uploads(
    pool: PgPool,
    clerk: FakeClerk,
    rooms: Rooms,
    uploads: Uploads,
) -> Router {
    router_with_everything(
        pool,
        clerk,
        rooms,
        Arc::new(Timelines::new(None)),
        uploads,
        FakeGitLab::default(),
    )
}

/// The router over `pool`, with `clerk` for Clerk and `gitlab` for GitLab.
pub(crate) fn router_with_gitlab(pool: PgPool, clerk: FakeClerk, gitlab: FakeGitLab) -> Router {
    let store: Arc<dyn Store> = Arc::new(Memory::default());
    router_with_everything(
        pool,
        clerk,
        Rooms(None),
        Arc::new(Timelines::new(None)),
        Uploads(Some(store)),
        gitlab,
    )
}

/// The router with every stand-in given.
pub(crate) fn router_with_everything(
    pool: PgPool,
    clerk: FakeClerk,
    rooms: Rooms,
    timelines: Arc<Timelines>,
    uploads: Uploads,
    gitlab: FakeGitLab,
) -> Router {
    build(
        pool,
        clerk,
        rooms,
        timelines,
        uploads,
        gitlab,
        (Analytics::off(), None),
    )
}

/// The collector [`router_recording`] configures, for the page-view script.
pub(crate) const ANALYTICS_HOST: &str = "https://analytics.example";
pub(crate) const ANALYTICS_KEY: &str = "wk_test";

/// The router with `clerk` for Clerk, an in-memory Upload store, and a
/// [`Recorder`] that keeps every analytics event the requests track.
pub(crate) fn router_recording(pool: PgPool, clerk: FakeClerk) -> (Router, Arc<Recorder>) {
    let recorder = Arc::new(Recorder::default());
    let store: Arc<dyn Store> = Arc::new(Memory::default());
    let router = build(
        pool,
        clerk,
        Rooms(None),
        Arc::new(Timelines::new(None)),
        Uploads(Some(store)),
        FakeGitLab::default(),
        (
            Analytics::new(recorder.clone()),
            Some(AnalyticsConfig {
                host: ANALYTICS_HOST.to_owned(),
                write_key: ANALYTICS_KEY.to_owned(),
            }),
        ),
    );
    (router, recorder)
}

fn build(
    pool: PgPool,
    clerk: FakeClerk,
    rooms: Rooms,
    timelines: Arc<Timelines>,
    uploads: Uploads,
    gitlab: FakeGitLab,
    (analytics, collector): (Analytics, Option<AnalyticsConfig>),
) -> Router {
    let dir = std::env::var("COMMUNITY_TEST_ASSETS").unwrap_or_else(|_| {
        let target = std::env::var("CARGO_TARGET_DIR")
            .unwrap_or_else(|_| concat!(env!("CARGO_MANIFEST_DIR"), "/target").to_owned());
        format!("{target}/debug/assets")
    });
    let assets = AssetBundle::load_dir(&dir)
        .unwrap_or_else(|e| panic!("no asset bundle in {dir} ({e}); run `topcoat asset bundle`"));
    app::router(
        app::State {
            pool,
            config: Config {
                database_url: String::new(),
                public_url: Url::parse(ORIGIN).unwrap(),
                clerk: ClerkConfig::new(DEV_KEY, "sk_test_x", Some(WEBHOOK_SECRET.to_owned()))
                    .unwrap(),
                admin_emails: vec![ADMIN_EMAIL.to_owned()],
                matrix: None,
                s3: None,
                analytics: collector,
                api_keys: crate::api_key::Signer::new(crate::api_key::tests::SECRET, ORIGIN),
            },
            backend: Arc::new(clerk),
            rooms,
            timelines,
            uploads,
            changelogs: Changelogs::new(Arc::new(gitlab)),
            analytics,
        },
        assets,
    )
}

/// A browser page load of `path` carrying a valid session for `user_id`.
pub(crate) fn signed_in_get(path: &str, user_id: &str) -> Request {
    let now = now();
    Request::get(path)
        .header(
            "cookie",
            format!(
                "__session={}; __client_uat={}",
                token(user_id, now - 5),
                now - 100
            ),
        )
        .header("sec-fetch-dest", "document")
        .body(Body::default())
        .unwrap()
}

/// A same-site form post to `path` carrying a valid session for `user_id`.
pub(crate) fn signed_in_post(path: &str, user_id: &str, form: &[(&str, &str)]) -> Request {
    let now = now();
    let body = url::form_urlencoded::Serializer::new(String::new())
        .extend_pairs(form)
        .finish();
    Request::post(path)
        .header(
            "cookie",
            format!(
                "__session={}; __client_uat={}",
                token(user_id, now - 5),
                now - 100
            ),
        )
        .header("content-type", "application/x-www-form-urlencoded")
        .header("origin", ORIGIN)
        .header("sec-fetch-site", "same-origin")
        .body(Body::from(body))
        .unwrap()
}

/// A same-site multipart post to `path` carrying a valid session for
/// `user_id`: the text `fields`, then each `(field, file name, bytes)` file.
pub(crate) fn signed_in_multipart(
    path: &str,
    user_id: &str,
    fields: &[(&str, &str)],
    files: &[(&str, &str, &[u8])],
) -> Request {
    const BOUNDARY: &str = "----hubtestboundary7MA4YWxkTrZu0gW";
    let now = now();
    let mut body = Vec::new();
    for (name, value) in fields {
        body.extend_from_slice(
            format!(
                "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n"
            )
            .as_bytes(),
        );
    }
    for (name, file_name, bytes) in files {
        body.extend_from_slice(
            format!(
                "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"{name}\"; filename=\"{file_name}\"\r\nContent-Type: image/png\r\n\r\n"
            )
            .as_bytes(),
        );
        body.extend_from_slice(bytes);
        body.extend_from_slice(b"\r\n");
    }
    body.extend_from_slice(format!("--{BOUNDARY}--\r\n").as_bytes());
    Request::post(path)
        .header(
            "cookie",
            format!(
                "__session={}; __client_uat={}",
                token(user_id, now - 5),
                now - 100
            ),
        )
        .header(
            "content-type",
            format!("multipart/form-data; boundary={BOUNDARY}"),
        )
        .header("accept", "application/json")
        .header("origin", ORIGIN)
        .header("sec-fetch-site", "same-origin")
        .body(Body::from(body))
        .unwrap()
}

/// A GET of `path` with the given request headers and no session.
pub(crate) fn get_with(path: &str, headers: &[(&str, &str)]) -> Request {
    let mut request = Request::get(path);
    for (name, value) in headers {
        request = request.header(*name, *value);
    }
    request.body(Body::default()).unwrap()
}

/// A Clerk stand-in that knows one user per `(user_id, username, email)`.
pub(crate) fn clerk_with(users: &[(&str, &str, &str)]) -> FakeClerk {
    let mut clerk = FakeClerk::default();
    for (id, username, email) in users {
        clerk.users.insert(
            (*id).into(),
            crate::auth::backend::ClerkUser {
                id: (*id).into(),
                username: Some((*username).into()),
                email: Some((*email).into()),
                image_url: None,
                updated_at: 1,
            },
        );
    }
    clerk
}

/// Sends `request` and returns the status, the `Location` header and the body.
pub(crate) async fn send(router: &Router, request: Request) -> (u16, Option<String>, String) {
    let response = router.handle(request).await;
    let location = response
        .headers()
        .get("location")
        .and_then(|value| value.to_str().ok())
        .map(str::to_owned);
    let (status, body) = read(response).await;
    (status, location, body)
}

/// Sends a GET and returns the status and body text.
pub(crate) async fn get(router: &Router, path: &str) -> (u16, String) {
    let request = Request::get(path).body(Body::default()).unwrap();
    read(router.handle(request).await).await
}

/// Reads a response into its status and body text.
pub(crate) async fn read(response: Response) -> (u16, String) {
    let status = response.status().as_u16();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    (status, String::from_utf8_lossy(&bytes).into_owned())
}
