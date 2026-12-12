//! `/projects/{slug}`: one Project, with its Suggestions and links
//! (design/project.html). Its Changelog joins the page in H9.

use topcoat::{
    Result,
    context::Cx,
    metadata::{Metadata, OpenGraph},
    router::{error::not_found, href, module_param, page},
    view::{View, attributes, view},
};

use crate::{
    access::{Facts, access, can, require},
    app::{
        changelog::{READ_CHANGELOG, changelog_page},
        chat::{COMMUNITY, READ_CHAT, feed, listed_rooms},
        projects::{READ_PROJECTS, projects},
        suggestions::{
            filter_from,
            new::{WRITE_SUGGESTION, new_suggestion},
            suggestion_list,
        },
    },
    changelog::for_project,
    components::{
        vk_button::{VkButtonVariant, vk_button},
        vk_icon::vk_icon,
        vk_link::vk_link,
    },
    db::db,
    member::current_member,
    project,
    ui::{
        changelog::changes_feed,
        chat::{FeedItem, RoomLink, chat_feed},
        project::{accent_style, project_links, project_logo, project_name, stage_badge},
    },
};

/// How many recent releases the Project page lists.
const RECENT_RELEASES: i64 = 3;

module_param!(pub slug);

/// The Project's name as the title, its subtitle and description, and a link
/// preview.
async fn project_meta(cx: &Cx) -> Result<Metadata> {
    let Some(p) = project::find_by_slug(db(cx), slug(cx)).await? else {
        return Ok(Metadata::new().title("Project · Mob"));
    };
    let url = format!("/projects/{}", p.slug);
    let description = format!(
        "Suggestions, releases and chat for {}. {}",
        p.name,
        about(&p)
    );
    Ok(Metadata::new()
        .title(format!("{} · Mob", p.name))
        .description(description.trim_end().to_owned())
        .canonical(url.clone())
        .open_graph(
            OpenGraph::new()
                .title(format!("{} on Mob", p.name))
                .url(url),
        ))
}

/// "Subtitle. Description", whichever of them is set.
fn about(p: &project::Project) -> String {
    match (p.subtitle.is_empty(), p.description.is_empty()) {
        (false, false) => format!("{}. {}", p.subtitle.trim_end_matches('.'), p.description),
        (false, true) => p.subtitle.clone(),
        _ => p.description.clone(),
    }
}

#[page(with(Metadata::from_fn(project_meta)))]
pub async fn project_page(cx: &Cx) -> Result<impl View> {
    require(cx, READ_PROJECTS, &Facts::default()).await?;
    let Some(p) = project::find_by_slug(db(cx), slug(cx)).await? else {
        return Err(not_found().into());
    };
    let about = about(&p);
    let (filter, show) = filter_from(cx, Some(&p.slug));
    let base = href!(project_page, slug: p.slug.as_str()).resolve(cx);
    let may_write =
        current_member(cx).await?.is_none() || access(cx).await?.may_attempt(WRITE_SUGGESTION);
    let write_url = format!("{}?project={}", href!(new_suggestion).resolve(cx), p.slug);
    let chat = project_chat(cx, &p).await?;
    let releases = if can(cx, READ_CHANGELOG, &Facts::default()).await? {
        for_project(db(cx), p.id, RECENT_RELEASES).await?
    } else {
        Vec::new()
    };
    let changelog_url = format!("{}?project={}", href!(changelog_page).resolve(cx), p.slug);
    let changelog_link = releases
        .first()
        .map(|r| (changelog_url.clone(), r.version_label().to_owned()));
    Ok(view! {
        <nav class="crumbs" aria-label="Breadcrumb">
            vk_link(attrs: attributes! { href=(href!(projects)) }, "Projects")
            <span aria-hidden="true">"/"</span>
            <span aria-current="page">project_name(slug: p.slug.clone(), name: p.name.clone())</span>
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
                    write_url: may_write.then(|| write_url.clone()),
                )
            </section>
            <aside class="side">
                <section class="pside" aria-labelledby="links-heading">
                    <h2 id="links-heading">"Links"</h2>
                    project_links(project: p.clone(), changelog: changelog_link)
                </section>
                if !releases.is_empty() {
                    <section class="pside" aria-labelledby="changelog-heading">
                        <h2 id="changelog-heading" class="pside__head">
                            "Latest releases"
                            vk_link(attrs: attributes! { href=(changelog_url.as_str()) }, "Full changelog")
                        </h2>
                        changes_feed(entries: releases.clone(), show_project: false)
                    </section>
                }
                if let Some((room, items)) = chat {
                    <section class="pside" aria-labelledby="chat-heading">
                        <h2 id="chat-heading" class="pside__head">
                            <span>"Chat in " (room.label.as_str())</span>
                            vk_link(attrs: attributes! { href=(room.url()) }, "Read the room")
                        </h2>
                        <div id="chat-feed" data-live="chat-feed" data-refresh="60">
                            chat_feed(items: items, empty: format!("No messages in {} yet.", room.label))
                        </div>
                    </section>
                }
            </aside>
        </div>
    })
}

/// The Project's room ("Other" talks in #community) and its latest messages,
/// when the room is listed and the visitor may read chat.
async fn project_chat(cx: &Cx, p: &project::Project) -> Result<Option<(RoomLink, Vec<FeedItem>)>> {
    if !can(cx, READ_CHAT, &Facts::default()).await? {
        return Ok(None);
    }
    let key = if p.is_other() {
        COMMUNITY
    } else {
        p.slug.as_str()
    };
    Ok(listed_rooms(cx)
        .await?
        .into_iter()
        .find(|r| r.key == key)
        .map(|room| {
            let items = feed(cx, std::slice::from_ref(&room), 5, false);
            (room, items)
        }))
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
            "One task, every repo. One manifest",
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
    async fn a_project_shows_its_latest_releases(pool: PgPool) {
        crate::changelog::Changelogs::new(std::sync::Arc::new(
            crate::changelog::tests::gitlab_with_fixtures(),
        ))
        .refresh_all(&pool)
        .await
        .unwrap();
        let router = testing::router(pool);
        let (_, body) = testing::get(&router, "/projects/pot").await;
        for expected in [
            "Latest releases",
            r#"href="/changelog?project=pot""#,
            r#"<span class="links__detail">0.5.0</span>"#,
            r#"<time datetime="2026-11-29">29 Nov</time>"#,
            "pot manages thread worktrees",
        ] {
            assert!(body.contains(expected), "missing {expected}");
        }
        let (_, body) = testing::get(&router, "/projects/other").await;
        assert!(!body.contains("Latest releases"), "Other has no Changelog");
        assert!(!body.contains("Changelog</span>"));
    }

    #[sqlx::test]
    async fn an_unknown_project_is_not_found(pool: PgPool) {
        let (status, _) = testing::get(&testing::router(pool), "/projects/nope").await;
        assert_eq!(status, 404);
    }
}
