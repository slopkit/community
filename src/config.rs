//! Settings read from the environment at start.

use anyhow::Context as _;
use url::Url;

use crate::{auth::clerk::ClerkConfig, upload::store::S3Config};

/// What the hub needs from its environment.
#[derive(Clone, Debug)]
pub struct Config {
    /// `postgres://…`, from `DATABASE_URL` (Push sets it in the cluster).
    pub database_url: String,
    /// The hub's public origin, from `PUBLIC_URL` (default
    /// `http://localhost:3000`). Handshake redirects come back here, and
    /// only session tokens issued for this origin are accepted.
    pub public_url: Url,
    /// The Clerk instance, from `CLERK_PUBLISHABLE_KEY`, `CLERK_SECRET_KEY`
    /// and, once the webhook endpoint exists, `CLERK_WEBHOOK_SECRET`.
    pub clerk: ClerkConfig,
    /// Email addresses whose Members become Admins, from `ADMIN_EMAILS`
    /// (separated by commas or spaces), lowercased.
    pub admin_emails: Vec<String>,
    /// The homeserver the hub's rooms live on, from `MATRIX_HOMESERVER` and
    /// `MATRIX_ACCESS_TOKEN` (the bot's token). `None` when either is unset:
    /// the hub then runs without managing rooms.
    pub matrix: Option<MatrixConfig>,
    /// The bucket Uploads go to, from `S3_ENDPOINT`, `S3_BUCKET`,
    /// `S3_ACCESS_KEY_ID`, `S3_SECRET_ACCESS_KEY` and `S3_REGION` (Push sets
    /// them). `None` when the endpoint or bucket is unset: no uploads.
    pub s3: Option<S3Config>,
    /// The SlopKit collector, from `ANALYTICS_HOST` and `ANALYTICS_WRITE_KEY`.
    /// `None` when the key is unset: nothing is sent, from the server or
    /// the browser.
    pub analytics: Option<AnalyticsConfig>,
}

/// Where events and page views go.
#[derive(Clone)]
pub struct AnalyticsConfig {
    /// The collector's origin, such as `https://analytics.slopkit.dev`.
    pub host: String,
    /// The `slopkit` instance's write key. It is public by design: the
    /// browser sends page views with it too.
    pub write_key: String,
}

impl std::fmt::Debug for AnalyticsConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AnalyticsConfig")
            .field("host", &self.host)
            .finish_non_exhaustive()
    }
}

/// Where the bot signs in, and with what.
#[derive(Clone)]
pub struct MatrixConfig {
    /// The client API base, such as `https://matrix.slopkit.dev`.
    pub homeserver: Url,
    pub access_token: String,
}

impl std::fmt::Debug for MatrixConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MatrixConfig")
            .field("homeserver", &self.homeserver.as_str())
            .finish_non_exhaustive()
    }
}

impl Config {
    /// Reads the settings, failing on the first one that is missing.
    pub fn from_env() -> anyhow::Result<Self> {
        let var = |name: &str| std::env::var(name).with_context(|| format!("{name} is not set"));
        let public_url =
            std::env::var("PUBLIC_URL").unwrap_or_else(|_| "http://localhost:3000".to_owned());
        Ok(Self {
            database_url: var("DATABASE_URL")?,
            public_url: Url::parse(&public_url).context("PUBLIC_URL is not a URL")?,
            clerk: ClerkConfig::new(
                var("CLERK_PUBLISHABLE_KEY")?,
                var("CLERK_SECRET_KEY")?,
                std::env::var("CLERK_WEBHOOK_SECRET")
                    .ok()
                    .filter(|secret| !secret.is_empty()),
            )
            .context("CLERK_PUBLISHABLE_KEY")?,
            admin_emails: parse_emails(&std::env::var("ADMIN_EMAILS").unwrap_or_default()),
            matrix: matrix_from_env()?,
            s3: S3Config::from_env("S3_")?,
            analytics: analytics_from_env()?,
        })
    }

    /// The origin session tokens must be issued for (their `azp` claim).
    pub fn origin(&self) -> String {
        self.public_url.origin().ascii_serialization()
    }
}

fn matrix_from_env() -> anyhow::Result<Option<MatrixConfig>> {
    let set = |name: &str| std::env::var(name).ok().filter(|v| !v.trim().is_empty());
    match (set("MATRIX_HOMESERVER"), set("MATRIX_ACCESS_TOKEN")) {
        (Some(homeserver), Some(access_token)) => Ok(Some(MatrixConfig {
            homeserver: Url::parse(homeserver.trim()).context("MATRIX_HOMESERVER is not a URL")?,
            access_token: access_token.trim().to_owned(),
        })),
        _ => Ok(None),
    }
}

/// The default collector when only the key is set.
pub const ANALYTICS_HOST: &str = "https://analytics.slopkit.dev";

fn analytics_from_env() -> anyhow::Result<Option<AnalyticsConfig>> {
    let set = |name: &str| {
        std::env::var(name)
            .ok()
            .map(|v| v.trim().to_owned())
            .filter(|v| !v.is_empty())
    };
    let Some(write_key) = set("ANALYTICS_WRITE_KEY") else {
        return Ok(None);
    };
    let host = set("ANALYTICS_HOST").unwrap_or_else(|| ANALYTICS_HOST.to_owned());
    let parsed = Url::parse(&host).context("ANALYTICS_HOST is not a URL")?;
    Ok(Some(AnalyticsConfig {
        host: parsed.origin().ascii_serialization(),
        write_key,
    }))
}

/// The addresses in a comma- or space-separated list, lowercased.
pub fn parse_emails(list: &str) -> Vec<String> {
    list.split([',', ' ', '\n', '\t'])
        .map(str::trim)
        .filter(|email| email.contains('@'))
        .map(str::to_lowercase)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::parse_emails;

    #[test]
    fn admin_emails_split_on_commas_and_spaces() {
        assert_eq!(
            parse_emails(" Slopkit@Wito.dev, a@b.example  c@d.example,,x"),
            ["slopkit@wito.dev", "a@b.example", "c@d.example"]
        );
        assert_eq!(parse_emails(""), Vec::<String>::new());
    }
}
