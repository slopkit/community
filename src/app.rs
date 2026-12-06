//! Routes. `module_router!` maps this module to `/`, so a `#[page]` in
//! `app::projects` serves `/projects`.

pub mod account;
pub mod admin;
pub mod changelog;
pub mod chat;
pub mod comments;
pub mod health;
pub mod mine;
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
    asset::{AssetBundle, RouterBuilderAssetExt},
    context::Cx,
    metadata::Metadata,
    router::{
        Body, Next, Router, Slot, href, layer, layout, module_router, page, query_params,
        response::Response,
    },
    view::{View, attributes, view},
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
    ui::{changelog::changes_feed, chat::chat_feed, frame::frame},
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
    module_router!()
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
                .title("SlopKit Community")
                .description(
                    "Suggest features for SlopKit tools, vote for them and follow what ships.",
                )
                .theme_color("#0a0d14"),
        )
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
    Ok(view! { frame((slot)) })
}

#[page(with(Metadata::new().title("SlopKit Community")))]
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
    let changes = if can(cx, changelog::READ_CHANGELOG, &Facts::default()).await? {
        crate::changelog::latest(db(cx), LATEST_CHANGES).await?
    } else {
        Vec::new()
    };
    Ok(view! {
        <div class=(if chat_feed.is_some() || !changes.is_empty() { "split" } else { "" })>
        <div>
        vk_page_header(attrs: attributes! {
            title="Suggestions for SlopKit"
            description="Vote for what should be built next in Pot, Rig, Roast and the other SlopKit tools."
        },
            if may_write {
                vk_button(variant: VkButtonVariant::Primary, attrs: attributes! { slot="actions" },
                    <a href=(href!(suggestions::new::new_suggestion))>
                        vk_icon(attrs: attributes! { name="plus" size="16" })
                        "Suggest a feature"
                    </a>
                )
            }
        )
        if deleted {
            vk_alert(variant: VkAlertVariant::Success, attrs: attributes! { class="notice" role="status" }, "Suggestion deleted.")
        }
        suggestion_list(base: "/".to_owned(), filter: filter, show: show, pick_project: true, title: None)
        </div>
        if chat_feed.is_some() || !changes.is_empty() {
            <aside class="side" aria-label="Changelog and chat">
                if !changes.is_empty() {
                    <section class="pside" aria-labelledby="changes-heading">
                        <h2 id="changes-heading" class="pside__head">
                            "Latest changes"
                            vk_link(attrs: attributes! { href=(href!(changelog::changelog_page)) }, "Changelog")
                        </h2>
                        changes_feed(entries: changes.clone(), show_project: true)
                    </section>
                }
                if let Some(items) = chat_feed {
                    <section class="sidefeed" aria-labelledby="chat-feed-heading">
                        <h2 id="chat-feed-heading">"Chat" <a class="link" href=(href!(chat::chat))>"Read the rooms"</a></h2>
                        <div id="chat-feed" data-live="chat-feed" data-refresh="60">
                            chat_feed(items: items, empty: "No messages yet.".to_owned())
                        </div>
                    </section>
                }
            </aside>
        }
        </div>
    })
}

/// How many releases the front page's "Latest changes" lists.
const LATEST_CHANGES: i64 = 5;

#[cfg(test)]
mod tests {
    use sqlx::PgPool;

    use crate::testing;

    #[sqlx::test]
    async fn front_page_renders_in_the_frame(pool: PgPool) {
        let (status, body) = testing::get(&testing::router(pool), "/").await;
        assert_eq!(status, 200);
        assert!(body.contains("<vk-navbar"), "header missing");
        assert!(
            body.contains(r#"aria-current="page">Suggestions</a>"#),
            "current page not marked"
        );
        assert!(body.contains("Suggestions for SlopKit"));
        assert!(!body.contains("Latest changes"), "nothing cached yet");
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
            "<b>Pot</b>",
            r#"<span class="mono">0.5.0</span>"#,
            "29 Nov",
        ] {
            assert!(body.contains(expected), "missing {expected}");
        }
    }
}
