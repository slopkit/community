//! Helpers for tests that drive the router in-process.

use http_body_util::BodyExt as _;
use sqlx::PgPool;
use topcoat::{
    asset::AssetBundle,
    router::{Body, Router, request::Request, response::Response},
};

use crate::{app, config::Config};

/// The router over `pool`, with the asset bundle that `topcoat asset bundle`
/// wrote for the dev profile: `$COMMUNITY_TEST_ASSETS`, else
/// `$CARGO_TARGET_DIR/debug/assets`, else `target/debug/assets`.
pub fn router(pool: PgPool) -> Router {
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
            },
        },
        assets,
    )
}

/// Sends a GET and returns the status and body text.
pub async fn get(router: &Router, path: &str) -> (u16, String) {
    let request = Request::get(path).body(Body::default()).unwrap();
    read(router.handle(request).await).await
}

/// Reads a response into its status and body text.
pub async fn read(response: Response) -> (u16, String) {
    let status = response.status().as_u16();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    (status, String::from_utf8_lossy(&bytes).into_owned())
}
