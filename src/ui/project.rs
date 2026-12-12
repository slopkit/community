//! Parts that show a Project: its logo, its stage badge and its links.

use std::collections::HashMap;

use topcoat::{
    Result,
    context::{Cx, memoize},
    view::{View, attributes, component, view},
};

use crate::{
    components::{
        vk_badge::{VkBadgeSize, VkBadgeVariant, vk_badge},
        vk_icon::vk_icon,
    },
    db::db,
    project::{self, Project, Stage},
};

/// `--accent: #rrggbb; --accent-ink: #rrggbb`, for a `style` attribute: the
/// Project's brand colour, which `hub.css` uses for its logo tile and
/// borders, and the shade of it that names the Project in text.
pub fn accent_style(project: &Project) -> String {
    let accent = project
        .accent
        .as_deref()
        .unwrap_or(crate::project::DEFAULT_ACCENT);
    format!("--accent: {accent}; --accent-ink: {}", ink(accent))
}

/// The hub's surfaces (the dark ui theme): text on them needs 4.5:1.
const SURFACES: [&str; 3] = ["#131824", "#0a0d14", "#06080d"];

/// `accent` lightened until it reads as text on every hub surface, as
/// slopkit.dev and the ui themes derive their dark-mode accent
/// (`accentShades` in `@slopkit/brand`'s `src/color.ts`).
pub fn ink(accent: &str) -> String {
    let Some(rgb) = parse_hex(accent) else {
        return accent.to_owned();
    };
    let (hue, sat, start) = to_hsl(rgb);
    let mut light = start;
    while light <= 100.0 {
        let candidate = from_hsl(hue, sat, light);
        if SURFACES
            .iter()
            .filter_map(|bg| parse_hex(bg))
            .all(|bg| contrast(candidate, bg) >= 4.5)
        {
            return hex(candidate);
        }
        light += 1.0;
    }
    "#ffffff".to_owned()
}

fn parse_hex(value: &str) -> Option<[u8; 3]> {
    let h = value.strip_prefix('#')?;
    if h.len() != 6 {
        return None;
    }
    let byte = |i: usize| u8::from_str_radix(&h[i..i + 2], 16).ok();
    Some([byte(0)?, byte(2)?, byte(4)?])
}

fn hex([r, g, b]: [u8; 3]) -> String {
    format!("#{r:02x}{g:02x}{b:02x}")
}

fn luminance(rgb: [u8; 3]) -> f64 {
    let [r, g, b] = rgb.map(|c| {
        let v = f64::from(c) / 255.0;
        if v <= 0.039_28 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    });
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

fn contrast(a: [u8; 3], b: [u8; 3]) -> f64 {
    let (x, y) = (luminance(a), luminance(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}

fn to_hsl(rgb: [u8; 3]) -> (f64, f64, f64) {
    let [red, green, blue] = rgb.map(|c| f64::from(c) / 255.0);
    let max = red.max(green).max(blue);
    let min = red.min(green).min(blue);
    let light = f64::midpoint(max, min);
    let delta = max - min;
    if delta < f64::EPSILON {
        return (0.0, 0.0, light * 100.0);
    }
    let sat = if light > 0.5 {
        delta / (2.0 - max - min)
    } else {
        delta / (max + min)
    };
    let hue = if (max - red).abs() < f64::EPSILON {
        (green - blue) / delta + if green < blue { 6.0 } else { 0.0 }
    } else if (max - green).abs() < f64::EPSILON {
        (blue - red) / delta + 2.0
    } else {
        (red - green) / delta + 4.0
    };
    (hue * 60.0, sat * 100.0, light * 100.0)
}

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn from_hsl(hue: f64, sat: f64, light: f64) -> [u8; 3] {
    let sat = sat.clamp(0.0, 100.0) / 100.0;
    let light = light.clamp(0.0, 100.0) / 100.0;
    let chroma = (1.0 - (2.0 * light - 1.0).abs()) * sat;
    let second = chroma * (1.0 - ((hue / 60.0) % 2.0 - 1.0).abs());
    let base = light - chroma / 2.0;
    let rgb = match hue {
        h if h < 60.0 => [chroma, second, 0.0],
        h if h < 120.0 => [second, chroma, 0.0],
        h if h < 180.0 => [0.0, chroma, second],
        h if h < 240.0 => [0.0, second, chroma],
        h if h < 300.0 => [second, 0.0, chroma],
        _ => [chroma, 0.0, second],
    };
    rgb.map(|v| ((v + base) * 255.0).round().clamp(0.0, 255.0) as u8)
}

/// Every Project by slug, read once per request for [`project_name`].
async fn by_slug(cx: &Cx) -> Result<&HashMap<String, Project>> {
    match load_by_slug(cx).await {
        Ok(all) => Ok(all),
        Err(error) => Err(topcoat::Error::msg(error.clone())),
    }
}

#[memoize(as_ref)]
async fn load_by_slug(cx: &Cx) -> std::result::Result<HashMap<String, Project>, String> {
    project::list(db(cx))
        .await
        .map(|all| all.into_iter().map(|p| (p.slug.clone(), p)).collect())
        .map_err(|e| e.to_string())
}

/// How [`project_name`] sets the name.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NameStyle {
    /// In running text.
    #[default]
    Plain,
    /// Bold, as a heading of a row.
    Bold,
    /// A small chip, as under a Suggestion.
    Chip,
}

/// A Project's name as the hub writes it wherever it names one: its logo on
/// the left at text size, and the name in its brand colour. `slug` finds the
/// Project; one that is gone shows `name` alone. With `href` it is a link.
#[component]
pub async fn project_name(
    cx: &Cx,
    slug: String,
    name: String,
    #[default] href: Option<String>,
    #[default] style: NameStyle,
) -> Result<impl View> {
    let project = by_slug(cx).await?.get(&slug).cloned();
    let accent = project.as_ref().map(accent_style);
    let logo = project.as_ref().and_then(Project::logo_src);
    let class = match style {
        NameStyle::Plain => "pname",
        NameStyle::Bold => "pname pname--bold",
        NameStyle::Chip => "pname proj",
    };
    Ok(view! {
        if let Some(href) = href {
            <a class=(class) href=(href) style=(accent)>
                if let Some(src) = logo {
                    <img class="pname__logo" src=(src) alt="" width="16" height="16">
                }
                <span class="pname__text">(name)</span>
            </a>
        } else {
            <span class=(class) style=(accent)>
                if let Some(src) = logo {
                    <img class="pname__logo" src=(src) alt="" width="16" height="16">
                }
                <span class="pname__text">(name)</span>
            </span>
        }
    })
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
