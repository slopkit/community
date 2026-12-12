//! `/projects`: the SlopKit tools, each linking to its Project page
//! (design/projects.html).

pub mod slug;

use topcoat::{
    Result,
    context::Cx,
    metadata::Metadata,
    router::{href, page},
    view::{View, attributes, view},
};

use crate::{
    access::{Facts, Operation, permission::PROJECT, require},
    components::vk_page_header::vk_page_header,
    db::db,
    project::{self, Phase, Project},
    ui::project::{accent_style, project_logo},
};

/// See the list of Projects and a Project's page.
pub const READ_PROJECTS: Operation = Operation::new("Read projects", PROJECT.read());

/// One group of the list: a phase of the pipeline, or the Projects with none.
struct Group {
    key: &'static str,
    name: &'static str,
    summary: &'static str,
    projects: Vec<Project>,
}

/// The Projects in phase order, as slopkit.dev groups its products; those
/// with no phase ("Other" among them) come last, under "Everything else".
fn groups(all: Vec<Project>) -> Vec<Group> {
    let mut groups: Vec<Group> = Phase::ALL
        .into_iter()
        .map(|phase| Group {
            key: phase.as_str(),
            name: phase.name(),
            summary: phase.summary(),
            projects: Vec::new(),
        })
        .collect();
    let mut rest = Vec::new();
    for p in all {
        match p.phase() {
            Some(phase) => groups[Phase::ALL.iter().position(|x| *x == phase).unwrap_or(0)]
                .projects
                .push(p),
            None => rest.push(p),
        }
    }
    groups.push(Group {
        key: "else",
        name: "Everything else",
        summary: "SlopKit as a whole, and what is not a product yet",
        projects: rest,
    });
    groups.retain(|g| !g.projects.is_empty());
    groups
}

#[page(with(Metadata::new().title("Projects · Mob")))]
pub async fn projects(cx: &Cx) -> Result<impl View> {
    require(cx, READ_PROJECTS, &Facts::default()).await?;
    let groups = groups(project::list(db(cx)).await?);
    Ok(view! {
        vk_page_header(attrs: attributes! {
            title="Projects"
            description="The SlopKit tools, grouped as on slopkit.dev. Each has its suggestions, its changelog and a chat room."
        })
        <div class="phases">
            for (i, group) in groups.iter().enumerate() {
                <section class="phase" aria-labelledby=(format!("phase-{}", group.key))>
                    <header class="phase__head">
                        <span class="phase__index">(format!("{:02}", i + 1))</span>
                        <h2 id=(format!("phase-{}", group.key))>(group.name)</h2>
                        <p>(group.summary)</p>
                    </header>
                    <ul class="pgrid">
                        for p in &group.projects {
                            <li class="pcard" style=(accent_style(p))>
                                <a class="pcard__main" href=(href!(slug::project_page, slug: p.slug.as_str()))>
                                    <span class="pcard__logo">project_logo(project: p.clone(), size: 40)</span>
                                    <span class="pcard__text">
                                        <span class="pcard__name">
                                            <b>(p.name.as_str())</b>
                                            if let Some(stage) = p.stage() {
                                                <span class="pcard__stage">(stage.as_str())</span>
                                            }
                                        </span>
                                        if !p.subtitle.is_empty() {
                                            <span class="pcard__sub">(p.subtitle.as_str())</span>
                                        }
                                    </span>
                                </a>
                                if let (Some(url), Some(host)) = (p.site_url.as_deref(), p.site_host()) {
                                    <div class="pcard__meta">
                                        <a href=(url) rel="noopener">(host)</a>
                                    </div>
                                }
                            </li>
                        }
                    </ul>
                </section>
            }
        </div>
    })
}

#[cfg(test)]
mod tests {
    use sqlx::PgPool;

    use crate::testing;

    #[sqlx::test]
    async fn guests_see_every_project(pool: PgPool) {
        let (status, body) = testing::get(&testing::router(pool), "/projects").await;
        assert_eq!(status, 200);
        for expected in [
            "Clown",
            "Pot",
            "Stalker",
            "Other",
            r#"href="/projects/pot""#,
            "Mob",
            "Narc",
            "Reftag",
            "pre-alpha",
            "--accent: #d946ef",
            r#"<img class="plogo" src="data:image/svg+xml;base64,"#,
            r#"<h2 id="phase-build">Build</h2>"#,
            r#"<h2 id="phase-monitor">Monitor</h2>"#,
            r#"<h2 id="phase-else">Everything else</h2>"#,
        ] {
            assert!(body.contains(expected), "missing {expected}");
        }
        let list = &body[body.find(r#"<div class="phases">"#).expect("the phases")..];
        let at = |needle: &str| list.find(needle).unwrap_or_else(|| panic!("no {needle}"));
        // In phase order, as on slopkit.dev: Roast reviews, Hunt tests, Hurl ships.
        assert!(at(">Pot<") < at(">Roast<"));
        assert!(at(">Roast<") < at(">Hunt<"));
        assert!(at(">Hunt<") < at(">Hurl<"));
        assert!(at(">Hurl<") < at(">Stalker<"));
        assert!(at(">Stalker<") < at(">Other<"), "Other is not last");
    }
}
