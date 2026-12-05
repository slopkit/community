//! Verifies Clerk webhooks, which Clerk sends through Svix.
//!
//! A delivery is signed with HMAC-SHA256 over `<svix-id>.<svix-timestamp>.<body>`
//! using the endpoint's `whsec_…` secret. `svix-signature` lists one or more
//! `v1,<base64>` signatures separated by spaces; any match is enough.

use base64::{Engine, engine::general_purpose::STANDARD};
use hmac::{Hmac, Mac};
use serde::Deserialize;
use sha2::Sha256;

/// How far a delivery's timestamp may be from now, either way.
pub const TOLERANCE_SECONDS: i64 = 5 * 60;

/// Why a delivery was refused.
#[derive(Debug, PartialEq, Eq)]
pub enum WebhookError {
    MissingHeader(&'static str),
    BadSecret,
    BadTimestamp,
    TimestampOutOfRange,
    NoMatchingSignature,
}

impl std::fmt::Display for WebhookError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::MissingHeader(name) => write!(f, "missing {name} header"),
            Self::BadSecret => f.write_str("the webhook secret is not a whsec_ base64 secret"),
            Self::BadTimestamp => f.write_str("svix-timestamp is not a number"),
            Self::TimestampOutOfRange => f.write_str("svix-timestamp is too far from now"),
            Self::NoMatchingSignature => f.write_str("no signature matches"),
        }
    }
}

impl std::error::Error for WebhookError {}

/// The three Svix headers of a delivery.
#[derive(Debug, Clone, Copy)]
pub struct SvixHeaders<'a> {
    pub id: Option<&'a str>,
    pub timestamp: Option<&'a str>,
    pub signature: Option<&'a str>,
}

/// Checks a delivery's signature and age. `now` is Unix seconds.
pub fn verify(
    secret: &str,
    headers: SvixHeaders<'_>,
    body: &[u8],
    now: i64,
) -> Result<(), WebhookError> {
    let id = headers.id.ok_or(WebhookError::MissingHeader("svix-id"))?;
    let timestamp = headers
        .timestamp
        .ok_or(WebhookError::MissingHeader("svix-timestamp"))?;
    let signatures = headers
        .signature
        .ok_or(WebhookError::MissingHeader("svix-signature"))?;

    let sent: i64 = timestamp.parse().map_err(|_| WebhookError::BadTimestamp)?;
    if (now - sent).abs() > TOLERANCE_SECONDS {
        return Err(WebhookError::TimestampOutOfRange);
    }

    let key = STANDARD
        .decode(secret.strip_prefix("whsec_").unwrap_or(secret))
        .map_err(|_| WebhookError::BadSecret)?;

    for candidate in signatures.split(' ') {
        let Some(encoded) = candidate.strip_prefix("v1,") else {
            continue;
        };
        let Ok(expected) = STANDARD.decode(encoded) else {
            continue;
        };
        let mut mac = Hmac::<Sha256>::new_from_slice(&key).map_err(|_| WebhookError::BadSecret)?;
        mac.update(id.as_bytes());
        mac.update(b".");
        mac.update(timestamp.as_bytes());
        mac.update(b".");
        mac.update(body);
        if mac.verify_slice(&expected).is_ok() {
            return Ok(());
        }
    }
    Err(WebhookError::NoMatchingSignature)
}

/// A Clerk webhook event: its type (`user.created`, …) and its object.
#[derive(Debug, Deserialize)]
pub struct Event {
    #[serde(rename = "type")]
    pub kind: String,
    pub data: serde_json::Value,
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) const SECRET: &str = "whsec_MfKQ9r8GKYqrTwjUPD8ILPZIo2LaLaSw";

    /// Signs `body` the way Svix does, for tests.
    pub(crate) fn sign(secret: &str, id: &str, timestamp: i64, body: &[u8]) -> String {
        let key = STANDARD
            .decode(secret.trim_start_matches("whsec_"))
            .unwrap();
        let mut mac = Hmac::<Sha256>::new_from_slice(&key).unwrap();
        mac.update(format!("{id}.{timestamp}.").as_bytes());
        mac.update(body);
        format!("v1,{}", STANDARD.encode(mac.finalize().into_bytes()))
    }

    fn headers<'a>(id: &'a str, ts: &'a str, sig: &'a str) -> SvixHeaders<'a> {
        SvixHeaders {
            id: Some(id),
            timestamp: Some(ts),
            signature: Some(sig),
        }
    }

    const NOW: i64 = 1_765_000_000;

    #[test]
    fn a_correctly_signed_delivery_passes() {
        let body = br#"{"type":"user.created","data":{}}"#;
        let sig = sign(SECRET, "msg_1", NOW, body);
        assert_eq!(
            verify(SECRET, headers("msg_1", &NOW.to_string(), &sig), body, NOW),
            Ok(())
        );
    }

    #[test]
    fn any_of_several_signatures_may_match() {
        let body = b"{}";
        let good = sign(SECRET, "msg_1", NOW, body);
        let list = format!("v1,AAAA {good} v2,ignored");
        assert_eq!(
            verify(SECRET, headers("msg_1", &NOW.to_string(), &list), body, NOW),
            Ok(())
        );
    }

    #[test]
    fn a_changed_body_fails() {
        let sig = sign(SECRET, "msg_1", NOW, b"{\"a\":1}");
        assert_eq!(
            verify(
                SECRET,
                headers("msg_1", &NOW.to_string(), &sig),
                b"{\"a\":2}",
                NOW
            ),
            Err(WebhookError::NoMatchingSignature)
        );
    }

    #[test]
    fn a_different_message_id_fails() {
        let sig = sign(SECRET, "msg_1", NOW, b"{}");
        assert_eq!(
            verify(SECRET, headers("msg_2", &NOW.to_string(), &sig), b"{}", NOW),
            Err(WebhookError::NoMatchingSignature)
        );
    }

    #[test]
    fn another_secret_fails() {
        let sig = sign(
            "whsec_c2VjcmV0LW9mLWFub3RoZXItZW5kcG9pbnQ=",
            "msg_1",
            NOW,
            b"{}",
        );
        assert_eq!(
            verify(SECRET, headers("msg_1", &NOW.to_string(), &sig), b"{}", NOW),
            Err(WebhookError::NoMatchingSignature)
        );
    }

    #[test]
    fn an_old_or_future_delivery_fails() {
        let old = NOW - TOLERANCE_SECONDS - 1;
        let sig = sign(SECRET, "msg_1", old, b"{}");
        assert_eq!(
            verify(SECRET, headers("msg_1", &old.to_string(), &sig), b"{}", NOW),
            Err(WebhookError::TimestampOutOfRange)
        );
        let future = NOW + TOLERANCE_SECONDS + 1;
        let sig = sign(SECRET, "msg_1", future, b"{}");
        assert_eq!(
            verify(
                SECRET,
                headers("msg_1", &future.to_string(), &sig),
                b"{}",
                NOW
            ),
            Err(WebhookError::TimestampOutOfRange)
        );
    }

    #[test]
    fn missing_headers_are_named() {
        let none = SvixHeaders {
            id: None,
            timestamp: Some("1"),
            signature: Some("v1,x"),
        };
        assert_eq!(
            verify(SECRET, none, b"{}", NOW),
            Err(WebhookError::MissingHeader("svix-id"))
        );
    }

    #[test]
    fn events_parse_their_type_and_data() {
        let event: Event = serde_json::from_str(
            r#"{"type":"user.deleted","data":{"id":"user_1","deleted":true},"object":"event"}"#,
        )
        .unwrap();
        assert_eq!(event.kind, "user.deleted");
        assert_eq!(event.data["id"], "user_1");
    }
}
