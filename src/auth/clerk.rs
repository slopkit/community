//! The Clerk instance the hub talks to, derived from its keys.

use anyhow::{Context, bail};
use base64::{
    Engine,
    engine::general_purpose::{STANDARD, STANDARD_NO_PAD},
};
use sha1::{Digest, Sha1};

/// Whether the keys belong to a development or a production Clerk instance.
///
/// Development instances keep the browser's Clerk client in a "dev browser"
/// token instead of cookies on Clerk's domain, which changes the handshake.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InstanceKind {
    Development,
    Production,
}

/// The Clerk instance: keys, its Frontend API host and its cookie names.
#[derive(Clone, Debug)]
pub struct ClerkConfig {
    pub publishable_key: String,
    pub secret_key: String,
    /// The `whsec_…` signing secret of the webhook endpoint, when one exists.
    pub webhook_secret: Option<String>,
    pub kind: InstanceKind,
    /// Frontend API host, such as `factual-liger-6530.clerk.accounts.dev`.
    pub frontend_api: String,
    /// The suffix clerk-js adds to its cookie names for this instance.
    pub cookie_suffix: String,
}

impl ClerkConfig {
    pub fn new(
        publishable_key: impl Into<String>,
        secret_key: impl Into<String>,
        webhook_secret: Option<String>,
    ) -> anyhow::Result<Self> {
        let publishable_key = publishable_key.into();
        let (kind, frontend_api) = parse_publishable_key(&publishable_key)?;
        Ok(Self {
            cookie_suffix: cookie_suffix(&publishable_key),
            publishable_key,
            secret_key: secret_key.into(),
            webhook_secret,
            kind,
            frontend_api,
        })
    }

    /// `https://` URL of the Frontend API, without a trailing slash.
    pub fn frontend_api_url(&self) -> String {
        format!("https://{}", self.frontend_api)
    }

    /// The name clerk-js gives cookie `name` for this instance.
    pub fn suffixed(&self, name: &str) -> String {
        format!("{name}_{}", self.cookie_suffix)
    }
}

/// Reads the instance kind and the Frontend API host out of a publishable key
/// (`pk_test_…` or `pk_live_…`, then base64 of `<host>$`).
pub fn parse_publishable_key(key: &str) -> anyhow::Result<(InstanceKind, String)> {
    let (kind, encoded) = if let Some(rest) = key.strip_prefix("pk_test_") {
        (InstanceKind::Development, rest)
    } else if let Some(rest) = key.strip_prefix("pk_live_") {
        (InstanceKind::Production, rest)
    } else {
        bail!("a Clerk publishable key starts with pk_test_ or pk_live_");
    };
    let bytes = STANDARD
        .decode(encoded)
        .or_else(|_| STANDARD_NO_PAD.decode(encoded))
        .context("the Clerk publishable key is not base64")?;
    let decoded = String::from_utf8(bytes).context("the Clerk publishable key is not UTF-8")?;
    let Some(host) = decoded.strip_suffix('$') else {
        bail!("the Clerk publishable key does not end its host with $");
    };
    if host.is_empty() || host.contains('/') {
        bail!("the Clerk publishable key holds no Frontend API host");
    }
    Ok((kind, host.to_owned()))
}

/// The first 8 characters of the URL-safe base64 SHA-1 of the publishable
/// key, as `@clerk/shared` computes it.
pub fn cookie_suffix(publishable_key: &str) -> String {
    let digest = Sha1::digest(publishable_key.as_bytes());
    STANDARD
        .encode(digest)
        .replace('+', "-")
        .replace('/', "_")
        .chars()
        .take(8)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const DEV_KEY: &str = "pk_test_ZmFjdHVhbC1saWdlci02NTMwLmNsZXJrLmFjY291bnRzLmRldiQ";

    #[test]
    fn a_test_key_names_a_development_instance_and_its_frontend_api() {
        let (kind, host) = parse_publishable_key(DEV_KEY).unwrap();
        assert_eq!(kind, InstanceKind::Development);
        assert_eq!(host, "factual-liger-6530.clerk.accounts.dev");
    }

    #[test]
    fn a_live_key_names_a_production_instance() {
        let key = format!("pk_live_{}", STANDARD.encode("clerk.slopkit.dev$"));
        let (kind, host) = parse_publishable_key(&key).unwrap();
        assert_eq!(kind, InstanceKind::Production);
        assert_eq!(host, "clerk.slopkit.dev");
    }

    #[test]
    fn malformed_keys_are_rejected() {
        assert!(parse_publishable_key("sk_test_abc").is_err());
        assert!(parse_publishable_key("pk_test_%%%").is_err());
        let no_dollar = format!("pk_test_{}", STANDARD.encode("clerk.slopkit.dev"));
        assert!(parse_publishable_key(&no_dollar).is_err());
    }

    #[test]
    fn the_cookie_suffix_matches_clerk_js() {
        // Computed with Node: base64(sha1(key)) with + and / made URL-safe, first 8.
        assert_eq!(cookie_suffix(DEV_KEY), "dmKafay3");
    }

    #[test]
    fn suffixed_names_append_the_suffix() {
        let config = ClerkConfig::new(DEV_KEY, "sk_test_x", None).unwrap();
        assert_eq!(config.suffixed("__session"), "__session_dmKafay3");
        assert_eq!(
            config.frontend_api_url(),
            "https://factual-liger-6530.clerk.accounts.dev"
        );
    }
}
