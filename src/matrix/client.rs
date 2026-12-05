//! A small client for the parts of the Matrix Client-Server API the hub
//! uses, over reqwest. It speaks as the bot (`@hub:slopkit.dev`), whose
//! access token is the appservice's `as_token`.
//!
//! Calls retry on errors worth retrying (no answer, 429, 5xx), waiting
//! longer each time and honouring `retry_after_ms`.

use std::{fmt, time::Duration};

use reqwest::Method;
use serde::{Deserialize, de::DeserializeOwned};
use serde_json::{Value, json};
use url::Url;

/// How many times a call is tried, and the wait before the first retry
/// (doubled on each one after).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Retry {
    pub attempts: u32,
    pub delay: Duration,
}

impl Retry {
    /// For work in the background, such as the start-up sync.
    pub const PATIENT: Self = Self {
        attempts: 5,
        delay: Duration::from_secs(1),
    };
    /// For work an Admin waits on, such as saving a Project.
    pub const QUICK: Self = Self {
        attempts: 2,
        delay: Duration::from_millis(500),
    };
}

/// Why a call failed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MatrixError {
    /// No answer: the connection failed or timed out.
    Unreachable(String),
    /// The homeserver answered with a Matrix error.
    Api {
        status: u16,
        errcode: String,
        message: String,
        retry_after: Option<Duration>,
    },
    /// The answer was not the JSON the spec describes.
    Malformed(String),
    /// A media file was larger than the caller allows.
    TooLarge,
}

impl MatrixError {
    /// The Matrix `errcode`, such as `M_NOT_FOUND`.
    pub fn errcode(&self) -> Option<&str> {
        match self {
            Self::Api { errcode, .. } => Some(errcode),
            _ => None,
        }
    }

    /// Whether trying again later may succeed.
    pub fn is_retryable(&self) -> bool {
        match self {
            Self::Unreachable(_) => true,
            Self::Api { status, .. } => *status == 429 || *status >= 500,
            Self::Malformed(_) | Self::TooLarge => false,
        }
    }

    fn retry_after(&self) -> Option<Duration> {
        match self {
            Self::Api { retry_after, .. } => *retry_after,
            _ => None,
        }
    }
}

impl fmt::Display for MatrixError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unreachable(reason) => write!(f, "the homeserver did not answer: {reason}"),
            Self::Api {
                status,
                errcode,
                message,
                ..
            } => write!(f, "the homeserver refused ({status} {errcode}): {message}"),
            Self::Malformed(reason) => write!(f, "the homeserver's answer was malformed: {reason}"),
            Self::TooLarge => write!(f, "the file is too large"),
        }
    }
}

impl std::error::Error for MatrixError {}

/// One state event of a room, as `GET /rooms/{id}/state` lists it.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct StateEvent {
    #[serde(rename = "type")]
    pub kind: String,
    pub state_key: String,
    pub sender: String,
    pub content: Value,
}

/// A page of a room's timeline from `GET /rooms/{id}/messages`. The events
/// stay JSON; M3 decides which kinds it renders.
#[derive(Clone, Debug, Deserialize)]
pub struct Messages {
    pub chunk: Vec<Value>,
    /// Pass as `from` for the next (older) page; `None` at the room's start.
    pub end: Option<String>,
}

#[derive(Default, Deserialize)]
struct ErrorBody {
    errcode: Option<String>,
    error: Option<String>,
    retry_after_ms: Option<u64>,
}

#[derive(Deserialize)]
struct RoomIdBody {
    room_id: String,
}

/// The bot's connection to one homeserver.
#[derive(Clone, Debug)]
pub struct Client {
    http: reqwest::Client,
    /// `https://matrix.slopkit.dev/_matrix/client/v3/`.
    api: Url,
    /// `https://matrix.slopkit.dev/_matrix/client/v1/media/`.
    media: Url,
    token: String,
    retry: Retry,
}

/// A file from the homeserver's media repository.
#[derive(Clone, Debug)]
pub struct Media {
    /// The `Content-Type` the homeserver sent, lowercased, without parameters.
    pub content_type: String,
    pub bytes: bytes::Bytes,
}

/// What [`Client::media`] fetches: a server-made thumbnail or the file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MediaSize {
    /// A thumbnail cropped to `width` × `height`.
    Crop(u32, u32),
    /// A thumbnail scaled to fit `width` × `height`.
    Scale(u32, u32),
    /// The file as uploaded.
    Original,
}

impl Client {
    /// A client for the homeserver at `homeserver` (its client API base,
    /// such as `https://matrix.slopkit.dev`), authenticating with `token`.
    pub fn new(homeserver: &Url, token: impl Into<String>) -> Self {
        let mut base = homeserver.clone();
        if !base.path().ends_with('/') {
            base.set_path(&format!("{}/", base.path()));
        }
        Self {
            http: reqwest::Client::builder()
                .timeout(Duration::from_secs(15))
                .user_agent(concat!("slopkit-community/", env!("CARGO_PKG_VERSION")))
                .build()
                .expect("the HTTP client builds"),
            api: base
                .join("_matrix/client/v3/")
                .expect("a relative path joins"),
            media: base
                .join("_matrix/client/v1/media/")
                .expect("a relative path joins"),
            token: token.into(),
            retry: Retry::PATIENT,
        }
    }

    /// The same client with a different retry policy.
    #[must_use]
    pub fn with_retry(mut self, retry: Retry) -> Self {
        self.retry = retry;
        self
    }

    /// `@hub:slopkit.dev`: whom the token belongs to.
    pub async fn whoami(&self) -> Result<String, MatrixError> {
        #[derive(Deserialize)]
        struct WhoAmI {
            user_id: String,
        }
        let me: WhoAmI = self
            .call(Method::GET, &["account", "whoami"], &[], None)
            .await?;
        Ok(me.user_id)
    }

    /// The room an alias points to, or `None` when no room has it.
    pub async fn resolve_alias(&self, alias: &str) -> Result<Option<String>, MatrixError> {
        match self
            .call::<RoomIdBody>(Method::GET, &["directory", "room", alias], &[], None)
            .await
        {
            Ok(body) => Ok(Some(body.room_id)),
            Err(error) if error.errcode() == Some("M_NOT_FOUND") => Ok(None),
            Err(error) => Err(error),
        }
    }

    /// Points `alias` at `room_id`. Fails with `M_UNKNOWN` or
    /// `M_ROOM_IN_USE` when the alias is someone else's.
    pub async fn set_alias(&self, alias: &str, room_id: &str) -> Result<(), MatrixError> {
        self.call::<Value>(
            Method::PUT,
            &["directory", "room", alias],
            &[],
            Some(&json!({ "room_id": room_id })),
        )
        .await?;
        Ok(())
    }

    /// Creates a room from a `POST /createRoom` body and returns its ID.
    pub async fn create_room(&self, body: &Value) -> Result<String, MatrixError> {
        let created: RoomIdBody = self
            .call(Method::POST, &["createRoom"], &[], Some(body))
            .await?;
        Ok(created.room_id)
    }

    /// Joins a room by ID or alias; joining a room the bot is in is a no-op.
    pub async fn join(&self, room: &str) -> Result<String, MatrixError> {
        let joined: RoomIdBody = self
            .call(Method::POST, &["join", room], &[], Some(&json!({})))
            .await?;
        Ok(joined.room_id)
    }

    /// The room's current state.
    pub async fn state(&self, room_id: &str) -> Result<Vec<StateEvent>, MatrixError> {
        self.call(Method::GET, &["rooms", room_id, "state"], &[], None)
            .await
    }

    /// Sends a state event and returns its event ID.
    pub async fn put_state(
        &self,
        room_id: &str,
        event_type: &str,
        state_key: &str,
        content: &Value,
    ) -> Result<String, MatrixError> {
        #[derive(Deserialize)]
        struct Sent {
            event_id: String,
        }
        let sent: Sent = self
            .call(
                Method::PUT,
                &["rooms", room_id, "state", event_type, state_key],
                &[],
                Some(content),
            )
            .await?;
        Ok(sent.event_id)
    }

    /// Whether the room is listed in the server's public room directory.
    pub async fn is_published(&self, room_id: &str) -> Result<bool, MatrixError> {
        #[derive(Deserialize)]
        struct Visibility {
            visibility: String,
        }
        let listed: Visibility = self
            .call(
                Method::GET,
                &["directory", "list", "room", room_id],
                &[],
                None,
            )
            .await?;
        Ok(listed.visibility == "public")
    }

    /// Lists the room in the server's public room directory.
    pub async fn publish(&self, room_id: &str) -> Result<(), MatrixError> {
        self.call::<Value>(
            Method::PUT,
            &["directory", "list", "room", room_id],
            &[],
            Some(&json!({ "visibility": "public" })),
        )
        .await?;
        Ok(())
    }

    /// Up to `limit` events before `from` (the newest when `None`), newest
    /// first. The bot is in every hub room, so it can read them all.
    pub async fn messages(
        &self,
        room_id: &str,
        from: Option<&str>,
        limit: u32,
    ) -> Result<Messages, MatrixError> {
        let limit = limit.to_string();
        let mut query = vec![("dir", "b"), ("limit", limit.as_str())];
        if let Some(from) = from {
            query.push(("from", from));
        }
        self.call(Method::GET, &["rooms", room_id, "messages"], &query, None)
            .await
    }

    /// `GET /sync`: what happened in the bot's rooms since `since` (or a
    /// first snapshot), waiting up to `wait` for something new. `filter` is
    /// an inline filter definition.
    pub async fn sync(
        &self,
        since: Option<&str>,
        filter: &Value,
        wait: Duration,
    ) -> Result<Value, MatrixError> {
        let filter = filter.to_string();
        let timeout = wait.as_millis().to_string();
        let mut query = vec![("filter", filter.as_str()), ("timeout", timeout.as_str())];
        if let Some(since) = since {
            query.push(("since", since));
        }
        let url = Self::endpoint(&self.api, &["sync"], &query);
        self.with_retries(&url, || {
            self.once(
                Method::GET,
                url.clone(),
                None,
                Some(wait + Duration::from_secs(15)),
            )
        })
        .await
    }

    /// A file from the media repository (`server`/`media_id` of an `mxc://`
    /// URI), through the authenticated endpoints. Fails with
    /// [`MatrixError::TooLarge`] past `max_bytes` without reading the rest.
    pub async fn media(
        &self,
        server: &str,
        media_id: &str,
        size: MediaSize,
        max_bytes: usize,
    ) -> Result<Media, MatrixError> {
        let (w, h);
        let (kind, query): (&str, Vec<(&str, &str)>) = match size {
            MediaSize::Crop(width, height) | MediaSize::Scale(width, height) => {
                w = width.to_string();
                h = height.to_string();
                let method = if matches!(size, MediaSize::Crop(..)) {
                    "crop"
                } else {
                    "scale"
                };
                (
                    "thumbnail",
                    vec![
                        ("width", w.as_str()),
                        ("height", h.as_str()),
                        ("method", method),
                    ],
                )
            }
            MediaSize::Original => ("download", vec![]),
        };
        let url = Self::endpoint(&self.media, &[kind, server, media_id], &query);
        self.with_retries(&url, || self.fetch_media(url.clone(), max_bytes))
            .await
    }

    async fn fetch_media(&self, url: Url, max_bytes: usize) -> Result<Media, MatrixError> {
        let unreachable = |e: reqwest::Error| MatrixError::Unreachable(e.to_string());
        let mut response = self
            .http
            .get(url)
            .bearer_auth(&self.token)
            .send()
            .await
            .map_err(unreachable)?;
        let status = response.status();
        if !status.is_success() {
            let bytes = response.bytes().await.map_err(unreachable)?;
            return Err(Self::api_error(status, &bytes));
        }
        if response
            .content_length()
            .is_some_and(|n| n > max_bytes as u64)
        {
            return Err(MatrixError::TooLarge);
        }
        let content_type = response
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.split(';').next())
            .unwrap_or("")
            .trim()
            .to_ascii_lowercase();
        let mut body = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(unreachable)? {
            if body.len() + chunk.len() > max_bytes {
                return Err(MatrixError::TooLarge);
            }
            body.extend_from_slice(&chunk);
        }
        Ok(Media {
            content_type,
            bytes: body.into(),
        })
    }

    fn url(&self, segments: &[&str], query: &[(&str, &str)]) -> Url {
        Self::endpoint(&self.api, segments, query)
    }

    fn endpoint(base: &Url, segments: &[&str], query: &[(&str, &str)]) -> Url {
        let mut url = base.clone();
        url.path_segments_mut()
            .expect("an http(s) URL has path segments")
            .pop_if_empty()
            .extend(segments);
        if !query.is_empty() {
            url.query_pairs_mut().extend_pairs(query);
        }
        url
    }

    async fn call<T: DeserializeOwned>(
        &self,
        method: Method,
        segments: &[&str],
        query: &[(&str, &str)],
        body: Option<&Value>,
    ) -> Result<T, MatrixError> {
        let url = self.url(segments, query);
        self.with_retries(&url, || self.once(method.clone(), url.clone(), body, None))
            .await
    }

    async fn with_retries<T, F, Fut>(&self, url: &Url, call: F) -> Result<T, MatrixError>
    where
        F: Fn() -> Fut,
        Fut: Future<Output = Result<T, MatrixError>>,
    {
        let mut attempt = 1;
        loop {
            match call().await {
                Err(error) if error.is_retryable() && attempt < self.retry.attempts => {
                    let wait = error
                        .retry_after()
                        .unwrap_or(self.retry.delay * 2u32.pow(attempt - 1));
                    tracing::warn!(%error, attempt, path = url.path(), "Matrix call failed; retrying");
                    tokio::time::sleep(wait).await;
                    attempt += 1;
                }
                result => return result,
            }
        }
    }

    async fn once<T: DeserializeOwned>(
        &self,
        method: Method,
        url: Url,
        body: Option<&Value>,
        timeout: Option<Duration>,
    ) -> Result<T, MatrixError> {
        let mut request = self.http.request(method, url).bearer_auth(&self.token);
        if let Some(body) = body {
            request = request.json(body);
        }
        if let Some(timeout) = timeout {
            request = request.timeout(timeout);
        }
        let unreachable = |e: reqwest::Error| MatrixError::Unreachable(e.to_string());
        let response = request.send().await.map_err(unreachable)?;
        let status = response.status();
        let bytes = response.bytes().await.map_err(unreachable)?;
        if status.is_success() {
            return serde_json::from_slice(&bytes)
                .map_err(|e| MatrixError::Malformed(e.to_string()));
        }
        Err(Self::api_error(status, &bytes))
    }

    fn api_error(status: reqwest::StatusCode, bytes: &[u8]) -> MatrixError {
        let error: ErrorBody = serde_json::from_slice(bytes).unwrap_or_default();
        MatrixError::Api {
            status: status.as_u16(),
            errcode: error.errcode.unwrap_or_else(|| "M_UNKNOWN".to_owned()),
            message: error
                .error
                .unwrap_or_else(|| status.canonical_reason().unwrap_or("").to_owned()),
            retry_after: error.retry_after_ms.map(Duration::from_millis),
        }
    }
}

#[cfg(test)]
mod tests {
    use wiremock::{
        Mock, MockServer, ResponseTemplate,
        matchers::{header, method, path, query_param},
    };

    use super::*;

    fn client(server: &MockServer) -> Client {
        Client::new(&Url::parse(&server.uri()).unwrap(), "as_token").with_retry(Retry {
            attempts: 3,
            delay: Duration::from_millis(1),
        })
    }

    #[tokio::test]
    async fn aliases_are_escaped_in_the_path_and_missing_ones_are_none() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/_matrix/client/v3/directory/room/%23pot:slopkit.dev"))
            .and(header("authorization", "Bearer as_token"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "room_id": "!pot:slopkit.dev", "servers": ["slopkit.dev"]
            })))
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path(
                "/_matrix/client/v3/directory/room/%23nope:slopkit.dev",
            ))
            .respond_with(ResponseTemplate::new(404).set_body_json(json!({
                "errcode": "M_NOT_FOUND", "error": "Room alias not found."
            })))
            .mount(&server)
            .await;
        let client = client(&server);
        assert_eq!(
            client.resolve_alias("#pot:slopkit.dev").await.unwrap(),
            Some("!pot:slopkit.dev".to_owned())
        );
        assert_eq!(
            client.resolve_alias("#nope:slopkit.dev").await.unwrap(),
            None
        );
    }

    #[tokio::test]
    async fn server_errors_are_retried_then_reported() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/_matrix/client/v3/account/whoami"))
            .respond_with(ResponseTemplate::new(502))
            .up_to_n_times(1)
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/_matrix/client/v3/account/whoami"))
            .respond_with(ResponseTemplate::new(429).set_body_json(json!({
                "errcode": "M_LIMIT_EXCEEDED", "error": "Slow down", "retry_after_ms": 1
            })))
            .up_to_n_times(1)
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/_matrix/client/v3/account/whoami"))
            .respond_with(
                ResponseTemplate::new(200).set_body_json(json!({ "user_id": "@hub:slopkit.dev" })),
            )
            .mount(&server)
            .await;
        assert_eq!(client(&server).whoami().await.unwrap(), "@hub:slopkit.dev");

        let down = MockServer::start().await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(503))
            .expect(3)
            .mount(&down)
            .await;
        let error = client(&down).whoami().await.unwrap_err();
        assert!(
            matches!(error, MatrixError::Api { status: 503, .. }),
            "{error:?}"
        );
    }

    #[tokio::test]
    async fn refusals_are_not_retried() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/_matrix/client/v3/join/!x:slopkit.dev"))
            .respond_with(ResponseTemplate::new(403).set_body_json(json!({
                "errcode": "M_FORBIDDEN", "error": "You are not invited."
            })))
            .expect(1)
            .mount(&server)
            .await;
        let error = client(&server).join("!x:slopkit.dev").await.unwrap_err();
        assert_eq!(error.errcode(), Some("M_FORBIDDEN"));
        assert!(error.to_string().contains("You are not invited."));
    }

    #[tokio::test]
    async fn empty_state_keys_keep_their_slash_and_messages_page_backwards() {
        let server = MockServer::start().await;
        Mock::given(method("PUT"))
            .and(path(
                "/_matrix/client/v3/rooms/!r:slopkit.dev/state/m.room.name/",
            ))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "event_id": "$e" })))
            .expect(1)
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/_matrix/client/v3/rooms/!r:slopkit.dev/messages"))
            .and(query_param("dir", "b"))
            .and(query_param("limit", "20"))
            .and(query_param("from", "t1"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "chunk": [{ "type": "m.room.message" }], "start": "t1", "end": "t0"
            })))
            .mount(&server)
            .await;
        let client = client(&server);
        let id = client
            .put_state(
                "!r:slopkit.dev",
                "m.room.name",
                "",
                &json!({ "name": "Pot" }),
            )
            .await
            .unwrap();
        assert_eq!(id, "$e");
        let page = client
            .messages("!r:slopkit.dev", Some("t1"), 20)
            .await
            .unwrap();
        assert_eq!(page.chunk.len(), 1);
        assert_eq!(page.end.as_deref(), Some("t0"));
    }
}
