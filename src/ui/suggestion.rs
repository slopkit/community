//! Parts that show a Suggestion: its Status badge and note, the vote
//! button, the row every list uses, and the Roadmap tile
//! (design/COMPONENTS.md, "Suggestion row" and "Roadmap tile").

use chrono::{DateTime, Utc};
use topcoat::{
    Result,
    context::Cx,
    router::{href, request},
    view::{View, attributes, component, view},
};

use crate::{
    components::{
        vk_avatar::{VkAvatarSize, vk_avatar},
        vk_badge::{VkBadgeVariant, vk_badge},
        vk_callout::{VkCalloutVariant, vk_callout},
        vk_icon::vk_icon,
        vk_vote::{VkVoteSize, vk_vote},
    },
    member::current_member,
    suggestion::{Status, Suggestion, Via},
    ui::{
        auth::with_next,
        header::initials,
        project::{NameStyle, project_name},
    },
};

/// The page of Suggestion `id`.
pub fn suggestion_url(id: i64) -> String {
    format!("/suggestions/{id}")
}

/// The page of the Project called `slug`.
pub fn project_url(slug: &str) -> String {
    format!("/projects/{slug}")
}

/// "3 days ago", "20 hours ago", "just now".
pub fn ago(at: DateTime<Utc>) -> String {
    let secs = (Utc::now() - at).num_seconds().max(0);
    let (n, unit) = match secs {
        0..60 => return "just now".into(),
        60..3_600 => (secs / 60, "minute"),
        3_600..86_400 => (secs / 3_600, "hour"),
        86_400..2_592_000 => (secs / 86_400, "day"),
        2_592_000..31_536_000 => (secs / 2_592_000, "month"),
        _ => (secs / 31_536_000, "year"),
    };
    if n == 1 {
        format!("1 {unit} ago")
    } else {
        format!("{n} {unit}s ago")
    }
}

/// "14 Nov", with the year when it is not this year.
pub fn day(at: DateTime<Utc>) -> String {
    if at.format("%Y").to_string() == Utc::now().format("%Y").to_string() {
        at.format("%-d %b").to_string()
    } else {
        at.format("%-d %b %Y").to_string()
    }
}

pub const fn badge_variant(status: Status) -> VkBadgeVariant {
    match status {
        Status::Open => VkBadgeVariant::Neutral,
        Status::Roadmap => VkBadgeVariant::Primary,
        Status::Shipped => VkBadgeVariant::Success,
        Status::Duplicate => VkBadgeVariant::Muted,
        Status::Rejected => VkBadgeVariant::Danger,
    }
}

/// The Status with its icon; Shipped also shows its version.
#[component]
pub async fn status_badge(cx: &Cx, status: Status, version: Option<String>) -> Result<impl View> {
    Ok(view! {
        vk_badge(variant: badge_variant(status), attrs: attributes! { icon=(status.icon()) },
            (status.label())
            if let Some(version) = version.filter(|_| status == Status::Shipped) {
                " " <span class="mono">(version)</span>
            }
        )
    })
}

/// What the Status means for this Suggestion, at the top of its page
/// (design/states.html, "Status notes").
#[component]
pub async fn status_note(cx: &Cx, suggestion: Suggestion) -> Result<impl View> {
    let status = suggestion.status();
    let variant = match status {
        Status::Open => VkCalloutVariant::Neutral,
        Status::Roadmap => VkCalloutVariant::Accent,
        Status::Shipped => VkCalloutVariant::Success,
        Status::Duplicate => VkCalloutVariant::Muted,
        Status::Rejected => VkCalloutVariant::Danger,
    };
    let only_project = match (
        suggestion.project_slugs.as_slice(),
        suggestion.project_names.as_slice(),
    ) {
        ([slug], [name]) if slug != "other" => Some((slug.clone(), name.clone())),
        _ => None,
    };
    let original = suggestion
        .original()
        .map(|(id, title)| (id, title.to_owned()));
    Ok(view! {
        vk_callout(variant: variant, attrs: attributes! { icon=(status.icon()) class="status-note" },
            match status {
                Status::Open => {
                    <b>"Open."</b> " Proposed, not yet decided. Vote if you want it."
                }
                Status::Roadmap => {
                    <b>"On roadmap."</b> " Accepted and planned. Voting stays open until it ships."
                }
                Status::Shipped => {
                    <b>"Shipped in "
                        if let Some((slug, name)) = &only_project {
                            project_name(slug: slug.clone(), name: name.clone()) " "
                        }
                        <span class="mono">(suggestion.shipped_version.clone().unwrap_or_default())</span>
                    </b>
                    (format!(", {}. Voting is closed.", day(suggestion.status_changed_at)))
                }
                Status::Duplicate => {
                    if let Some((id, title)) = &original {
                        <b>"Duplicate of " <a class="link" href=(suggestion_url(*id))>(format!("#{id} {title}"))</a> "."</b>
                        " Its Votes count there. Voting here is closed."
                    } else {
                        <b>"Duplicate"</b> " of a suggestion that was deleted. Voting here is closed."
                    }
                }
                Status::Rejected => {
                    <b>"Rejected."</b> " " (suggestion.rejected_reason.clone().unwrap_or_default()) " Voting is closed."
                }
            }
        )
    })
}

/// The vote button with the count (design/states.html, "Vote button").
/// Open voting: a Member gets a form posting to `/suggestions/{id}/vote`
/// (`vote=up`, or `vote=revoke` once their Vote counts here, also through a
/// Duplicate), and `assets/suggestions.js` sends it with `fetch` instead.
/// A Guest gets a link to Sign in. Closed voting shows the lock.
#[component]
pub async fn vote_button(cx: &Cx, suggestion: Suggestion, large: bool) -> Result<impl View> {
    let status = suggestion.status();
    let member = current_member(cx).await?.is_some();
    let voted = member
        && crate::vote::counted_here(cx)
            .await?
            .contains(&suggestion.id);
    let count = suggestion.votes.to_string();
    let size = large.then_some(VkVoteSize::Lg);
    let here = suggestion_url(suggestion.id);
    let sign_in = with_next("/sign-in", &here, None);
    // Back to the same place after a post without JavaScript: the row
    // carries `id="s-12"`, the Suggestion page is its own anchor.
    let uri = request::uri(cx);
    let back = if uri.path() == here {
        here.clone()
    } else {
        format!(
            "{}#s-{}",
            uri.path_and_query().map_or("/", |p| p.as_str()),
            suggestion.id
        )
    };
    let label = if voted {
        format!("Remove your vote for {}", suggestion.title)
    } else {
        format!("Vote for {}", suggestion.title)
    };
    Ok(view! {
        if !status.voting_open() {
            vk_vote(closed: true, size: size, attrs: attributes! { data-suggestion=(suggestion.id.to_string()) count=(count.as_str()) label=(suggestion.title.as_str()) },
                <button type="button" disabled=(true)>(count.as_str())</button>
            )
        } else if member {
            <form method="post" action=(format!("{here}/vote")) class="vote-form"
                data-vote=(suggestion.id.to_string()) data-title=(suggestion.title.as_str())>
                <input type="hidden" name="next" value=(back.as_str())>
                vk_vote(voted: voted, size: size, attrs: attributes! { data-suggestion=(suggestion.id.to_string()) count=(count.as_str()) label=(label.as_str()) },
                    <button type="submit" name="vote" value=(if voted { "revoke" } else { "up" })
                        aria-pressed=(if voted { "true" } else { "false" })>(count.as_str())</button>
                )
            </form>
        } else {
            vk_vote(size: size, attrs: attributes! { data-suggestion=(suggestion.id.to_string()) count=(count.as_str()) label=(format!("Sign in to vote for {}", suggestion.title)) },
                <a href=(sign_in.as_str())>(count.as_str())</a>
            )
        }
    })
}

/// The Projects as small links.
#[component]
pub async fn project_tags(cx: &Cx, suggestion: Suggestion) -> Result<impl View> {
    Ok(view! {
        for (slug, name) in suggestion.projects() {
            project_name(slug: slug.to_owned(), name: name.to_owned(), href: Some(project_url(slug)), style: NameStyle::Chip)
        }
    })
}

/// The author's avatar and name; a deleted Member shows as such.
#[component]
pub async fn author(cx: &Cx, suggestion: Suggestion, avatar: bool) -> Result<impl View> {
    let name = suggestion.author().to_owned();
    let deleted = suggestion.author_name.is_none();
    Ok(view! {
        <span class=(if deleted { "author author--deleted" } else { "author" })>
            if avatar {
                vk_avatar(size: VkAvatarSize::Sm, attrs: attributes! {
                    src=(suggestion.author_image.as_deref())
                    initials=(if deleted { "–".to_owned() } else { initials(&name) })
                    alt=""
                })
            }
            (name)
        </span>
    })
}

/// One Suggestion in a list (design/index.html): vote, title, excerpt,
/// Status, Projects, author and age, and the original of a Duplicate. In My
/// suggestions, `via` names the Duplicates whose Votes count here ("Your
/// vote for #18 … counts here").
#[component]
pub async fn suggestion_row(
    cx: &Cx,
    suggestion: Suggestion,
    #[default] via: Vec<Via>,
) -> Result<impl View> {
    let s = suggestion;
    let excerpt = crate::markdown::excerpt(&s.body, 200);
    let original = s.original().map(|(id, title)| (id, title.to_owned()));
    Ok(view! {
        <li class="srow" id=(format!("s-{}", s.id))>
            vote_button(suggestion: s.clone(), large: false)
            <div class="srow__body">
                <a class="srow__link" href=(suggestion_url(s.id))><h2 class="srow__title">(s.title.as_str())</h2></a>
                if !excerpt.is_empty() {
                    <p class="srow__excerpt">(excerpt)</p>
                }
                <div class="srow__meta">
                    status_badge(status: s.status(), version: s.shipped_version.clone())
                    project_tags(suggestion: s.clone())
                    <span class="byline">author(suggestion: s.clone(), avatar: false) (format!(", {}", ago(s.created_at)))</span>
                    if s.comments > 0 {
                        <a class="srow__comments" href=(format!("{}#comments", suggestion_url(s.id)))
                            aria-label=(if s.comments == 1 { "1 comment".to_owned() } else { format!("{} comments", s.comments) })>
                            crate::components::vk_icon::vk_icon(attrs: attributes! { name="message_square" size="14" })
                            (s.comments.to_string())
                        </a>
                    }
                    if let Some((id, title)) = original {
                        <span>"of " <a class="link" href=(suggestion_url(id))>(format!("#{id} {title}"))</a></span>
                    }
                    for v in &via {
                        <span class="via">
                            vk_icon(attrs: attributes! { name="corner_down_right" size="14" })
                            "Your vote for " <a class="link" href=(suggestion_url(v.id))>(format!("#{} {}", v.id, v.title))</a> " counts here"
                        </span>
                    }
                </div>
            </div>
        </li>
    })
}

/// A Suggestion on the Roadmap board: title, Projects, version, votes.
#[component]
pub async fn roadmap_tile(cx: &Cx, suggestion: Suggestion) -> Result<impl View> {
    let s = suggestion;
    Ok(view! {
        <a href=(suggestion_url(s.id)) class="tile">
            <h3>(s.title.as_str())</h3>
            <div class="tile__meta">
                for (slug, name) in s.projects() {
                    project_name(slug: slug.to_owned(), name: name.to_owned(), style: NameStyle::Chip)
                }
                if let Some(version) = s.shipped_version.as_deref() {
                    <span class="mono tile__version">(version)</span>
                }
                <span class="tile__votes" aria-label=(format!("{} votes", s.votes))>
                    crate::components::vk_icon::vk_icon(attrs: attributes! { name="arrow_up" size="13" })
                    (s.votes.to_string())
                </span>
            </div>
        </a>
    })
}

/// The link to a list sorted or filtered differently, keeping the rest.
pub fn list_url(base: &str, status: Option<Status>, project: Option<&str>, sort: &str) -> String {
    let mut query = url::form_urlencoded::Serializer::new(String::new());
    if sort != "top" {
        query.append_pair("sort", sort);
    }
    if let Some(status) = status {
        query.append_pair("status", status.as_str());
    }
    if let Some(project) = project {
        query.append_pair("project", project);
    }
    let query = query.finish();
    if query.is_empty() {
        base.to_owned()
    } else {
        format!("{base}?{query}")
    }
}

/// `href!` resolves the home page; kept here so callers need one import.
pub fn home_url(cx: &Cx) -> String {
    href!(crate::app::home).resolve(cx)
}

#[cfg(test)]
mod tests {
    use chrono::Duration;

    use super::*;

    #[test]
    fn ages_read_naturally() {
        let now = Utc::now();
        assert_eq!(ago(now), "just now");
        assert_eq!(ago(now - Duration::minutes(1)), "1 minute ago");
        assert_eq!(ago(now - Duration::hours(20)), "20 hours ago");
        assert_eq!(ago(now - Duration::days(3)), "3 days ago");
        assert_eq!(ago(now - Duration::days(45)), "1 month ago");
    }

    #[test]
    fn list_urls_keep_the_other_choices() {
        assert_eq!(list_url("/", None, None, "top"), "/");
        assert_eq!(
            list_url("/", Some(Status::Roadmap), Some("pot"), "new"),
            "/?sort=new&status=roadmap&project=pot"
        );
    }
}
