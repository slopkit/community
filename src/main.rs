//! The Mob server: the SlopKit feature request hub.

use anyhow::Context as _;
use std::sync::Arc;

use community::{
    access,
    analytics::{Analytics, Collector},
    app,
    auth::backend::ClerkApi,
    changelog,
    chat::{Timelines, sync::Syncer},
    config, db,
    matrix::{self, Chat, Rooms},
    upload::{self, Store, Uploads, store::S3},
};
use topcoat::asset::AssetBundle;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    if let Some(arg) = std::env::args().nth(1) {
        match arg.as_str() {
            "--version" | "-V" => {
                println!("community {}", env!("CARGO_PKG_VERSION"));
                return Ok(());
            }
            "--help" | "-h" => {
                println!(
                    "community {}: the Mob server, the SlopKit feature request hub.\n\n\
                     Takes no arguments; it reads its settings from the environment\n\
                     (DATABASE_URL, PUBLIC_URL, CLERK_*, MATRIX_*, S3_*, HOST, PORT) and\n\
                     lists the missing ones at start. See the README, Configuration.",
                    env!("CARGO_PKG_VERSION")
                );
                return Ok(());
            }
            other => anyhow::bail!("unknown argument {other:?}; try --help"),
        }
    }
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "info,sqlx=warn".into()),
        )
        .init();

    let config = match config::Config::from_env() {
        Ok(config) => config,
        Err(error) => {
            eprintln!("community: {error:#}");
            std::process::exit(2);
        }
    };
    let pool = db::connect(&config.database_url).await?;
    db::migrate(&pool).await?;
    let admins = access::role::bootstrap_admins(&pool, &config.admin_emails).await?;
    if admins > 0 {
        tracing::info!(admins, "made Admins from ADMIN_EMAILS");
    }

    let assets = AssetBundle::load().context(
        "no asset bundle next to the binary; run `topcoat dev` or `topcoat asset bundle`",
    )?;
    let client = config
        .matrix
        .as_ref()
        .map(|m| matrix::Client::new(&m.homeserver, m.access_token.clone()));
    let chat = client
        .clone()
        .map(|client| Arc::new(Chat::new(client, config.public_url.clone())));
    let timelines = Arc::new(Timelines::new(client.clone()));
    // Rooms are synced in the background so a homeserver outage never keeps
    // the hub from starting.
    // MATRIX_READ_ONLY=1 is for local development against the real
    // homeserver: the chat pages fill in, but rooms are left alone (a sync
    // from a local database would rewrite their topics).
    let manage_rooms = std::env::var("MATRIX_READ_ONLY").is_err();
    if let (Some(chat), Some(client)) = (&chat, client) {
        if manage_rooms {
            tokio::spawn(chat.clone().sync_in_background(pool.clone()));
        }
        // The timelines the chat pages read, kept current by `/sync`.
        tokio::spawn(Syncer::new(client, timelines.clone()).run());
    } else {
        tracing::warn!("MATRIX_HOMESERVER or MATRIX_ACCESS_TOKEN unset; rooms are not managed");
    }
    let store: Option<Arc<dyn Store>> = if let Some(s3) = &config.s3 {
        Some(Arc::new(S3::new(s3)?))
    } else {
        tracing::warn!("S3_ENDPOINT or S3_BUCKET unset; uploads are off");
        None
    };

    if let Some(store) = &store {
        upload::spawn_sweeper(pool.clone(), store.clone());
    }
    let analytics = if let Some(a) = &config.analytics {
        tracing::info!(host = %a.host, "sending analytics");
        Analytics::new(Collector::start(&a.host, &a.write_key))
    } else {
        tracing::warn!("ANALYTICS_WRITE_KEY unset; no analytics are sent");
        Analytics::off()
    };
    let changelogs = changelog::Changelogs::new(Arc::new(changelog::Http::new()?));
    changelogs.clone().spawn(pool.clone());
    let router = app::router(
        app::State {
            backend: Arc::new(ClerkApi::new(&config.clerk)),
            changelogs,
            pool,
            config,
            rooms: Rooms(chat),
            timelines,
            uploads: Uploads(store),
            analytics,
        },
        assets,
    );
    topcoat::start(router).await?;
    Ok(())
}
