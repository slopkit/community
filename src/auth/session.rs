//! Decides who a request comes from, the way Clerk's own backend SDK does.
//!
//! clerk-js keeps a short-lived session token in the `__session` cookie and
//! the time of the client's last sign-in or sign-out in `__client_uat`. The
//! hub verifies the token against the instance's JWKS. When the two cookies
//! disagree or the token has expired, a page load is sent through Clerk's
//! handshake, which comes back with fresh cookies under a one-time nonce.

use std::collections::HashMap;

use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use clerk_rs::validators::authorizer::validate_jwt_with_key;
use serde::Deserialize;
use url::Url;

use super::{
    backend::ClerkBackend,
    clerk::{ClerkConfig, InstanceKind},
};

pub const SESSION_COOKIE: &str = "__session";
pub const CLIENT_UAT_COOKIE: &str = "__client_uat";
pub const DEV_BROWSER: &str = "__clerk_db_jwt";
pub const HANDSHAKE_NONCE: &str = "__clerk_handshake_nonce";
pub const HANDSHAKE_TOKEN: &str = "__clerk_handshake";
pub const HANDSHAKE_HELP: &str = "__clerk_help";
/// Query parameters the handshake adds, removed before the URL is reused.
const HANDSHAKE_PARAMS: [&str; 4] = [
    HANDSHAKE_NONCE,
    HANDSHAKE_TOKEN,
    HANDSHAKE_HELP,
    DEV_BROWSER,
];
pub const REDIRECT_COUNT_COOKIE: &str = "__clerk_redirect_count";
/// The Backend API version the handshake is asked to speak.
pub const API_VERSION: &str = "2026-05-12";
/// More handshakes than this within two seconds is a loop; stop and sign out.
const MAX_HANDSHAKE_REDIRECTS: u32 = 3;

/// The verified session: who is signed in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Session {
    /// The Clerk user id (`user_…`).
    pub user_id: String,
    /// The Clerk session id (`sess_…`).
    pub session_id: Option<String>,
}

/// What the request carries that matters for authentication.
#[derive(Clone, Debug)]
pub struct RequestFacts {
    pub is_get: bool,
    /// The request's public URL (scheme and host as the browser sees them).
    pub url: Url,
    pub cookies: HashMap<String, String>,
    pub sec_fetch_dest: Option<String>,
    pub accept: Option<String>,
}

impl RequestFacts {
    /// Only a page load may be redirected through the handshake; a `fetch`
    /// or a form post cannot follow it back.
    fn is_document_request(&self) -> bool {
        if !self.is_get {
            return false;
        }
        match self.sec_fetch_dest.as_deref() {
            Some("document" | "iframe") => true,
            Some(_) => false,
            None => self
                .accept
                .as_deref()
                .is_some_and(|accept| accept.starts_with("text/html")),
        }
    }

    fn query(&self, name: &str) -> Option<String> {
        self.url
            .query_pairs()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.into_owned())
    }
}

/// The result of [`authenticate`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    SignedIn(Session),
    SignedOut,
    /// Answer with a temporary redirect, setting these cookies, and stop.
    Redirect {
        location: String,
        set_cookies: Vec<String>,
    },
}

/// Why a request goes through the handshake; Clerk logs it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Reason {
    ClientUatWithoutSessionToken,
    SessionTokenWithoutClientUat,
    SessionTokenExpired,
    SessionTokenNotActiveYet,
    SessionTokenIatBeforeClientUat,
    UnknownSigningKey,
    DevBrowserSync,
}

impl Reason {
    const fn as_str(self) -> &'static str {
        match self {
            Self::ClientUatWithoutSessionToken => "client-uat-but-no-session-token",
            Self::SessionTokenWithoutClientUat => "session-token-but-no-client-uat",
            Self::SessionTokenExpired => "session-token-expired",
            Self::SessionTokenNotActiveYet => "session-token-nbf",
            Self::SessionTokenIatBeforeClientUat => "session-token-iat-before-client-uat",
            Self::UnknownSigningKey => "jwk-kid-mismatch",
            Self::DevBrowserSync => "dev-browser-sync",
        }
    }
}

/// The claims read before the signature is checked, to tell an expired
/// token (refresh it) from a forged one (ignore it).
#[derive(Deserialize)]
struct UnverifiedClaims {
    exp: i64,
    #[serde(default)]
    nbf: Option<i64>,
    #[serde(default)]
    iat: i64,
}

#[derive(Deserialize)]
struct UnverifiedHeader {
    kid: Option<String>,
}

/// Leeway for clocks that disagree by a few seconds.
const CLOCK_SKEW: i64 = 5;

/// Decides who `request` comes from. `authorized_parties` are the origins
/// whose session tokens the hub accepts (the token's `azp`); `now` is Unix
/// seconds.
pub async fn authenticate(
    config: &ClerkConfig,
    authorized_parties: &[String],
    backend: &dyn ClerkBackend,
    request: &RequestFacts,
    now: i64,
) -> anyhow::Result<Outcome> {
    if let Some(outcome) = handshake_return(backend, request).await? {
        return Ok(outcome);
    }

    if config.kind == InstanceKind::Development && request.query(DEV_BROWSER).is_some() {
        return Ok(handshake(config, request, Reason::DevBrowserSync, None));
    }

    let session_token = cookie(config, request, SESSION_COOKIE);
    let client_uat: i64 = cookie(config, request, CLIENT_UAT_COOKIE)
        .and_then(|value| value.parse().ok())
        .unwrap_or(0);

    let token = match (session_token, client_uat > 0) {
        (None, false) => return Ok(Outcome::SignedOut),
        (None, true) => {
            return Ok(handshake(
                config,
                request,
                Reason::ClientUatWithoutSessionToken,
                None,
            ));
        }
        (Some(token), false) => {
            return Ok(handshake(
                config,
                request,
                Reason::SessionTokenWithoutClientUat,
                Some(&token),
            ));
        }
        (Some(token), true) => token,
    };

    let Some((header, claims)) = peek(&token) else {
        return Ok(Outcome::SignedOut);
    };
    if claims.iat < client_uat {
        return Ok(handshake(
            config,
            request,
            Reason::SessionTokenIatBeforeClientUat,
            Some(&token),
        ));
    }
    if claims.exp <= now {
        return Ok(handshake(
            config,
            request,
            Reason::SessionTokenExpired,
            Some(&token),
        ));
    }
    if claims.nbf.is_some_and(|nbf| nbf > now + CLOCK_SKEW) {
        return Ok(handshake(
            config,
            request,
            Reason::SessionTokenNotActiveYet,
            Some(&token),
        ));
    }

    let Some(kid) = header.kid else {
        return Ok(Outcome::SignedOut);
    };
    let Some(key) = backend.signing_key(&kid).await? else {
        return Ok(handshake(
            config,
            request,
            Reason::UnknownSigningKey,
            Some(&token),
        ));
    };
    let Ok(verified) = validate_jwt_with_key(&token, &key) else {
        return Ok(Outcome::SignedOut);
    };

    if verified.iss != config.frontend_api_url() {
        return Ok(Outcome::SignedOut);
    }
    if let Some(azp) = &verified.azp
        && !authorized_parties.iter().any(|party| party == azp)
    {
        return Ok(Outcome::SignedOut);
    }

    Ok(Outcome::SignedIn(Session {
        user_id: verified.sub,
        session_id: verified.sid,
    }))
}

/// Back from the handshake: set its cookies and reload without its query
/// parameters. `None` when the request is not a handshake return.
async fn handshake_return(
    backend: &dyn ClerkBackend,
    request: &RequestFacts,
) -> anyhow::Result<Option<Outcome>> {
    // Production instances send a nonce to redeem through the Backend API.
    if let Some(nonce) = request
        .query(HANDSHAKE_NONCE)
        .or_else(|| request.cookies.get(HANDSHAKE_NONCE).cloned())
    {
        let mut set_cookies = backend.handshake_payload(&nonce).await?;
        set_cookies.push(expire(HANDSHAKE_NONCE));
        return Ok(Some(Outcome::Redirect {
            location: without_params(&request.url, &HANDSHAKE_PARAMS),
            set_cookies,
        }));
    }

    // Development instances answer with the cookies in a signed token instead.
    if let Some(token) = request
        .query(HANDSHAKE_TOKEN)
        .or_else(|| request.cookies.get(HANDSHAKE_TOKEN).cloned())
    {
        let mut set_cookies = match handshake_directives(backend, &token).await {
            Ok(directives) => directives,
            Err(error) => {
                tracing::warn!(error = %format!("{error:#}"), "ignored a Clerk handshake token");
                Vec::new()
            }
        };
        set_cookies.push(expire(HANDSHAKE_TOKEN));
        return Ok(Some(Outcome::Redirect {
            location: without_params(&request.url, &HANDSHAKE_PARAMS),
            set_cookies,
        }));
    }
    Ok(None)
}

#[derive(Deserialize)]
struct HandshakeClaims {
    handshake: Vec<String>,
}

/// The `Set-Cookie` directives in a handshake token, once its signature
/// checks out against the instance's JWKS.
async fn handshake_directives(
    backend: &dyn ClerkBackend,
    token: &str,
) -> anyhow::Result<Vec<String>> {
    let kid = jsonwebtoken::decode_header(token)?
        .kid
        .ok_or_else(|| anyhow::anyhow!("the handshake token names no key"))?;
    let key = backend
        .signing_key(&kid)
        .await?
        .ok_or_else(|| anyhow::anyhow!("the handshake token's key {kid} is not in the JWKS"))?;
    let decoding = jsonwebtoken::DecodingKey::from_rsa_components(&key.n, &key.e)?;
    let mut validation = jsonwebtoken::Validation::new(jsonwebtoken::Algorithm::RS256);
    validation.required_spec_claims.clear();
    validation.validate_exp = false;
    let claims = jsonwebtoken::decode::<HandshakeClaims>(token, &decoding, &validation)?.claims;
    Ok(claims.handshake)
}

/// Reads cookie `name`, preferring the instance's suffixed copy.
fn cookie(config: &ClerkConfig, request: &RequestFacts, name: &str) -> Option<String> {
    request
        .cookies
        .get(&config.suffixed(name))
        .or_else(|| request.cookies.get(name))
        .filter(|value| !value.is_empty())
        .cloned()
}

fn peek(token: &str) -> Option<(UnverifiedHeader, UnverifiedClaims)> {
    let mut parts = token.split('.');
    let (Some(header), Some(payload), Some(_), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return None;
    };
    let header = serde_json::from_slice(&URL_SAFE_NO_PAD.decode(header).ok()?).ok()?;
    let claims = serde_json::from_slice(&URL_SAFE_NO_PAD.decode(payload).ok()?).ok()?;
    Some((header, claims))
}

/// Sends a page load through Clerk's handshake, or treats any other request
/// as signed out. Stops after a few rounds in case the handshake loops.
fn handshake(
    config: &ClerkConfig,
    request: &RequestFacts,
    reason: Reason,
    session_token: Option<&str>,
) -> Outcome {
    if !request.is_document_request() {
        return Outcome::SignedOut;
    }
    let rounds: u32 = request
        .cookies
        .get(REDIRECT_COUNT_COOKIE)
        .and_then(|value| value.parse().ok())
        .unwrap_or(0);
    if rounds >= MAX_HANDSHAKE_REDIRECTS {
        tracing::warn!(
            reason = reason.as_str(),
            "Clerk handshake loop; treating the request as signed out"
        );
        return Outcome::SignedOut;
    }

    let mut url = Url::parse(&config.frontend_api_url())
        .expect("the Frontend API host parses")
        .join("v1/client/handshake")
        .expect("a relative path joins");
    let uses_suffixed = request
        .cookies
        .contains_key(&config.suffixed(CLIENT_UAT_COOKIE))
        || request
            .cookies
            .contains_key(&config.suffixed(SESSION_COOKIE));
    {
        let mut query = url.query_pairs_mut();
        query.append_pair(
            "redirect_url",
            &without_params(&request.url, &HANDSHAKE_PARAMS),
        );
        query.append_pair("__clerk_api_version", API_VERSION);
        query.append_pair(
            "suffixed_cookies",
            if uses_suffixed { "true" } else { "false" },
        );
        query.append_pair("__clerk_hs_reason", reason.as_str());
        query.append_pair("format", "nonce");
        if let Some(token) = session_token {
            query.append_pair(SESSION_COOKIE, token);
        }
        if config.kind == InstanceKind::Development
            && let Some(dev_browser) = request
                .query(DEV_BROWSER)
                .or_else(|| cookie(config, request, DEV_BROWSER))
        {
            query.append_pair(DEV_BROWSER, &dev_browser);
        }
    }

    Outcome::Redirect {
        location: url.into(),
        set_cookies: vec![format!(
            "{REDIRECT_COUNT_COOKIE}={}; Path=/; SameSite=Lax; HttpOnly; Max-Age=2",
            rounds + 1
        )],
    }
}

fn expire(name: &str) -> String {
    format!("{name}=; Path=/; Max-Age=0")
}

/// `url` without the named query parameters.
fn without_params(url: &Url, names: &[&str]) -> String {
    let mut url = url.clone();
    let kept: Vec<(String, String)> = url
        .query_pairs()
        .filter(|(key, _)| !names.contains(&key.as_ref()))
        .map(|(key, value)| (key.into_owned(), value.into_owned()))
        .collect();
    if kept.is_empty() {
        url.set_query(None);
    } else {
        url.query_pairs_mut().clear().extend_pairs(kept);
    }
    url.into()
}

#[cfg(test)]
pub(crate) mod tests {
    use std::time::{SystemTime, UNIX_EPOCH};

    use async_trait::async_trait;
    use clerk_rs::validators::jwks::JwksKey;
    use jsonwebtoken::{Algorithm, EncodingKey, Header, encode};
    use serde_json::json;

    use super::*;
    use crate::auth::backend::ClerkUser;

    pub(crate) const DEV_KEY: &str = "pk_test_ZmFjdHVhbC1saWdlci02NTMwLmNsZXJrLmFjY291bnRzLmRldiQ";
    pub(crate) const ISSUER: &str = "https://factual-liger-6530.clerk.accounts.dev";
    pub(crate) const ORIGIN: &str = "http://localhost:3000";
    pub(crate) const KID: &str = "ins_test";
    const PRIVATE_KEY: &[u8] = include_bytes!("../../tests/fixtures/test-signing-key.pem");
    const MODULUS: &str = include_str!("../../tests/fixtures/test-signing-key.n");

    pub(crate) fn now() -> i64 {
        i64::try_from(
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_secs(),
        )
        .unwrap()
    }

    /// Stands in for Clerk: one signing key, canned handshake payloads and users.
    #[derive(Default)]
    pub(crate) struct FakeClerk {
        pub(crate) payloads: HashMap<String, Vec<String>>,
        pub(crate) users: HashMap<String, ClerkUser>,
    }

    #[async_trait]
    impl ClerkBackend for FakeClerk {
        async fn signing_key(&self, kid: &str) -> anyhow::Result<Option<JwksKey>> {
            Ok((kid == KID).then(|| JwksKey {
                use_key: "sig".into(),
                kty: "RSA".into(),
                kid: KID.into(),
                alg: "RS256".into(),
                n: MODULUS.trim().into(),
                e: "AQAB".into(),
            }))
        }

        async fn handshake_payload(&self, nonce: &str) -> anyhow::Result<Vec<String>> {
            self.payloads
                .get(nonce)
                .cloned()
                .ok_or_else(|| anyhow::anyhow!("unknown nonce"))
        }

        async fn user(&self, user_id: &str) -> anyhow::Result<Option<ClerkUser>> {
            Ok(self.users.get(user_id).cloned())
        }
    }

    pub(crate) fn config() -> ClerkConfig {
        ClerkConfig::new(DEV_KEY, "sk_test_x", None).unwrap()
    }

    /// A session token signed with the test key.
    pub(crate) fn token_with(claims: &serde_json::Value, kid: &str) -> String {
        let mut header = Header::new(Algorithm::RS256);
        header.kid = Some(kid.into());
        encode(
            &header,
            claims,
            &EncodingKey::from_rsa_pem(PRIVATE_KEY).unwrap(),
        )
        .unwrap()
    }

    pub(crate) fn token(user: &str, iat: i64) -> String {
        token_with(
            &json!({
                "sub": user, "sid": "sess_1", "iss": ISSUER, "azp": ORIGIN,
                "iat": iat, "nbf": iat - 10, "exp": iat + 60,
            }),
            KID,
        )
    }

    fn page(path: &str, cookies: &[(&str, &str)]) -> RequestFacts {
        RequestFacts {
            is_get: true,
            url: Url::parse(&format!("{ORIGIN}{path}")).unwrap(),
            cookies: cookies
                .iter()
                .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
                .collect(),
            sec_fetch_dest: Some("document".into()),
            accept: Some("text/html".into()),
        }
    }

    async fn run(request: &RequestFacts) -> Outcome {
        run_with(&FakeClerk::default(), request).await
    }

    async fn run_with(clerk: &FakeClerk, request: &RequestFacts) -> Outcome {
        authenticate(&config(), &[ORIGIN.to_owned()], clerk, request, now())
            .await
            .unwrap()
    }

    fn location(outcome: &Outcome) -> Url {
        match outcome {
            Outcome::Redirect { location, .. } => Url::parse(location).unwrap(),
            other => panic!("expected a redirect, got {other:?}"),
        }
    }

    fn param(url: &Url, name: &str) -> Option<String> {
        url.query_pairs()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.into_owned())
    }

    #[tokio::test]
    async fn no_cookies_is_signed_out() {
        assert_eq!(run(&page("/", &[])).await, Outcome::SignedOut);
    }

    #[tokio::test]
    async fn a_signed_out_client_is_signed_out() {
        assert_eq!(
            run(&page("/", &[("__client_uat", "0")])).await,
            Outcome::SignedOut
        );
    }

    #[tokio::test]
    async fn a_valid_token_signs_the_member_in() {
        let now = now();
        let token = token("user_1", now - 5);
        let request = page(
            "/",
            &[
                ("__session", &token),
                ("__client_uat", &(now - 100).to_string()),
            ],
        );
        assert_eq!(
            run(&request).await,
            Outcome::SignedIn(Session {
                user_id: "user_1".into(),
                session_id: Some("sess_1".into())
            })
        );
    }

    #[tokio::test]
    async fn the_suffixed_cookie_wins_over_the_plain_one() {
        let now = now();
        let fresh = token("user_2", now - 5);
        let uat = (now - 100).to_string();
        let request = page(
            "/",
            &[
                ("__session", "garbage"),
                ("__session_dmKafay3", &fresh),
                ("__client_uat_dmKafay3", &uat),
            ],
        );
        assert!(matches!(run(&request).await, Outcome::SignedIn(s) if s.user_id == "user_2"));
    }

    #[tokio::test]
    async fn a_forged_token_is_signed_out() {
        let now = now();
        let token = token("user_1", now - 5);
        let mut parts: Vec<&str> = token.split('.').collect();
        let forged_payload = URL_SAFE_NO_PAD.encode(
            json!({"sub":"user_admin","iss":ISSUER,"azp":ORIGIN,"iat":now-5,"exp":now+55})
                .to_string(),
        );
        parts[1] = &forged_payload;
        let forged = parts.join(".");
        let request = page("/", &[("__session", &forged), ("__client_uat", "1")]);
        assert_eq!(run(&request).await, Outcome::SignedOut);
    }

    #[tokio::test]
    async fn a_token_from_another_origin_is_signed_out() {
        let now = now();
        let token = token_with(
            &json!({"sub":"user_1","iss":ISSUER,"azp":"https://evil.example","iat":now-5,"exp":now+55}),
            KID,
        );
        let request = page("/", &[("__session", &token), ("__client_uat", "1")]);
        assert_eq!(run(&request).await, Outcome::SignedOut);
    }

    #[tokio::test]
    async fn a_token_from_another_instance_is_signed_out() {
        let now = now();
        let token = token_with(
            &json!({"sub":"user_1","iss":"https://other.clerk.accounts.dev","azp":ORIGIN,"iat":now-5,"exp":now+55}),
            KID,
        );
        let request = page("/", &[("__session", &token), ("__client_uat", "1")]);
        assert_eq!(run(&request).await, Outcome::SignedOut);
    }

    #[tokio::test]
    async fn an_expired_token_goes_through_the_handshake() {
        let now = now();
        let token = token("user_1", now - 120);
        let request = page(
            "/projects?x=1",
            &[
                ("__session", &token),
                ("__client_uat", "1"),
                ("__clerk_db_jwt", "dvb_1"),
            ],
        );
        let outcome = run(&request).await;
        let url = location(&outcome);
        assert_eq!(
            url.host_str(),
            Some("factual-liger-6530.clerk.accounts.dev")
        );
        assert_eq!(url.path(), "/v1/client/handshake");
        assert_eq!(
            param(&url, "redirect_url").as_deref(),
            Some("http://localhost:3000/projects?x=1")
        );
        assert_eq!(
            param(&url, "__clerk_hs_reason").as_deref(),
            Some("session-token-expired")
        );
        assert_eq!(param(&url, "format").as_deref(), Some("nonce"));
        assert_eq!(param(&url, "__session").as_deref(), Some(token.as_str()));
        assert_eq!(param(&url, "__clerk_db_jwt").as_deref(), Some("dvb_1"));
        assert_eq!(param(&url, "suffixed_cookies").as_deref(), Some("false"));
        let Outcome::Redirect { set_cookies, .. } = outcome else {
            unreachable!()
        };
        assert_eq!(
            set_cookies[0],
            "__clerk_redirect_count=1; Path=/; SameSite=Lax; HttpOnly; Max-Age=2"
        );
    }

    #[tokio::test]
    async fn an_expired_token_on_a_fetch_is_signed_out() {
        let now = now();
        let token = token("user_1", now - 120);
        let mut request = page("/", &[("__session", &token), ("__client_uat", "1")]);
        request.sec_fetch_dest = Some("empty".into());
        assert_eq!(run(&request).await, Outcome::SignedOut);
        request.is_get = false;
        request.sec_fetch_dest = Some("document".into());
        assert_eq!(run(&request).await, Outcome::SignedOut);
    }

    #[tokio::test]
    async fn without_sec_fetch_dest_an_html_accept_counts_as_a_page_load() {
        let mut request = page("/", &[("__client_uat", "1")]);
        request.sec_fetch_dest = None;
        assert!(matches!(run(&request).await, Outcome::Redirect { .. }));
        request.accept = Some("application/json".into());
        assert_eq!(run(&request).await, Outcome::SignedOut);
    }

    #[tokio::test]
    async fn a_signed_in_client_without_a_token_goes_through_the_handshake() {
        let url = location(&run(&page("/", &[("__client_uat_dmKafay3", "1700000000")])).await);
        assert_eq!(
            param(&url, "__clerk_hs_reason").as_deref(),
            Some("client-uat-but-no-session-token")
        );
        assert_eq!(param(&url, "suffixed_cookies").as_deref(), Some("true"));
    }

    #[tokio::test]
    async fn a_token_older_than_the_last_sign_in_goes_through_the_handshake() {
        let now = now();
        let token = token("user_1", now - 30);
        let request = page(
            "/",
            &[
                ("__session", &token),
                ("__client_uat", &(now - 10).to_string()),
            ],
        );
        let url = location(&run(&request).await);
        assert_eq!(
            param(&url, "__clerk_hs_reason").as_deref(),
            Some("session-token-iat-before-client-uat")
        );
    }

    #[tokio::test]
    async fn a_token_signed_with_an_unknown_key_goes_through_the_handshake() {
        let now = now();
        let token = token_with(
            &json!({"sub":"user_1","iss":ISSUER,"azp":ORIGIN,"iat":now-5,"exp":now+55}),
            "ins_rotated",
        );
        let request = page("/", &[("__session", &token), ("__client_uat", "1")]);
        let url = location(&run(&request).await);
        assert_eq!(
            param(&url, "__clerk_hs_reason").as_deref(),
            Some("jwk-kid-mismatch")
        );
    }

    #[tokio::test]
    async fn the_handshake_stops_after_three_rounds() {
        let request = page(
            "/",
            &[("__client_uat", "1"), ("__clerk_redirect_count", "3")],
        );
        assert_eq!(run(&request).await, Outcome::SignedOut);
        let request = page(
            "/",
            &[("__client_uat", "1"), ("__clerk_redirect_count", "2")],
        );
        let Outcome::Redirect { set_cookies, .. } = run(&request).await else {
            panic!("expected a redirect")
        };
        assert!(set_cookies[0].starts_with("__clerk_redirect_count=3;"));
    }

    #[tokio::test]
    async fn the_handshake_nonce_sets_the_cookies_and_cleans_the_url() {
        let mut clerk = FakeClerk::default();
        clerk.payloads.insert(
            "n1".into(),
            vec![
                "__session=abc; Path=/; SameSite=Lax".into(),
                "__client_uat=1700000000; Path=/; Max-Age=315360000".into(),
            ],
        );
        let request = page(
            "/projects?__clerk_handshake_nonce=n1&__clerk_db_jwt=dvb_1&tab=all",
            &[],
        );
        let Outcome::Redirect {
            location,
            set_cookies,
        } = run_with(&clerk, &request).await
        else {
            panic!("expected a redirect")
        };
        assert_eq!(location, "http://localhost:3000/projects?tab=all");
        assert_eq!(set_cookies[0], "__session=abc; Path=/; SameSite=Lax");
        assert_eq!(set_cookies.len(), 3);
        assert!(set_cookies[2].starts_with("__clerk_handshake_nonce=;"));
    }

    #[tokio::test]
    async fn a_handshake_token_sets_its_cookies_and_cleans_the_url() {
        let handshake = token_with(
            &json!({"handshake": ["__session=abc; Path=/", "__client_uat=17; Path=/"]}),
            KID,
        );
        let request = page(
            &format!("/account?__clerk_handshake={handshake}&tab=1"),
            &[],
        );
        let Outcome::Redirect {
            location,
            set_cookies,
        } = run(&request).await
        else {
            panic!("expected a redirect")
        };
        assert_eq!(location, "http://localhost:3000/account?tab=1");
        assert_eq!(
            set_cookies[..2],
            ["__session=abc; Path=/", "__client_uat=17; Path=/"]
        );
        assert!(set_cookies[2].starts_with("__clerk_handshake=;"));
    }

    #[tokio::test]
    async fn a_forged_handshake_token_is_ignored() {
        let handshake = token_with(&json!({"handshake": ["__session=evil; Path=/"]}), KID);
        let mut parts: Vec<&str> = handshake.split('.').collect();
        let forged = URL_SAFE_NO_PAD.encode(r#"{"handshake":["__session=forged; Path=/"]}"#);
        parts[1] = &forged;
        let request = page(&format!("/?__clerk_handshake={}", parts.join(".")), &[]);
        let Outcome::Redirect { set_cookies, .. } = run(&request).await else {
            panic!("expected a redirect")
        };
        assert!(
            set_cookies.iter().all(|c| !c.contains("forged")),
            "{set_cookies:?}"
        );
    }

    #[tokio::test]
    async fn the_handshake_never_returns_to_a_url_with_handshake_params() {
        let request = page("/a?__clerk_handshake=x.y.z", &[("__client_uat", "1")]);
        // A broken token is dropped; the request then needs a fresh handshake,
        // whose redirect_url must not carry the old token.
        let outcome = run(&request).await;
        if let Outcome::Redirect { location, .. } = outcome
            && location.contains("/v1/client/handshake")
        {
            let url = Url::parse(&location).unwrap();
            assert_eq!(
                param(&url, "redirect_url").as_deref(),
                Some("http://localhost:3000/a")
            );
        }
    }

    #[tokio::test]
    async fn a_dev_browser_in_the_url_is_synced_through_the_handshake() {
        let url = location(&run(&page("/?__clerk_db_jwt=dvb_9", &[])).await);
        assert_eq!(
            param(&url, "__clerk_hs_reason").as_deref(),
            Some("dev-browser-sync")
        );
        assert_eq!(param(&url, "__clerk_db_jwt").as_deref(), Some("dvb_9"));
        assert_eq!(
            param(&url, "redirect_url").as_deref(),
            Some("http://localhost:3000/")
        );
    }
}
