//! Routes. `module_router!` maps this module to `/`, so a `#[page]` in
//! `app::projects` serves `/projects`.

pub mod account;
pub mod admin;
pub mod api;
pub mod changelog;
pub mod chat;
pub mod comments;
pub mod health;
pub mod mine;
pub mod missing;
pub mod projects;
pub mod reset;
pub mod roadmap;
pub mod sign_in;
pub mod sign_up;
pub mod sso_callback;
pub mod suggestions;
pub mod uploads;
pub mod webhooks;

use std::sync::Arc;

use sqlx::PgPool;
use topcoat::{
    Result,
    asset::{AssetBundle, RouterBuilderAssetExt, asset},
    context::{BaseUrl, Cx},
    metadata::{Image, Metadata, OpenGraph, Twitter, TwitterCard},
    router::{
        Body, Next, Router, Slot,
        content::sitemap::{Sitemap, SitemapUrl},
        href, layer, layout, module_router, page, query_params,
        response::Response,
        route,
    },
    view::{View, attributes, error_boundary, view},
};

use crate::{
    access::{Facts, access, can, require},
    analytics::Analytics,
    app::suggestions::{
        ListQuery, READ_SUGGESTIONS, filter_from, new::WRITE_SUGGESTION, suggestion_list,
    },
    auth::backend::Backend,
    changelog::Changelogs,
    chat::Timelines,
    components::{
        vk_alert::{VkAlertVariant, vk_alert},
        vk_button::{VkButtonVariant, vk_button},
        vk_icon::vk_icon,
        vk_link::vk_link,
        vk_page_header::vk_page_header,
    },
    config::Config,
    db::db,
    matrix::Rooms,
    member::current_member,
    ui::{
        changelog::changes_feed,
        chat::chat_feed,
        error::{Problem, error_page},
        frame::frame,
    },
    upload::Uploads,
};

/// What every request can read from its context.
pub struct State {
    pub pool: PgPool,
    pub config: Config,
    /// Clerk's servers, or a stand-in in tests.
    pub backend: Backend,
    /// The chat rooms, when Matrix is configured.
    pub rooms: Rooms,
    /// The rooms' cached timelines, which the chat pages read.
    pub timelines: Arc<Timelines>,
    /// Where Uploads are stored, when a bucket is configured.
    pub uploads: Uploads,
    /// Fetches Changelogs, for an Admin's refresh.
    pub changelogs: Changelogs,
    /// Where product events go (`crate::analytics`).
    pub analytics: Analytics,
}

/// The hub's router, with the shared state and the asset bundle.
pub fn router(state: State, assets: AssetBundle) -> Router {
    // Open Graph URLs and the sitemap are absolute, on the public origin.
    let base =
        BaseUrl::new(state.config.public_url.as_str()).expect("PUBLIC_URL is an http(s) URL");
    module_router!()
        .with(base)
        .with(state.pool)
        .with(state.config)
        .with(state.backend)
        .with(state.rooms)
        .with(state.timelines)
        .with(state.uploads)
        .with(state.changelogs)
        .with(state.analytics)
        .with(
            Metadata::new()
                .title("Mob: feature requests, voted on")
                .description(
                    "Suggest a feature for any SlopKit tool, vote on the ones you want, and follow them to the Changelog.",
                )
                .theme_color("#0a0d14")
                .open_graph(
                    OpenGraph::new().site_name("Mob, by SlopKit").image(
                        Image::new(asset!("assets/meta/og.png"))
                            .size(1200, 630)
                            .alt("slopkit / mob: suggest features, vote for what ships next. community.slopkit.dev"),
                    ),
                )
                .twitter(Twitter::new().card(TwitterCard::SummaryLargeImage)),
        )
        .route(crate::channel::cram_pointer)
        .route(crate::channel::install_sh)
        .assets(assets)
        .build()
}

/// Verifies the Clerk session of every request (see [`crate::auth`]).
#[layer]
async fn authentication(cx: &Cx, body: Body, next: Next<'_>) -> Result<Response> {
    crate::auth::authentication(cx, body, next).await
}

#[layout]
async fn root_layout(cx: &Cx, slot: Slot<'_>) -> Result<impl View> {
    Ok(view! {
        frame(
            error_boundary(
                fallback: |error| {
                    let Some(problem) = Problem::of(&error) else {
                        return Err(error);
                    };
                    if problem == Problem::Failed {
                        tracing::error!(%error, "page failed");
                    }
                    Ok(view! { error_page(problem: problem) })
                },
                (slot)
            )
        )
    })
}

#[page(with(Metadata::new().title("Mob: feature requests, voted on")))]
pub async fn home(cx: &Cx) -> Result<impl View> {
    require(cx, READ_SUGGESTIONS, &Facts::default()).await?;
    let (filter, show) = filter_from(cx, None);
    let deleted = query_params::<ListQuery>(cx)
        .ok()
        .and_then(|q| q.notice.as_deref())
        == Some("deleted");
    let may_write =
        current_member(cx).await?.is_none() || access(cx).await?.may_attempt(WRITE_SUGGESTION);
    let chat_feed = if can(cx, chat::READ_CHAT, &Facts::default()).await?
        && crate::chat::timelines(cx).readiness() != crate::chat::Readiness::Off
    {
        let rooms = chat::listed_rooms(cx).await?;
        Some(chat::feed(cx, &rooms, 5, true))
    } else {
        None
    };
    // `None` hides a feed the reader may not see; an empty one says so.
    let changes = if can(cx, changelog::READ_CHANGELOG, &Facts::default()).await? {
        Some(crate::changelog::latest(db(cx), LATEST_CHANGES).await?)
    } else {
        None
    };
    let write_url = may_write.then(|| href!(suggestions::new::new_suggestion).resolve(cx).clone());
    let side = chat_feed.is_some() || changes.is_some();
    Ok(view! {
        <div class=(if side { "split" } else { "" })>
        <div>
        vk_page_header(attrs: attributes! {
            title="Suggestions for SlopKit"
            description="Suggest a feature for any SlopKit tool, vote on the ones you want, and follow each one to the Changelog. The mob votes; someone still has to build it."
        },
            if let Some(url) = &write_url {
                vk_button(variant: VkButtonVariant::Primary, attrs: attributes! { slot="actions" },
                    <a href=(url.as_str())>
                        vk_icon(attrs: attributes! { name="plus" size="16" })
                        "Suggest a feature"
                    </a>
                )
            }
        )
        if deleted {
            vk_alert(variant: VkAlertVariant::Success, attrs: attributes! { class="notice" role="status" }, "Suggestion deleted.")
        }
        suggestion_list(base: "/".to_owned(), filter: filter, show: show, pick_project: true, title: None, write_url: write_url.clone())
        </div>
        if side {
            <aside class="side side--offset" aria-label="Changelog and chat">
                if let Some(changes) = changes {
                    <section class="pside" aria-labelledby="changes-heading">
                        <h2 id="changes-heading" class="pside__head">
                            <span>"Latest changes"</span>
                            vk_link(attrs: attributes! { href=(href!(changelog::changelog_page)) }, "Changelog")
                        </h2>
                        if changes.is_empty() {
                            <p class="muted feed-empty">"Releases show up here once a Project publishes its changelog."</p>
                        } else {
                            changes_feed(entries: changes, show_project: true)
                        }
                    </section>
                }
                if let Some(items) = chat_feed {
                    <section class="pside" aria-labelledby="chat-feed-heading">
                        <h2 id="chat-feed-heading" class="pside__head">
                            <span>"Chat"</span>
                            vk_link(attrs: attributes! { href=(href!(chat::chat)) }, "Read the rooms")
                        </h2>
                        <div id="chat-feed" data-live="chat-feed" data-refresh="60">
                            chat_feed(items: items, empty: "Nobody has written in the rooms yet. Say hello in #community.".to_owned())
                        </div>
                    </section>
                }
            </aside>
        }
        </div>
    })
}

/// `robots.txt`: public pages are open to crawlers; sign-in, account,
/// admin, write forms and files are not.
#[route(GET "./robots.txt")]
async fn robots_txt(cx: &Cx) -> Result<String> {
    let base = topcoat::context::base_url(cx);
    Ok(format!(
        "User-agent: *\n\
         Disallow: /admin\n\
         Disallow: /account\n\
         Disallow: /mine\n\
         Disallow: /sign-in\n\
         Disallow: /sign-up\n\
         Disallow: /reset\n\
         Disallow: /sso-callback\n\
         Disallow: /suggestions/new\n\
         Disallow: /suggestions/*/edit\n\
         Disallow: /suggestions/*/revisions\n\
         Disallow: /comments/\n\
         Disallow: /uploads/\n\
         Disallow: /chat/media/\n\
         Disallow: /webhooks/\n\
         \n\
         Sitemap: {}/sitemap.xml\n",
        base.as_str()
    ))
}

/// `sitemap.xml`: the sections, every Project and every shown Suggestion a
/// Guest may read.
#[route(GET "./sitemap.xml")]
async fn sitemap_xml(cx: &Cx) -> Result<Sitemap> {
    let pool = db(cx);
    let mut map = Sitemap::new().urls(["/", "/roadmap", "/changelog", "/chat"]);
    if can(cx, projects::READ_PROJECTS, &Facts::default()).await? {
        map = map.url("/projects").urls(
            crate::project::list(pool)
                .await?
                .into_iter()
                .map(|p| format!("/projects/{}", p.slug)),
        );
    }
    if can(cx, READ_SUGGESTIONS, &Facts::default()).await? {
        let rows: Vec<(i64, chrono::DateTime<chrono::Utc>)> = sqlx::query_as(
            "SELECT id, updated_at FROM suggestions WHERE deleted_at IS NULL ORDER BY id",
        )
        .fetch_all(pool)
        .await?;
        map = map.urls(rows.into_iter().map(|(id, updated)| {
            SitemapUrl::new(crate::ui::suggestion::suggestion_url(id))
                .last_modified(std::time::SystemTime::from(updated))
        }));
    }
    Ok(map)
}

/// `favicon.ico` for clients that ask for it by name; pages link the SVG.
#[route(GET "./favicon.ico")]
async fn favicon_ico(cx: &Cx) -> Result<impl topcoat::router::response::IntoResponse> {
    let _ = cx;
    Ok((
        [
            ("content-type", "image/x-icon"),
            ("cache-control", "public, max-age=604800"),
        ],
        include_bytes!("../assets/meta/favicon.ico").as_slice(),
    ))
}

/// How many releases the front page's "Latest changes" lists.
const LATEST_CHANGES: i64 = 5;

#[cfg(test)]
mod tests {
    use sqlx::PgPool;

    use crate::testing;

    #[sqlx::test]
    async fn the_header_is_defined_before_the_first_paint(pool: PgPool) {
        let (_, body) = testing::get(&testing::router(pool), "/").await;
        for module in ["vk-avatar", "vk-button"] {
            assert!(
                body.split("<script")
                    .any(|tag| tag.contains(&format!("/{module}-"))
                        && tag.contains(r#"blocking="render""#)),
                "{module} must render-block: {body}"
            );
        }
    }

    #[sqlx::test]
    async fn front_page_renders_in_the_frame(pool: PgPool) {
        let (status, body) = testing::get(&testing::router(pool), "/").await;
        assert_eq!(status, 200);
        assert!(
            body.contains(r#"<header class="sk-header">"#),
            "header missing"
        );
        assert!(
            body.contains(r#"<footer class="sk-footer">"#),
            "footer missing"
        );
        assert!(
            body.contains(r#"aria-current="page">Suggestions</a>"#),
            "current page not marked"
        );
        assert!(body.contains("Suggestions for SlopKit"));
        assert!(
            body.contains("Releases show up here once a Project publishes its changelog."),
            "nothing cached yet"
        );
        assert!(body.contains("<title>Mob: feature requests, voted on</title>"));
        assert!(body.contains(r#"<span class="sk-switcher__hub-name">Mob</span>"#));
        assert!(body.contains(r#"href="https://github.com/slopkit/mob""#));
        assert!(
            body.contains("Reftag"),
            "the newest products are in the menu"
        );
    }

    #[sqlx::test]
    async fn the_front_page_lists_the_latest_changes(pool: PgPool) {
        crate::changelog::Changelogs::new(std::sync::Arc::new(
            crate::changelog::tests::gitlab_with_fixtures(),
        ))
        .refresh_all(&pool)
        .await
        .unwrap();
        let (_, body) = testing::get(&testing::router(pool), "/").await;
        for expected in [
            "Latest changes",
            r#"href="/changelog""#,
            r#"<span class="pname__text">Pot</span>"#,
            r#"<span class="mono">0.5.0</span>"#,
            "29 Nov",
        ] {
            assert!(body.contains(expected), "missing {expected}");
        }
    }

    #[sqlx::test]
    async fn a_fresh_install_says_what_to_do(pool: PgPool) {
        let (_, body) = testing::get(&testing::router(pool), "/").await;
        assert!(body.contains("No suggestions yet"));
        assert!(
            body.contains(r#"<a href="/suggestions/new">"#),
            "a Guest is offered to write, which leads to Sign in"
        );
    }

    #[sqlx::test]
    async fn unknown_addresses_get_the_404_page(pool: PgPool) {
        let router = testing::router(pool);
        for path in ["/nope", "/suggestions/99999", "/projects/nope", "/a/b/c"] {
            let (status, body) = testing::get(&router, path).await;
            assert_eq!(status, 404, "{path}");
            assert!(body.contains("Nothing at this address"), "{path}");
            assert!(
                body.contains(r#"<header class="sk-header">"#),
                "{path}: inside the frame"
            );
        }
        let (status, _) = testing::get(&router, "/health").await;
        assert_eq!(status, 200, "real routes win over the catch-all");
    }

    #[sqlx::test]
    async fn a_denied_member_gets_the_403_page(pool: PgPool) {
        let router = testing::router_with(
            pool,
            testing::clerk_with(&[("user_m", "member", "member@example.com")]),
        );
        let (status, _, body) =
            testing::send(&router, testing::signed_in_get("/admin/roles", "user_m")).await;
        assert_eq!(status, 403);
        assert!(body.contains("You can’t open this page"), "{body}");
    }

    #[sqlx::test]
    async fn crawlers_get_robots_a_sitemap_and_previews(pool: PgPool) {
        let mk = crate::app::suggestions::tests::member(&pool, "mk").await;
        let id =
            crate::app::suggestions::tests::write(&pool, mk, "Run Pot on macOS", &["pot"]).await;
        let router = testing::router(pool);

        let (status, robots) = testing::get(&router, "/robots.txt").await;
        assert_eq!(status, 200);
        assert!(robots.contains("Disallow: /admin"));
        assert!(robots.contains("/sitemap.xml"));

        let (status, sitemap) = testing::get(&router, "/sitemap.xml").await;
        assert_eq!(status, 200);
        for path in [
            "/roadmap</loc>",
            "/projects/pot</loc>",
            &format!("/suggestions/{id}</loc>"),
        ] {
            assert!(sitemap.contains(path), "missing {path}: {sitemap}");
        }

        let (_, page) = testing::get(&router, &format!("/suggestions/{id}")).await;
        assert!(page.contains(&format!("#{id} Run Pot on macOS · Mob")));
        assert!(page.contains(r#"<meta property="og:title" content="Run Pot on macOS">"#));
        assert!(page.contains(r#"<meta name="twitter:card" content="summary_large_image">"#));
        assert!(page.contains(r#"rel="icon""#));

        let (_, pot) = testing::get(&router, "/projects/pot").await;
        assert!(pot.contains("<title>Pot · Mob</title>"), "{pot}");

        let (status, _) = testing::get(&router, "/favicon.ico").await;
        assert_eq!(status, 200);
    }
}
