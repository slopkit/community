//! `/sign-up/finish`: a new account from GitHub, GitLab or MetaMask still
//! needs a username before Clerk completes the sign-up.

use topcoat::{
    Result,
    context::Cx,
    metadata::Metadata,
    router::page,
    view::{View, view},
};

use crate::ui::auth::{auth_box, auth_query, submit_button, username_field};

#[page(with(Metadata::new().title("Choose your username · SlopKit Community")))]
pub async fn sign_up_finish(cx: &Cx) -> Result<impl View> {
    let (next, _) = auth_query(cx);
    Ok(view! {
        auth_box(flow: "sign-up-finish", next: next.as_str(), title: "Choose your username",
            subtitle: "Your username is your handle in the hub and in chat.",
            <form class="form" method="post" novalidate=(true)>
                username_field()
                submit_button(label: "Save username")
            </form>
        )
    })
}
