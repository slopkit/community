//! `/account`: Clerk's `<UserProfile/>` for the username, email addresses,
//! password and connected accounts, themed with the hub's tokens (ADR 0002).
//! The Member's API keys are on `/account/api-keys` (`account::api_keys`).

pub mod api_keys;

use topcoat::{
    Result,
    context::{Cx, context},
    metadata::Metadata,
    router::{error::redirect, page},
    view::{View, attributes, view},
};

use crate::{
    components::{
        vk_button::{VkButtonVariant, vk_button},
        vk_link::vk_link,
        vk_page_header::vk_page_header,
    },
    config::Config,
    member::current_member,
    ui::auth::with_next,
};

/// The `@clerk/ui` build that renders `<UserProfile/>`, served by the
/// instance's Frontend API next to clerk-js.
pub const CLERK_UI_VERSION: &str = "1.47.2";

#[page(with(Metadata::new().title("Your account · Mob")))]
pub async fn account(cx: &Cx) -> Result<impl View> {
    let Some(member) = current_member(cx).await? else {
        return Err(redirect(with_next("/sign-in", "/account", None)).into());
    };
    let ui_url = format!(
        "{}/npm/@clerk/ui@{CLERK_UI_VERSION}/dist/ui.browser.js",
        context::<Config>(cx).clerk.frontend_api_url()
    );
    Ok(view! {
        <div class="account" data-auth="account" data-next="/" data-clerk-ui=(ui_url.as_str())>
            vk_page_header(attrs: attributes! {
                title="Your account"
                description="Your username, email addresses, password and connected accounts. Changes apply in chat too."
            },
                vk_button(variant: VkButtonVariant::Secondary, attrs: attributes! { slot="actions" },
                    <button type="button" data-action="sign-out">"Sign out"</button>
                )
            )
            <p class="account__who">"Signed in as " <strong>(member.display_name())</strong>
                " · " vk_link(attrs: attributes! { href="/account/api-keys" }, "API keys")</p>
            <div id="user-profile" class="account__profile" aria-live="polite">
                <p class="account__loading">"Loading your account settings…"</p>
            </div>
        </div>
    })
}

#[cfg(test)]
mod tests {
    use sqlx::PgPool;
    use topcoat::router::{Body, request::Request};

    use crate::{
        auth::backend::ClerkUser,
        testing::{self, FakeClerk},
    };

    #[sqlx::test]
    async fn a_guest_is_sent_to_sign_in_and_back(pool: PgPool) {
        let request = Request::get("/account").body(Body::default()).unwrap();
        let (status, location, _) = testing::send(&testing::router(pool), request).await;
        assert_eq!(status, 307);
        assert_eq!(
            location.as_deref(),
            Some("/sign-in?redirect_url=%2Faccount")
        );
    }

    #[sqlx::test]
    async fn a_member_gets_the_profile_mount(pool: PgPool) {
        let mut clerk = FakeClerk::default();
        clerk.users.insert(
            "user_1".into(),
            ClerkUser {
                id: "user_1".into(),
                username: Some("mk".into()),
                email: None,
                image_url: None,
                updated_at: 1,
            },
        );
        let router = testing::router_with(pool, clerk);
        let (status, _, body) =
            testing::send(&router, testing::signed_in_get("/account", "user_1")).await;
        assert_eq!(status, 200);
        assert!(body.contains(r#"id="user-profile""#));
        assert!(body.contains("/npm/@clerk/ui@1.47.2/dist/ui.browser.js"));
        assert!(body.contains("Sign out"));
    }
}
