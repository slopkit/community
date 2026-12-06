//! The hub's own release channel (cram). The cram release job commits one
//! pointer file per version and per channel to `.well-known/cram/`; `build.rs`
//! embeds them, and the hub serves them where installed binaries look for
//! updates:
//!
//! - `GET /.well-known/cram/channels/{name}` and `…/versions/{version}`: the
//!   release binary's URL in the package registry, one line of `text/plain`.
//!   The cram runtime (`community update`) follows it.
//! - `GET /install.sh`: the installer, which follows the same pointers.

use topcoat::{
    Result,
    context::Cx,
    router::{StatusCode, header, path_param, response::Response, route},
};

/// `(kind/name, url)` for every pointer file, sorted.
const POINTERS: &[(&str, &str)] = include!(concat!(env!("OUT_DIR"), "/cram_pointers.rs"));

const INSTALL_SH: &str = include_str!("../install.sh");

path_param!(kind);
path_param!(name);

/// The release URL a channel or version points at.
pub fn pointer(kind: &str, name: &str) -> Option<&'static str> {
    if !matches!(kind, "channels" | "versions") {
        return None;
    }
    POINTERS
        .iter()
        .find(|(path, _)| path.split_once('/') == Some((kind, name)))
        .map(|(_, url)| *url)
}

fn text(status: StatusCode, body: String, cache: &'static str) -> Result<Response> {
    Ok(Response::builder()
        .status(status)
        .header(header::CONTENT_TYPE, "text/plain; charset=utf-8")
        .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff")
        .header(header::CACHE_CONTROL, cache)
        .body(body.into())?)
}

/// One pointer, or 404. Channels move, so they are cached only briefly.
#[route(GET "/.well-known/cram/{kind}/{name}")]
pub async fn cram_pointer(cx: &Cx) -> Result<Response> {
    match pointer(kind(cx), name(cx)) {
        Some(url) => text(StatusCode::OK, format!("{url}\n"), "public, max-age=60"),
        None => text(
            StatusCode::NOT_FOUND,
            "no such channel or version\n".to_owned(),
            "no-store",
        ),
    }
}

/// The installer: `curl -fsSL https://community.slopkit.dev/install.sh | sh`.
#[route(GET "/install.sh")]
pub async fn install_sh(cx: &Cx) -> Result<Response> {
    let _ = cx;
    text(StatusCode::OK, INSTALL_SH.to_owned(), "public, max-age=300")
}

#[cfg(test)]
mod tests {
    use sqlx::PgPool;

    use super::{POINTERS, pointer};
    use crate::testing;

    #[test]
    fn only_channels_and_versions_resolve() {
        assert_eq!(pointer("other", "stable"), None);
        assert_eq!(pointer("channels", "no-such-channel"), None);
        for (path, url) in POINTERS {
            let (kind, name) = path.split_once('/').unwrap();
            assert_eq!(pointer(kind, name), Some(*url));
        }
    }

    #[sqlx::test]
    async fn serves_the_installer_and_404s_unknown_pointers(pool: PgPool) {
        let router = testing::router(pool);
        let (status, body) = testing::get(&router, "/install.sh").await;
        assert_eq!(status, 200);
        assert!(body.starts_with("#!/usr/bin/env sh"), "{body}");
        assert!(body.contains("community.slopkit.dev/.well-known/cram"));

        let (status, _) = testing::get(&router, "/.well-known/cram/channels/no-such-channel").await;
        assert_eq!(status, 404);
        let (status, _) = testing::get(&router, "/.well-known/cram/other/stable").await;
        assert_eq!(status, 404);
    }

    #[sqlx::test]
    async fn serves_each_pointer_as_one_line(pool: PgPool) {
        let router = testing::router(pool);
        for (path, url) in POINTERS {
            let (status, body) = testing::get(&router, &format!("/.well-known/cram/{path}")).await;
            assert_eq!((status, body.as_str()), (200, format!("{url}\n").as_str()));
        }
    }
}
