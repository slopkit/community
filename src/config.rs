//! Settings read from the environment at start.

use std::fmt::Write as _;

use anyhow::Context as _;
use url::Url;

use crate::{api_key::Signer, auth::clerk::ClerkConfig, upload::store::S3Config};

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
    /// `MATRIX_ACCESS_TOKEN` (the bot's token). `None` when both are unset,
    /// which only a debug build allows: the hub then runs without rooms.
    pub matrix: Option<MatrixConfig>,
    /// The bucket Uploads go to, from `S3_ENDPOINT`, `S3_BUCKET`,
    /// `S3_ACCESS_KEY_ID`, `S3_SECRET_ACCESS_KEY` and `S3_REGION` (Push sets
    /// them). `None` when all are unset, which only a debug build allows:
    /// no uploads.
    pub s3: Option<S3Config>,
    /// The SlopKit collector, from `ANALYTICS_HOST` and `ANALYTICS_WRITE_KEY`.
    /// `None` when the key is unset: nothing is sent, from the server or
    /// the browser.
    pub analytics: Option<AnalyticsConfig>,
    /// Signs and checks API keys (`crate::api_key`), from `API_KEY_SECRET`.
    /// A debug build without it makes a random one at start, so keys made
    /// then stop working at the next start.
    pub api_keys: Signer,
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

/// The default collector when only the key is set.
pub const ANALYTICS_HOST: &str = "https://analytics.slopkit.dev";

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

/// Which settings must be present.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Required {
    /// Release builds (the pod and the cram binary): every setting the hub
    /// uses in production, so a forgotten one stops it at start instead of
    /// quietly turning a feature off.
    Everything,
    /// Debug builds (`topcoat dev`, tests): only the database and Clerk.
    /// Matrix and the bucket may be left out as a whole, which turns rooms
    /// and Uploads off.
    Minimum,
}

impl Required {
    /// `Everything` in release builds, `Minimum` in debug builds.
    pub const fn for_this_build() -> Self {
        if cfg!(debug_assertions) {
            Self::Minimum
        } else {
            Self::Everything
        }
    }
}

/// A setting the hub reads, and what goes in it (for the start-up error).
struct Setting {
    name: &'static str,
    what: &'static str,
    /// Needed even in debug builds.
    always: bool,
}

const fn setting(name: &'static str, what: &'static str, always: bool) -> Setting {
    Setting { name, what, always }
}

const DATABASE: &[Setting] = &[setting(
    "DATABASE_URL",
    "postgres://user:password@host:5432/database",
    true,
)];
const HUB: &[Setting] = &[setting(
    "PUBLIC_URL",
    "the origin browsers use, such as https://community.slopkit.dev",
    false,
)];
const CLERK: &[Setting] = &[
    setting("CLERK_PUBLISHABLE_KEY", "pk_live_… or pk_test_…", true),
    setting("CLERK_SECRET_KEY", "sk_live_… or sk_test_…", true),
    setting(
        "CLERK_WEBHOOK_SECRET",
        "whsec_…, signs /webhooks/clerk",
        false,
    ),
];
const API_KEYS: &[Setting] = &[setting(
    "API_KEY_SECRET",
    "a random secret of at least 32 bytes that signs API keys (openssl rand -hex 32)",
    false,
)];
const MATRIX: &[Setting] = &[
    setting(
        "MATRIX_HOMESERVER",
        "the homeserver's client API, such as https://matrix.slopkit.dev",
        false,
    ),
    setting("MATRIX_ACCESS_TOKEN", "the hub bot's access token", false),
];
const S3: &[Setting] = &[
    setting("S3_ENDPOINT", "the bucket's S3 endpoint URL", false),
    setting("S3_BUCKET", "the bucket Uploads go to", false),
    setting("S3_ACCESS_KEY_ID", "the bucket's access key", false),
    setting("S3_SECRET_ACCESS_KEY", "the bucket's secret key", false),
];

impl Config {
    /// Reads the settings from the process environment, with the
    /// requirements of this build ([`Required::for_this_build`]).
    pub fn from_env() -> anyhow::Result<Self> {
        Self::from_lookup(|name| std::env::var(name).ok(), Required::for_this_build())
    }

    /// Reads the settings through `lookup`. Every missing setting is
    /// reported in one error, each with what it should hold, so a first
    /// run shows the whole list at once.
    pub fn from_lookup(
        lookup: impl Fn(&str) -> Option<String>,
        required: Required,
    ) -> anyhow::Result<Self> {
        let get = |name: &str| {
            lookup(name)
                .map(|v| v.trim().to_owned())
                .filter(|v| !v.is_empty())
        };
        // `true`: all or nothing. Half a bucket is a mistake even where the
        // bucket itself may be left out.
        let groups = [
            (DATABASE, false),
            (HUB, false),
            (CLERK, false),
            (API_KEYS, false),
            (MATRIX, true),
            (S3, true),
        ];
        let mut missing: Vec<&Setting> = Vec::new();
        for (group, whole) in groups {
            let absent: Vec<&Setting> = group.iter().filter(|s| get(s.name).is_none()).collect();
            let partly_set = whole && absent.len() < group.len();
            missing.extend(
                absent
                    .into_iter()
                    .filter(|s| s.always || required == Required::Everything || partly_set),
            );
        }
        if !missing.is_empty() {
            let width = missing.iter().map(|s| s.name.len()).max().unwrap_or(0);
            let mut message = String::from(
                "missing configuration; set these environment variables (README: Configuration):",
            );
            for s in &missing {
                let _ = write!(message, "\n  {:width$}  {}", s.name, s.what);
            }
            anyhow::bail!(message);
        }

        let public_url = get("PUBLIC_URL").unwrap_or_else(|| "http://localhost:3000".to_owned());
        let matrix = match (get("MATRIX_HOMESERVER"), get("MATRIX_ACCESS_TOKEN")) {
            (Some(homeserver), Some(access_token)) => Some(MatrixConfig {
                homeserver: Url::parse(&homeserver).context("MATRIX_HOMESERVER is not a URL")?,
                access_token,
            }),
            _ => None,
        };
        let s3 = match get("S3_ENDPOINT") {
            Some(endpoint) => Some(S3Config {
                endpoint: Url::parse(&endpoint).context("S3_ENDPOINT is not a URL")?,
                bucket: get("S3_BUCKET").unwrap_or_default(),
                access_key_id: get("S3_ACCESS_KEY_ID").unwrap_or_default(),
                secret_access_key: get("S3_SECRET_ACCESS_KEY").unwrap_or_default(),
                region: get("S3_REGION").unwrap_or_else(|| "garage".to_owned()),
            }),
            None => None,
        };
        // Optional everywhere: without the key nothing is sent.
        let analytics = match get("ANALYTICS_WRITE_KEY") {
            Some(write_key) => {
                let host = get("ANALYTICS_HOST").unwrap_or_else(|| ANALYTICS_HOST.to_owned());
                let parsed = Url::parse(&host).context("ANALYTICS_HOST is not a URL")?;
                Some(AnalyticsConfig {
                    host: parsed.origin().ascii_serialization(),
                    write_key,
                })
            }
            None => None,
        };
        let public_url = Url::parse(&public_url).context("PUBLIC_URL is not a URL")?;
        let api_key_secret = match get("API_KEY_SECRET") {
            Some(secret) if secret.len() < 32 => {
                anyhow::bail!("API_KEY_SECRET is too short; use at least 32 bytes")
            }
            Some(secret) => secret,
            None => {
                tracing::warn!("API_KEY_SECRET is unset; API keys last until the next start");
                format!(
                    "{}{}",
                    uuid::Uuid::new_v4().simple(),
                    uuid::Uuid::new_v4().simple()
                )
            }
        };
        let api_keys = Signer::new(api_key_secret, public_url.origin().ascii_serialization());
        Ok(Self {
            database_url: get("DATABASE_URL").unwrap_or_default(),
            public_url,
            clerk: ClerkConfig::new(
                get("CLERK_PUBLISHABLE_KEY").unwrap_or_default(),
                get("CLERK_SECRET_KEY").unwrap_or_default(),
                get("CLERK_WEBHOOK_SECRET"),
            )
            .context("CLERK_PUBLISHABLE_KEY is not a Clerk publishable key")?,
            admin_emails: parse_emails(&get("ADMIN_EMAILS").unwrap_or_default()),
            matrix,
            s3,
            analytics,
            api_keys,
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
    use std::collections::HashMap;

    use super::{Config, Required, parse_emails};

    const CLERK_PK: &str = "pk_test_Y2xlcmsuZXhhbXBsZS5jb20k";

    fn load(vars: &[(&str, &str)], required: Required) -> anyhow::Result<Config> {
        let vars: HashMap<String, String> = vars
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect();
        Config::from_lookup(|name| vars.get(name).cloned(), required)
    }

    fn production() -> Vec<(&'static str, &'static str)> {
        vec![
            ("DATABASE_URL", "postgres://localhost/community"),
            ("PUBLIC_URL", "https://community.example"),
            ("CLERK_PUBLISHABLE_KEY", CLERK_PK),
            ("CLERK_SECRET_KEY", "sk_test_x"),
            ("CLERK_WEBHOOK_SECRET", "whsec_x"),
            ("API_KEY_SECRET", "0123456789abcdef0123456789abcdef"),
            ("MATRIX_HOMESERVER", "https://matrix.example"),
            ("MATRIX_ACCESS_TOKEN", "token"),
            ("S3_ENDPOINT", "https://s3.example"),
            ("S3_BUCKET", "bucket"),
            ("S3_ACCESS_KEY_ID", "key"),
            ("S3_SECRET_ACCESS_KEY", "secret"),
        ]
    }

    #[test]
    fn an_empty_environment_lists_every_setting_a_release_needs() {
        let error = load(&[], Required::Everything).unwrap_err().to_string();
        for name in [
            "DATABASE_URL",
            "PUBLIC_URL",
            "CLERK_PUBLISHABLE_KEY",
            "CLERK_SECRET_KEY",
            "CLERK_WEBHOOK_SECRET",
            "API_KEY_SECRET",
            "MATRIX_HOMESERVER",
            "MATRIX_ACCESS_TOKEN",
            "S3_ENDPOINT",
            "S3_BUCKET",
            "S3_ACCESS_KEY_ID",
            "S3_SECRET_ACCESS_KEY",
        ] {
            assert!(error.contains(name), "{name} not in: {error}");
        }
        assert!(!error.contains("ADMIN_EMAILS"), "{error}");
        assert!(!error.contains("S3_REGION"), "{error}");
    }

    #[test]
    fn a_release_with_everything_set_loads() {
        let config = load(&production(), Required::Everything).unwrap();
        assert!(config.matrix.is_some());
        assert_eq!(config.s3.unwrap().region, "garage");
    }

    #[test]
    fn a_short_api_key_secret_is_refused() {
        let mut vars = production();
        vars.retain(|(name, _)| *name != "API_KEY_SECRET");
        vars.push(("API_KEY_SECRET", "short"));
        let error = load(&vars, Required::Everything).unwrap_err().to_string();
        assert!(error.contains("API_KEY_SECRET is too short"), "{error}");
    }

    #[test]
    fn a_release_names_the_one_setting_left_out() {
        let vars: Vec<_> = production()
            .into_iter()
            .filter(|(k, _)| *k != "MATRIX_ACCESS_TOKEN")
            .collect();
        let error = load(&vars, Required::Everything).unwrap_err().to_string();
        assert!(error.contains("MATRIX_ACCESS_TOKEN"), "{error}");
        assert!(!error.contains("MATRIX_HOMESERVER"), "{error}");
    }

    #[test]
    fn a_debug_build_needs_only_the_database_and_clerk() {
        let error = load(&[], Required::Minimum).unwrap_err().to_string();
        assert!(error.contains("DATABASE_URL"), "{error}");
        assert!(error.contains("CLERK_SECRET_KEY"), "{error}");
        assert!(!error.contains("S3_BUCKET"), "{error}");
        assert!(!error.contains("MATRIX_HOMESERVER"), "{error}");

        let config = load(
            &[
                ("DATABASE_URL", "postgres://localhost/community"),
                ("CLERK_PUBLISHABLE_KEY", CLERK_PK),
                ("CLERK_SECRET_KEY", "sk_test_x"),
            ],
            Required::Minimum,
        )
        .unwrap();
        assert!(config.matrix.is_none() && config.s3.is_none());
        assert_eq!(config.public_url.as_str(), "http://localhost:3000/");
    }

    #[test]
    fn half_a_bucket_is_refused_even_in_a_debug_build() {
        let error = load(
            &[
                ("DATABASE_URL", "postgres://localhost/community"),
                ("CLERK_PUBLISHABLE_KEY", CLERK_PK),
                ("CLERK_SECRET_KEY", "sk_test_x"),
                ("S3_ENDPOINT", "https://s3.example"),
            ],
            Required::Minimum,
        )
        .unwrap_err()
        .to_string();
        assert!(error.contains("S3_BUCKET"), "{error}");
        assert!(error.contains("S3_SECRET_ACCESS_KEY"), "{error}");
    }

    #[test]
    fn admin_emails_split_on_commas_and_spaces() {
        assert_eq!(
            parse_emails(" Slopkit@Wito.dev, a@b.example  c@d.example,,x"),
            ["slopkit@wito.dev", "a@b.example", "c@d.example"]
        );
        assert_eq!(parse_emails(""), Vec::<String>::new());
    }
}
