//! Uploads (GLOSSARY "Upload"): images a Member adds to a Suggestion or a
//! Comment.
//!
//! - **In:** [`accept`] checks the Member may upload and has room, then
//!   [`encode::encode`] sniffs, checks and re-encodes the file. The result
//!   goes to the [`Store`] under `uploads/<id>.<ext>` with a row in
//!   `uploads`.
//! - **Out:** `/uploads/<id>.<ext>` (`app::uploads::name`) serves it to this
//!   hub's pages only. [`crate::markdown::render`] turns exactly these paths
//!   into `<img>`; every other image address stays a link.
//! - **Attached:** saving a Suggestion or Comment calls [`attach`] with its
//!   body; [`check_count`] keeps a body to [`MAX_PER_POST`] images.
//! - **Orphans:** [`sweep_orphans`] deletes Uploads no saved body has shown
//!   within [`ORPHAN_AFTER`]; [`spawn_sweeper`] runs it hourly.

pub mod encode;
pub mod store;

use std::{fmt::Write as _, sync::Arc, time::Duration};

use chrono::{DateTime, Utc};
use pulldown_cmark::{Event, Parser, Tag};
use sha2::{Digest as _, Sha256};
use sqlx::{FromRow, PgExecutor, PgPool};
use tokio::sync::Semaphore;
use topcoat::context::{Cx, context};
use uuid::Uuid;

pub use encode::{Kind, MAX_BYTES, Refused};
pub use store::Store;

/// The most images one Suggestion or Comment may show.
pub const MAX_PER_POST: usize = 10;
/// The most Uploads a Member may hold that no saved post shows yet.
pub const MAX_PENDING: i64 = 30;
/// How long an Upload may wait to be posted before it is deleted.
pub const ORPHAN_AFTER: Duration = Duration::from_hours(24);
/// What the hint under an editor says.
pub const HINT: &str = "Drop images here or paste them. PNG, JPEG, WebP or GIF, up to 5 MB.";
/// The `accept` list of the editor and the file field.
pub const ACCEPT: &str = "image/png,image/jpeg,image/webp,image/gif";

/// The hub's bucket, when one is configured.
#[derive(Clone)]
pub struct Uploads(pub Option<Arc<dyn Store>>);

/// The request's store, if uploads are set up.
pub fn store(cx: &Cx) -> Option<&Arc<dyn Store>> {
    context::<Uploads>(cx).0.as_ref()
}

/// One Upload's row.
#[derive(Clone, Debug, FromRow)]
pub struct Upload {
    pub id: Uuid,
    pub owner_id: Uuid,
    pub content_type: String,
    pub size: i32,
    pub width: i32,
    pub height: i32,
    pub animated: bool,
    pub sha256: String,
    pub created_at: DateTime<Utc>,
    pub attached_at: Option<DateTime<Utc>>,
}

impl Upload {
    pub fn kind(&self) -> Kind {
        Kind::from_mime(&self.content_type).unwrap_or(Kind::Png)
    }

    /// Where the hub serves it: `/uploads/<id>.<ext>`.
    pub fn url(&self) -> String {
        url(self.id, self.kind())
    }

    /// Its object key in the bucket.
    pub fn key(&self) -> String {
        key(self.id, self.kind())
    }
}

pub fn url(id: Uuid, kind: Kind) -> String {
    format!("/uploads/{id}.{}", kind.ext())
}

pub fn key(id: Uuid, kind: Kind) -> String {
    format!("uploads/{id}.{}", kind.ext())
}

/// The Upload a hub path names: `/uploads/<uuid>.<ext>`, exactly, lowercase,
/// with no query, fragment, host or scheme.
pub fn parse_url(path: &str) -> Option<(Uuid, Kind)> {
    parse_name(path.strip_prefix("/uploads/")?)
}

/// The Upload a file name names: `<uuid>.<ext>`.
pub fn parse_name(name: &str) -> Option<(Uuid, Kind)> {
    let (id, ext) = name.split_once('.')?;
    if id.len() != 36 || id.bytes().any(|b| b.is_ascii_uppercase()) {
        return None;
    }
    Some((Uuid::parse_str(id).ok()?, Kind::from_ext(ext)?))
}

/// The distinct Uploads `source` shows as images, in order of appearance.
pub fn referenced(source: &str) -> Vec<Uuid> {
    let mut ids = Vec::new();
    for event in Parser::new(source) {
        if let Event::Start(Tag::Image { dest_url, .. }) = event
            && let Some((id, _)) = parse_url(&dest_url)
            && !ids.contains(&id)
        {
            ids.push(id);
        }
    }
    ids
}

/// The error for a body showing more than [`MAX_PER_POST`] images, if it does.
pub fn check_count(source: &str) -> Option<String> {
    let n = referenced(source).len();
    (n > MAX_PER_POST)
        .then(|| format!("Use at most {MAX_PER_POST} images in one post; this one has {n}."))
}

/// Marks the Uploads `source` shows as attached, so they are kept.
pub async fn attach(executor: impl PgExecutor<'_>, source: &str) -> sqlx::Result<()> {
    let ids = referenced(source);
    if ids.is_empty() {
        return Ok(());
    }
    sqlx::query(
        "UPDATE uploads SET attached_at = now() WHERE id = ANY($1) AND attached_at IS NULL",
    )
    .bind(&ids)
    .execute(executor)
    .await?;
    Ok(())
}

pub async fn find(pool: &PgPool, id: Uuid) -> sqlx::Result<Option<Upload>> {
    sqlx::query_as("SELECT * FROM uploads WHERE id = $1")
        .bind(id)
        .fetch_optional(pool)
        .await
}

/// Uploads by `owner` that no saved post shows yet.
pub async fn pending(pool: &PgPool, owner: Uuid) -> sqlx::Result<i64> {
    sqlx::query_scalar("SELECT count(*) FROM uploads WHERE owner_id = $1 AND attached_at IS NULL")
        .bind(owner)
        .fetch_one(pool)
        .await
}

/// Why [`accept`] did not store a file. `Display` is the Member's message.
#[derive(Debug)]
pub enum Refusal {
    /// The file itself (type, size, pixels).
    File(Refused),
    /// Too many Uploads waiting to be posted.
    TooMany,
    /// No bucket configured, or it failed.
    Unavailable,
}

impl std::fmt::Display for Refusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::File(refused) => refused.fmt(f),
            Self::TooMany => write!(
                f,
                "You have {MAX_PENDING} images waiting to be posted. Post them, or try again tomorrow."
            ),
            Self::Unavailable => {
                f.write_str("Images cannot be uploaded right now. Try again later.")
            }
        }
    }
}

/// At most two images are decoded at once, so a burst of uploads cannot
/// take all the memory.
static ENCODING: Semaphore = Semaphore::const_new(2);

/// Checks, re-encodes and stores `input` for `owner`. The caller has checked
/// the Permission (`app::uploads::UPLOAD_IMAGE`).
pub async fn accept(
    pool: &PgPool,
    store: Option<&Arc<dyn Store>>,
    owner: Uuid,
    input: Vec<u8>,
) -> anyhow::Result<Result<Upload, Refusal>> {
    let Some(store) = store else {
        return Ok(Err(Refusal::Unavailable));
    };
    if input.len() > MAX_BYTES {
        return Ok(Err(Refusal::File(Refused::TooLarge)));
    }
    if pending(pool, owner).await? >= MAX_PENDING {
        return Ok(Err(Refusal::TooMany));
    }
    let encoded = {
        let _permit = ENCODING.acquire().await?;
        tokio::task::spawn_blocking(move || encode::encode(&input)).await?
    };
    let encoded = match encoded {
        Ok(encoded) => encoded,
        Err(refused) => return Ok(Err(Refusal::File(refused))),
    };
    let id = Uuid::new_v4();
    let sha256 =
        Sha256::digest(&encoded.bytes)
            .iter()
            .fold(String::with_capacity(64), |mut hex, b| {
                let _ = write!(hex, "{b:02x}");
                hex
            });
    let size = i32::try_from(encoded.bytes.len())?;
    if let Err(error) = store
        .put(&key(id, encoded.kind), encoded.bytes, encoded.kind.mime())
        .await
    {
        tracing::error!(error = %format!("{error:#}"), "could not store an upload");
        return Ok(Err(Refusal::Unavailable));
    }
    let upload = sqlx::query_as(
        "INSERT INTO uploads (id, owner_id, content_type, size, width, height, animated, sha256)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8) RETURNING *",
    )
    .bind(id)
    .bind(owner)
    .bind(encoded.kind.mime())
    .bind(size)
    .bind(i32::try_from(encoded.width)?)
    .bind(i32::try_from(encoded.height)?)
    .bind(encoded.animated)
    .bind(sha256)
    .fetch_one(pool)
    .await?;
    Ok(Ok(upload))
}

/// Deletes Uploads older than `age` that no saved post has shown: the file
/// first, then the row, so a failed delete is retried next time. Returns
/// how many went.
pub async fn sweep_orphans(
    pool: &PgPool,
    store: &dyn Store,
    age: Duration,
) -> anyhow::Result<usize> {
    let cutoff = Utc::now() - chrono::Duration::from_std(age)?;
    let orphans: Vec<Upload> = sqlx::query_as(
        "SELECT * FROM uploads WHERE attached_at IS NULL AND created_at < $1 ORDER BY created_at LIMIT 500",
    )
    .bind(cutoff)
    .fetch_all(pool)
    .await?;
    let mut deleted = 0;
    for upload in orphans {
        store.delete(&upload.key()).await?;
        // Attached meanwhile? Then the row stays (and the image is gone,
        // which only happens to a post saved in the same second).
        let gone = sqlx::query("DELETE FROM uploads WHERE id = $1 AND attached_at IS NULL")
            .bind(upload.id)
            .execute(pool)
            .await?
            .rows_affected();
        deleted += usize::try_from(gone)?;
    }
    Ok(deleted)
}

/// Sweeps orphans every hour, starting a minute after start-up.
pub fn spawn_sweeper(pool: PgPool, store: Arc<dyn Store>) {
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_secs(60)).await;
        let mut every = tokio::time::interval(Duration::from_hours(1));
        loop {
            every.tick().await;
            match sweep_orphans(&pool, store.as_ref(), ORPHAN_AFTER).await {
                Ok(0) => {}
                Ok(n) => tracing::info!(deleted = n, "deleted orphaned uploads"),
                Err(error) => {
                    tracing::error!(error = %format!("{error:#}"), "sweeping orphaned uploads failed");
                }
            }
        }
    });
}

#[cfg(test)]
pub(crate) mod tests {
    use sqlx::PgPool;

    use super::{store::Memory, *};

    pub(crate) async fn member(pool: &PgPool, name: &str) -> Uuid {
        sqlx::query_scalar(
            "INSERT INTO members (clerk_user_id, username) VALUES ($1, $1) RETURNING id",
        )
        .bind(name)
        .fetch_one(pool)
        .await
        .unwrap()
    }

    #[test]
    fn only_exact_hub_paths_are_uploads() {
        let id = "0b9d2f43-6f0a-4a3e-9d55-5c1f3c2b7a10";
        assert!(parse_url(&format!("/uploads/{id}.png")).is_some());
        assert!(parse_url(&format!("/uploads/{id}.jpg")).is_some());
        for bad in [
            format!("https://evil.example/uploads/{id}.png"),
            format!("//evil.example/uploads/{id}.png"),
            format!("/uploads/{id}.svg"),
            format!("/uploads/{id}.png?x=1"),
            format!("/uploads/{id}.png#x"),
            format!("/uploads/../{id}.png"),
            format!("/uploads/{}.png", id.to_uppercase()),
            format!("/uploads/x/{id}.png"),
            "/uploads/.png".to_owned(),
        ] {
            assert_eq!(parse_url(&bad), None, "{bad}");
        }
    }

    #[test]
    fn references_are_the_distinct_upload_images() {
        let a = "0b9d2f43-6f0a-4a3e-9d55-5c1f3c2b7a10";
        let b = "1c9d2f43-6f0a-4a3e-9d55-5c1f3c2b7a10";
        let source = format!(
            "![a](/uploads/{a}.png) and again ![a2](/uploads/{a}.png)\n\n\
             [a link](/uploads/{b}.png) is not an image, nor `![x](/uploads/{b}.png)`\n\n\
             ![b](/uploads/{b}.gif) ![ext](https://x.example/p.png)"
        );
        let ids: Vec<String> = referenced(&source).iter().map(Uuid::to_string).collect();
        assert_eq!(ids, [a, b]);
    }

    #[test]
    fn ten_images_are_fine_eleven_are_not() {
        let body = |n: usize| {
            (0..n)
                .map(|_| format!("![x]({})", url(Uuid::new_v4(), Kind::Png)))
                .collect::<Vec<_>>()
                .join("\n")
        };
        assert_eq!(check_count(&body(10)), None);
        assert_eq!(
            check_count(&body(11)).as_deref(),
            Some("Use at most 10 images in one post; this one has 11.")
        );
    }

    #[sqlx::test]
    async fn accept_stores_the_reencoded_file_and_a_row(pool: PgPool) {
        let owner = member(&pool, "mk").await;
        let memory = Arc::new(Memory::default());
        let store: Arc<dyn Store> = memory.clone();
        let upload = accept(&pool, Some(&store), owner, encode::tests::png(30, 20))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(
            (upload.content_type.as_str(), upload.width, upload.height),
            ("image/png", 30, 20)
        );
        assert_eq!(upload.sha256.len(), 64);
        assert_eq!(memory.keys(), [upload.key()]);
        let stored = memory.get(&upload.key()).await.unwrap().unwrap();
        assert_eq!(usize::try_from(upload.size).unwrap(), stored.len());
        assert!(
            upload.url().starts_with("/uploads/") && upload.url().rsplit('.').next() == Some("png")
        );
        assert_eq!(
            find(&pool, upload.id).await.unwrap().unwrap().owner_id,
            owner
        );
    }

    #[sqlx::test]
    async fn accept_refuses_without_a_store_or_with_a_bad_file(pool: PgPool) {
        let owner = member(&pool, "mk").await;
        let refused = accept(&pool, None, owner, encode::tests::png(2, 2))
            .await
            .unwrap();
        assert!(matches!(refused, Err(Refusal::Unavailable)));
        let store: Arc<dyn Store> = Arc::new(Memory::default());
        let refused = accept(&pool, Some(&store), owner, b"GIF89a broken".to_vec())
            .await
            .unwrap();
        assert!(matches!(refused, Err(Refusal::File(Refused::Unreadable))));
    }

    #[sqlx::test]
    async fn a_member_holds_at_most_thirty_unposted(pool: PgPool) {
        let owner = member(&pool, "mk").await;
        let store: Arc<dyn Store> = Arc::new(Memory::default());
        for _ in 0..MAX_PENDING {
            sqlx::query(
                "INSERT INTO uploads (id, owner_id, content_type, size, width, height, sha256)
                 VALUES (gen_random_uuid(), $1, 'image/png', 1, 1, 1, '')",
            )
            .bind(owner)
            .execute(&pool)
            .await
            .unwrap();
        }
        let refused = accept(&pool, Some(&store), owner, encode::tests::png(2, 2))
            .await
            .unwrap();
        assert!(matches!(refused, Err(Refusal::TooMany)));
        sqlx::query("UPDATE uploads SET attached_at = now()")
            .execute(&pool)
            .await
            .unwrap();
        assert!(
            accept(&pool, Some(&store), owner, encode::tests::png(2, 2))
                .await
                .unwrap()
                .is_ok(),
            "posted ones do not count"
        );
    }

    #[sqlx::test]
    async fn orphans_go_after_a_day_attached_ones_stay(pool: PgPool) {
        let owner = member(&pool, "mk").await;
        let memory = Arc::new(Memory::default());
        let store: Arc<dyn Store> = memory.clone();
        let mut uploads = Vec::new();
        for _ in 0..3 {
            uploads.push(
                accept(&pool, Some(&store), owner, encode::tests::png(4, 4))
                    .await
                    .unwrap()
                    .unwrap(),
            );
        }
        let (old_orphan, old_attached, new_orphan) = (&uploads[0], &uploads[1], &uploads[2]);
        sqlx::query(
            "UPDATE uploads SET created_at = now() - interval '25 hours' WHERE id = ANY($1)",
        )
        .bind(vec![old_orphan.id, old_attached.id])
        .execute(&pool)
        .await
        .unwrap();
        attach(&pool, &format!("Look ![x]({})", old_attached.url()))
            .await
            .unwrap();

        let deleted = sweep_orphans(&pool, store.as_ref(), ORPHAN_AFTER)
            .await
            .unwrap();
        assert_eq!(deleted, 1);
        assert!(find(&pool, old_orphan.id).await.unwrap().is_none());
        let mut left = vec![old_attached.key(), new_orphan.key()];
        left.sort();
        assert_eq!(memory.keys(), left, "only the old orphan's file is gone");
    }
}
