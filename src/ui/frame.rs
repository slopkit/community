//! The HTML document around every page: head, header and main column.

use slopkit_ui::{ColorMode, Theme, head};
use topcoat::{
    Result,
    asset::asset,
    context::{Cx, context},
    view::{Child, View, component, view},
};

use super::header::header;
use crate::config::Config;

/// The clerk-js build every page loads from the instance's Frontend API. It
/// keeps the session token fresh and drives the sign-in screens.
pub const CLERK_JS_VERSION: &str = "6.50.1";

/// The modules of the header (`super::header`): the navbar and what sits in
/// its actions slot. They render-block, so every page paints the bar upgraded;
/// otherwise each navigation's view transition fades into the bar's fallback
/// layout and the header jumps, and the avatar and name blink.
const HEADER_MODULES: &[&str] = &[
    "@slopkit/navigation/vk-navbar.js",
    "@slopkit/media/vk-avatar.js",
    "@slopkit/forms/vk-button.js",
];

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
                head(
                    theme: Theme::Community,
                    stylesheet: asset!("assets/hub.css"),
                    blocking: HEADER_MODULES,
                )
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
            <body>
                <a class="skip" href="#main">"Skip to content"</a>
                header()
                <main id="main" class="page">(child)</main>
            </body>
        </html>
    })
}
