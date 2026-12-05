//! `/sign-up/verify`: the code Clerk emailed to confirm a new account's
//! address (design/verify.html).

use topcoat::{
    Result,
    context::Cx,
    metadata::Metadata,
    router::page,
    view::{View, view},
};

use crate::{
    app::sign_in::code::sent_to,
    ui::auth::{auth_box, auth_query, code_field, submit_button},
};

#[page(with(Metadata::new().title("Check your email · SlopKit Community")))]
pub async fn sign_up_verify(cx: &Cx) -> Result<impl View> {
    let (next, email) = auth_query(cx);
    Ok(view! {
        auth_box(flow: "sign-up-verify", next: next.as_str(), title: "Check your email",
            subtitle: sent_to(email.as_deref()),
            <form class="form form--code" method="post" novalidate=(true)>
                code_field()
                submit_button(label: "Verify email")
            </form>
            <p class="auth__foot">
                "No email? " <button type="button" class="link" data-action="resend">"Send a new code"</button>
            </p>
        )
    })
}
