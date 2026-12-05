//! Settings read from the environment at start.

use anyhow::Context as _;

/// What the hub needs from its environment.
#[derive(Clone, Debug)]
pub struct Config {
    /// `postgres://…`, from `DATABASE_URL` (Push sets it in the cluster).
    pub database_url: String,
}

impl Config {
    /// Reads the settings, failing on the first one that is missing.
    pub fn from_env() -> anyhow::Result<Self> {
        Ok(Self {
            database_url: std::env::var("DATABASE_URL").context("DATABASE_URL is not set")?,
        })
    }
}
