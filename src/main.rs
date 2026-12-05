//! The SlopKit Community hub server.

use anyhow::Context as _;
use std::sync::Arc;

use community::{
    access, app,
    auth::backend::ClerkApi,
    config, db,
    matrix::{self, Chat, Rooms},
};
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
    let admins = access::role::bootstrap_admins(&pool, &config.admin_emails).await?;
    if admins > 0 {
        tracing::info!(admins, "made Admins from ADMIN_EMAILS");
    }

    let assets = AssetBundle::load().context(
        "no asset bundle next to the binary; run `topcoat dev` or `topcoat asset bundle`",
    )?;
    let chat = config.matrix.as_ref().map(|m| {
        Arc::new(Chat::new(
            matrix::Client::new(&m.homeserver, m.access_token.clone()),
            config.public_url.clone(),
        ))
    });
    // Rooms are synced in the background so a homeserver outage never keeps
    // the hub from starting.
    if let Some(chat) = &chat {
        tokio::spawn(chat.clone().sync_in_background(pool.clone()));
    } else {
        tracing::warn!("MATRIX_HOMESERVER or MATRIX_ACCESS_TOKEN unset; rooms are not managed");
    }
    let router = app::router(
        app::State {
            backend: Arc::new(ClerkApi::new(&config.clerk)),
            pool,
            config,
            rooms: Rooms(chat),
        },
        assets,
    );
    topcoat::start(router).await?;
    Ok(())
}
