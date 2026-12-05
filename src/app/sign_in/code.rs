//! `/sign-in/code`: the six-digit code Clerk emailed for signing in
//! (design/verify.html). Also the second step on a new device.

use topcoat::{
    Result,
    context::Cx,
    metadata::Metadata,
    router::page,
    view::{View, attributes, view},
};

use crate::components::vk_link::vk_link;

use crate::ui::auth::{auth_box, auth_query, code_field, submit_button, with_next};

#[page(with(Metadata::new().title("Check your email · SlopKit Community")))]
pub async fn sign_in_code(cx: &Cx) -> Result<impl View> {
    let (next, email) = auth_query(cx);
    Ok(view! {
        auth_box(flow: "sign-in-code", next: next.as_str(), title: "Check your email",
            subtitle: sent_to(email.as_deref()),
            <form class="form form--code" method="post" novalidate=(true)>
                code_field()
                submit_button(label: "Sign in")
            </form>
            <p class="auth__foot">
                "No email? " <button type="button" class="link" data-action="resend">"Send a new code"</button>
                " or " vk_link(attrs: attributes! { href=(with_next("/sign-in", &next, email.as_deref())) }, "use your password")
            </p>
        )
    })
}

/// "We sent a six-digit code to …", naming the address when it is known.
pub fn sent_to(email: Option<&str>) -> String {
    match email {
        Some(email) => format!("We sent a six-digit code to {email}. It works for 10 minutes."),
        None => "We sent you a six-digit code. It works for 10 minutes.".to_owned(),
    }
}
