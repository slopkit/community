//! `/sign-up`: username, email and password, or GitHub, GitLab and MetaMask
//! (design/sign-up.html). Usernames are required.

pub mod finish;
pub mod verify;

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
    components::vk_input::vk_input,
    ui::auth::{
        auth_box, auth_query, new_password_field, provider_buttons, submit_button, username_field,
        with_next,
    },
};

#[page(with(Metadata::new().title("Create your account · SlopKit Community")))]
pub async fn sign_up(cx: &Cx) -> Result<impl View> {
    let (next, email) = auth_query(cx);
    if signed_in(cx).is_some() {
        return Err(redirect(next).into());
    }
    Ok(view! {
        auth_box(flow: "sign-up", next: next.as_str(), title: "Create your SlopKit account",
            subtitle: "Your username is your handle in the hub and in chat.",
            provider_buttons()
            <form class="form" method="post" novalidate=(true)>
                username_field()
                vk_input(
                    <label slot="label" for="email">"Email"</label>
                    <input id="email" name="email" type="email" autocomplete="email" required=(true) value=(email.as_deref().unwrap_or(""))>
                )
                new_password_field(label: "Password")
                                submit_button(label: "Create account")
            </form>
            <p class="auth__foot">"Have an account? " vk_link(attrs: attributes! { href=(with_next("/sign-in", &next, None)) }, "Sign in")</p>
        )
    })
}
