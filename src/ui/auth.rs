//! Parts the sign-in, sign-up, code, reset and account screens share. The
//! forms are driven by clerk-js in `assets/auth.js` (ADR 0002): each screen
//! names its flow in `data-auth`, and the script finds fields by `name`.

use topcoat::{
    Result,
    asset::asset,
    context::{Cx, context},
    router::query_params,
    view::{Child, View, attributes, component, view},
};

use crate::components::{
    vk_alert::{VkAlertVariant, vk_alert},
    vk_button::{VkButtonSize, VkButtonVariant, vk_button},
    vk_input::vk_input,
    vk_otp::vk_otp,
};

/// The query every auth screen reads: where to go afterwards, and the email
/// address a code was sent to.
#[query_params]
pub struct AuthQuery {
    pub redirect_url: Option<String>,
    pub email: Option<String>,
}

/// The query of the request, or an empty one when it does not parse.
///
/// Besides same-site paths, an auth screen may return to the Clerk instance's
/// own `/oauth/authorize`: Clerk sends people here (its `paths.sign_in`) when
/// another app, such as the Matrix web chat, signs in through Clerk as an
/// OAuth provider, and the authorization continues once they are signed in.
pub fn auth_query(cx: &Cx) -> (String, Option<String>) {
    let frontend_api = context::<crate::config::Config>(cx)
        .clerk
        .frontend_api_url();
    match query_params::<AuthQuery>(cx) {
        Ok(query) => (
            auth_next(query.redirect_url.as_deref(), &frontend_api),
            query.email.clone(),
        ),
        Err(_) => ("/".to_owned(), None),
    }
}

/// [`safe_next`], plus `<frontend_api>/oauth/authorize?…` exactly, or its
/// `/oauth/authorize/continue?…`, which is where Clerk actually sends people.
pub fn auth_next(next: Option<&str>, frontend_api: &str) -> String {
    if let Some(raw) = next
        && let (Ok(url), Ok(api)) = (url::Url::parse(raw), url::Url::parse(frontend_api))
        && url.scheme() == "https"
        && url.origin() == api.origin()
        && matches!(url.path(), "/oauth/authorize" | "/oauth/authorize/continue")
        && url.username().is_empty()
        && url.password().is_none()
        && !raw.contains(['\r', '\n'])
    {
        return url.to_string();
    }
    safe_next(next)
}

/// A same-site path to continue to after signing in; anything else (another
/// site, `//host`, a scheme) becomes `/`.
pub fn safe_next(next: Option<&str>) -> String {
    match next {
        Some(path)
            if path.starts_with('/')
                && !path.starts_with("//")
                && !path.starts_with("/\\")
                && !path.contains(['\r', '\n']) =>
        {
            path.to_owned()
        }
        _ => "/".to_owned(),
    }
}

/// `path` with `redirect_url` (and `email`) carried along.
pub fn with_next(path: &str, next: &str, email: Option<&str>) -> String {
    let mut url = url::Url::parse("http://hub")
        .expect("static URL")
        .join(path)
        .expect("path");
    {
        let mut query = url.query_pairs_mut();
        if next != "/" {
            query.append_pair("redirect_url", next);
        }
        if let Some(email) = email {
            query.append_pair("email", email);
        }
    }
    let query = url.query().filter(|q| !q.is_empty());
    match query {
        Some(query) => format!("{}?{query}", url.path()),
        None => url.path().to_owned(),
    }
}

/// The centred column of an auth screen: heading, subtitle, then the form.
/// `flow` names the screen for `assets/auth.js`; `next` is where it goes on
/// success.
#[component]
pub async fn auth_box(
    cx: &Cx,
    #[into] flow: String,
    #[into] next: String,
    #[into] title: String,
    #[into] subtitle: String,
    #[default] child: Child<'_>,
) -> Result<impl View> {
    Ok(view! {
        <div class="auth" data-auth=(flow.as_str()) data-next=(next.as_str())>
            <div class="auth__box">
                <h1>(title.as_str())</h1>
                <p class="auth__sub" data-auth-subtitle=(true)>(subtitle.as_str())</p>
                <noscript>
                    vk_alert(variant: VkAlertVariant::Warning,
                        "Signing in runs in your browser through Clerk. Turn on JavaScript for this site to continue."
                    )
                </noscript>
                vk_alert(variant: VkAlertVariant::Danger, attrs: attributes! { class="auth__error" role="alert" hidden=(true) data-auth-error=(true) })
                (child)
                // Clerk's bot checks (Turnstile) draw here when they need the person.
                <div id="clerk-captcha" class="auth__captcha" hidden=(true)></div>
            </div>
        </div>
    })
}

/// "Continue with GitHub, GitLab or MetaMask", with each provider's own mark.
#[component]
pub async fn provider_buttons(cx: &Cx) -> Result<impl View> {
    let providers = [
        ("oauth_github", "GitHub", asset!("assets/marks/github.svg")),
        ("oauth_gitlab", "GitLab", asset!("assets/marks/gitlab.svg")),
        (
            "web3_metamask_signature",
            "MetaMask",
            asset!("assets/marks/metamask.svg"),
        ),
    ];
    Ok(view! {
        <div class="oauth">
            for (strategy, name, mark) in providers {
                vk_button(variant: VkButtonVariant::Secondary, size: VkButtonSize::Lg, block: true,
                    <button type="button" data-provider=(strategy)>
                        <img src=(mark) alt="" width="18" height="18">
                        "Continue with " (name)
                    </button>
                )
            }
        </div>
        <div class="or">"or with your email"</div>
    })
}

/// The screen's main action: a full-width primary submit button.
/// `code_label` is the label it switches to on the reset screen's second step.
#[component]
pub async fn submit_button(
    cx: &Cx,
    #[into] label: String,
    #[default]
    #[into]
    code_label: Option<String>,
) -> Result<impl View> {
    Ok(view! {
        vk_button(variant: VkButtonVariant::Primary, size: VkButtonSize::Lg, block: true,
            <button type="submit" data-label-code=(code_label.as_deref())>(label.as_str())</button>
        )
    })
}

/// The six-digit code, one cell per digit over a single native input.
#[component]
pub async fn code_field(cx: &Cx) -> Result<impl View> {
    Ok(view! {
        vk_otp(attrs: attributes! { length="6" },
            <label slot="label" for="code">"Code"</label>
            <input id="code" name="code" autocomplete="one-time-code" inputmode="numeric" pattern="[0-9]{6}" maxlength="6" required=(true)>
        )
    })
}

/// A new password, with Clerk's length rule as the hint.
#[component]
pub async fn new_password_field(cx: &Cx, #[into] label: String) -> Result<impl View> {
    Ok(view! {
        vk_input(attrs: attributes! { hint="At least 15 characters." },
            <label slot="label" for="password">(label.as_str())</label>
            <input id="password" name="password" type="password" autocomplete="new-password" minlength="15" required=(true)>
        )
    })
}

/// The username field, with the rule Clerk applies.
#[component]
pub async fn username_field(cx: &Cx) -> Result<impl View> {
    Ok(view! {
        vk_input(attrs: attributes! { hint="At least 4 letters, digits, - or _. It is also your name in chat." },
            <label slot="label" for="username">"Username"</label>
            <input id="username" name="username" autocomplete="username" minlength="4" maxlength="64" pattern="[A-Za-z0-9_-]+" required=(true)>
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_same_site_paths_are_followed() {
        assert_eq!(safe_next(Some("/projects?x=1")), "/projects?x=1");
        assert_eq!(safe_next(Some("https://evil.example/")), "/");
        assert_eq!(safe_next(Some("//evil.example/")), "/");
        assert_eq!(safe_next(Some("/\\evil.example")), "/");
        assert_eq!(safe_next(Some("javascript:alert(1)")), "/");
        assert_eq!(safe_next(None), "/");
    }

    #[test]
    fn auth_next_allows_only_the_instances_oauth_authorize() {
        let api = "https://clerk.slopkit.dev";
        let authorize = "https://clerk.slopkit.dev/oauth/authorize?client_id=abc&redirect_uri=https%3A%2F%2Fmatrix.slopkit.dev%2Fcb&state=x";
        assert_eq!(auth_next(Some(authorize), api), authorize);
        let cont = "https://clerk.slopkit.dev/oauth/authorize/continue?client_id=abc&state=x";
        assert_eq!(auth_next(Some(cont), api), cont);
        assert_eq!(
            auth_next(Some("https://clerk.slopkit.dev/oauth/authorize/other"), api),
            "/"
        );
        assert_eq!(auth_next(Some("/account"), api), "/account");
        assert_eq!(
            auth_next(Some("https://clerk.slopkit.dev/v1/client"), api),
            "/"
        );
        assert_eq!(
            auth_next(Some("http://clerk.slopkit.dev/oauth/authorize"), api),
            "/"
        );
        assert_eq!(
            auth_next(Some("https://evil.example/oauth/authorize"), api),
            "/"
        );
        assert_eq!(
            auth_next(
                Some("https://clerk.slopkit.dev.evil.example/oauth/authorize"),
                api
            ),
            "/"
        );
        assert_eq!(
            auth_next(Some("https://user@clerk.slopkit.dev/oauth/authorize"), api),
            "/"
        );
        assert_eq!(auth_next(None, api), "/");
    }

    #[test]
    fn links_carry_the_next_page_and_email() {
        assert_eq!(with_next("/sign-in/code", "/", None), "/sign-in/code");
        assert_eq!(
            with_next("/sign-in/code", "/account", Some("a+b@mail.example")),
            "/sign-in/code?redirect_url=%2Faccount&email=a%2Bb%40mail.example"
        );
    }
}
