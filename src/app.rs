//! Routes. `module_router!` maps this module to `/`, so a `#[page]` in
//! `app::projects` serves `/projects`.

pub mod account;
pub mod admin;
pub mod health;
pub mod projects;
pub mod reset;
pub mod sign_in;
pub mod sign_up;
pub mod sso_callback;
pub mod webhooks;

use sqlx::PgPool;
use topcoat::{
    Result,
    asset::{AssetBundle, RouterBuilderAssetExt},
    context::Cx,
    metadata::Metadata,
    router::{Body, Next, Router, Slot, layer, layout, module_router, page, response::Response},
    view::{View, attributes, view},
};

use crate::{
    auth::backend::Backend,
    components::{vk_empty::vk_empty, vk_icon::vk_icon, vk_page_header::vk_page_header},
    config::Config,
    ui::frame::frame,
};

/// What every request can read from its context.
pub struct State {
    pub pool: PgPool,
    pub config: Config,
    /// Clerk's servers, or a stand-in in tests.
    pub backend: Backend,
}

/// The hub's router, with the shared state and the asset bundle.
pub fn router(state: State, assets: AssetBundle) -> Router {
    module_router!()
        .with(state.pool)
        .with(state.config)
        .with(state.backend)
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
    Ok(view! {
        vk_page_header(attrs: attributes! {
            title="Suggestions for SlopKit"
            description="Vote for what should be built next in Pot, Rig, Roast and the other SlopKit tools."
        })
        vk_empty(attrs: attributes! {
            title="No suggestions yet"
            description="Writing and voting open soon."
        },
            vk_icon(attrs: attributes! { slot="icon" name="lightbulb" size="24" })
        )
    })
}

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
    }
}
