//! `/changelog`: every Project's releases, newest first, or one Project's
//! with `?project=<slug>` (design/changelog.html).

use std::collections::HashMap;

use topcoat::{
    Result,
    context::Cx,
    metadata::Metadata,
    router::{content::Form, error::not_found, href, page},
    view::{View, attributes, view},
};

use crate::{
    access::{Facts, Operation, permission::CHANGELOG, require},
    changelog::{Kind, Locations, attach_shipped, for_project, latest, projects_with_releases},
    components::{
        vk_empty::vk_empty, vk_icon::vk_icon, vk_page_header::vk_page_header,
        vk_segmented::vk_segmented,
    },
    db::db,
    project,
    ui::{changelog::release_list, project::project_name},
};

/// Read the Changelogs, on their page, the Project pages and the front page.
pub const READ_CHANGELOG: Operation = Operation::new("Read changelogs", CHANGELOG.read());

/// How many releases the page lists across every Project.
const ALL_LIMIT: i64 = 40;

#[page(with(Metadata::new().title("Changelog · Mob")))]
pub async fn changelog_page(
    cx: &Cx,
    Form(query): Form<HashMap<String, String>>,
) -> Result<impl View> {
    require(cx, READ_CHANGELOG, &Facts::default()).await?;
    let pool = db(cx);
    let all = project::list(pool).await?;
    let with_releases = projects_with_releases(pool).await?;
    let chosen = match query.get("project").filter(|s| !s.is_empty()) {
        Some(slug) => Some(
            all.iter()
                .find(|p| &p.slug == slug)
                .cloned()
                .ok_or_else(not_found)?,
        ),
        None => None,
    };
    let mut entries = match &chosen {
        Some(p) => for_project(pool, p.id, 500).await?,
        None => latest(pool, ALL_LIMIT).await?,
    };
    attach_shipped(pool, &mut entries).await?;
    let base = href!(changelog_page).resolve(cx);
    let chips = chips(&base, &all, &with_releases, chosen.as_ref());
    let sources: Vec<(String, String)> = chosen
        .as_ref()
        .and_then(|p| Locations::of(p).map(|at| (p, at)))
        .map(|(p, at)| {
            Kind::of(p.changelog_source())
                .iter()
                .map(|&kind| {
                    let what = match kind {
                        Kind::File => format!("CHANGELOG.md in {}", at.path),
                        Kind::Releases => format!("GitLab Releases of {}", at.path),
                    };
                    (what, at.page_url(kind))
                })
                .collect()
        })
        .unwrap_or_default();
    let description = match &chosen {
        Some(p) => format!("Release notes for {}, newest first.", p.name),
        None => "Each Project's own release notes, newest first.".to_owned(),
    };
    let title = match &chosen {
        Some(p) => format!("{} changelog", p.name),
        None => "Changelog".to_owned(),
    };
    let show_project = chosen.is_none();
    let empty_title = match &chosen {
        Some(p) => format!("{} has no release notes yet", p.name),
        None => "No release notes yet".to_owned(),
    };

    Ok(view! {
        <div class="changelog-page">
            vk_page_header(attrs: attributes! { title=(title) description=(description) })
            if chips.len() > 2 {
                vk_segmented(wrap: true, attrs: attributes! { label="Project" class="projnav" },
                    for (label, url, current, slug) in &chips {
                        <a href=(url.as_str()) aria-current=(current.then_some("page"))>
                            if let Some(slug) = slug {
                                project_name(slug: slug.clone(), name: label.clone())
                            } else {
                                (label.as_str())
                            }
                        </a>
                    }
                )
            }
            if entries.is_empty() {
                vk_empty(attrs: attributes! {
                    title=(empty_title)
                    description="Release notes show up here once the Project publishes a CHANGELOG.md or a GitLab Release."
                },
                    vk_icon(attrs: attributes! { slot="icon" name="history" size="24" })
                )
            } else {
                release_list(entries: entries.clone(), show_project: show_project)
            }
            if !sources.is_empty() && !entries.is_empty() {
                <p class="cl-source">
                    "From "
                    for (i, (what, url)) in sources.iter().enumerate() {
                        if i > 0 { " and " }
                        <a class="link" href=(url.as_str()) rel="noopener">(what.as_str())</a>
                    }
                    "."
                </p>
            }
        </div>
    })
}

/// The Project picker: "All", then each Project with releases, as
/// (label, link, current, the Project's slug).
fn chips(
    base: &str,
    all: &[project::Project],
    with_releases: &[uuid::Uuid],
    chosen: Option<&project::Project>,
) -> Vec<(String, String, bool, Option<String>)> {
    std::iter::once(("All".to_owned(), base.to_owned(), chosen.is_none(), None))
        .chain(
            all.iter()
                .filter(|p| with_releases.contains(&p.id))
                .map(|p| {
                    (
                        p.name.clone(),
                        format!("{base}?project={}", p.slug),
                        chosen.is_some_and(|c| c.id == p.id),
                        Some(p.slug.clone()),
                    )
                }),
        )
        .collect()
}

#[cfg(test)]
mod tests {
    use sqlx::PgPool;

    use crate::{
        changelog::{Changelogs, tests::gitlab_with_fixtures},
        testing,
    };
    use std::sync::Arc;

    async fn filled(pool: &PgPool) {
        Changelogs::new(Arc::new(gitlab_with_fixtures()))
            .refresh_all(pool)
            .await
            .unwrap();
    }

    #[sqlx::test]
    async fn guests_read_every_project_newest_first(pool: PgPool) {
        filled(&pool).await;
        let (status, body) = testing::get(&testing::router(pool), "/changelog").await;
        assert_eq!(status, 200);
        for expected in [
            "Changelog",
            r#"aria-current="page">All</a>"#,
            r#"href="/changelog?project=pot""#,
            r#"href="/changelog?project=hurl""#,
            r#"<time datetime="2026-11-29">29 Nov 2026</time>"#,
            "<h3>Changed</h3>",
            r#"<a class="pname pname--bold" href="/projects/pot" style="--accent: #d946ef;"#,
        ] {
            assert!(body.contains(expected), "missing {expected}");
        }
        assert!(
            body.find(">0.5.0<") < body.find(">1.2.3<"),
            "Pot 0.5.0 (Nov) lists before Hurl 1.2.3 (Aug)"
        );
        assert!(!body.contains("project=roast"), "Roast has no releases");
        assert!(
            body.match_indices("<img")
                .all(|(at, _)| body[at..].starts_with(r#"<img class="pname__logo" src="data:"#)),
            "only Project logos are images"
        );
    }

    #[sqlx::test]
    async fn one_project_with_its_source(pool: PgPool) {
        filled(&pool).await;
        let router = testing::router(pool);
        let (status, body) = testing::get(&router, "/changelog?project=pot").await;
        assert_eq!(status, 200);
        assert!(body.contains("Pot changelog"));
        assert!(
            body.contains(r#"aria-current="page"><span class="pname" style="--accent: #d946ef;"#)
        );
        assert!(body.contains("CHANGELOG.md in slopkit/pot"));
        assert!(!body.contains("1.2.3"), "Hurl's releases are filtered out");

        let (status, body) = testing::get(&router, "/changelog?project=roast").await;
        assert_eq!(status, 200);
        assert!(body.contains("Roast has no release notes yet"));
        let (status, _) = testing::get(&router, "/changelog?project=nope").await;
        assert_eq!(status, 404);
    }

    #[sqlx::test]
    async fn a_release_lists_its_shipped_suggestions(pool: PgPool) {
        use crate::app::suggestions::tests::{member, write};
        filled(&pool).await;
        let mk = member(&pool, "mk").await;
        let id = write(&pool, mk, "Pull origins in one command", &["pot"]).await;
        sqlx::query(
            "UPDATE suggestions SET status = 'shipped', shipped_version = '0.4.0' WHERE id = $1",
        )
        .bind(id)
        .execute(&pool)
        .await
        .unwrap();
        let (_, body) = testing::get(&testing::router(pool), "/changelog?project=pot").await;
        assert!(body.contains("Shipped suggestions"), "{body}");
        assert!(body.contains(&format!(r#"href="/suggestions/{id}""#)));
        assert_eq!(
            body.matches("Shipped suggestions").count(),
            1,
            "only 0.4.0 lists it"
        );
    }

    #[sqlx::test]
    async fn an_empty_cache_shows_an_empty_state(pool: PgPool) {
        let (status, body) = testing::get(&testing::router(pool), "/changelog").await;
        assert_eq!(status, 200);
        assert!(body.contains("No release notes yet"));
    }
}
