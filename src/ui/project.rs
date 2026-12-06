//! Parts that show a Project: its logo, its stage badge and its links.

use topcoat::{
    Result,
    context::Cx,
    view::{View, attributes, component, view},
};

use crate::{
    components::{
        vk_badge::{VkBadgeSize, VkBadgeVariant, vk_badge},
        vk_icon::vk_icon,
    },
    project::{Project, Stage},
};

/// `--accent: #rrggbb`, for a `style` attribute: the Project's brand colour,
/// which `hub.css` uses for its logo tile, name and borders.
pub fn accent_style(project: &Project) -> String {
    format!(
        "--accent: {}",
        project
            .accent
            .as_deref()
            .unwrap_or(crate::project::DEFAULT_ACCENT)
    )
}

/// The Project's logo, `size` pixels square, or its initial on its accent
/// colour when it has none. Decorative: the name is always next to it.
#[component]
pub async fn project_logo(cx: &Cx, project: Project, size: u16) -> Result<impl View> {
    let initial: String = project.name.chars().take(1).collect();
    Ok(view! {
        if let Some(src) = project.logo_src() {
            <img class="plogo" src=(src) alt="" width=(size.to_string()) height=(size.to_string())>
        } else {
            <span class="plogo plogo--initial" aria-hidden="true"
                style=(format!("{}; width: {size}px; height: {size}px", accent_style(&project)))>(initial)</span>
        }
    })
}

/// The stage as a badge: pre-alpha and alpha warn, beta informs, stable is a success.
#[component]
pub async fn stage_badge(cx: &Cx, stage: Option<Stage>) -> Result<impl View> {
    Ok(view! {
        if let Some(stage) = stage {
            vk_badge(
                variant: match stage {
                    Stage::PreAlpha | Stage::Alpha => VkBadgeVariant::Warning,
                    Stage::Beta => VkBadgeVariant::Info,
                    Stage::Stable => VkBadgeVariant::Success,
                },
                size: VkBadgeSize::Sm,
                attrs: attributes! { icon="activity" },
                (stage.as_str())
            )
        }
    })
}

/// One row of a Project's links.
struct LinkRow {
    icon: &'static str,
    label: &'static str,
    detail: String,
    url: String,
    /// Leaves the hub (an external-link icon) rather than staying on it.
    external: bool,
}

/// The Project's website, source, Changelog (with its latest version), and
/// chat room in the web chat and on matrix.to, each on its own row
/// (design/project.html, "Links").
#[component]
pub async fn project_links(
    cx: &Cx,
    project: Project,
    #[default] changelog: Option<(String, String)>,
) -> Result<impl View> {
    let mut rows = Vec::new();
    if let (Some(url), Some(host)) = (project.site_url.clone(), project.site_host()) {
        rows.push(LinkRow {
            icon: "home",
            label: "Website",
            detail: host,
            url,
            external: true,
        });
    }
    if let (Some(url), Some(path)) = (project.repo_url.clone(), project.repo_path()) {
        rows.push(LinkRow {
            icon: "code",
            label: "Source code",
            detail: path,
            url,
            external: true,
        });
    }
    if let Some((url, version)) = changelog {
        rows.push(LinkRow {
            icon: "history",
            label: "Changelog",
            detail: version,
            url,
            external: false,
        });
    }
    if let (Some(url), Some(room)) = (project.chat_url(), project.matrix_room.clone()) {
        rows.push(LinkRow {
            icon: "message",
            label: "Chat room",
            detail: room,
            url,
            external: true,
        });
    }
    if let Some(url) = project.matrix_to_url() {
        rows.push(LinkRow {
            icon: "link",
            label: "In another Matrix app",
            detail: "matrix.to".into(),
            url,
            external: true,
        });
    }
    Ok(view! {
        if rows.is_empty() {
            <p class="muted">"No links yet."</p>
        } else {
            <ul class="links">
                for row in &rows {
                    <li>
                        <a href=(row.url.as_str()) rel=(row.external.then_some("noopener"))>
                            vk_icon(attrs: attributes! { name=(row.icon) size="16" })
                            <span class="links__label">(row.label)</span>
                            <span class="links__detail">(row.detail.as_str())</span>
                            vk_icon(attrs: attributes! { name=(if row.external { "external" } else { "arrow_right" }) size="14" class="links__out" })
                        </a>
                    </li>
                }
            </ul>
        }
    })
}
