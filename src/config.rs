//! Settings read from the environment at start.

use anyhow::Context as _;
use url::Url;

use crate::auth::clerk::ClerkConfig;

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
        })
    }

    /// The origin session tokens must be issued for (their `azp` claim).
    pub fn origin(&self) -> String {
        self.public_url.origin().ascii_serialization()
    }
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
