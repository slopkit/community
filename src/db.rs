//! The Postgres pool and its migrations.

use std::time::Duration;

use anyhow::Context as _;
use sqlx::{PgPool, postgres::PgPoolOptions};
use topcoat::context::{Cx, context};

/// Opens the pool, retrying for a minute while the database comes up.
pub async fn connect(url: &str) -> anyhow::Result<PgPool> {
    let mut attempt = 0;
    loop {
        match PgPoolOptions::new()
            .max_connections(10)
            .acquire_timeout(Duration::from_secs(5))
            .connect(url)
            .await
        {
            Ok(pool) => return Ok(pool),
            Err(error) if attempt < 30 => {
                attempt += 1;
                tracing::warn!(%error, attempt, "database not reachable yet");
                tokio::time::sleep(Duration::from_secs(2)).await;
            }
            Err(error) => return Err(error).context("cannot connect to the database"),
        }
    }
}

/// Applies the migrations in `migrations/` that have not run yet.
pub async fn migrate(pool: &PgPool) -> anyhow::Result<()> {
    sqlx::migrate!("./migrations")
        .run(pool)
        .await
        .context("database migrations failed")
}

/// The request's database pool.
pub fn db(cx: &Cx) -> &PgPool {
    context::<PgPool>(cx)
}
