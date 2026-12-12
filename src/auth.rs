//! Who is making a request (ADR 0002): Clerk owns identity, the hub verifies
//! Clerk's session token on every request and keeps a Member row per person.
//!
//! - [`session`] decides from the request's cookies, sending page loads
//!   through Clerk's handshake when the token needs refreshing.
//! - [`authentication`] is the root layer that runs it and puts the
//!   [`Session`] into the request context.
//! - [`signed_in`] reads it back; [`crate::member::current_member`] turns it
//!   into the Member.
//! - [`webhook`] verifies Clerk's webhooks, which keep Member rows current.
//!
//! The JSON API under [`API_PREFIX`] is the exception: it never reads
//! cookies. A request there is a Guest, or carries an API key as
//! `Authorization: Bearer <key>` and acts as its Member with its scopes
//! ([`crate::api_key`]).

pub mod backend;
pub mod clerk;
pub mod session;
pub mod webhook;

use std::collections::HashMap;

use topcoat::{
    Result,
    context::{Cx, context, try_context},
    router::{
        Body, HeaderValue, Next, StatusCode, header,
        request::{headers, method, uri},
        response::Response,
    },
};
use url::Url;

pub use self::session::Session;
use self::{
    backend::Backend,
    session::{Outcome, RequestFacts, authenticate},
};
use crate::{api_key, config::Config, db::db};

/// The signed-in person's session, or `None` for a Guest.
pub fn signed_in(cx: &Cx) -> Option<&Session> {
    try_context::<Session>(cx)
}

/// The Clerk backend in the request context.
pub fn clerk_backend(cx: &Cx) -> &Backend {
    context::<Backend>(cx)
}

/// Runs [`authenticate`] for the request: a signed-in request continues with
/// its [`Session`] in the context, a signed-out one without, and a handshake
/// answers with its redirect straight away. If Clerk cannot be reached the
/// request continues as a Guest.
pub async fn authentication(cx: &Cx, body: Body, next: Next<'_>) -> Result<Response> {
    let config = context::<Config>(cx);
    if is_api(uri(cx).path()) {
        return match bearer(cx) {
            None => next.run(cx, body).await,
            Some(Err(())) => Ok(unauthorized(
                "Send the API key as Authorization: Bearer <key>.",
            )),
            Some(Ok(token)) => {
                let token = token.to_owned();
                match api_key::verify(db(cx), &config.api_keys, &token).await {
                    Ok(Ok(key)) => next.run(&cx.with(key), body).await,
                    Ok(Err(invalid)) => Ok(unauthorized(&invalid.to_string())),
                    Err(error) => Err(topcoat::Error::msg(format!("{error:#}"))),
                }
            }
        };
    }
    let facts = request_facts(cx, &config.public_url);
    let outcome = authenticate(
        &config.clerk,
        &[config.origin()],
        clerk_backend(cx).as_ref(),
        &facts,
        chrono::Utc::now().timestamp(),
    )
    .await;

    match outcome {
        Ok(Outcome::SignedIn(session)) => next.run(&cx.with(session), body).await,
        Ok(Outcome::SignedOut) => next.run(cx, body).await,
        Ok(Outcome::Redirect {
            location,
            set_cookies,
        }) => Ok(redirect(&location, &set_cookies)),
        Err(error) => {
            tracing::warn!(error = %format!("{error:#}"), "Clerk authentication failed; continuing as a Guest");
            next.run(cx, body).await
        }
    }
}

/// Where the JSON API lives. Requests under it are authenticated by API key
/// only, so a browser's session cookie can never act there.
pub const API_PREFIX: &str = "/api/";

fn is_api(path: &str) -> bool {
    path.starts_with(API_PREFIX) || path == API_PREFIX.trim_end_matches('/')
}

/// The API key the request carries: `None` without an `Authorization`
/// header, `Err` when there is one that is not `Bearer <token>`.
fn bearer(cx: &Cx) -> Option<std::result::Result<&str, ()>> {
    let value = headers(cx).get(header::AUTHORIZATION)?;
    let value = value.to_str().map_err(|_| ());
    Some(value.and_then(|value| {
        let (scheme, token) = value.trim().split_once(' ').ok_or(())?;
        let token = token.trim();
        if scheme.eq_ignore_ascii_case("bearer") && !token.is_empty() {
            Ok(token)
        } else {
            Err(())
        }
    }))
}

/// `401` with a JSON error and the Bearer challenge (RFC 6750).
pub fn unauthorized(message: &str) -> Response {
    let body = serde_json::json!({ "error": message }).to_string();
    let mut response = Response::new(Body::from(body));
    *response.status_mut() = StatusCode::UNAUTHORIZED;
    let headers = response.headers_mut();
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/json"),
    );
    headers.insert(
        header::WWW_AUTHENTICATE,
        HeaderValue::from_static(r#"Bearer realm="mob", error="invalid_token""#),
    );
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    response
}

fn request_facts(cx: &Cx, public_url: &Url) -> RequestFacts {
    let headers = headers(cx);
    let header_str = |name: header::HeaderName| {
        headers
            .get(name)
            .and_then(|value| value.to_str().ok())
            .map(str::to_owned)
    };
    let path = uri(cx).path_and_query().map_or("/", |pq| pq.as_str());
    let url = public_url.join(path).unwrap_or_else(|_| public_url.clone());
    RequestFacts {
        is_get: method(cx) == topcoat::router::Method::GET,
        url,
        cookies: parse_cookies(headers.get_all(header::COOKIE).iter()),
        sec_fetch_dest: header_str(header::HeaderName::from_static("sec-fetch-dest")),
        accept: header_str(header::ACCEPT),
    }
}

/// Reads every `Cookie` header into a name → value map (first one wins).
fn parse_cookies<'a>(values: impl Iterator<Item = &'a HeaderValue>) -> HashMap<String, String> {
    let mut cookies = HashMap::new();
    for value in values.filter_map(|value| value.to_str().ok()) {
        for pair in value.split(';') {
            if let Some((name, value)) = pair.trim().split_once('=') {
                cookies
                    .entry(name.trim().to_owned())
                    .or_insert_with(|| value.trim().trim_matches('"').to_owned());
            }
        }
    }
    cookies
}

fn redirect(location: &str, set_cookies: &[String]) -> Response {
    let mut response = Response::new(Body::empty());
    *response.status_mut() = StatusCode::TEMPORARY_REDIRECT;
    let headers = response.headers_mut();
    if let Ok(value) = HeaderValue::from_str(location) {
        headers.insert(header::LOCATION, value);
    }
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    for cookie in set_cookies {
        if let Ok(value) = HeaderValue::from_str(cookie) {
            headers.append(header::SET_COOKIE, value);
        }
    }
    response
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cookies_parse_from_every_header() {
        let a = HeaderValue::from_static("__session=abc; __client_uat=17");
        let b = HeaderValue::from_static("theme=\"dark\"; __session=ignored");
        let cookies = parse_cookies([&a, &b].into_iter());
        assert_eq!(cookies["__session"], "abc");
        assert_eq!(cookies["__client_uat"], "17");
        assert_eq!(cookies["theme"], "dark");
    }
}
