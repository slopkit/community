//! The HTML document around every page: head, header and main column.

use slopkit_ui::{ColorMode, Theme, head};
use topcoat::{
    Result,
    asset::asset,
    context::{Cx, context},
    view::{Child, View, component, view},
};

use super::{brand::footer, header::header};
use crate::config::Config;

/// The clerk-js build every page loads from the instance's Frontend API. It
/// keeps the session token fresh and drives the sign-in screens.
pub const CLERK_JS_VERSION: &str = "6.50.1";

/// The modules in the header's actions (`super::header`). They render-block,
/// so every page paints them upgraded; otherwise each navigation's view
/// transition fades into their fallback layout and the avatar and name blink.
const HEADER_MODULES: &[&str] = &["@slopkit/media/vk-avatar.js", "@slopkit/forms/vk-button.js"];

/// Renders the document with `child` in `<main>`.
#[component]
pub async fn frame(cx: &Cx, #[default] child: Child<'_>) -> Result<impl View> {
    let config = context::<Config>(cx);
    let clerk = &config.clerk;
    let clerk_js = format!(
        "{}/npm/@clerk/clerk-js@{CLERK_JS_VERSION}/dist/clerk.browser.js",
        clerk.frontend_api_url()
    );
    Ok(view! {
        <!DOCTYPE html>
        <html lang="en" data-vk-theme=(ColorMode::Dark.as_str())>
            <head>
                topcoat::metadata::tags()
                <link rel="icon" href=(asset!("assets/meta/favicon.svg")) type="image/svg+xml">
                <link rel="apple-touch-icon" href=(asset!("assets/meta/apple-touch-icon.png"))>
                // The hub theme: the slopkit.dev cyan and Bricolage Grotesque.
                head(
                    theme: Theme::Slopkit,
                    stylesheet: asset!("assets/hub.css"),
                    blocking: HEADER_MODULES,
                )
                <link rel="stylesheet" href=(asset!("assets/brand.css"))>
                <script type="module" src=(asset!("assets/brand.js"))></script>
                <script defer=(true) crossorigin="anonymous" src=(clerk_js.as_str())
                    data-clerk-publishable-key=(clerk.publishable_key.as_str())></script>
                <script type="module" src=(asset!("assets/auth.js"))></script>
                <script type="module" src=(asset!("assets/suggestions.js"))></script>
                <script type="module" src=(asset!("assets/chat.js"))></script>
                <script type="module" src=(asset!("assets/comments.js"))></script>
                <script type="module" src=(asset!("assets/uploads.js"))></script>
                // Page views (crate::analytics), served from the hub itself.
                if let Some(analytics) = &config.analytics {
                    <script defer=(true) src=(asset!("assets/vendor/slopkit-web-analytics.js"))></script>
                    <script defer=(true) src=(asset!("assets/analytics.js"))
                        data-host=(analytics.host.as_str())
                        data-write-key=(analytics.write_key.as_str())></script>
                }
                topcoat::dev::script()
            </head>
            <body class="sk-page">
                <a class="skip" href="#main">"Skip to content"</a>
                header()
                <main id="main" class="page sk-main">(child)</main>
                footer()
            </body>
        </html>
    })
}
