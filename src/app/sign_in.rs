//! `/sign-in`: email and password, an emailed code, or GitHub, GitLab and
//! MetaMask (design/sign-in.html).

pub mod code;

use topcoat::{
    Result,
    context::Cx,
    metadata::Metadata,
    router::{error::redirect, page},
    view::{View, attributes, view},
};

use crate::components::vk_link::vk_link;

use crate::{
    auth::signed_in,
    components::{
        vk_button::{VkButtonSize, VkButtonVariant, vk_button},
        vk_icon::vk_icon,
        vk_input::vk_input,
    },
    ui::auth::{auth_box, auth_query, provider_buttons, submit_button, with_next},
};

#[page(with(Metadata::new().title("Sign in · SlopKit Community")))]
pub async fn sign_in(cx: &Cx) -> Result<impl View> {
    let (next, email) = auth_query(cx);
    if signed_in(cx).is_some() {
        return Err(redirect(next).into());
    }
    Ok(view! {
        auth_box(flow: "sign-in", next: next.as_str(), title: "Sign in to SlopKit",
            subtitle: "One account for the hub and chat.slopkit.dev.",
            provider_buttons()
            <form class="form" method="post" novalidate=(true)>
                vk_input(
                    <label slot="label" for="email">"Email"</label>
                    <input id="email" name="email" type="email" autocomplete="email username" required=(true) value=(email.as_deref().unwrap_or(""))>
                )
                <div class="field">
                    vk_input(
                        <label slot="label" for="password">"Password"</label>
                        <input id="password" name="password" type="password" autocomplete="current-password" required=(true)>
                    )
                    vk_link(attrs: attributes! { class="field__link" href=(with_next("/reset", &next, None)) }, "Forgot your password?")
                </div>
                submit_button(label: "Sign in")
                vk_button(variant: VkButtonVariant::Ghost, size: VkButtonSize::Lg, block: true,
                    <button type="button" data-action="email-code">
                        vk_icon(attrs: attributes! { name="mail" size="16" })
                        "Email me a sign-in code"
                    </button>
                )
            </form>
            <p class="auth__foot">"New here? " vk_link(attrs: attributes! { href=(with_next("/sign-up", &next, None)) }, "Create an account")</p>
        )
    })
}

#[cfg(test)]
mod tests {
    use sqlx::PgPool;

    use crate::testing;

    #[sqlx::test]
    async fn the_screen_offers_every_way_in(pool: PgPool) {
        let (status, body) =
            testing::get(&testing::router(pool), "/sign-in?redirect_url=/account").await;
        assert_eq!(status, 200);
        assert!(body.contains(r#"data-auth="sign-in""#));
        assert!(body.contains(r#"data-next="/account""#));
        for provider in ["oauth_github", "oauth_gitlab", "web3_metamask_signature"] {
            assert!(body.contains(provider), "{provider} missing");
        }
        assert!(body.contains(r#"<label slot="label" for="email">Email</label>"#));
        assert!(body.contains("clerk.browser.js"));
        assert!(body.contains(r#"data-clerk-publishable-key="pk_test_"#));
    }

    #[sqlx::test]
    async fn another_site_is_never_the_next_page(pool: PgPool) {
        let (_, body) = testing::get(
            &testing::router(pool),
            "/sign-in?redirect_url=https://evil.example",
        )
        .await;
        assert!(body.contains(r#"data-next="/""#));
    }

    #[sqlx::test]
    async fn a_member_is_sent_on(pool: PgPool) {
        let router = testing::router(pool);
        let (status, location, _) = testing::send(
            &router,
            testing::signed_in_get("/sign-in?redirect_url=/account", "user_1"),
        )
        .await;
        assert_eq!(status, 307);
        assert_eq!(location.as_deref(), Some("/account"));
    }
}
