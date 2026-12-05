//! The site header: brand, the main navigation and the actions slot.

use topcoat::{
    Result,
    context::Cx,
    router::href,
    view::{View, attributes, component, view},
};

use crate::components::vk_navbar::vk_navbar;

/// One entry of the main navigation.
struct NavItem {
    label: &'static str,
    url: String,
    current: bool,
}

/// Builds a [`NavItem`] from an `href!`.
macro_rules! nav_item {
    ($cx:expr, $label:literal, $href:expr) => {{
        let href = $href;
        NavItem {
            label: $label,
            current: href.is_current($cx),
            url: href.resolve($cx),
        }
    }};
}

/// The pages in the main navigation, in order. A section joins the list in
/// the slice that builds its page.
fn nav_items(cx: &Cx) -> Vec<NavItem> {
    vec![nav_item!(cx, "Suggestions", href!(crate::app::home))]
}

/// `<vk-navbar>` with the hub's brand mark and navigation.
#[component]
pub async fn header(cx: &Cx) -> Result<impl View> {
    let items = nav_items(cx);
    Ok(view! {
        vk_navbar(sticky: true, attrs: attributes! { label="Main" },
            <a slot="brand" class="mark" href=(href!(crate::app::home)) aria-label="SlopKit Community, Suggestions">
                <span class="mark__sq" aria-hidden="true">"SK"</span>
                <span class="mark__name">"SlopKit " <span>"Community"</span></span>
            </a>
            for item in &items {
                <a href=(item.url.as_str()) aria-current=(item.current.then_some("page"))>(item.label)</a>
            }
        )
    })
}
