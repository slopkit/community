//! Projects: the SlopKit products Suggestions are about, and "Other"
//! (GLOSSARY "Project"). Admins manage the list on `/admin/projects`.
//!
//! "Other" carries the key `other`: it always exists, cannot be deleted,
//! keeps its slug and always lists last.

use std::collections::BTreeMap;

use sqlx::{FromRow, PgPool};
use url::Url;
use uuid::Uuid;

/// The key of the Project that holds everything outside the SlopKit tools.
pub const OTHER: &str = "other";

/// How far along a Project is, shown as a badge.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    PreAlpha,
    Alpha,
    Beta,
    Stable,
}

impl Stage {
    pub const ALL: [Self; 4] = [Self::PreAlpha, Self::Alpha, Self::Beta, Self::Stable];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::PreAlpha => "pre-alpha",
            Self::Alpha => "alpha",
            Self::Beta => "beta",
            Self::Stable => "stable",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|stage| stage.as_str() == value)
    }
}

/// Where a Project's Changelog comes from (H9 reads it).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChangelogSource {
    /// `CHANGELOG.md` in the repository.
    File,
    /// The repository's GitLab Releases.
    Releases,
    Both,
    None,
}

impl ChangelogSource {
    pub const ALL: [Self; 4] = [Self::Both, Self::File, Self::Releases, Self::None];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::File => "changelog",
            Self::Releases => "releases",
            Self::Both => "both",
            Self::None => "none",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::File => "CHANGELOG.md",
            Self::Releases => "GitLab Releases",
            Self::Both => "CHANGELOG.md and GitLab Releases",
            Self::None => "No changelog",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|source| source.as_str() == value)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, FromRow)]
pub struct Project {
    pub id: Uuid,
    pub key: Option<String>,
    pub slug: String,
    pub name: String,
    pub subtitle: String,
    pub description: String,
    pub stage: Option<String>,
    pub site_url: Option<String>,
    pub repo_url: Option<String>,
    pub changelog_source: String,
    pub matrix_room: Option<String>,
    pub position: i32,
    /// The brand colour, `#rrggbb`.
    pub accent: Option<String>,
    /// The logo as SVG markup. Show it only through [`Project::logo_src`].
    pub logo: Option<String>,
}

impl Project {
    pub fn is_other(&self) -> bool {
        self.key.as_deref() == Some(OTHER)
    }

    pub fn stage(&self) -> Option<Stage> {
        self.stage.as_deref().and_then(Stage::parse)
    }

    pub fn changelog_source(&self) -> ChangelogSource {
        ChangelogSource::parse(&self.changelog_source).unwrap_or(ChangelogSource::None)
    }

    /// `pot.slopkit.dev` for `https://pot.slopkit.dev/`.
    pub fn site_host(&self) -> Option<String> {
        self.site_url
            .as_deref()
            .and_then(|url| Url::parse(url).ok())
            .and_then(|url| url.host_str().map(str::to_owned))
    }

    /// `slopkit/pot` for `https://gitlab.techtailors.net/slopkit/pot`.
    pub fn repo_path(&self) -> Option<String> {
        self.repo_url
            .as_deref()
            .and_then(|url| Url::parse(url).ok())
            .map(|url| {
                url.path()
                    .trim_matches('/')
                    .trim_end_matches(".git")
                    .to_owned()
            })
            .filter(|path| !path.is_empty())
    }

    /// The logo as a `data:` URL for `<img src>`. An image loaded this way
    /// runs no script and loads nothing else, so any stored SVG is safe.
    pub fn logo_src(&self) -> Option<String> {
        use base64::Engine as _;
        self.logo.as_deref().map(|svg| {
            format!(
                "data:image/svg+xml;base64,{}",
                base64::engine::general_purpose::STANDARD.encode(svg)
            )
        })
    }

    /// The room in the web chat, for a link.
    pub fn chat_url(&self) -> Option<String> {
        self.matrix_room.as_deref().map(|room| {
            format!(
                "https://chat.slopkit.dev/#/room/{}",
                url::form_urlencoded::byte_serialize(room.as_bytes()).collect::<String>()
            )
        })
    }
}

const COLUMNS: &str = "id, key, slug, name, subtitle, description, stage, site_url, repo_url,
    changelog_source, matrix_room, position, accent, logo";

/// Every Project in display order, "Other" last.
pub async fn list(pool: &PgPool) -> sqlx::Result<Vec<Project>> {
    sqlx::query_as(&format!(
        "SELECT {COLUMNS} FROM projects
         ORDER BY key IS NOT DISTINCT FROM 'other', position, lower(name)"
    ))
    .fetch_all(pool)
    .await
}

pub async fn find_by_slug(pool: &PgPool, slug: &str) -> sqlx::Result<Option<Project>> {
    sqlx::query_as(&format!("SELECT {COLUMNS} FROM projects WHERE slug = $1"))
        .bind(slug)
        .fetch_optional(pool)
        .await
}

pub async fn find(pool: &PgPool, id: Uuid) -> sqlx::Result<Option<Project>> {
    sqlx::query_as(&format!("SELECT {COLUMNS} FROM projects WHERE id = $1"))
        .bind(id)
        .fetch_optional(pool)
        .await
}

/// The fields of the Project form, as typed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProjectForm {
    pub name: String,
    pub slug: String,
    pub subtitle: String,
    pub description: String,
    pub stage: String,
    pub site_url: String,
    pub repo_url: String,
    pub changelog_source: String,
    pub matrix_room: String,
    pub accent: String,
    pub logo: String,
}

impl ProjectForm {
    /// The form filled from `fields` (a posted form).
    pub fn from_fields(fields: &std::collections::HashMap<String, String>) -> Self {
        let get = |name: &str| {
            fields
                .get(name)
                .map(|v| v.trim().to_owned())
                .unwrap_or_default()
        };
        Self {
            name: get("name"),
            slug: get("slug"),
            subtitle: get("subtitle"),
            description: get("description"),
            stage: get("stage"),
            site_url: get("site_url"),
            repo_url: get("repo_url"),
            changelog_source: get("changelog_source"),
            matrix_room: get("matrix_room"),
            accent: get("accent"),
            logo: get("logo"),
        }
    }

    /// The form filled from a stored Project.
    pub fn from_project(project: &Project) -> Self {
        Self {
            name: project.name.clone(),
            slug: project.slug.clone(),
            subtitle: project.subtitle.clone(),
            description: project.description.clone(),
            stage: project.stage.clone().unwrap_or_default(),
            site_url: project.site_url.clone().unwrap_or_default(),
            repo_url: project.repo_url.clone().unwrap_or_default(),
            changelog_source: project.changelog_source.clone(),
            matrix_room: project.matrix_room.clone().unwrap_or_default(),
            accent: project.accent.clone().unwrap_or_default(),
            logo: project.logo.clone().unwrap_or_default(),
        }
    }

    /// A new, empty form.
    pub fn blank() -> Self {
        Self {
            stage: Stage::PreAlpha.as_str().into(),
            changelog_source: ChangelogSource::Both.as_str().into(),
            accent: DEFAULT_ACCENT.into(),
            ..Self::default()
        }
    }
}

/// A checked Project form, ready to store.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ValidProject {
    pub name: String,
    pub slug: String,
    pub subtitle: String,
    pub description: String,
    pub stage: Option<Stage>,
    pub site_url: Option<String>,
    pub repo_url: Option<String>,
    pub changelog_source: ChangelogSource,
    pub matrix_room: Option<String>,
    pub accent: Option<String>,
    pub logo: Option<String>,
}

/// The SlopKit indigo, for a new Project until it has its own colour.
pub const DEFAULT_ACCENT: &str = "#6366f1";

/// The longest logo stored, in bytes of SVG markup.
pub const LOGO_MAX: usize = 20_000;

/// What is wrong with a form, by field name. The messages are shown.
pub type FieldErrors = BTreeMap<&'static str, String>;

/// A slug made from `name`: lowercase letters and digits joined by `-`.
pub fn slugify(name: &str) -> String {
    let mut slug = String::new();
    for c in name.to_lowercase().chars() {
        if c.is_ascii_alphanumeric() {
            slug.push(c);
        } else if !slug.is_empty() && !slug.ends_with('-') {
            slug.push('-');
        }
    }
    slug.trim_end_matches('-').to_owned()
}

fn valid_slug(slug: &str) -> bool {
    !slug.is_empty()
        && slug.len() <= 40
        && slug.starts_with(|c: char| c.is_ascii_lowercase() || c.is_ascii_digit())
        && slug
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

fn web_url(value: &str) -> Option<String> {
    let url = Url::parse(value).ok()?;
    (matches!(url.scheme(), "http" | "https") && url.host_str().is_some()).then(|| url.to_string())
}

fn accent(value: &str) -> Option<String> {
    let hex = value.strip_prefix('#')?;
    (hex.len() == 6 && hex.chars().all(|c| c.is_ascii_hexdigit())).then(|| value.to_lowercase())
}

fn valid_logo(svg: &str) -> bool {
    svg.len() <= LOGO_MAX && svg.starts_with("<svg") && svg.ends_with("</svg>")
}

fn valid_room(room: &str) -> bool {
    let Some((local, server)) = room.strip_prefix('#').and_then(|r| r.split_once(':')) else {
        return false;
    };
    !local.is_empty()
        && !server.is_empty()
        && local
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || "._=-".contains(c))
        && server
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || ".-:".contains(c))
}

/// The accent colour and logo of `form`, noting what is wrong in `errors`.
fn brand(form: &ProjectForm, errors: &mut FieldErrors) -> (Option<String>, Option<String>) {
    let accent = match form.accent.as_str() {
        "" => None,
        value => {
            let parsed = accent(value);
            if parsed.is_none() {
                errors.insert("accent", "Use a colour such as #d946ef.".into());
            }
            parsed
        }
    };
    let logo = match form.logo.trim() {
        "" => None,
        svg if valid_logo(svg) => Some(svg.to_owned()),
        _ => {
            errors.insert(
                "logo",
                "Paste SVG markup, from <svg to </svg>, up to 20 kB.".into(),
            );
            None
        }
    };
    (accent, logo)
}

/// Checks the form. Uniqueness of the name and slug is checked on save.
pub fn validate(form: &ProjectForm) -> Result<ValidProject, FieldErrors> {
    let mut errors = FieldErrors::new();
    let name = form.name.trim();
    if name.is_empty() {
        errors.insert("name", "Give the project a name.".into());
    } else if name.chars().count() > 40 {
        errors.insert("name", "Keep the name to 40 characters.".into());
    }
    let slug = if form.slug.is_empty() {
        slugify(name)
    } else {
        form.slug.to_lowercase()
    };
    if !errors.contains_key("name") && !valid_slug(&slug) {
        errors.insert(
            "slug",
            "Use lowercase letters, digits and -, starting with a letter or digit.".into(),
        );
    }
    if form.subtitle.chars().count() > 80 {
        errors.insert("subtitle", "Keep the subtitle to 80 characters.".into());
    }
    if form.description.chars().count() > 400 {
        errors.insert(
            "description",
            "Keep the description to 400 characters.".into(),
        );
    }
    let stage = match form.stage.as_str() {
        "" => None,
        value => {
            let stage = Stage::parse(value);
            if stage.is_none() {
                errors.insert("stage", "Pick a stage from the list.".into());
            }
            stage
        }
    };
    let mut url_field = |field: &'static str, value: &str| match value {
        "" => None,
        value => {
            let parsed = web_url(value);
            if parsed.is_none() {
                errors.insert(field, "Enter a full http(s) address.".into());
            }
            parsed
        }
    };
    let site_url = url_field("site_url", &form.site_url);
    let repo_url = url_field("repo_url", &form.repo_url);
    let changelog_source = ChangelogSource::parse(&form.changelog_source).unwrap_or_else(|| {
        errors.insert("changelog_source", "Pick a source from the list.".into());
        ChangelogSource::None
    });
    if changelog_source != ChangelogSource::None
        && repo_url.is_none()
        && !errors.contains_key("repo_url")
    {
        errors.insert(
            "repo_url",
            "The changelog is read from the repository; add it or pick No changelog.".into(),
        );
    }
    let matrix_room = match form.matrix_room.as_str() {
        "" => None,
        room if valid_room(room) => Some(room.to_owned()),
        _ => {
            errors.insert(
                "matrix_room",
                "Use a room alias such as #pot:slopkit.dev.".into(),
            );
            None
        }
    };
    let (accent, logo) = brand(form, &mut errors);
    if !errors.is_empty() {
        return Err(errors);
    }
    Ok(ValidProject {
        name: name.to_owned(),
        slug,
        subtitle: form.subtitle.trim().to_owned(),
        description: form.description.trim().to_owned(),
        stage,
        site_url,
        repo_url,
        changelog_source,
        matrix_room,
        accent,
        logo,
    })
}

/// Why a change was refused (beyond field errors). The message is shown.
#[derive(Debug, PartialEq, Eq)]
pub enum ProjectError {
    Invalid(FieldErrors),
    NoSuchProject,
    /// "Other" cannot be deleted.
    OtherStays,
}

impl From<sqlx::Error> for SaveError {
    fn from(error: sqlx::Error) -> Self {
        Self::Database(error)
    }
}

/// A refusal to show, or a database failure.
#[derive(Debug)]
pub enum SaveError {
    Refused(ProjectError),
    Database(sqlx::Error),
}

impl From<ProjectError> for SaveError {
    fn from(error: ProjectError) -> Self {
        Self::Refused(error)
    }
}

fn taken(field: &'static str, message: &str) -> SaveError {
    SaveError::Refused(ProjectError::Invalid(FieldErrors::from([(
        field,
        message.to_owned(),
    )])))
}

/// Translates unique-index violations into field errors.
fn on_conflict(error: sqlx::Error) -> SaveError {
    if let sqlx::Error::Database(db) = &error {
        match db.constraint() {
            Some("projects_slug_key") => {
                return taken("slug", "Another project uses this address.");
            }
            Some("projects_name") => return taken("name", "Another project has this name."),
            _ => {}
        }
    }
    SaveError::Database(error)
}

/// Adds a Project at the end of the list (before "Other").
pub async fn create(pool: &PgPool, form: &ProjectForm) -> Result<Project, SaveError> {
    let valid = validate(form).map_err(ProjectError::Invalid)?;
    sqlx::query_as(&format!(
        "INSERT INTO projects (slug, name, subtitle, description, stage, site_url, repo_url,
                               changelog_source, matrix_room, accent, logo, position)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11,
                 (SELECT COALESCE(max(position), 0) + 1 FROM projects WHERE key IS NULL))
         RETURNING {COLUMNS}"
    ))
    .bind(&valid.slug)
    .bind(&valid.name)
    .bind(&valid.subtitle)
    .bind(&valid.description)
    .bind(valid.stage.map(Stage::as_str))
    .bind(&valid.site_url)
    .bind(&valid.repo_url)
    .bind(valid.changelog_source.as_str())
    .bind(&valid.matrix_room)
    .bind(&valid.accent)
    .bind(&valid.logo)
    .fetch_one(pool)
    .await
    .map_err(on_conflict)
}

/// Saves the form over Project `id`. "Other" keeps its slug.
pub async fn update(pool: &PgPool, id: Uuid, form: &ProjectForm) -> Result<Project, SaveError> {
    let existing = find(pool, id).await?.ok_or(ProjectError::NoSuchProject)?;
    let mut form = form.clone();
    if existing.is_other() {
        form.slug = OTHER.into();
    }
    let valid = validate(&form).map_err(ProjectError::Invalid)?;
    sqlx::query_as(&format!(
        "UPDATE projects SET slug = $2, name = $3, subtitle = $4, description = $5, stage = $6,
                site_url = $7, repo_url = $8, changelog_source = $9, matrix_room = $10,
                accent = $11, logo = $12, updated_at = now()
         WHERE id = $1
         RETURNING {COLUMNS}"
    ))
    .bind(id)
    .bind(&valid.slug)
    .bind(&valid.name)
    .bind(&valid.subtitle)
    .bind(&valid.description)
    .bind(valid.stage.map(Stage::as_str))
    .bind(&valid.site_url)
    .bind(&valid.repo_url)
    .bind(valid.changelog_source.as_str())
    .bind(&valid.matrix_room)
    .bind(&valid.accent)
    .bind(&valid.logo)
    .fetch_one(pool)
    .await
    .map_err(on_conflict)
}

/// Removes a Project. "Other" stays.
pub async fn delete(pool: &PgPool, id: Uuid) -> Result<(), SaveError> {
    let existing = find(pool, id).await?.ok_or(ProjectError::NoSuchProject)?;
    if existing.is_other() {
        return Err(ProjectError::OtherStays.into());
    }
    // A Suggestion about only this Project moves to "Other", so every
    // Suggestion keeps at least one Project.
    let mut tx = pool.begin().await?;
    sqlx::query(
        "INSERT INTO suggestion_projects (suggestion_id, project_id)
         SELECT sp.suggestion_id, (SELECT id FROM projects WHERE key = 'other')
         FROM suggestion_projects sp
         WHERE sp.project_id = $1
           AND NOT EXISTS (SELECT 1 FROM suggestion_projects o
                           WHERE o.suggestion_id = sp.suggestion_id AND o.project_id <> $1)",
    )
    .bind(id)
    .execute(&mut *tx)
    .await?;
    sqlx::query("DELETE FROM projects WHERE id = $1")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(())
}

/// Puts the Projects called `slugs` in that order. Projects missing from the
/// list keep their place after them; "Other" stays last whatever is sent.
pub async fn reorder(pool: &PgPool, slugs: &[String]) -> sqlx::Result<()> {
    sqlx::query(
        "UPDATE projects p SET position = o.n, updated_at = now()
         FROM unnest($1::text[]) WITH ORDINALITY AS o (slug, n)
         WHERE p.slug = o.slug AND p.key IS NULL",
    )
    .bind(slugs)
    .execute(pool)
    .await?;
    Ok(())
}

/// Moves one Project a place up or down, for the no-JavaScript buttons.
pub async fn move_one(pool: &PgPool, slug: &str, up: bool) -> sqlx::Result<()> {
    let mut order: Vec<String> = list(pool)
        .await?
        .into_iter()
        .filter(|p| !p.is_other())
        .map(|p| p.slug)
        .collect();
    if let Some(i) = order.iter().position(|s| s == slug) {
        let j = if up { i.checked_sub(1) } else { Some(i + 1) };
        if let Some(j) = j.filter(|j| *j < order.len()) {
            order.swap(i, j);
        }
    }
    reorder(pool, &order).await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn form(name: &str) -> ProjectForm {
        ProjectForm {
            name: name.into(),
            repo_url: "https://gitlab.techtailors.net/slopkit/x".into(),
            ..ProjectForm::blank()
        }
    }

    fn slugs(projects: &[Project]) -> Vec<&str> {
        projects.iter().map(|p| p.slug.as_str()).collect()
    }

    #[test]
    fn slugs_come_from_names() {
        assert_eq!(slugify("Pot"), "pot");
        assert_eq!(slugify("  Hunt & Peck 2 "), "hunt-peck-2");
        assert_eq!(slugify("Żółw"), "w");
        assert_eq!(slugify("ŻÓŁ"), "");
    }

    #[test]
    fn a_minimal_form_is_valid() {
        let valid = validate(&form("Pot")).unwrap();
        assert_eq!(valid.slug, "pot");
        assert_eq!(valid.stage, Some(Stage::PreAlpha));
        assert_eq!(valid.changelog_source, ChangelogSource::Both);
        assert_eq!(valid.site_url, None);
    }

    #[test]
    fn bad_fields_are_named() {
        let errors = validate(&ProjectForm {
            name: String::new(),
            stage: "gamma".into(),
            site_url: "javascript:alert(1)".into(),
            repo_url: "not a url".into(),
            changelog_source: "rss".into(),
            matrix_room: "pot".into(),
            ..ProjectForm::default()
        })
        .unwrap_err();
        let fields: Vec<&str> = errors.keys().copied().collect();
        assert_eq!(
            fields,
            [
                "changelog_source",
                "matrix_room",
                "name",
                "repo_url",
                "site_url",
                "stage"
            ]
        );
    }

    #[test]
    fn the_brand_is_checked() {
        let valid = validate(&ProjectForm {
            accent: "#D946EF".into(),
            logo: "<svg viewBox=\"0 0 80 80\"><rect/></svg>".into(),
            ..form("Pot")
        })
        .unwrap();
        assert_eq!(valid.accent.as_deref(), Some("#d946ef"));
        assert!(valid.logo.is_some());

        let errors = validate(&ProjectForm {
            accent: "red".into(),
            logo: "<img src=x>".into(),
            ..form("Pot")
        })
        .unwrap_err();
        assert!(errors.contains_key("accent"));
        assert!(errors.contains_key("logo"));

        let long = format!("<svg>{}</svg>", "x".repeat(LOGO_MAX));
        assert!(
            validate(&ProjectForm {
                logo: long,
                ..form("Pot")
            })
            .unwrap_err()
            .contains_key("logo")
        );
    }

    #[sqlx::test]
    async fn every_seeded_project_has_a_brand(pool: PgPool) {
        for p in list(&pool).await.unwrap() {
            assert!(p.accent.is_some(), "{} has no accent", p.slug);
            let src = p
                .logo_src()
                .unwrap_or_else(|| panic!("{} has no logo", p.slug));
            assert!(src.starts_with("data:image/svg+xml;base64,"));
        }
    }

    #[test]
    fn a_changelog_needs_a_repository() {
        let errors = validate(&ProjectForm {
            name: "Pot".into(),
            ..ProjectForm::blank()
        })
        .unwrap_err();
        assert!(errors.contains_key("repo_url"));
        let none = ProjectForm {
            name: "Pot".into(),
            changelog_source: "none".into(),
            ..ProjectForm::blank()
        };
        assert!(validate(&none).is_ok());
    }

    #[test]
    fn rooms_are_aliases() {
        for room in ["#pot:slopkit.dev", "#a-b_c.d:matrix.org"] {
            assert!(valid_room(room), "{room}");
        }
        for room in [
            "pot",
            "#:slopkit.dev",
            "#pot:",
            "#Pot:slopkit.dev",
            "!id:slopkit.dev",
        ] {
            assert!(!valid_room(room), "{room}");
        }
    }

    #[test]
    fn links_read_well() {
        let project = Project {
            id: Uuid::nil(),
            key: None,
            slug: "pot".into(),
            name: "Pot".into(),
            subtitle: String::new(),
            description: String::new(),
            stage: Some("beta".into()),
            site_url: Some("https://pot.slopkit.dev/".into()),
            repo_url: Some("https://gitlab.techtailors.net/slopkit/pot.git".into()),
            changelog_source: "both".into(),
            matrix_room: Some("#pot:slopkit.dev".into()),
            position: 1,
            accent: None,
            logo: Some("<svg/>".into()),
        };
        assert_eq!(
            project.logo_src().as_deref(),
            Some("data:image/svg+xml;base64,PHN2Zy8+")
        );
        assert_eq!(project.site_host().as_deref(), Some("pot.slopkit.dev"));
        assert_eq!(project.repo_path().as_deref(), Some("slopkit/pot"));
        assert_eq!(project.stage(), Some(Stage::Beta));
        assert_eq!(
            project.chat_url().as_deref(),
            Some("https://chat.slopkit.dev/#/room/%23pot%3Aslopkit.dev")
        );
    }

    #[sqlx::test]
    async fn the_seed_lists_the_tools_then_other(pool: PgPool) {
        let all = list(&pool).await.unwrap();
        assert_eq!(all.len(), 13);
        assert_eq!(all[0].name, "Clown");
        assert_eq!(all[3].name, "Pot");
        let last = all.last().unwrap();
        assert!(last.is_other());
        assert_eq!(last.name, "Other");
        for project in &all[..12] {
            assert!(
                project.repo_url.is_some(),
                "{} has no repository",
                project.name
            );
            assert_eq!(project.stage(), Some(Stage::PreAlpha));
        }
    }

    #[sqlx::test]
    async fn created_projects_go_before_other(pool: PgPool) {
        let made = create(&pool, &form("Quill")).await.unwrap();
        let all = list(&pool).await.unwrap();
        assert_eq!(all[all.len() - 2].id, made.id);
        assert!(all.last().unwrap().is_other());
    }

    #[sqlx::test]
    async fn names_and_slugs_stay_unique(pool: PgPool) {
        let Err(SaveError::Refused(ProjectError::Invalid(errors))) =
            create(&pool, &form("pot")).await
        else {
            panic!("a second Pot was accepted");
        };
        assert!(errors.contains_key("slug") || errors.contains_key("name"));
        let renamed = ProjectForm {
            slug: "pot".into(),
            ..form("Pot Two")
        };
        let Err(SaveError::Refused(ProjectError::Invalid(errors))) = create(&pool, &renamed).await
        else {
            panic!("a second pot slug was accepted");
        };
        assert!(errors.contains_key("slug"));
    }

    #[sqlx::test]
    async fn other_cannot_be_deleted_or_moved_or_re_slugged(pool: PgPool) {
        let other = find_by_slug(&pool, OTHER).await.unwrap().unwrap();
        assert!(matches!(
            delete(&pool, other.id).await,
            Err(SaveError::Refused(ProjectError::OtherStays))
        ));
        let renamed = update(
            &pool,
            other.id,
            &ProjectForm {
                name: "Something else".into(),
                slug: "else".into(),
                changelog_source: "none".into(),
                ..ProjectForm::default()
            },
        )
        .await
        .unwrap();
        assert_eq!(renamed.slug, OTHER);
        assert_eq!(renamed.name, "Something else");
        reorder(&pool, &["other".into(), "pot".into()])
            .await
            .unwrap();
        assert!(list(&pool).await.unwrap().last().unwrap().is_other());
    }

    #[sqlx::test]
    async fn other_projects_can_be_deleted(pool: PgPool) {
        let pot = find_by_slug(&pool, "pot").await.unwrap().unwrap();
        delete(&pool, pot.id).await.unwrap();
        assert!(find_by_slug(&pool, "pot").await.unwrap().is_none());
    }

    #[sqlx::test]
    async fn reordering_follows_the_list(pool: PgPool) {
        let mut order: Vec<String> = list(&pool)
            .await
            .unwrap()
            .into_iter()
            .filter(|p| !p.is_other())
            .map(|p| p.slug)
            .collect();
        order.reverse();
        reorder(&pool, &order).await.unwrap();
        let all = list(&pool).await.unwrap();
        assert_eq!(slugs(&all)[0], "stalker");
        assert_eq!(slugs(&all)[11], "clown");

        move_one(&pool, "clown", true).await.unwrap();
        let all = list(&pool).await.unwrap();
        assert_eq!(&slugs(&all)[10..13], ["clown", "roast", "other"]);
        move_one(&pool, "stalker", true).await.unwrap();
        assert_eq!(slugs(&list(&pool).await.unwrap())[0], "stalker");
    }
}
