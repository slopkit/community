//! `GET /uploads/{name}`: one Upload, read from the bucket (which is not
//! public) and served by the hub to its own pages only.
//!
//! - **No hotlinking:** a request another site makes is refused. Browsers
//!   say who asks in `Sec-Fetch-Site`: `same-origin` (the hub's pages) and
//!   `none` (opened directly) are served, anything else is 403. Without the
//!   header, a `Referer` from another origin is refused; no `Referer` at all
//!   is served. `Cross-Origin-Resource-Policy: same-origin` makes browsers
//!   enforce the same.
//! - **Caching:** an Upload never changes, so it is cached for a year, but
//!   `private`: a shared cache must not answer another site's request.
//! - **Sniffing:** the stored type is sent with `nosniff`, and a CSP that
//!   allows nothing, in case the file is ever opened as a document.

use topcoat::{
    Result,
    context::{Cx, context},
    router::{
        Body, HeaderMap, HeaderValue, StatusCode, header, module_param, request::headers,
        response::Response, route,
    },
};
use url::Url;

use crate::{
    config::Config,
    db::db,
    upload::{self, parse_name},
};

module_param!(pub name);

/// Whether the request comes from the hub itself (or nobody), going by
/// `Sec-Fetch-Site`, else by `Referer`.
pub fn same_site(headers: &HeaderMap, public_url: &Url) -> bool {
    let value = |name: header::HeaderName| headers.get(name).and_then(|v| v.to_str().ok());
    match value(header::HeaderName::from_static("sec-fetch-site")) {
        Some(site) => matches!(site.trim(), "same-origin" | "none"),
        None => match value(header::REFERER) {
            None => true,
            Some(referer) => Url::parse(referer).is_ok_and(|r| r.origin() == public_url.origin()),
        },
    }
}

fn plain(status: StatusCode, text: &'static str) -> Result<Response> {
    Ok(Response::builder()
        .status(status)
        .header(header::CONTENT_TYPE, "text/plain; charset=utf-8")
        .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff")
        .header(header::CACHE_CONTROL, "no-store")
        .body(Body::from(text))?)
}

#[route(GET)]
async fn upload_file(cx: &Cx) -> Result<Response> {
    if !same_site(headers(cx), &context::<Config>(cx).public_url) {
        return plain(
            StatusCode::FORBIDDEN,
            "Images on SlopKit Community are only shown on its own pages.",
        );
    }
    let not_found = || plain(StatusCode::NOT_FOUND, "No such image.");
    let Some((id, kind)) = parse_name(name(cx)) else {
        return not_found();
    };
    let Some(found) = upload::find(db(cx), id).await? else {
        return not_found();
    };
    if found.kind() != kind {
        return not_found();
    }
    let Some(store) = upload::store(cx) else {
        return not_found();
    };
    let bytes = match store.get(&found.key()).await {
        Ok(Some(bytes)) => bytes,
        Ok(None) => return not_found(),
        Err(error) => {
            tracing::error!(error = %format!("{error:#}"), %id, "could not read an upload");
            return plain(StatusCode::BAD_GATEWAY, "The image could not be loaded.");
        }
    };
    Ok(Response::builder()
        .header(header::CONTENT_TYPE, HeaderValue::from_static(kind.mime()))
        .header(header::CONTENT_LENGTH, bytes.len())
        .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff")
        .header(
            header::CACHE_CONTROL,
            "private, max-age=31536000, immutable",
        )
        .header(header::ETAG, format!("\"{}\"", found.sha256))
        .header("cross-origin-resource-policy", "same-origin")
        .header(
            header::CONTENT_SECURITY_POLICY,
            "default-src 'none'; sandbox",
        )
        .body(Body::from(bytes))?)
}
