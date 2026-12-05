//! Suggestions (GLOSSARY "Suggestion"): writing, editing with Revisions,
//! soft deletion, Status changes with their history, the lists, and the
//! title searches behind similar-title hints and the Duplicate picker.
//!
//! Who may do what is decided by the Operations in `app::suggestions`; this
//! module only stores and checks data. The one exception is
//! [`create`], which takes the decision as a closure so the count of
//! Suggestions written and the insert happen under one lock.

use chrono::{DateTime, Utc};
use sqlx::{FromRow, PgPool, Postgres, Transaction};
use uuid::Uuid;

use crate::{member::DELETED_MEMBER, project::FieldErrors, upload};

pub const TITLE_MAX: usize = 120;
pub const BODY_MAX: usize = 20_000;
pub const VERSION_MAX: usize = 40;
pub const REASON_MAX: usize = 1_000;

/// Where a Suggestion stands (GLOSSARY "Status").
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Status {
    Open,
    Roadmap,
    Shipped,
    Duplicate,
    Rejected,
}

impl Status {
    pub const ALL: [Self; 5] = [
        Self::Open,
        Self::Roadmap,
        Self::Shipped,
        Self::Duplicate,
        Self::Rejected,
    ];

    /// The stored value and the value in URLs and forms.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::Roadmap => "roadmap",
            Self::Shipped => "shipped",
            Self::Duplicate => "duplicate",
            Self::Rejected => "rejected",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|s| s.as_str() == value)
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Open => "Open",
            Self::Roadmap => "On roadmap",
            Self::Shipped => "Shipped",
            Self::Duplicate => "Duplicate",
            Self::Rejected => "Rejected",
        }
    }

    /// Every Status has its own icon; none is shown as a dot.
    pub const fn icon(self) -> &'static str {
        match self {
            Self::Open => "lightbulb",
            Self::Roadmap => "map",
            Self::Shipped => "rocket",
            Self::Duplicate => "copy",
            Self::Rejected => "ban",
        }
    }

    /// Voting closes when a Suggestion is Shipped, Duplicate or Rejected.
    pub const fn voting_open(self) -> bool {
        matches!(self, Self::Open | Self::Roadmap)
    }
}

/// A Suggestion with what its row and page show.
#[derive(Clone, Debug, PartialEq, Eq, FromRow)]
pub struct Suggestion {
    /// Shown as `#12`.
    pub id: i64,
    pub author_id: Uuid,
    /// `None` once the author is deleted.
    pub author_name: Option<String>,
    pub author_image: Option<String>,
    pub title: String,
    /// Markdown source; show it through [`crate::markdown::render`].
    pub body: String,
    pub status: String,
    pub shipped_version: Option<String>,
    pub rejected_reason: Option<String>,
    pub duplicate_of: Option<i64>,
    /// The original's title, for "Duplicate of #12 …".
    pub original_title: Option<String>,
    pub original_deleted: Option<bool>,
    /// Distinct Members who voted for it or one of its Duplicates.
    pub votes: i64,
    /// Comments under it, deleted ones not counted.
    pub comments: i64,
    pub project_slugs: Vec<String>,
    pub project_names: Vec<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub status_changed_at: DateTime<Utc>,
    pub deleted_at: Option<DateTime<Utc>>,
}

impl Suggestion {
    pub fn status(&self) -> Status {
        Status::parse(&self.status).unwrap_or(Status::Open)
    }

    pub fn author(&self) -> &str {
        self.author_name.as_deref().unwrap_or(DELETED_MEMBER)
    }

    /// `(slug, name)` of each Project, "Other" last.
    pub fn projects(&self) -> impl Iterator<Item = (&str, &str)> {
        self.project_slugs
            .iter()
            .map(String::as_str)
            .zip(self.project_names.iter().map(String::as_str))
    }

    /// The original, when this is a Duplicate of a Suggestion still shown.
    pub fn original(&self) -> Option<(i64, &str)> {
        match (
            self.duplicate_of,
            &self.original_title,
            self.original_deleted,
        ) {
            (Some(id), Some(title), Some(false)) => Some((id, title)),
            _ => None,
        }
    }
}

const SELECT: &str = "
    SELECT s.id, s.author_id,
           CASE WHEN m.deleted_at IS NULL THEN m.username END AS author_name,
           CASE WHEN m.deleted_at IS NULL THEN m.image_url END AS author_image,
           s.title, s.body, s.status, s.shipped_version, s.rejected_reason,
           s.duplicate_of, o.title AS original_title,
           (o.deleted_at IS NOT NULL) AS original_deleted,
           COALESCE(vc.votes, 0) AS votes,
           (SELECT count(*) FROM comments c
            WHERE c.suggestion_id = s.id AND c.deleted_at IS NULL) AS comments,
           COALESCE(ps.slugs, '{}') AS project_slugs,
           COALESCE(ps.names, '{}') AS project_names,
           s.created_at, s.updated_at, s.status_changed_at, s.deleted_at
    FROM suggestions s
    JOIN members m ON m.id = s.author_id
    LEFT JOIN suggestions o ON o.id = s.duplicate_of
    LEFT JOIN suggestion_vote_counts vc ON vc.suggestion_id = s.id
    LEFT JOIN LATERAL (
        SELECT array_agg(p.slug ORDER BY p.key IS NOT DISTINCT FROM 'other', p.position, p.name) AS slugs,
               array_agg(p.name ORDER BY p.key IS NOT DISTINCT FROM 'other', p.position, p.name) AS names
        FROM suggestion_projects sp JOIN projects p ON p.id = sp.project_id
        WHERE sp.suggestion_id = s.id
    ) ps ON true";

/// A Suggestion that is not deleted.
pub async fn find(pool: &PgPool, id: i64) -> sqlx::Result<Option<Suggestion>> {
    sqlx::query_as(&format!(
        "{SELECT} WHERE s.id = $1 AND s.deleted_at IS NULL"
    ))
    .bind(id)
    .fetch_optional(pool)
    .await
}

/// How many Suggestions `member` has written, deleted ones included.
pub async fn written_by(pool: &PgPool, member: Uuid) -> sqlx::Result<i64> {
    sqlx::query_scalar("SELECT count(*) FROM suggestions WHERE author_id = $1")
        .bind(member)
        .fetch_one(pool)
        .await
}

/// How many Comments the Suggestion has, deleted ones not counted. The
/// `open_without_comments` Rule reads it.
pub async fn comment_count(pool: &PgPool, id: i64) -> sqlx::Result<i64> {
    sqlx::query_scalar(
        "SELECT count(*) FROM comments WHERE suggestion_id = $1 AND deleted_at IS NULL",
    )
    .bind(id)
    .fetch_one(pool)
    .await
}

// ---------- lists ----------

/// The order of a list.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Sort {
    /// Most Votes first.
    #[default]
    Top,
    /// Newest first.
    New,
    /// Latest Status change first (the Roadmap's Shipped column).
    StatusChanged,
}

impl Sort {
    pub fn parse(value: &str) -> Self {
        match value {
            "new" => Self::New,
            _ => Self::Top,
        }
    }

    const fn order_by(self) -> &'static str {
        match self {
            Self::Top => "votes DESC, s.created_at DESC, s.id DESC",
            Self::New => "s.created_at DESC, s.id DESC",
            Self::StatusChanged => "s.status_changed_at DESC, s.id DESC",
        }
    }
}

/// Which Suggestions a list shows.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Filter {
    pub status: Option<Status>,
    /// A Project's slug.
    pub project: Option<String>,
    pub sort: Sort,
}

/// One page of a list: `limit` Suggestions and how many match in all.
pub async fn list(
    pool: &PgPool,
    filter: &Filter,
    limit: i64,
) -> sqlx::Result<(Vec<Suggestion>, i64)> {
    const WHERE: &str = "
        WHERE s.deleted_at IS NULL
          AND ($1::text IS NULL OR s.status = $1)
          AND ($2::text IS NULL OR EXISTS (
              SELECT 1 FROM suggestion_projects sp JOIN projects p ON p.id = sp.project_id
              WHERE sp.suggestion_id = s.id AND p.slug = $2))";
    let status = filter.status.map(Status::as_str);
    let rows = sqlx::query_as(&format!(
        "{SELECT} {WHERE} ORDER BY {} LIMIT $3",
        filter.sort.order_by()
    ))
    .bind(status)
    .bind(&filter.project)
    .bind(limit)
    .fetch_all(pool)
    .await?;
    let total = sqlx::query_scalar(&format!("SELECT count(*) FROM suggestions s {WHERE}"))
        .bind(status)
        .bind(&filter.project)
        .fetch_one(pool)
        .await?;
    Ok((rows, total))
}

// ---------- My suggestions ----------

/// Shown Suggestions `member` wrote, about Project `project` when given,
/// most voted first.
pub async fn written_list(
    pool: &PgPool,
    member: Uuid,
    project: Option<&str>,
) -> sqlx::Result<Vec<Suggestion>> {
    sqlx::query_as(&format!(
        "{SELECT} WHERE s.deleted_at IS NULL AND s.author_id = $1 AND {ABOUT_PROJECT}
         ORDER BY {}",
        Sort::Top.order_by()
    ))
    .bind(member)
    .bind(project)
    .fetch_all(pool)
    .await
}

/// A Vote given to a Duplicate, shown on the original it counts toward
/// ("Your vote for #18 … counts here").
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Via {
    pub id: i64,
    pub title: String,
}

/// What My suggestions' Voted tab lists: the shown Suggestions `member`
/// voted for, plus the original (at the end of any chain) of each Duplicate
/// they voted for, most voted first. `vias` says, for an original listed
/// only because of such a Vote, which Duplicates the Votes went to.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Voted {
    pub rows: Vec<Suggestion>,
    pub vias: std::collections::HashMap<i64, Vec<Via>>,
}

pub async fn voted_list(pool: &PgPool, member: Uuid, project: Option<&str>) -> sqlx::Result<Voted> {
    let found: Vec<(i64, Option<i64>, Option<String>)> = sqlx::query_as(
        "SELECT v.suggestion_id, NULL::bigint, NULL::text
         FROM votes v WHERE v.member_id = $1
         UNION ALL
         SELECT f.suggestion_id, d.id, d.title
         FROM votes v
         JOIN suggestion_families f ON f.counted_id = v.suggestion_id
                                   AND f.suggestion_id <> f.counted_id
         JOIN suggestions r ON r.id = f.suggestion_id AND r.status <> 'duplicate'
         JOIN suggestions d ON d.id = v.suggestion_id
         WHERE v.member_id = $1
           AND NOT EXISTS (SELECT 1 FROM votes w
                           WHERE w.member_id = $1 AND w.suggestion_id = f.suggestion_id)
         ORDER BY 2 NULLS FIRST",
    )
    .bind(member)
    .fetch_all(pool)
    .await?;
    let mut ids = Vec::new();
    let mut vias = std::collections::HashMap::<i64, Vec<Via>>::new();
    for (id, via, title) in found {
        ids.push(id);
        if let (Some(via), Some(title)) = (via, title) {
            vias.entry(id).or_default().push(Via { id: via, title });
        }
    }
    let rows = sqlx::query_as(&format!(
        "{SELECT} WHERE s.deleted_at IS NULL AND s.id = ANY($1) AND {ABOUT_PROJECT}
         ORDER BY {}",
        Sort::Top.order_by()
    ))
    .bind(&ids)
    .bind(project)
    .fetch_all(pool)
    .await?;
    Ok(Voted { rows, vias })
}

/// `$2` is a Project's slug, or NULL for every Project.
const ABOUT_PROJECT: &str = "($2::text IS NULL OR EXISTS (
    SELECT 1 FROM suggestion_projects sp JOIN projects p ON p.id = sp.project_id
    WHERE sp.suggestion_id = s.id AND p.slug = $2))";

// ---------- writing and editing ----------

/// The fields of the write and edit forms, as typed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Draft {
    pub title: String,
    pub body: String,
    /// Project slugs.
    pub projects: Vec<String>,
}

impl Draft {
    /// The form from posted pairs; `project` repeats.
    pub fn from_pairs(pairs: &[(String, String)]) -> Self {
        let get = |name: &str| {
            pairs
                .iter()
                .find(|(k, _)| k == name)
                .map(|(_, v)| v.clone())
                .unwrap_or_default()
        };
        Self {
            title: get("title"),
            body: get("body"),
            projects: pairs
                .iter()
                .filter(|(k, _)| k == "project")
                .map(|(_, v)| v.clone())
                .collect(),
        }
    }

    pub fn from_suggestion(s: &Suggestion) -> Self {
        Self {
            title: s.title.clone(),
            body: s.body.clone(),
            projects: s.project_slugs.clone(),
        }
    }
}

/// A checked [`Draft`], ready to store.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Valid {
    pub title: String,
    pub body: String,
    pub project_ids: Vec<Uuid>,
}

/// Checks the form; the Projects are looked up by slug.
pub async fn check(pool: &PgPool, draft: &Draft) -> sqlx::Result<Result<Valid, FieldErrors>> {
    let mut errors = FieldErrors::new();
    let title = draft.title.split_whitespace().collect::<Vec<_>>().join(" ");
    if title.is_empty() {
        errors.insert("title", "Give the suggestion a title.".into());
    } else if title.chars().count() > TITLE_MAX {
        errors.insert(
            "title",
            format!("Keep the title to {TITLE_MAX} characters."),
        );
    }
    let body = draft.body.trim().replace("\r\n", "\n");
    if body.is_empty() {
        errors.insert(
            "body",
            "Say what you want to do and what gets in the way today.".into(),
        );
    } else if body.chars().count() > BODY_MAX {
        errors.insert(
            "body",
            format!("Keep the description to {BODY_MAX} characters."),
        );
    } else if let Some(error) = upload::check_count(&body) {
        errors.insert("body", error);
    }
    let project_ids: Vec<Uuid> =
        sqlx::query_scalar("SELECT id FROM projects WHERE slug = ANY($1) ORDER BY position")
            .bind(&draft.projects)
            .fetch_all(pool)
            .await?;
    if project_ids.is_empty() {
        errors.insert(
            "projects",
            "Pick at least one Project. Other is for anything outside them.".into(),
        );
    }
    if !errors.is_empty() {
        return Ok(Err(errors));
    }
    Ok(Ok(Valid {
        title,
        body,
        project_ids,
    }))
}

/// Stores a new Suggestion by `author`, if `allowed(written)` says yes for
/// the number of Suggestions they have written so far (deleted ones
/// included). The count and the insert run under a lock on the author, so
/// two posts at once cannot both pass a cap. `None` means refused.
pub async fn create(
    pool: &PgPool,
    author: Uuid,
    valid: &Valid,
    allowed: impl FnOnce(i64) -> bool,
) -> sqlx::Result<Option<i64>> {
    let mut tx = pool.begin().await?;
    sqlx::query("SELECT 1 FROM members WHERE id = $1 FOR UPDATE")
        .bind(author)
        .execute(&mut *tx)
        .await?;
    let written: i64 = sqlx::query_scalar("SELECT count(*) FROM suggestions WHERE author_id = $1")
        .bind(author)
        .fetch_one(&mut *tx)
        .await?;
    if !allowed(written) {
        return Ok(None);
    }
    let id: i64 = sqlx::query_scalar(
        "INSERT INTO suggestions (author_id, title, body) VALUES ($1, $2, $3) RETURNING id",
    )
    .bind(author)
    .bind(&valid.title)
    .bind(&valid.body)
    .fetch_one(&mut *tx)
    .await?;
    set_projects(&mut tx, id, &valid.project_ids).await?;
    upload::attach(&mut *tx, &valid.body).await?;
    tx.commit().await?;
    Ok(Some(id))
}

async fn set_projects(
    tx: &mut Transaction<'_, Postgres>,
    id: i64,
    project_ids: &[Uuid],
) -> sqlx::Result<()> {
    sqlx::query("DELETE FROM suggestion_projects WHERE suggestion_id = $1")
        .bind(id)
        .execute(&mut **tx)
        .await?;
    sqlx::query(
        "INSERT INTO suggestion_projects (suggestion_id, project_id)
         SELECT $1, unnest($2::uuid[]) ON CONFLICT DO NOTHING",
    )
    .bind(id)
    .bind(project_ids)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

/// Saves an edit by `editor`, keeping the version it replaces as a Revision.
/// An edit that changes nothing stores nothing. Returns whether it changed.
pub async fn update(pool: &PgPool, id: i64, editor: Uuid, valid: &Valid) -> sqlx::Result<bool> {
    let mut tx = pool.begin().await?;
    sqlx::query("SELECT 1 FROM suggestions WHERE id = $1 FOR UPDATE")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    let current: Option<(String, String, Vec<Uuid>, Vec<String>)> = sqlx::query_as(
        "SELECT s.title, s.body,
                COALESCE(array_agg(p.id ORDER BY p.position) FILTER (WHERE p.id IS NOT NULL), '{}'),
                COALESCE(array_agg(p.name ORDER BY p.position) FILTER (WHERE p.id IS NOT NULL), '{}')
         FROM suggestions s
         LEFT JOIN suggestion_projects sp ON sp.suggestion_id = s.id
         LEFT JOIN projects p ON p.id = sp.project_id
         WHERE s.id = $1 AND s.deleted_at IS NULL
         GROUP BY s.id",
    )
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?;
    let Some((title, body, project_ids, project_names)) = current else {
        return Ok(false);
    };
    let mut wanted = valid.project_ids.clone();
    wanted.sort();
    let mut had = project_ids.clone();
    had.sort();
    if title == valid.title && body == valid.body && wanted == had {
        return Ok(false);
    }
    sqlx::query(
        "INSERT INTO suggestion_revisions (suggestion_id, editor_id, title, body, projects)
         VALUES ($1, $2, $3, $4, $5)",
    )
    .bind(id)
    .bind(editor)
    .bind(&title)
    .bind(&body)
    .bind(&project_names)
    .execute(&mut *tx)
    .await?;
    sqlx::query("UPDATE suggestions SET title = $2, body = $3, updated_at = now() WHERE id = $1")
        .bind(id)
        .bind(&valid.title)
        .bind(&valid.body)
        .execute(&mut *tx)
        .await?;
    set_projects(&mut tx, id, &valid.project_ids).await?;
    upload::attach(&mut *tx, &valid.body).await?;
    tx.commit().await?;
    Ok(true)
}

/// Hides the Suggestion. It still counts toward its author's three.
pub async fn delete(pool: &PgPool, id: i64) -> sqlx::Result<()> {
    sqlx::query("UPDATE suggestions SET deleted_at = now() WHERE id = $1 AND deleted_at IS NULL")
        .bind(id)
        .execute(pool)
        .await?;
    Ok(())
}

// ---------- Revisions ----------

/// The version an edit replaced, with who made the edit and when.
#[derive(Clone, Debug, PartialEq, Eq, FromRow)]
pub struct Revision {
    pub editor_name: Option<String>,
    pub title: String,
    pub body: String,
    pub projects: Vec<String>,
    pub edited_at: DateTime<Utc>,
}

impl Revision {
    pub fn editor(&self) -> &str {
        self.editor_name.as_deref().unwrap_or(DELETED_MEMBER)
    }
}

/// Newest first.
pub async fn revisions(pool: &PgPool, id: i64) -> sqlx::Result<Vec<Revision>> {
    sqlx::query_as(
        "SELECT CASE WHEN m.deleted_at IS NULL THEN m.username END AS editor_name,
                r.title, r.body, r.projects, r.edited_at
         FROM suggestion_revisions r JOIN members m ON m.id = r.editor_id
         WHERE r.suggestion_id = $1
         ORDER BY r.edited_at DESC, r.id DESC",
    )
    .bind(id)
    .fetch_all(pool)
    .await
}

pub async fn revision_count(pool: &PgPool, id: i64) -> sqlx::Result<i64> {
    sqlx::query_scalar("SELECT count(*) FROM suggestion_revisions WHERE suggestion_id = $1")
        .bind(id)
        .fetch_one(pool)
        .await
}

// ---------- Status ----------

/// The Admin status form, as typed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StatusForm {
    pub status: String,
    pub version: String,
    pub reason: String,
    /// The original's number, for Duplicate.
    pub original: String,
}

impl StatusForm {
    pub fn from_pairs(pairs: &[(String, String)]) -> Self {
        let get = |name: &str| {
            pairs
                .iter()
                .find(|(k, _)| k == name)
                .map(|(_, v)| v.trim().to_owned())
                .unwrap_or_default()
        };
        Self {
            status: get("status"),
            version: get("version"),
            reason: get("reason"),
            original: get("original").trim_start_matches('#').to_owned(),
        }
    }

    /// The form showing the Suggestion's current Status.
    pub fn from_suggestion(s: &Suggestion) -> Self {
        Self {
            status: s.status.clone(),
            version: s.shipped_version.clone().unwrap_or_default(),
            reason: s.rejected_reason.clone().unwrap_or_default(),
            original: s.duplicate_of.map(|id| id.to_string()).unwrap_or_default(),
        }
    }
}

/// A Status with the detail it needs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StatusChange {
    Open,
    Roadmap,
    Shipped { version: String },
    Duplicate { of: i64 },
    Rejected { reason: String },
}

impl StatusChange {
    pub fn status(&self) -> Status {
        match self {
            Self::Open => Status::Open,
            Self::Roadmap => Status::Roadmap,
            Self::Shipped { .. } => Status::Shipped,
            Self::Duplicate { .. } => Status::Duplicate,
            Self::Rejected { .. } => Status::Rejected,
        }
    }
}

/// Checks the form for Suggestion `id`. Shipped needs a version, Rejected a
/// reason, and Duplicate an original that is shown, is not this Suggestion
/// and is not a Duplicate itself.
pub async fn check_status(
    pool: &PgPool,
    id: i64,
    form: &StatusForm,
) -> sqlx::Result<Result<StatusChange, FieldErrors>> {
    let mut errors = FieldErrors::new();
    let change = match Status::parse(&form.status) {
        None => {
            errors.insert("status", "Pick a status.".into());
            None
        }
        Some(Status::Open) => Some(StatusChange::Open),
        Some(Status::Roadmap) => Some(StatusChange::Roadmap),
        Some(Status::Shipped) => {
            let version = form.version.trim();
            if version.is_empty() {
                errors.insert("version", "Say which version shipped it.".into());
            } else if version.chars().count() > VERSION_MAX || version.contains(char::is_whitespace)
            {
                errors.insert(
                    "version",
                    format!("Write the version as it was released, such as 0.4.0, up to {VERSION_MAX} characters."),
                );
            }
            Some(StatusChange::Shipped {
                version: version.to_owned(),
            })
        }
        Some(Status::Rejected) => {
            let reason = form.reason.trim();
            if reason.is_empty() {
                errors.insert("reason", "Say why it will not be done.".into());
            } else if reason.chars().count() > REASON_MAX {
                errors.insert(
                    "reason",
                    format!("Keep the reason to {REASON_MAX} characters."),
                );
            }
            Some(StatusChange::Rejected {
                reason: reason.to_owned(),
            })
        }
        Some(Status::Duplicate) => match form.original.parse::<i64>() {
            Err(_) => {
                errors.insert("original", "Pick the original suggestion.".into());
                None
            }
            Ok(of) if of == id => {
                errors.insert(
                    "original",
                    "A suggestion cannot be a duplicate of itself.".into(),
                );
                None
            }
            Ok(of) => {
                let original: Option<String> = sqlx::query_scalar(
                    "SELECT status FROM suggestions WHERE id = $1 AND deleted_at IS NULL",
                )
                .bind(of)
                .fetch_optional(pool)
                .await?;
                match original.as_deref() {
                    None => {
                        errors.insert("original", format!("There is no suggestion #{of}."));
                    }
                    Some("duplicate") => {
                        errors.insert(
                            "original",
                            format!("#{of} is a duplicate itself; pick its original."),
                        );
                    }
                    Some(_) => {}
                }
                Some(StatusChange::Duplicate { of })
            }
        },
    };
    match change {
        Some(change) if errors.is_empty() => Ok(Ok(change)),
        _ => Ok(Err(errors)),
    }
}

/// Sets the Status and records who set it. Setting any other Status on a
/// Duplicate unmarks it, which returns its Votes to itself alone.
pub async fn set_status(
    pool: &PgPool,
    id: i64,
    actor: Uuid,
    change: &StatusChange,
) -> sqlx::Result<()> {
    let (version, reason, of) = match change {
        StatusChange::Shipped { version } => (Some(version.as_str()), None, None),
        StatusChange::Rejected { reason } => (None, Some(reason.as_str()), None),
        StatusChange::Duplicate { of } => (None, None, Some(*of)),
        StatusChange::Open | StatusChange::Roadmap => (None, None, None),
    };
    let status = change.status().as_str();
    let mut tx = pool.begin().await?;
    sqlx::query(
        "UPDATE suggestions SET status = $2, shipped_version = $3, rejected_reason = $4,
                duplicate_of = $5, status_changed_at = now(), updated_at = now()
         WHERE id = $1",
    )
    .bind(id)
    .bind(status)
    .bind(version)
    .bind(reason)
    .bind(of)
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "INSERT INTO suggestion_status_changes
             (suggestion_id, actor_id, status, shipped_version, rejected_reason, duplicate_of)
         VALUES ($1, $2, $3, $4, $5, $6)",
    )
    .bind(id)
    .bind(actor)
    .bind(status)
    .bind(version)
    .bind(reason)
    .bind(of)
    .execute(&mut *tx)
    .await?;
    tx.commit().await
}

/// One entry of a Suggestion's Status history.
#[derive(Clone, Debug, PartialEq, Eq, FromRow)]
pub struct StatusEntry {
    pub actor_name: Option<String>,
    pub status: String,
    pub shipped_version: Option<String>,
    pub rejected_reason: Option<String>,
    pub duplicate_of: Option<i64>,
    pub changed_at: DateTime<Utc>,
}

impl StatusEntry {
    pub fn actor(&self) -> &str {
        self.actor_name.as_deref().unwrap_or(DELETED_MEMBER)
    }

    pub fn status(&self) -> Status {
        Status::parse(&self.status).unwrap_or(Status::Open)
    }
}

/// Newest first.
pub async fn status_history(pool: &PgPool, id: i64) -> sqlx::Result<Vec<StatusEntry>> {
    sqlx::query_as(
        "SELECT CASE WHEN m.deleted_at IS NULL THEN m.username END AS actor_name,
                c.status, c.shipped_version, c.rejected_reason, c.duplicate_of, c.changed_at
         FROM suggestion_status_changes c JOIN members m ON m.id = c.actor_id
         WHERE c.suggestion_id = $1
         ORDER BY c.changed_at DESC, c.id DESC",
    )
    .bind(id)
    .fetch_all(pool)
    .await
}

// ---------- title search ----------

/// A short match: for similar-title hints and the Duplicate picker.
#[derive(Clone, Debug, PartialEq, Eq, FromRow, serde::Serialize)]
pub struct Hint {
    pub id: i64,
    pub title: String,
    pub status: String,
    pub votes: i64,
}

/// A `to_tsquery` that matches any word of `text` as a prefix, or `None`
/// when `text` has no word to search for.
pub fn prefix_query(text: &str) -> Option<String> {
    let words: Vec<String> = text
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.chars().count() >= 2)
        .take(12)
        .map(|w| format!("{}:*", w.to_lowercase()))
        .collect();
    (!words.is_empty()).then(|| words.join(" | "))
}

/// Up to five shown Suggestions whose titles share words with `title`, best
/// first. `except` leaves out the Suggestion being edited.
pub async fn similar(pool: &PgPool, title: &str, except: Option<i64>) -> sqlx::Result<Vec<Hint>> {
    let Some(query) = prefix_query(title) else {
        return Ok(Vec::new());
    };
    sqlx::query_as(
        "SELECT s.id, s.title, s.status, COALESCE(vc.votes, 0) AS votes
         FROM suggestions s
         LEFT JOIN suggestion_vote_counts vc ON vc.suggestion_id = s.id,
              to_tsquery('english', $1) q
         WHERE s.deleted_at IS NULL AND s.search @@ q
           AND ($2::bigint IS NULL OR s.id <> $2)
         ORDER BY ts_rank(s.search, q) DESC, votes DESC, s.id DESC
         LIMIT 5",
    )
    .bind(query)
    .bind(except)
    .fetch_all(pool)
    .await
}

/// Suggestions that can be the original of Duplicate `of`: shown, not `of`
/// itself and not Duplicates. `query` is a number (`12`, `#12`) or words of
/// the title; empty lists the most voted.
pub async fn originals(pool: &PgPool, of: i64, query: &str, limit: i64) -> sqlx::Result<Vec<Hint>> {
    let query = query.trim().trim_start_matches('#');
    let number = query.parse::<i64>().ok();
    let words = if number.is_some() {
        None
    } else {
        prefix_query(query)
    };
    sqlx::query_as(
        "SELECT s.id, s.title, s.status, COALESCE(vc.votes, 0) AS votes
         FROM suggestions s
         LEFT JOIN suggestion_vote_counts vc ON vc.suggestion_id = s.id
         WHERE s.deleted_at IS NULL AND s.status <> 'duplicate' AND s.id <> $1
           AND ($2::bigint IS NULL OR s.id = $2)
           AND ($3::text IS NULL OR s.search @@ to_tsquery('english', $3))
         ORDER BY CASE WHEN $3::text IS NULL THEN 0
                       ELSE ts_rank(s.search, to_tsquery('english', $3)) END DESC,
                  votes DESC, s.id DESC
         LIMIT $4",
    )
    .bind(of)
    .bind(number)
    .bind(words)
    .bind(limit)
    .fetch_all(pool)
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        access::{
            Access, Facts, Grant, Operation, Rule, permission::SUGGESTION,
            rule::SUGGESTION_CAP as CAP,
        },
        project,
    };

    const WRITE: Operation = Operation::new("Write a suggestion", SUGGESTION.create());

    async fn member(pool: &PgPool, name: &str) -> Uuid {
        sqlx::query_scalar(
            "INSERT INTO members (clerk_user_id, username) VALUES ($1, $1) RETURNING id",
        )
        .bind(name)
        .fetch_one(pool)
        .await
        .unwrap()
    }

    async fn valid(pool: &PgPool, title: &str, projects: &[&str]) -> Valid {
        let draft = Draft {
            title: title.into(),
            body: "Because it would help.".into(),
            projects: projects.iter().map(|p| (*p).to_owned()).collect(),
        };
        check(pool, &draft).await.unwrap().unwrap()
    }

    async fn write(pool: &PgPool, author: Uuid, title: &str) -> i64 {
        let v = valid(pool, title, &["pot"]).await;
        create(pool, author, &v, |_| true).await.unwrap().unwrap()
    }

    /// The Member Role's grant: under the cap.
    fn capped(actor: Uuid) -> Access {
        Access::new(
            Some(actor),
            vec![Grant::new(SUGGESTION.create(), [Rule::UnderSuggestionCap])],
        )
    }

    fn may_write(access: &Access) -> impl FnOnce(i64) -> bool + '_ {
        move |written| {
            access.allows(
                WRITE,
                &Facts {
                    suggestions_written: Some(written),
                    ..Facts::default()
                },
            )
        }
    }

    #[test]
    fn statuses_round_trip_and_close_voting() {
        for status in Status::ALL {
            assert_eq!(Status::parse(status.as_str()), Some(status));
        }
        assert!(Status::Open.voting_open());
        assert!(Status::Roadmap.voting_open());
        assert!(!Status::Shipped.voting_open());
        assert!(!Status::Duplicate.voting_open());
        assert!(!Status::Rejected.voting_open());
    }

    #[test]
    fn prefix_queries_keep_words_only() {
        assert_eq!(
            prefix_query("Run Pot's stacks on macOS!").as_deref(),
            Some("run:* | pot:* | stacks:* | on:* | macos:*")
        );
        assert_eq!(prefix_query("a ' & | !"), None);
    }

    #[sqlx::test]
    async fn the_form_needs_a_title_a_description_and_a_project(pool: PgPool) {
        let errors = check(&pool, &Draft::default()).await.unwrap().unwrap_err();
        assert_eq!(
            errors.keys().copied().collect::<Vec<_>>(),
            ["body", "projects", "title"]
        );
        let long = Draft {
            title: "x".repeat(TITLE_MAX + 1),
            body: "ok".into(),
            projects: vec!["nope".into()],
        };
        let errors = check(&pool, &long).await.unwrap().unwrap_err();
        assert!(errors["title"].contains("120"));
        assert!(errors.contains_key("projects"), "unknown slug");
    }

    #[sqlx::test]
    async fn a_member_writes_three_and_no_more(pool: PgPool) {
        let me = member(&pool, "mk").await;
        let access = capped(me);
        let v = valid(&pool, "Run Pot stacks on macOS", &["pot", "other"]).await;
        for _ in 0..CAP {
            assert!(
                create(&pool, me, &v, may_write(&access))
                    .await
                    .unwrap()
                    .is_some()
            );
        }
        assert_eq!(
            create(&pool, me, &v, may_write(&access)).await.unwrap(),
            None
        );
        assert_eq!(written_by(&pool, me).await.unwrap(), CAP);
    }

    #[sqlx::test]
    async fn deleted_suggestions_still_count(pool: PgPool) {
        let me = member(&pool, "mk").await;
        let access = capped(me);
        for n in 0..CAP {
            let id = write(&pool, me, &format!("Idea {n}")).await;
            delete(&pool, id).await.unwrap();
            assert_eq!(find(&pool, id).await.unwrap(), None, "deleted is hidden");
        }
        let v = valid(&pool, "One more", &["pot"]).await;
        assert_eq!(
            create(&pool, me, &v, may_write(&access)).await.unwrap(),
            None
        );
    }

    #[sqlx::test]
    async fn a_contributor_writes_past_three(pool: PgPool) {
        let me = member(&pool, "mk").await;
        let contributor = Access::new(
            Some(me),
            vec![
                Grant::new(SUGGESTION.create(), [Rule::UnderSuggestionCap]),
                Grant::new(SUGGESTION.create(), []),
            ],
        );
        let v = valid(&pool, "Idea", &["pot"]).await;
        for _ in 0..=CAP {
            assert!(
                create(&pool, me, &v, may_write(&contributor))
                    .await
                    .unwrap()
                    .is_some()
            );
        }
    }

    #[sqlx::test]
    async fn the_cap_holds_when_posts_race(pool: PgPool) {
        let me = member(&pool, "mk").await;
        let v = valid(&pool, "Idea", &["pot"]).await;
        let attempts = (0..6).map(|_| {
            let (pool, v) = (pool.clone(), v.clone());
            tokio::spawn(async move {
                let access = capped(me);
                create(&pool, me, &v, may_write(&access)).await.unwrap()
            })
        });
        let mut written = 0;
        for attempt in attempts {
            written += i64::from(attempt.await.unwrap().is_some());
        }
        assert_eq!(written, CAP);
    }

    #[sqlx::test]
    async fn an_edit_keeps_the_previous_version_as_a_revision(pool: PgPool) {
        let me = member(&pool, "mk").await;
        let admin = member(&pool, "admin").await;
        let id = write(&pool, me, "Run Pot on macOS").await;
        assert_eq!(revisions(&pool, id).await.unwrap(), []);

        let v = valid(
            &pool,
            "Run Pot stacks on macOS, tested in CI",
            &["pot", "hurl"],
        )
        .await;
        assert!(update(&pool, id, me, &v).await.unwrap());
        let v2 = Valid {
            body: "Tested in CI on every merge.".into(),
            ..v.clone()
        };
        assert!(update(&pool, id, admin, &v2).await.unwrap());

        let revs = revisions(&pool, id).await.unwrap();
        assert_eq!(revs.len(), 2);
        assert_eq!(revs[0].editor(), "admin", "newest first");
        assert_eq!(revs[0].title, "Run Pot stacks on macOS, tested in CI");
        assert_eq!(revs[1].editor(), "mk");
        assert_eq!(revs[1].title, "Run Pot on macOS");
        assert_eq!(revs[1].projects, ["Pot"]);

        let now = find(&pool, id).await.unwrap().unwrap();
        assert_eq!(now.body, "Tested in CI on every merge.");
        assert_eq!(now.project_names, ["Hurl", "Pot"]);
    }

    #[sqlx::test]
    async fn an_edit_that_changes_nothing_keeps_no_revision(pool: PgPool) {
        let me = member(&pool, "mk").await;
        let id = write(&pool, me, "Run Pot on macOS").await;
        let same = valid(&pool, "Run Pot on macOS", &["pot"]).await;
        assert!(!update(&pool, id, me, &same).await.unwrap());
        assert_eq!(revision_count(&pool, id).await.unwrap(), 0);
    }

    fn form(status: &str, field: (&str, &str)) -> StatusForm {
        let mut form = StatusForm {
            status: status.into(),
            ..StatusForm::default()
        };
        match field.0 {
            "version" => form.version = field.1.into(),
            "reason" => form.reason = field.1.into(),
            "original" => form.original = field.1.into(),
            _ => {}
        }
        form
    }

    #[sqlx::test]
    async fn shipped_needs_a_version_and_rejected_a_reason(pool: PgPool) {
        let me = member(&pool, "mk").await;
        let id = write(&pool, me, "Idea").await;
        let err = |f: StatusForm| {
            let pool = pool.clone();
            async move { check_status(&pool, id, &f).await.unwrap().unwrap_err() }
        };
        assert!(err(form("shipped", ("", ""))).await.contains_key("version"));
        assert!(
            err(form("shipped", ("version", "0.4 beta")))
                .await
                .contains_key("version")
        );
        assert!(
            err(form("rejected", ("reason", "  ")))
                .await
                .contains_key("reason")
        );
        assert!(err(form("flying", ("", ""))).await.contains_key("status"));
    }

    #[sqlx::test]
    async fn a_duplicate_needs_an_original_that_is_not_itself_or_a_duplicate(pool: PgPool) {
        let me = member(&pool, "mk").await;
        let admin = member(&pool, "admin").await;
        let a = write(&pool, me, "Dark theme for the chat window").await;
        let b = write(&pool, me, "Let the host set the chat window's theme").await;
        let c = write(&pool, me, "Chat theme").await;
        let gone = write(&pool, me, "Deleted one").await;
        delete(&pool, gone).await.unwrap();

        let check = |id, original: String| {
            let pool = pool.clone();
            async move {
                check_status(&pool, id, &form("duplicate", ("original", &original)))
                    .await
                    .unwrap()
            }
        };
        assert!(
            check(a, String::new())
                .await
                .unwrap_err()
                .contains_key("original")
        );
        assert!(check(a, a.to_string()).await.is_err(), "itself");
        assert!(check(a, "999".into()).await.is_err(), "missing");
        assert!(check(a, gone.to_string()).await.is_err(), "deleted");

        let change = check(a, b.to_string()).await.unwrap();
        assert_eq!(change, StatusChange::Duplicate { of: b });
        set_status(&pool, a, admin, &change).await.unwrap();
        assert!(
            check(c, a.to_string()).await.is_err(),
            "a is a duplicate now"
        );

        let shown = find(&pool, a).await.unwrap().unwrap();
        assert_eq!(shown.status(), Status::Duplicate);
        assert_eq!(
            shown.original(),
            Some((b, "Let the host set the chat window's theme"))
        );
        let picks: Vec<i64> = originals(&pool, c, "", 10)
            .await
            .unwrap()
            .into_iter()
            .map(|h| h.id)
            .collect();
        assert_eq!(picks, [b], "no self, no duplicate, no deleted");
    }

    #[sqlx::test]
    async fn status_changes_keep_their_detail_and_history(pool: PgPool) {
        let me = member(&pool, "mk").await;
        let admin = member(&pool, "admin").await;
        let id = write(&pool, me, "Idea").await;
        let other = write(&pool, me, "Original").await;
        let shipped = StatusChange::Shipped {
            version: "0.4.0".into(),
        };
        set_status(&pool, id, admin, &shipped).await.unwrap();
        let s = find(&pool, id).await.unwrap().unwrap();
        assert_eq!(
            (s.status(), s.shipped_version.as_deref()),
            (Status::Shipped, Some("0.4.0"))
        );

        set_status(&pool, id, admin, &StatusChange::Duplicate { of: other })
            .await
            .unwrap();
        // Unmark: any other Status clears the link and the old detail.
        set_status(&pool, id, admin, &StatusChange::Open)
            .await
            .unwrap();
        let s = find(&pool, id).await.unwrap().unwrap();
        assert_eq!(
            (s.status(), s.duplicate_of, s.shipped_version),
            (Status::Open, None, None)
        );

        let history = status_history(&pool, id).await.unwrap();
        let seen: Vec<_> = history.iter().map(StatusEntry::status).collect();
        assert_eq!(seen, [Status::Open, Status::Duplicate, Status::Shipped]);
        assert_eq!(history[1].duplicate_of, Some(other));
        assert_eq!(history[2].shipped_version.as_deref(), Some("0.4.0"));
        assert!(history.iter().all(|e| e.actor() == "admin"));
    }

    #[sqlx::test]
    async fn an_original_counts_its_duplicates_votes_once_per_member(pool: PgPool) {
        let me = member(&pool, "mk").await;
        let admin = member(&pool, "admin").await;
        let voters = [member(&pool, "v1").await, member(&pool, "v2").await];
        let original = write(&pool, me, "Original").await;
        let dup = write(&pool, me, "Copy").await;
        let vote = |s: i64, m: Uuid| {
            let pool = pool.clone();
            async move {
                sqlx::query("INSERT INTO votes (suggestion_id, member_id) VALUES ($1, $2)")
                    .bind(s)
                    .bind(m)
                    .execute(&pool)
                    .await
                    .unwrap();
            }
        };
        vote(original, voters[0]).await;
        vote(dup, voters[0]).await;
        vote(dup, voters[1]).await;
        let votes = |id| {
            let pool = pool.clone();
            async move { find(&pool, id).await.unwrap().unwrap().votes }
        };
        assert_eq!((votes(original).await, votes(dup).await), (1, 2));

        set_status(&pool, dup, admin, &StatusChange::Duplicate { of: original })
            .await
            .unwrap();
        assert_eq!(votes(original).await, 2, "v1 counts once");

        let (top, total) = list(&pool, &Filter::default(), 10).await.unwrap();
        assert_eq!((top[0].id, total), (dup, 2), "Top sorts by the count");

        set_status(&pool, dup, admin, &StatusChange::Open)
            .await
            .unwrap();
        assert_eq!(votes(original).await, 1, "unmarking returns them");
    }

    #[sqlx::test]
    async fn lists_filter_by_status_and_project_and_sort(pool: PgPool) {
        let me = member(&pool, "mk").await;
        let admin = member(&pool, "admin").await;
        let pot = write(&pool, me, "Pot idea").await;
        let v = valid(&pool, "Rig idea", &["rig"]).await;
        let rig = create(&pool, me, &v, |_| true).await.unwrap().unwrap();
        set_status(&pool, rig, admin, &StatusChange::Roadmap)
            .await
            .unwrap();

        let ids = |filter: Filter| {
            let pool = pool.clone();
            async move {
                let (rows, total) = list(&pool, &filter, 10).await.unwrap();
                assert_eq!(i64::try_from(rows.len()).unwrap(), total);
                rows.into_iter().map(|s| s.id).collect::<Vec<_>>()
            }
        };
        assert_eq!(
            ids(Filter {
                sort: Sort::New,
                ..Filter::default()
            })
            .await,
            [rig, pot]
        );
        assert_eq!(
            ids(Filter {
                project: Some("pot".into()),
                ..Filter::default()
            })
            .await,
            [pot]
        );
        assert_eq!(
            ids(Filter {
                status: Some(Status::Roadmap),
                ..Filter::default()
            })
            .await,
            [rig]
        );
    }

    #[sqlx::test]
    async fn similar_titles_match_by_words(pool: PgPool) {
        let me = member(&pool, "mk").await;
        let a = write(&pool, me, "Show a request's CPU profile next to its trace").await;
        let _ = write(&pool, me, "Export a Hunt map as one HTML file").await;
        let hits = similar(&pool, "cpu profil", None).await.unwrap();
        assert_eq!(hits.iter().map(|h| h.id).collect::<Vec<_>>(), [a]);
        assert_eq!(similar(&pool, "cpu profil", Some(a)).await.unwrap(), []);
        assert_eq!(similar(&pool, "", None).await.unwrap(), []);
    }

    #[sqlx::test]
    async fn a_deleted_project_leaves_its_suggestions_under_other(pool: PgPool) {
        let me = member(&pool, "mk").await;
        let id = write(&pool, me, "Pot idea").await;
        let pot = project::find_by_slug(&pool, "pot").await.unwrap().unwrap();
        project::delete(&pool, pot.id).await.unwrap();
        let s = find(&pool, id).await.unwrap().unwrap();
        assert_eq!(s.project_names, ["Other"]);
    }
}
