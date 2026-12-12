//! Parts that show Changelogs: a release with its notes
//! (COMPONENTS.md "Changelog release") and the short feed of recent changes.

use chrono::NaiveDate;
use topcoat::{
    Result,
    context::Cx,
    view::{Unescaped, View, attributes, component, view},
};

use crate::{
    changelog::Entry,
    components::vk_icon::vk_icon,
    ui::{
        project::{NameStyle, project_name},
        suggestion::{project_url, suggestion_url},
    },
};

/// `29 Nov 2026`.
pub fn long_date(date: NaiveDate) -> String {
    date.format("%-d %b %Y").to_string()
}

/// `29 Nov`.
pub fn short_date(date: NaiveDate) -> String {
    date.format("%-d %b").to_string()
}

/// Releases, each with its version and date beside its notes. With
/// `show_project`, each also names its Project and links to it.
#[component]
pub async fn release_list(cx: &Cx, entries: Vec<Entry>, show_project: bool) -> Result<impl View> {
    Ok(view! {
        <div class="releases">
            for entry in &entries {
                <article class="release" aria-label=(format!("{} {}", entry.project_name, entry.version_label()))>
                    <div class="release__side">
                        if show_project {
                            <span class="release__project">
                                project_name(slug: entry.project_slug.clone(), name: entry.project_name.clone(),
                                    href: Some(project_url(&entry.project_slug)), style: NameStyle::Bold)
                            </span>
                        }
                        <span class="release__ver">
                            if let Some(url) = &entry.url {
                                <a href=(url.as_str()) rel="noopener">(entry.version_label())</a>
                            } else {
                                (entry.version_label())
                            }
                        </span>
                        if let Some(date) = entry.released_on {
                            <time datetime=(date.to_string())>(long_date(date))</time>
                        } else if entry.version.is_none() {
                            <span>"Not released yet"</span>
                        }
                    </div>
                    <div class="cl">
                        if !entry.shipped.is_empty() {
                            <div class="shipped-box">
                                <h3>"Shipped suggestions"</h3>
                                <ul>
                                    for s in &entry.shipped {
                                        <li>
                                            <a href=(suggestion_url(s.id))>
                                                vk_icon(attrs: attributes! { name="rocket" size="14" })
                                                <span class="shipped-box__title">(s.title.as_str())</span>
                                                <span class="mono shipped-box__votes" aria-label=(format!("{} votes", s.votes))>
                                                    vk_icon(attrs: attributes! { name="arrow_up" size="12" })
                                                    (s.votes.to_string())
                                                </span>
                                            </a>
                                        </li>
                                    }
                                </ul>
                            </div>
                        }
                        (Unescaped::new_unchecked(entry.html.clone()))
                    </div>
                </article>
            }
        </div>
    })
}

/// Recent changes as a compact feed: Project (with `show_project`),
/// version, date and the first line of the notes.
#[component]
pub async fn changes_feed(cx: &Cx, entries: Vec<Entry>, show_project: bool) -> Result<impl View> {
    Ok(view! {
        <ul class="feed">
            for entry in &entries {
                <li>
                    <div class="feed__head">
                        if show_project {
                            project_name(slug: entry.project_slug.clone(), name: entry.project_name.clone(),
                                href: Some(project_url(&entry.project_slug)), style: NameStyle::Bold)
                        }
                        <span class="mono">(entry.version_label())</span>
                        if let Some(date) = entry.released_on {
                            <time datetime=(date.to_string())>(short_date(date))</time>
                        }
                    </div>
                    if !entry.summary.is_empty() {
                        <p>(Unescaped::new_unchecked(entry.summary.clone()))</p>
                    }
                </li>
            }
        </ul>
    })
}

/// `just now`, `5 min ago`, `3 h ago`, `2 days ago`.
pub fn ago(when: chrono::DateTime<chrono::Utc>) -> String {
    let minutes = (chrono::Utc::now() - when).num_minutes();
    match minutes {
        ..1 => "just now".to_owned(),
        1..60 => format!("{minutes} min ago"),
        60..2880 => format!("{} h ago", minutes / 60),
        _ => format!("{} days ago", minutes / 1440),
    }
}
