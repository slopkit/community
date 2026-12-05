//! `/admin`: the hub's settings, one screen per section. Each section gates
//! itself with its own Operation; the header shows "Admin" to anyone who may
//! attempt one of them.

pub mod projects;
pub mod roles;

use topcoat::{
    Result,
    context::Cx,
    router::{error::redirect, href, page},
    view::{View, view},
};

use crate::{
    access::{Operation, access},
    components::vk_segmented::vk_segmented,
};

/// The Admin sections, in order: label, the Operation that opens it, and
/// whether `path` is inside it. A section joins the list in the slice that
/// builds it.
fn sections(cx: &Cx) -> Vec<(&'static str, Operation, String)> {
    vec![
        (
            "Roles",
            roles::MANAGE_ROLES,
            href!(roles::roles).resolve(cx),
        ),
        (
            "Projects",
            projects::MANAGE_PROJECTS,
            href!(projects::admin_projects).resolve(cx),
        ),
    ]
}

/// The first Admin section the actor may open, if any.
pub async fn first_section(cx: &Cx) -> Result<Option<String>> {
    let access = access(cx).await?;
    Ok(sections(cx)
        .into_iter()
        .find(|(_, operation, _)| access.may_attempt(*operation))
        .map(|(_, _, url)| url))
}

#[page]
pub async fn admin(cx: &Cx) -> Result<impl View> {
    let target = first_section(cx)
        .await?
        .unwrap_or_else(|| href!(roles::roles).resolve(cx));
    let sent: Result<()> = Err(redirect(target).into());
    sent.map(|()| view! {})
}

/// The switcher between Admin sections, shown once there is more than one.
#[topcoat::view::component]
pub async fn admin_nav(cx: &Cx) -> Result<impl View> {
    let access = access(cx).await?;
    let path = topcoat::router::request::uri(cx).path().to_owned();
    let visible: Vec<_> = sections(cx)
        .into_iter()
        .filter(|(_, operation, _)| access.may_attempt(*operation))
        .collect();
    Ok(view! {
        if visible.len() > 1 {
            vk_segmented(attrs: topcoat::view::attributes! { label="Admin" class="adminnav" },
                for (label, _, url) in &visible {
                    <a href=(url.as_str()) aria-current=(path.starts_with(url.as_str()).then_some("page"))>(*label)</a>
                }
            )
        }
    })
}
