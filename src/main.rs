//! The SlopKit Community hub server.

use anyhow::Context as _;
use std::sync::Arc;

use community::{app, auth::backend::ClerkApi, config, db};
use topcoat::asset::AssetBundle;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "info,sqlx=warn".into()),
        )
        .init();

    let config = config::Config::from_env()?;
    let pool = db::connect(&config.database_url).await?;
    db::migrate(&pool).await?;

    let assets = AssetBundle::load().context(
        "no asset bundle next to the binary; run `topcoat dev` or `topcoat asset bundle`",
    )?;
    let router = app::router(
        app::State {
            backend: Arc::new(ClerkApi::new(&config.clerk)),
            pool,
            config,
        },
        assets,
    );
    topcoat::start(router).await?;
    Ok(())
}
