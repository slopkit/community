//! What the hub asks Clerk's servers: signing keys, handshake results and
//! users. A trait, so tests can stand in for Clerk.

use std::sync::Arc;

use anyhow::Context;
use async_trait::async_trait;
use clerk_rs::{
    ClerkConfiguration,
    clerk::Clerk,
    validators::jwks::{JwksKey, JwksProvider, JwksProviderError, MemoryCacheJwksProvider},
};
use serde::Deserialize;

use super::clerk::ClerkConfig;

/// The parts of a Clerk user the hub keeps on its Member row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClerkUser {
    pub id: String,
    pub username: Option<String>,
    /// The primary email address, only when it is verified.
    pub email: Option<String>,
    pub image_url: Option<String>,
    /// Clerk's `updated_at`, in Unix milliseconds.
    pub updated_at: i64,
}

#[async_trait]
pub trait ClerkBackend: Send + Sync {
    /// The JWKS key with this `kid`, or `None` when the instance has none.
    async fn signing_key(&self, kid: &str) -> anyhow::Result<Option<JwksKey>>;
    /// The `Set-Cookie` directives a handshake left under `nonce`.
    async fn handshake_payload(&self, nonce: &str) -> anyhow::Result<Vec<String>>;
    /// The user, or `None` when Clerk has no such user.
    async fn user(&self, user_id: &str) -> anyhow::Result<Option<ClerkUser>>;
}

/// Shared handle to the backend, as stored in the request context.
pub type Backend = Arc<dyn ClerkBackend>;

/// The real backend: Clerk's Backend API through `clerk-rs`, with the JWKS
/// cached in memory and refreshed when an unknown `kid` shows up.
pub struct ClerkApi {
    clerk: Clerk,
    jwks: MemoryCacheJwksProvider,
}

impl ClerkApi {
    pub fn new(config: &ClerkConfig) -> Self {
        let clerk = Clerk::new(ClerkConfiguration::new(config.secret_key.clone()));
        Self {
            jwks: MemoryCacheJwksProvider::new(clerk.clone()),
            clerk,
        }
    }
}

#[derive(Deserialize)]
struct HandshakePayload {
    directives: Vec<String>,
}

#[async_trait]
impl ClerkBackend for ClerkApi {
    async fn signing_key(&self, kid: &str) -> anyhow::Result<Option<JwksKey>> {
        match self.jwks.get_key(kid).await {
            Ok(key) => Ok(Some(key)),
            Err(JwksProviderError::UnknownKey) => Ok(None),
            Err(JwksProviderError::JwksApi) => anyhow::bail!("could not fetch Clerk's JWKS"),
        }
    }

    async fn handshake_payload(&self, nonce: &str) -> anyhow::Result<Vec<String>> {
        let config = &self.clerk.config;
        let url = format!("{}/clients/handshake_payload", config.base_path);
        let mut request = config.client.get(url).query(&[("nonce", nonce)]);
        if let Some(token) = &config.bearer_access_token {
            request = request.bearer_auth(token);
        }
        let payload: HandshakePayload = request
            .send()
            .await
            .context("asking Clerk for the handshake payload")?
            .error_for_status()
            .context("Clerk refused the handshake nonce")?
            .json()
            .await
            .context("reading the handshake payload")?;
        Ok(payload.directives)
    }

    async fn user(&self, user_id: &str) -> anyhow::Result<Option<ClerkUser>> {
        // clerk-rs's generated `User` model rejects some real payloads (its
        // verification enums are incomplete), so read the JSON ourselves.
        let config = &self.clerk.config;
        let url = format!("{}/users/{user_id}", config.base_path);
        let mut request = config.client.get(url);
        if let Some(token) = &config.bearer_access_token {
            request = request.bearer_auth(token);
        }
        let response = request.send().await.context("asking Clerk for a user")?;
        if response.status().as_u16() == 404 {
            return Ok(None);
        }
        let data: serde_json::Value = response
            .error_for_status()
            .context("Clerk refused to return the user")?
            .json()
            .await
            .context("reading the Clerk user")?;
        user_from_json(&data).map(Some)
    }
}

/// A user object as the Backend API and webhooks deliver it.
#[derive(Debug, Deserialize)]
struct WebhookUser {
    id: String,
    username: Option<String>,
    primary_email_address_id: Option<String>,
    #[serde(default)]
    email_addresses: Vec<WebhookEmail>,
    image_url: Option<String>,
    updated_at: i64,
}

#[derive(Debug, Deserialize)]
struct WebhookEmail {
    id: String,
    email_address: String,
    verification: Option<WebhookVerification>,
}

#[derive(Debug, Deserialize)]
struct WebhookVerification {
    status: String,
}

/// Reads a user out of Backend API JSON or a `user.created`/`user.updated`
/// event's data.
pub fn user_from_json(data: &serde_json::Value) -> anyhow::Result<ClerkUser> {
    let user: WebhookUser =
        serde_json::from_value(data.clone()).context("the webhook does not hold a user")?;
    let email = user
        .email_addresses
        .iter()
        .find(|address| Some(&address.id) == user.primary_email_address_id.as_ref())
        .filter(|address| {
            address
                .verification
                .as_ref()
                .is_some_and(|verification| verification.status == "verified")
        })
        .map(|address| address.email_address.clone());
    Ok(ClerkUser {
        id: user.id,
        username: user.username,
        email,
        image_url: user.image_url,
        updated_at: user.updated_at,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_webhook_user_keeps_only_a_verified_primary_email() {
        let data = serde_json::json!({
            "id": "user_1",
            "object": "user",
            "username": "mkalinowska",
            "primary_email_address_id": "idn_2",
            "email_addresses": [
                {"id": "idn_1", "email_address": "old@mail.example", "verification": {"status": "verified"}},
                {"id": "idn_2", "email_address": "m@mail.example", "verification": {"status": "verified"}}
            ],
            "image_url": "https://img.clerk.com/x",
            "updated_at": 1_765_000_000_123_i64
        });
        let user = user_from_json(&data).unwrap();
        assert_eq!(user.id, "user_1");
        assert_eq!(user.username.as_deref(), Some("mkalinowska"));
        assert_eq!(user.email.as_deref(), Some("m@mail.example"));
        assert_eq!(user.updated_at, 1_765_000_000_123);
    }

    #[test]
    fn an_unverified_primary_email_is_not_kept() {
        let data = serde_json::json!({
            "id": "user_1",
            "username": null,
            "primary_email_address_id": "idn_1",
            "email_addresses": [
                {"id": "idn_1", "email_address": "m@mail.example", "verification": {"status": "unverified"}}
            ],
            "image_url": null,
            "updated_at": 1
        });
        let user = user_from_json(&data).unwrap();
        assert_eq!(user.email, None);
        assert_eq!(user.username, None);
    }
}
