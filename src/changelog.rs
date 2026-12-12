//! Changelogs (GLOSSARY "Changelog"): each Project's release notes, read from
//! its repository's `CHANGELOG.md`, its GitLab Releases, or both.
//!
//! Pages only ever read the cache in Postgres. A background task refreshes
//! every Project every [`REFRESH_EVERY`], and an Admin can ask for a refresh
//! on `/admin/projects`. Fetches are conditional (`ETag`, `Last-Modified`). When a
//! source fails, the last good copy stays and the error is kept for Admins.

pub mod parse;
pub mod render;

use std::{sync::Arc, time::Duration};

use anyhow::Context as _;
use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use reqwest::{StatusCode, header};
use sqlx::{FromRow, PgPool};
use tokio::sync::Mutex;
use url::Url;
use uuid::Uuid;

use crate::project::{self, ChangelogSource, Project};

/// How often the background task refreshes every Changelog.
pub const REFRESH_EVERY: Duration = Duration::from_mins(15);

/// How long the summary in feeds may run, in characters.
const SUMMARY_CHARS: usize = 220;

/// One of the two places a Changelog comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// `CHANGELOG.md` at the head of the default branch.
    File,
    /// The GitLab Releases API.
    Releases,
}

impl Kind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::File => "changelog",
            Self::Releases => "releases",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::File => "CHANGELOG.md",
            Self::Releases => "GitLab Releases",
        }
    }

    fn parse(value: &str) -> Option<Self> {
        [Self::File, Self::Releases]
            .into_iter()
            .find(|k| k.as_str() == value)
    }

    /// The kinds a Project's `changelog_source` reads.
    pub fn of(source: ChangelogSource) -> &'static [Self] {
        match source {
            ChangelogSource::File => &[Self::File],
            ChangelogSource::Releases => &[Self::Releases],
            ChangelogSource::Both => &[Self::File, Self::Releases],
            ChangelogSource::None => &[],
        }
    }
}

/// Where each source of a Project lives, worked out from its repository URL.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Locations {
    /// `https://host/group/repo`, without a trailing slash or `.git`.
    pub repo: String,
    pub host: String,
    pub path: String,
}

impl Locations {
    pub fn of(project: &Project) -> Option<Self> {
        let url = Url::parse(project.repo_url.as_deref()?).ok()?;
        let host = url.host_str()?.to_owned();
        let path = project.repo_path()?;
        let origin = url.origin().ascii_serialization();
        Some(Self {
            repo: format!("{origin}/{path}"),
            host,
            path,
        })
    }

    /// The URL the hub fetches for `kind`.
    pub fn fetch_url(&self, kind: Kind) -> String {
        match kind {
            // The raw endpoint answers with an ETag; the API's raw file doesn't.
            Kind::File => format!("{}/-/raw/HEAD/CHANGELOG.md", self.repo),
            Kind::Releases => {
                let id: String =
                    url::form_urlencoded::byte_serialize(self.path.as_bytes()).collect();
                let origin = self
                    .repo
                    .strip_suffix(&format!("/{}", self.path))
                    .unwrap_or(&self.repo);
                format!("{origin}/api/v4/projects/{id}/releases?per_page=100")
            }
        }
    }

    /// The page a reader opens to see `kind` at its source.
    pub fn page_url(&self, kind: Kind) -> String {
        match kind {
            Kind::File => format!("{}/-/blob/HEAD/CHANGELOG.md", self.repo),
            Kind::Releases => format!("{}/-/releases", self.repo),
        }
    }

    /// What relative links in release notes resolve against.
    pub fn link_base(&self) -> Option<Url> {
        Url::parse(&format!("{}/-/blob/HEAD/", self.repo)).ok()
    }
}

/// The answer to a conditional GET.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Fetched {
    NotModified,
    Body {
        body: String,
        etag: Option<String>,
        last_modified: Option<String>,
    },
}

/// Fetches a source over HTTP. A trait, so tests can stand in for GitLab.
#[async_trait]
pub trait Fetch: Send + Sync {
    /// `GET url`, conditional on `etag` and `last_modified` when given. Any
    /// answer other than 200 or 304 is an error.
    async fn get(
        &self,
        url: &str,
        etag: Option<&str>,
        last_modified: Option<&str>,
    ) -> anyhow::Result<Fetched>;
}

/// The real fetcher.
pub struct Http(reqwest::Client);

impl Http {
    pub fn new() -> anyhow::Result<Self> {
        Ok(Self(
            reqwest::Client::builder()
                .user_agent("slopkit-community-hub (changelogs)")
                .timeout(Duration::from_secs(20))
                .build()?,
        ))
    }
}

/// Bodies larger than this are refused.
const MAX_BODY: usize = 2 * 1024 * 1024;

#[async_trait]
impl Fetch for Http {
    async fn get(
        &self,
        url: &str,
        etag: Option<&str>,
        last_modified: Option<&str>,
    ) -> anyhow::Result<Fetched> {
        let mut request = self.0.get(url);
        if let Some(etag) = etag {
            request = request.header(header::IF_NONE_MATCH, etag);
        }
        if let Some(since) = last_modified {
            request = request.header(header::IF_MODIFIED_SINCE, since);
        }
        let response = request.send().await.context("request failed")?;
        match response.status() {
            StatusCode::NOT_MODIFIED => Ok(Fetched::NotModified),
            StatusCode::OK => {
                let header = |name| {
                    response
                        .headers()
                        .get(name)
                        .and_then(|v: &header::HeaderValue| v.to_str().ok())
                        .map(str::to_owned)
                };
                let etag = header(header::ETAG);
                let last_modified = header(header::LAST_MODIFIED);
                let bytes = response.bytes().await.context("reading the body failed")?;
                anyhow::ensure!(bytes.len() <= MAX_BODY, "the response is over 2 MB");
                let body = String::from_utf8(bytes.to_vec()).context("the body is not UTF-8")?;
                Ok(Fetched::Body {
                    body,
                    etag,
                    last_modified,
                })
            }
            status => anyhow::bail!("HTTP {status}"),
        }
    }
}

/// The fetcher and the lock that keeps two refreshes from running at once.
#[derive(Clone)]
pub struct Changelogs {
    fetch: Arc<dyn Fetch>,
    running: Arc<Mutex<()>>,
}

impl Changelogs {
    pub fn new(fetch: Arc<dyn Fetch>) -> Self {
        Self {
            fetch,
            running: Arc::new(Mutex::new(())),
        }
    }

    /// Refreshes every Project, a few at a time.
    pub async fn refresh_all(&self, pool: &PgPool) -> anyhow::Result<()> {
        let _guard = self.running.lock().await;
        let projects = project::list(pool).await?;
        let mut tasks = tokio::task::JoinSet::new();
        for chunk in projects.chunks(4) {
            for p in chunk.iter().cloned() {
                let pool = pool.clone();
                let fetch = self.fetch.clone();
                tasks.spawn(async move {
                    let slug = p.slug.clone();
                    (slug, refresh_project(&pool, fetch.as_ref(), &p).await)
                });
            }
            while let Some(done) = tasks.join_next().await {
                if let Ok((slug, Err(error))) = done {
                    tracing::warn!(%slug, error = format!("{error:#}"), "changelog refresh failed");
                }
            }
        }
        Ok(())
    }

    /// Refreshes one Project.
    pub async fn refresh(&self, pool: &PgPool, project: &Project) -> anyhow::Result<()> {
        let _guard = self.running.lock().await;
        refresh_project(pool, self.fetch.as_ref(), project).await
    }

    /// Refreshes everything now and then every [`REFRESH_EVERY`], for as
    /// long as the server runs.
    pub fn spawn(self, pool: PgPool) {
        tokio::spawn(async move {
            let mut every = tokio::time::interval(REFRESH_EVERY);
            every.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
            loop {
                every.tick().await;
                if let Err(error) = self.refresh_all(&pool).await {
                    tracing::warn!(error = format!("{error:#}"), "changelog refresh failed");
                }
            }
        });
    }
}

/// The cached state of one source.
#[derive(Clone, Debug, FromRow)]
pub struct SourceRow {
    pub project_id: Uuid,
    pub kind: String,
    pub url: String,
    pub etag: Option<String>,
    pub last_modified: Option<String>,
    pub body: Option<String>,
    pub fetched_at: Option<DateTime<Utc>>,
    pub checked_at: DateTime<Utc>,
    pub error: Option<String>,
}

impl SourceRow {
    pub fn kind(&self) -> Option<Kind> {
        Kind::parse(&self.kind)
    }
}

/// Fetches each of the Project's sources and rebuilds its releases from the
/// copies in the cache. Sources the Project no longer reads are dropped.
pub async fn refresh_project(
    pool: &PgPool,
    fetch: &dyn Fetch,
    project: &Project,
) -> anyhow::Result<()> {
    let locations = Locations::of(project);
    let kinds: &[Kind] = if locations.is_some() {
        Kind::of(project.changelog_source())
    } else {
        &[]
    };
    let keep: Vec<String> = kinds.iter().map(|k| k.as_str().to_owned()).collect();
    sqlx::query("DELETE FROM changelog_sources WHERE project_id = $1 AND NOT kind = ANY($2)")
        .bind(project.id)
        .bind(&keep)
        .execute(pool)
        .await?;

    let mut file = None;
    let mut releases = None;
    if let Some(locations) = &locations {
        for &kind in kinds {
            let parsed =
                refresh_source(pool, fetch, project.id, kind, &locations.fetch_url(kind)).await?;
            match kind {
                Kind::File => file = parsed,
                Kind::Releases => releases = parsed,
            }
        }
    }
    let list = match (file, releases) {
        (Some(file), Some(releases)) => parse::merge(file, releases),
        (Some(mut one), None) | (None, Some(mut one)) => {
            parse::sort(&mut one);
            one
        }
        (None, None) => Vec::new(),
    };
    store_releases(pool, project.id, locations.as_ref(), &list).await
}

/// Brings one source's cache up to date and parses the cached copy. A failed
/// fetch, or a new copy that doesn't parse, keeps the previous copy and
/// records the error.
async fn refresh_source(
    pool: &PgPool,
    fetch: &dyn Fetch,
    project_id: Uuid,
    kind: Kind,
    url: &str,
) -> anyhow::Result<Option<Vec<parse::Release>>> {
    let row: Option<SourceRow> =
        sqlx::query_as("SELECT * FROM changelog_sources WHERE project_id = $1 AND kind = $2")
            .bind(project_id)
            .bind(kind.as_str())
            .fetch_optional(pool)
            .await?;
    // A new address starts over: its ETag and copy belong to the old one.
    let row = row.filter(|r| r.url == url);
    let (etag, last_modified) = row
        .as_ref()
        .filter(|r| r.body.is_some())
        .map_or((None, None), |r| {
            (r.etag.as_deref(), r.last_modified.as_deref())
        });

    let outcome = fetch.get(url, etag, last_modified).await;
    let (body, etag, last_modified, error, fetched) = match outcome {
        Ok(Fetched::NotModified) => (
            row.as_ref().and_then(|r| r.body.clone()),
            etag.map(str::to_owned),
            last_modified.map(str::to_owned),
            None,
            true,
        ),
        Ok(Fetched::Body {
            body,
            etag: new_etag,
            last_modified: new_last_modified,
        }) => match parse_source(kind, &body) {
            Ok(_) => (Some(body), new_etag, new_last_modified, None, true),
            Err(error) => (
                row.as_ref().and_then(|r| r.body.clone()),
                etag.map(str::to_owned),
                last_modified.map(str::to_owned),
                Some(format!("{error:#}")),
                false,
            ),
        },
        Err(error) => (
            row.as_ref().and_then(|r| r.body.clone()),
            etag.map(str::to_owned),
            last_modified.map(str::to_owned),
            Some(format!("{error:#}")),
            false,
        ),
    };
    sqlx::query(
        "INSERT INTO changelog_sources
             (project_id, kind, url, etag, last_modified, body, fetched_at, checked_at, error)
         VALUES ($1, $2, $3, $4, $5, $6, CASE WHEN $7::boolean THEN now() END, now(), $8)
         ON CONFLICT (project_id, kind) DO UPDATE SET
             url = EXCLUDED.url, etag = EXCLUDED.etag,
             last_modified = EXCLUDED.last_modified, body = EXCLUDED.body,
             fetched_at = CASE WHEN $7::boolean THEN now()
                               WHEN changelog_sources.url = EXCLUDED.url
                               THEN changelog_sources.fetched_at END,
             checked_at = now(), error = EXCLUDED.error",
    )
    .bind(project_id)
    .bind(kind.as_str())
    .bind(url)
    .bind(&etag)
    .bind(&last_modified)
    .bind(&body)
    .bind(fetched)
    .bind(&error)
    .execute(pool)
    .await?;
    Ok(body.and_then(|b| parse_source(kind, &b).ok()))
}

/// The releases in a source's text. A `CHANGELOG.md` without a single
/// release heading counts as malformed.
fn parse_source(kind: Kind, body: &str) -> anyhow::Result<Vec<parse::Release>> {
    match kind {
        Kind::File => {
            let releases = parse::keep_a_changelog(body);
            anyhow::ensure!(
                !releases.is_empty() || body.trim().is_empty(),
                "no release headings (## [version] - date) in CHANGELOG.md"
            );
            Ok(releases)
        }
        Kind::Releases => parse::gitlab_releases(body).context("not a GitLab Releases list"),
    }
}

/// Replaces the Project's rendered releases.
async fn store_releases(
    pool: &PgPool,
    project_id: Uuid,
    locations: Option<&Locations>,
    releases: &[parse::Release],
) -> anyhow::Result<()> {
    let base = locations.and_then(Locations::link_base);
    let mut tx = pool.begin().await?;
    sqlx::query("DELETE FROM changelog_releases WHERE project_id = $1")
        .bind(project_id)
        .execute(&mut *tx)
        .await?;
    for (position, release) in releases.iter().enumerate() {
        sqlx::query(
            "INSERT INTO changelog_releases
                 (project_id, position, version, released_on, url, html, summary)
             VALUES ($1, $2, $3, $4, $5, $6, $7)",
        )
        .bind(project_id)
        .bind(i32::try_from(position).unwrap_or(i32::MAX))
        .bind(&release.version)
        .bind(release.date)
        .bind(
            release
                .url
                .as_deref()
                .filter(|u| u.starts_with("https://") || u.starts_with("http://")),
        )
        .bind(render::release_html(release, base.as_ref()))
        .bind(render::release_summary(release, SUMMARY_CHARS))
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(())
}

/// A release as pages show it, with its Project.
#[derive(Clone, Debug, PartialEq, Eq, FromRow)]
pub struct Entry {
    pub project_id: Uuid,
    pub project_slug: String,
    pub project_name: String,
    /// `None` for Unreleased.
    pub version: Option<String>,
    pub released_on: Option<NaiveDate>,
    pub url: Option<String>,
    /// Sanitised HTML.
    pub html: String,
    /// Inline HTML, `<code>` only.
    pub summary: String,
    /// The Shipped Suggestions of this Project whose version is this
    /// release's, filled by [`attach_shipped`].
    #[sqlx(skip)]
    pub shipped: Vec<Shipped>,
}

/// A Shipped Suggestion as a release lists it.
#[derive(Clone, Debug, PartialEq, Eq, FromRow)]
pub struct Shipped {
    pub id: i64,
    pub title: String,
    pub votes: i64,
    #[sqlx(skip)]
    version: String,
}

#[derive(FromRow)]
struct ShippedRow {
    project_id: Uuid,
    id: i64,
    title: String,
    votes: i64,
    shipped_version: String,
}

/// Fills each release's [`Entry::shipped`]: the Shipped Suggestions about
/// its Project whose version matches, compared without tag prefixes
/// (`v0.4.0` matches `0.4.0`). Most voted first.
pub async fn attach_shipped(pool: &PgPool, entries: &mut [Entry]) -> sqlx::Result<()> {
    let mut projects: Vec<Uuid> = entries
        .iter()
        .filter(|e| e.version.is_some())
        .map(|e| e.project_id)
        .collect();
    projects.sort_unstable();
    projects.dedup();
    if projects.is_empty() {
        return Ok(());
    }
    let rows: Vec<ShippedRow> = sqlx::query_as(
        "SELECT sp.project_id, s.id, s.title, COALESCE(vc.votes, 0) AS votes, s.shipped_version
         FROM suggestions s
         JOIN suggestion_projects sp ON sp.suggestion_id = s.id
         LEFT JOIN suggestion_vote_counts vc ON vc.suggestion_id = s.id
         WHERE s.status = 'shipped' AND s.deleted_at IS NULL
           AND s.shipped_version IS NOT NULL AND sp.project_id = ANY($1)
         ORDER BY votes DESC, s.id",
    )
    .bind(&projects)
    .fetch_all(pool)
    .await?;
    let mut by_project: std::collections::HashMap<Uuid, Vec<Shipped>> =
        std::collections::HashMap::new();
    for row in rows {
        by_project.entry(row.project_id).or_default().push(Shipped {
            id: row.id,
            title: row.title,
            votes: row.votes,
            version: parse::normalize_version(&row.shipped_version),
        });
    }
    for entry in entries {
        let (Some(version), Some(list)) = (&entry.version, by_project.get(&entry.project_id))
        else {
            continue;
        };
        let version = parse::normalize_version(version);
        entry.shipped = list
            .iter()
            .filter(|s| s.version == version)
            .cloned()
            .collect();
    }
    Ok(())
}

impl Entry {
    pub fn version_label(&self) -> &str {
        self.version.as_deref().unwrap_or("Unreleased")
    }
}

const ENTRY: &str = "SELECT r.project_id, p.slug AS project_slug, p.name AS project_name,
        r.version, r.released_on, r.url, r.html, r.summary
    FROM changelog_releases r JOIN projects p ON p.id = r.project_id";

/// Releases of every Project: dated ones newest first, then Unreleased ones
/// in Project order.
pub async fn latest(pool: &PgPool, limit: i64) -> sqlx::Result<Vec<Entry>> {
    sqlx::query_as(&format!(
        "{ENTRY} ORDER BY r.released_on DESC NULLS LAST, p.position, r.position LIMIT $1"
    ))
    .bind(limit)
    .fetch_all(pool)
    .await
}

/// One Project's releases in its own order (Unreleased first).
pub async fn for_project(pool: &PgPool, project_id: Uuid, limit: i64) -> sqlx::Result<Vec<Entry>> {
    sqlx::query_as(&format!(
        "{ENTRY} WHERE r.project_id = $1 ORDER BY r.position LIMIT $2"
    ))
    .bind(project_id)
    .bind(limit)
    .fetch_all(pool)
    .await
}

/// The Projects that have at least one release, in display order.
pub async fn projects_with_releases(pool: &PgPool) -> sqlx::Result<Vec<Uuid>> {
    sqlx::query_scalar(
        "SELECT p.id FROM projects p
         WHERE EXISTS (SELECT 1 FROM changelog_releases r WHERE r.project_id = p.id)
         ORDER BY p.position, lower(p.name)",
    )
    .fetch_all(pool)
    .await
}

/// Every cached source, for the admin screen.
pub async fn sources(pool: &PgPool) -> sqlx::Result<Vec<SourceRow>> {
    sqlx::query_as("SELECT * FROM changelog_sources ORDER BY project_id, kind")
        .fetch_all(pool)
        .await
}

#[cfg(test)]
pub mod tests {
    use std::{
        collections::HashMap,
        sync::{Arc, Mutex},
    };

    use super::*;

    /// A request the fake saw: the URL and the `If-None-Match` it carried.
    pub type Request = (String, Option<String>);

    /// A stand-in for GitLab: answers from a map of URL to body, honours
    /// `If-None-Match`, and records each request.
    #[derive(Default, Clone)]
    pub struct FakeGitLab {
        pub bodies: Arc<Mutex<HashMap<String, Result<String, String>>>>,
        pub requests: Arc<Mutex<Vec<Request>>>,
    }

    impl FakeGitLab {
        pub fn serve(&self, url: &str, body: &str) {
            self.bodies
                .lock()
                .unwrap()
                .insert(url.to_owned(), Ok(body.to_owned()));
        }

        pub fn fail(&self, url: &str, error: &str) {
            self.bodies
                .lock()
                .unwrap()
                .insert(url.to_owned(), Err(error.to_owned()));
        }

        pub fn etag(body: &str) -> String {
            format!(
                "\"{:x}\"",
                body.len() * 31 + body.bytes().map(usize::from).sum::<usize>()
            )
        }
    }

    #[async_trait]
    impl Fetch for FakeGitLab {
        async fn get(
            &self,
            url: &str,
            etag: Option<&str>,
            _last_modified: Option<&str>,
        ) -> anyhow::Result<Fetched> {
            self.requests
                .lock()
                .unwrap()
                .push((url.to_owned(), etag.map(str::to_owned)));
            match self.bodies.lock().unwrap().get(url) {
                None => anyhow::bail!("HTTP 404 Not Found"),
                Some(Err(error)) => anyhow::bail!("{error}"),
                Some(Ok(body)) => {
                    let tag = Self::etag(body);
                    if etag == Some(tag.as_str()) {
                        Ok(Fetched::NotModified)
                    } else {
                        Ok(Fetched::Body {
                            body: body.clone(),
                            etag: Some(tag),
                            last_modified: None,
                        })
                    }
                }
            }
        }
    }

    pub fn fixture(name: &str) -> String {
        std::fs::read_to_string(format!(
            "{}/tests/fixtures/changelog/{name}",
            env!("CARGO_MANIFEST_DIR")
        ))
        .unwrap()
    }

    pub const POT_FILE: &str = "https://gitlab.techtailors.net/slopkit/pot/-/raw/HEAD/CHANGELOG.md";
    pub const POT_RELEASES: &str =
        "https://gitlab.techtailors.net/api/v4/projects/slopkit%2Fpot/releases?per_page=100";
    pub const PUSH_RELEASES: &str =
        "https://gitlab.techtailors.net/api/v4/projects/slopkit%2Fpush/releases?per_page=100";

    /// GitLab serving the real pot and push sources.
    pub fn gitlab_with_fixtures() -> FakeGitLab {
        let gitlab = FakeGitLab::default();
        gitlab.serve(POT_FILE, &fixture("pot.CHANGELOG.md"));
        gitlab.serve(POT_RELEASES, &fixture("pot.releases.json"));
        gitlab.serve(PUSH_RELEASES, &fixture("push.releases.json"));
        gitlab
    }

    async fn pot(pool: &PgPool) -> Project {
        project::find_by_slug(pool, "pot").await.unwrap().unwrap()
    }

    async fn source(pool: &PgPool, project: &Project, kind: Kind) -> SourceRow {
        sqlx::query_as("SELECT * FROM changelog_sources WHERE project_id = $1 AND kind = $2")
            .bind(project.id)
            .bind(kind.as_str())
            .fetch_one(pool)
            .await
            .unwrap()
    }

    #[test]
    fn locations_come_from_the_repository() {
        let mut p = Project {
            id: Uuid::nil(),
            key: None,
            slug: "pot".into(),
            name: "Pot".into(),
            subtitle: String::new(),
            description: String::new(),
            stage: None,
            phase: None,
            site_url: None,
            repo_url: Some("https://gitlab.techtailors.net/slopkit/pot.git/".into()),
            changelog_source: "both".into(),
            matrix_room: None,
            matrix_room_id: None,
            matrix_error: None,
            position: 0,
            accent: None,
            logo: None,
        };
        let at = Locations::of(&p).unwrap();
        assert_eq!(at.fetch_url(Kind::File), POT_FILE);
        assert_eq!(at.fetch_url(Kind::Releases), POT_RELEASES);
        assert_eq!(
            at.page_url(Kind::Releases),
            "https://gitlab.techtailors.net/slopkit/pot/-/releases"
        );
        p.repo_url = None;
        assert_eq!(Locations::of(&p), None);
    }

    #[sqlx::test]
    async fn the_seeded_sources_match_the_repositories(pool: PgPool) {
        let all = project::list(&pool).await.unwrap();
        let source = |slug: &str| {
            let p = all.iter().find(|p| p.slug == slug).unwrap();
            (
                p.changelog_source.clone(),
                p.repo_path().unwrap_or_default(),
            )
        };
        for slug in ["clown", "rig", "pot", "analytics", "agency"] {
            assert_eq!(source(slug).0, "changelog", "{slug}");
        }
        for slug in [
            "hurl", "hunt", "jetlag", "decoy", "stalker", "skills", "roast",
        ] {
            assert_eq!(source(slug).0, "releases", "{slug}");
        }
        assert_eq!(source("hurl").1, "slopkit/push");
        assert_eq!(source("agency").1, "slopkit/agency");
        assert_eq!(source("other").0, "none");
    }

    #[sqlx::test]
    async fn a_refresh_caches_and_renders_releases(pool: PgPool) {
        let gitlab = gitlab_with_fixtures();
        let changelogs = Changelogs::new(Arc::new(gitlab.clone()));
        changelogs.refresh(&pool, &pot(&pool).await).await.unwrap();

        let releases = for_project(&pool, pot(&pool).await.id, 100).await.unwrap();
        assert_eq!(releases[0].version.as_deref(), Some("0.5.0"));
        assert_eq!(
            releases[0].released_on,
            NaiveDate::from_ymd_opt(2026, 11, 29)
        );
        assert!(releases[0].html.starts_with("<h3>Changed</h3>"));
        assert!(
            releases[0]
                .summary
                .starts_with("pot manages thread worktrees")
        );
        let row = source(&pool, &pot(&pool).await, Kind::File).await;
        assert!(row.fetched_at.is_some() && row.error.is_none() && row.etag.is_some());
        assert_eq!(
            gitlab.requests.lock().unwrap().len(),
            1,
            "pot reads the file only"
        );
    }

    #[sqlx::test]
    async fn an_unchanged_source_is_not_downloaded_again(pool: PgPool) {
        let gitlab = gitlab_with_fixtures();
        let changelogs = Changelogs::new(Arc::new(gitlab.clone()));
        let pot = pot(&pool).await;
        changelogs.refresh(&pool, &pot).await.unwrap();
        changelogs.refresh(&pool, &pot).await.unwrap();
        let requests = gitlab.requests.lock().unwrap().clone();
        assert_eq!(requests.len(), 2);
        assert_eq!(requests[0].1, None);
        assert_eq!(
            requests[1].1,
            Some(FakeGitLab::etag(&fixture("pot.CHANGELOG.md")))
        );
        assert_eq!(for_project(&pool, pot.id, 1).await.unwrap().len(), 1);
    }

    #[sqlx::test]
    async fn a_failure_keeps_the_last_good_copy(pool: PgPool) {
        let gitlab = gitlab_with_fixtures();
        let changelogs = Changelogs::new(Arc::new(gitlab.clone()));
        let pot = pot(&pool).await;
        changelogs.refresh(&pool, &pot).await.unwrap();
        let before = for_project(&pool, pot.id, 100).await.unwrap();
        let fetched = source(&pool, &pot, Kind::File).await.fetched_at;

        gitlab.fail(POT_FILE, "HTTP 503 Service Unavailable");
        changelogs.refresh(&pool, &pot).await.unwrap();
        assert_eq!(for_project(&pool, pot.id, 100).await.unwrap(), before);
        let row = source(&pool, &pot, Kind::File).await;
        assert_eq!(row.error.as_deref(), Some("HTTP 503 Service Unavailable"));
        assert_eq!(row.fetched_at, fetched, "the last success is kept");

        // A copy that doesn't parse is an error too, and the old copy stays.
        gitlab.serve(POT_FILE, "Just some notes, no headings.");
        changelogs.refresh(&pool, &pot).await.unwrap();
        assert_eq!(for_project(&pool, pot.id, 100).await.unwrap(), before);
        let row = source(&pool, &pot, Kind::File).await;
        assert!(row.error.unwrap().contains("no release headings"));

        gitlab.serve(POT_FILE, &fixture("pot.CHANGELOG.md"));
        changelogs.refresh(&pool, &pot).await.unwrap();
        assert_eq!(source(&pool, &pot, Kind::File).await.error, None);
    }

    #[sqlx::test]
    async fn changing_the_source_drops_what_no_longer_applies(pool: PgPool) {
        let gitlab = gitlab_with_fixtures();
        let changelogs = Changelogs::new(Arc::new(gitlab.clone()));
        let mut pot = pot(&pool).await;
        changelogs.refresh(&pool, &pot).await.unwrap();

        pot.changelog_source = "both".into();
        changelogs.refresh(&pool, &pot).await.unwrap();
        let releases = for_project(&pool, pot.id, 100).await.unwrap();
        let v040 = releases
            .iter()
            .find(|r| r.version.as_deref() == Some("0.4.0"))
            .unwrap();
        assert_eq!(
            v040.url.as_deref(),
            Some("https://gitlab.techtailors.net/slopkit/pot/-/releases/pot-v0.4.0")
        );

        pot.changelog_source = "none".into();
        changelogs.refresh(&pool, &pot).await.unwrap();
        assert_eq!(for_project(&pool, pot.id, 100).await.unwrap(), []);
        assert_eq!(sources(&pool).await.unwrap().len(), 0);
    }

    #[sqlx::test]
    async fn shipped_suggestions_join_their_release(pool: PgPool) {
        use crate::app::suggestions::tests::{member, write};
        Changelogs::new(Arc::new(gitlab_with_fixtures()))
            .refresh_all(&pool)
            .await
            .unwrap();
        let mk = member(&pool, "mk").await;
        let pull = write(&pool, mk, "Pull origins in one command", &["pot"]).await;
        let other = write(&pool, mk, "Something for rig", &["rig"]).await;
        let open = write(&pool, mk, "Still open", &["pot"]).await;
        for (id, version) in [(pull, "v0.4.0"), (other, "0.4.0")] {
            sqlx::query(
                "UPDATE suggestions SET status = 'shipped', shipped_version = $2 WHERE id = $1",
            )
            .bind(id)
            .bind(version)
            .execute(&pool)
            .await
            .unwrap();
        }
        let pot = pot(&pool).await;
        let mut entries = for_project(&pool, pot.id, 100).await.unwrap();
        attach_shipped(&pool, &mut entries).await.unwrap();
        let v040 = entries
            .iter()
            .find(|e| e.version.as_deref() == Some("0.4.0"))
            .unwrap();
        assert_eq!(
            v040.shipped.iter().map(|s| s.id).collect::<Vec<_>>(),
            [pull]
        );
        assert_eq!(v040.shipped[0].title, "Pull origins in one command");
        assert!(
            entries
                .iter()
                .all(|e| e.shipped.iter().all(|s| s.id != open && s.id != other))
        );
        assert_eq!(entries.iter().map(|e| e.shipped.len()).sum::<usize>(), 1);
    }

    #[sqlx::test]
    async fn refresh_all_reads_every_project_and_lists_newest_first(pool: PgPool) {
        let gitlab = gitlab_with_fixtures();
        Changelogs::new(Arc::new(gitlab.clone()))
            .refresh_all(&pool)
            .await
            .unwrap();
        let requested = gitlab.requests.lock().unwrap().len();
        assert_eq!(
            requested, 16,
            "sixteen Projects have a source; Other, Narc, Hoard and Reftag have none"
        );

        let latest = latest(&pool, 100).await.unwrap();
        assert_eq!(latest[0].project_slug, "pot");
        assert_eq!(latest[0].version.as_deref(), Some("0.5.0"));
        assert!(latest.iter().any(|e| e.project_slug == "hurl"));
        assert!(
            latest
                .windows(2)
                .all(|w| w[0].released_on >= w[1].released_on || w[1].released_on.is_none())
        );
        let errors = sources(&pool)
            .await
            .unwrap()
            .into_iter()
            .filter(|s| s.error.is_some())
            .count();
        assert_eq!(
            errors, 14,
            "sources this fake GitLab doesn't serve are recorded"
        );
        assert_eq!(projects_with_releases(&pool).await.unwrap().len(), 2);
    }
}
