//! `/projects/{slug}`: one Project, with its Suggestions and links
//! (design/project.html). Its Changelog joins the page in H9.

use topcoat::{
    Result,
    context::Cx,
    metadata::Metadata,
    router::{error::not_found, href, module_param, page},
    view::{View, attributes, view},
};

use crate::{
    access::{Facts, access, can, require},
    app::{
        chat::{COMMUNITY, READ_CHAT, feed, listed_rooms},
        projects::{READ_PROJECTS, projects},
        suggestions::{
            filter_from,
            new::{WRITE_SUGGESTION, new_suggestion},
            suggestion_list,
        },
    },
    components::{
        vk_button::{VkButtonVariant, vk_button},
        vk_icon::vk_icon,
        vk_link::vk_link,
    },
    db::db,
    member::current_member,
    project,
    ui::{
        chat::chat_feed,
        project::{accent_style, project_links, project_logo, stage_badge},
    },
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
    let (filter, show) = filter_from(cx, Some(&p.slug));
    let base = href!(project_page, slug: p.slug.as_str()).resolve(cx);
    let may_write =
        current_member(cx).await?.is_none() || access(cx).await?.may_attempt(WRITE_SUGGESTION);
    let write_url = format!("{}?project={}", href!(new_suggestion).resolve(cx), p.slug);
    // The Project's room ("Other" talks in #community), when it is listed.
    let chat = if can(cx, READ_CHAT, &Facts::default()).await? {
        let key = if p.is_other() {
            COMMUNITY
        } else {
            p.slug.as_str()
        };
        listed_rooms(cx)
            .await?
            .into_iter()
            .find(|r| r.key == key)
            .map(|room| {
                let items = feed(cx, std::slice::from_ref(&room), 5, false);
                (room, items)
            })
    } else {
        None
    };
    Ok(view! {
        <nav class="crumbs" aria-label="Breadcrumb">
            vk_link(attrs: attributes! { href=(href!(projects)) }, "Projects")
            <span aria-hidden="true">"/"</span>
            <span aria-current="page">(p.name.as_str())</span>
        </nav>
        <header class="phead" style=(accent_style(&p))>
            <div class="phead__main">
                <div class="phead__title">
                    project_logo(project: p.clone(), size: 56)
                    <h1>(p.name.as_str())</h1>
                    stage_badge(stage: p.stage())
                </div>
                <p>(about)</p>
            </div>
            if may_write {
                vk_button(variant: VkButtonVariant::Primary,
                    <a href=(write_url.as_str())>
                        vk_icon(attrs: attributes! { name="plus" size="16" })
                        if p.is_other() { "Suggest a feature" } else { (format!("Suggest a feature for {}", p.name)) }
                    </a>
                )
            }
        </header>
        <div class="split psplit">
            <section aria-label=(format!("Suggestions for {}", p.name))>
                suggestion_list(
                    base: base,
                    filter: filter,
                    show: show,
                    pick_project: false,
                    title: Some(format!("Suggestions for {}", p.name)),
                )
            </section>
            <aside class="side">
                <section class="pside" aria-labelledby="links-heading">
                    <h2 id="links-heading">"Links"</h2>
                    project_links(project: p.clone())
                </section>
                if let Some((room, items)) = chat {
                    <section class="pside" aria-labelledby="chat-heading">
                        <h2 id="chat-heading">"Chat in " (room.label.as_str()) <a class="link" href=(room.url())>"Read the room"</a></h2>
                        <div id="chat-feed" data-live="chat-feed" data-refresh="60">
                            chat_feed(items: items, empty: format!("No messages in {} yet.", room.label))
                        </div>
                    </section>
                }
            </aside>
        </div>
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
    async fn a_project_lists_its_suggestions(pool: PgPool) {
        use crate::app::suggestions::tests::{member, write};
        let mk = member(&pool, "mk").await;
        let pot = write(&pool, mk, "Run Pot stacks on macOS", &["pot"]).await;
        let rig = write(&pool, mk, "Resume a session", &["rig"]).await;
        let (_, body) = testing::get(&testing::router(pool), "/projects/pot").await;
        assert!(body.contains("Suggestions for Pot"));
        assert!(body.contains(&format!(r#"href="/suggestions/{pot}""#)));
        assert!(!body.contains(&format!(r#"href="/suggestions/{rig}""#)));
        assert!(
            body.contains(r#"href="/suggestions/new?project=pot""#),
            "{body}"
        );
        assert!(
            body.contains(r#"href="/projects/pot?sort=new""#),
            "sort stays on the page"
        );
    }

    #[sqlx::test]
    async fn an_unknown_project_is_not_found(pool: PgPool) {
        let (status, _) = testing::get(&testing::router(pool), "/projects/nope").await;
        assert_eq!(status, 404);
    }
}
