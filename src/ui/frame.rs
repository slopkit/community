//! The HTML document around every page: head, header and main column.

use slopkit_ui::{ColorMode, Theme, head};
use topcoat::{
    Result,
    asset::asset,
    context::Cx,
    view::{Child, View, component, view},
};

use super::header::header;

/// Renders the document with `child` in `<main>`.
#[component]
pub async fn frame(cx: &Cx, #[default] child: Child<'_>) -> Result<impl View> {
    Ok(view! {
        <!DOCTYPE html>
        <html lang="en" data-vk-theme=(ColorMode::Dark.as_str())>
            <head>
                topcoat::metadata::tags()
                head(theme: Theme::Community, stylesheet: asset!("assets/hub.css"))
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
