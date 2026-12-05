//! `/projects/{slug}`: one Project, with its links (design/project.html).
//! Its Suggestions (H5) and Changelog (H9) join the page in their slices.

use topcoat::{
    Result,
    context::Cx,
    metadata::Metadata,
    router::{error::not_found, href, module_param, page},
    view::{View, attributes, view},
};

use crate::{
    access::{Facts, require},
    app::projects::{READ_PROJECTS, projects},
    components::vk_link::vk_link,
    db::db,
    project,
    ui::project::{accent_style, project_links, project_logo, stage_badge},
};

module_param!(pub slug);

#[page(with(Metadata::new().title("Project · SlopKit Community")))]
pub async fn project_page(cx: &Cx) -> Result<impl View> {
    require(cx, READ_PROJECTS, &Facts::default()).await?;
    let Some(p) = project::find_by_slug(db(cx), slug(cx)).await? else {
        return Err(not_found().into());
    };
    let about = match (p.subtitle.is_empty(), p.description.is_empty()) {
        (false, false) => format!("{}. {}", p.subtitle.trim_end_matches('.'), p.description),
        (false, true) => p.subtitle.clone(),
        _ => p.description.clone(),
    };
    Ok(view! {
        <nav class="crumbs" aria-label="Breadcrumb">
            vk_link(attrs: attributes! { href=(href!(projects)) }, "Projects")
            <span aria-hidden="true">"/"</span>
            <span aria-current="page">(p.name.as_str())</span>
        </nav>
        <header class="phead" style=(accent_style(&p))>
            <div class="phead__title">
                project_logo(project: p.clone(), size: 56)
                <h1>(p.name.as_str())</h1>
                stage_badge(stage: p.stage())
            </div>
            <p>(about)</p>
        </header>
        <section class="pside" aria-labelledby="links-heading">
            <h2 id="links-heading">"Links"</h2>
            project_links(project: p.clone())
        </section>
    })
}

#[cfg(test)]
mod tests {
    use sqlx::PgPool;

    use crate::testing;

    #[sqlx::test]
    async fn a_project_shows_its_links(pool: PgPool) {
        let (status, body) = testing::get(&testing::router(pool), "/projects/pot").await;
        assert_eq!(status, 200);
        for expected in [
            "<h1>Pot</h1>",
            "Stack orchestrator. One manifest",
            r#"href="https://pot.slopkit.dev/""#,
            "slopkit/pot",
            "--accent: #d946ef",
            "data:image/svg+xml;base64,",
        ] {
            assert!(body.contains(expected), "missing {expected}");
        }
        assert!(!body.contains("Chat room"), "no room exists yet");
    }

    #[sqlx::test]
    async fn an_unknown_project_is_not_found(pool: PgPool) {
        let (status, _) = testing::get(&testing::router(pool), "/projects/nope").await;
        assert_eq!(status, 404);
    }
}
