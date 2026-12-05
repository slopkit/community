//! `/sso-callback`: GitHub and GitLab send the browser back here; clerk-js
//! finishes the sign-in or sign-up and moves on.

use topcoat::{
    Result,
    context::Cx,
    metadata::Metadata,
    router::page,
    view::{View, attributes, view},
};

use crate::components::vk_link::vk_link;

use crate::ui::auth::{auth_box, auth_query, with_next};

#[page(with(Metadata::new().title("Signing in · SlopKit Community")))]
pub async fn sso_callback(cx: &Cx) -> Result<impl View> {
    let (next, _) = auth_query(cx);
    Ok(view! {
        auth_box(flow: "sso-callback", next: next.as_str(), title: "Signing you in",
            subtitle: "One moment while Clerk confirms your account.",
            <p class="auth__foot">vk_link(attrs: attributes! { href=(with_next("/sign-in", &next, None)) }, "Back to sign in")</p>
        )
    })
}
