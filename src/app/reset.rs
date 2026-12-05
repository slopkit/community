//! `/reset`: a password reset by emailed code (design/reset.html). The code
//! and new password fields appear once the code is sent.

use topcoat::{
    Result,
    context::Cx,
    metadata::Metadata,
    router::page,
    view::{View, attributes, view},
};

use crate::components::vk_link::vk_link;

use crate::{
    components::vk_input::vk_input,
    ui::auth::{auth_box, auth_query, code_field, new_password_field, submit_button, with_next},
};

#[page(with(Metadata::new().title("Reset your password · SlopKit Community")))]
pub async fn reset(cx: &Cx) -> Result<impl View> {
    let (next, email) = auth_query(cx);
    Ok(view! {
        auth_box(flow: "reset", next: next.as_str(), title: "Reset your password",
            subtitle: "Enter your email and we will send you a code to choose a new password.",
            <form class="form form--code" method="post" novalidate=(true)>
                vk_input(
                    <label slot="label" for="email">"Email"</label>
                    <input id="email" name="email" type="email" autocomplete="email username" required=(true) value=(email.as_deref().unwrap_or(""))>
                )
                <div class="form__step" data-step="code" hidden=(true)>
                    code_field()
                    new_password_field(label: "New password")
                </div>
                submit_button(label: "Email me a code", code_label: Some("Set new password".to_owned()))
            </form>
            <p class="auth__foot">vk_link(attrs: attributes! { href=(with_next("/sign-in", &next, None)) }, "Back to sign in")</p>
        )
    })
}
