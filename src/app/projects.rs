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
    components::{
        vk_card::{VkCardVariant, vk_card},
        vk_page_header::vk_page_header,
    },
    db::db,
    project,
    ui::project::{accent_style, project_logo, stage_badge},
};

/// See the list of Projects and a Project's page.
pub const READ_PROJECTS: Operation = Operation::new("Read projects", PROJECT.read());

#[page(with(Metadata::new().title("Projects · SlopKit Community")))]
pub async fn projects(cx: &Cx) -> Result<impl View> {
    require(cx, READ_PROJECTS, &Facts::default()).await?;
    let all = project::list(db(cx)).await?;
    Ok(view! {
        vk_page_header(attrs: attributes! {
            title="Projects"
            description="The SlopKit tools. Each has its suggestions, its changelog and a chat room."
        })
        <div class="pgrid">
            for p in &all {
                <a class="pcard" href=(href!(slug::project_page, slug: p.slug.as_str())) style=(accent_style(p))>
                    vk_card(variant: VkCardVariant::Outlined, hoverable: true, fill: true,
                        <div class="pcard__top">
                            project_logo(project: p.clone(), size: 44)
                            <b>(p.name.as_str())</b>
                            stage_badge(stage: p.stage())
                        </div>
                        <span class="pcard__sub">(p.subtitle.as_str())</span>
                        <p>(p.description.as_str())</p>
                        if let Some(host) = p.site_host() {
                            <span class="pcard__host">(host)</span>
                        }
                    )
                </a>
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
            "pre-alpha",
            "--accent: #d946ef",
            r#"<img class="plogo" src="data:image/svg+xml;base64,"#,
        ] {
            assert!(body.contains(expected), "missing {expected}");
        }
        assert!(
            body.find("Stalker") < body.find(">Other<"),
            "Other is not last"
        );
    }
}
