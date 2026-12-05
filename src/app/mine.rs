//! `/mine`: My suggestions (GLOSSARY "My suggestions", design/mine.html).
//! Two tabs, Voted (the default) and Written, grouped by Status or as one
//! list, filtered by Project. Every choice is in the URL
//! (`?tab=written&project=pot&group=none`), so it all works without
//! JavaScript. A Vote given to a Duplicate also lists its original, with
//! "Your vote for #18 … counts here". Deleted Suggestions are not listed.

use std::collections::HashMap;

use topcoat::{
    Result,
    context::Cx,
    metadata::Metadata,
    router::{error::redirect, href, page, query_params},
    view::{View, attributes, component, view},
};

use crate::{
    access::{Facts, access, require},
    app::suggestions::{
        READ_SUGGESTIONS,
        new::{WRITE_SUGGESTION, new_suggestion},
    },
    components::{
        vk_button::{VkButtonSize, VkButtonVariant, vk_button},
        vk_empty::vk_empty,
        vk_icon::vk_icon,
        vk_page_header::vk_page_header,
        vk_segmented::vk_segmented,
        vk_select::vk_select,
        vk_tabs::vk_tabs,
    },
    db::db,
    member::current_member,
    project,
    suggestion::{self, Status, Suggestion, Via},
    ui::{
        auth::with_next,
        suggestion::{status_badge, suggestion_row},
    },
};

/// The order of the groups: what is still moving first.
pub const GROUPS: [Status; 5] = [
    Status::Roadmap,
    Status::Open,
    Status::Shipped,
    Status::Duplicate,
    Status::Rejected,
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tab {
    Voted,
    Written,
}

/// The page's choices, from its query string.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Choice {
    pub tab: Tab,
    pub project: Option<String>,
    pub grouped: bool,
}

#[query_params]
pub struct MineQuery {
    pub tab: Option<String>,
    pub project: Option<String>,
    pub group: Option<String>,
}

/// The address of My suggestions with these choices; defaults are left out.
pub fn mine_url(tab: Tab, project: Option<&str>, grouped: bool) -> String {
    let mut query = url::form_urlencoded::Serializer::new(String::new());
    if tab == Tab::Written {
        query.append_pair("tab", "written");
    }
    if let Some(project) = project {
        query.append_pair("project", project);
    }
    if !grouped {
        query.append_pair("group", "none");
    }
    let query = query.finish();
    if query.is_empty() {
        "/mine".to_owned()
    } else {
        format!("/mine?{query}")
    }
}

/// The Project filter and the grouping switch. The filter applies when it
/// changes, or with its button without JavaScript.
#[component]
async fn toolbar(cx: &Cx, choice: Choice, projects: Vec<project::Project>) -> Result<impl View> {
    Ok(view! {
        <form method="get" action="/mine" class="toolbar mine-toolbar" data-autosubmit=(true)>
            if choice.tab == Tab::Written {
                <input type="hidden" name="tab" value="written">
            }
            if !choice.grouped {
                <input type="hidden" name="group" value="none">
            }
            vk_select(attrs: attributes! { class="toolbar__select" },
                <label slot="label" class="sr" for="m-project">"Project"</label>
                <select id="m-project" name="project">
                    <option value="" selected=(choice.project.is_none())>"All projects"</option>
                    for p in &projects {
                        <option value=(p.slug.as_str()) selected=(choice.project.as_deref() == Some(p.slug.as_str()))>(p.name.as_str())</option>
                    }
                </select>
            )
            <noscript>
                vk_button(variant: VkButtonVariant::Secondary, size: VkButtonSize::Sm,
                    <button type="submit">"Filter"</button>
                )
            </noscript>
            <span class="toolbar__grow"></span>
            vk_segmented(attrs: attributes! { label="Group" },
                <a href=(mine_url(choice.tab, choice.project.as_deref(), true)) aria-current=(choice.grouped.then_some("page"))>"By status"</a>
                <a href=(mine_url(choice.tab, choice.project.as_deref(), false)) aria-current=((!choice.grouped).then_some("page"))>"One list"</a>
            )
        </form>
    })
}

/// Rows with the Duplicates whose Votes count there.
type Rows = Vec<(Suggestion, Vec<Via>)>;

/// The rows under each Status heading in [`GROUPS`] order, skipping empty
/// ones; or, not `grouped`, all of them under no heading. Empty when there
/// are no rows.
fn group(
    rows: &[Suggestion],
    vias: &HashMap<i64, Vec<Via>>,
    grouped: bool,
) -> Vec<(Option<Status>, Rows)> {
    let with_via = |s: &Suggestion| (s.clone(), vias.get(&s.id).cloned().unwrap_or_default());
    if rows.is_empty() {
        return Vec::new();
    }
    if !grouped {
        return vec![(None, rows.iter().map(with_via).collect())];
    }
    GROUPS
        .into_iter()
        .map(|status| {
            let in_group: Rows = rows
                .iter()
                .filter(|s| s.status() == status)
                .map(with_via)
                .collect();
            (Some(status), in_group)
        })
        .filter(|(_, rows)| !rows.is_empty())
        .collect()
}

/// The empty state's title and text.
fn empty_text(tab: Tab, project: Option<&str>) -> (String, String) {
    match (tab, project) {
        (Tab::Voted, None) => (
            "No votes yet".to_owned(),
            "Vote for the suggestions you want built; they collect here.".to_owned(),
        ),
        (Tab::Written, None) => (
            "You have not written a suggestion".to_owned(),
            "What you suggest collects here, with its Status.".to_owned(),
        ),
        (Tab::Voted, Some(name)) => (
            format!("No votes for {name}"),
            "Try another Project.".to_owned(),
        ),
        (Tab::Written, Some(name)) => (
            format!("Nothing written for {name}"),
            "Try another Project.".to_owned(),
        ),
    }
}

#[page(with(Metadata::new().title("My suggestions · SlopKit Community")))]
pub async fn mine(cx: &Cx) -> Result<impl View> {
    require(cx, READ_SUGGESTIONS, &Facts::default()).await?;
    let Some(me) = current_member(cx).await? else {
        let back = topcoat::router::request::uri(cx)
            .path_and_query()
            .map_or("/mine", |p| p.as_str())
            .to_owned();
        return Err(redirect(with_next("/sign-in", &back, None)).into());
    };
    let pool = db(cx);
    let query = query_params::<MineQuery>(cx).ok();
    let projects = project::list(pool).await?;
    let choice = Choice {
        tab: if query.and_then(|q| q.tab.as_deref()) == Some("written") {
            Tab::Written
        } else {
            Tab::Voted
        },
        // Only a Project that exists filters; anything else shows them all.
        project: query
            .and_then(|q| q.project.as_deref())
            .filter(|slug| projects.iter().any(|p| p.slug == *slug))
            .map(str::to_owned),
        grouped: query.and_then(|q| q.group.as_deref()) != Some("none"),
    };
    let written = suggestion::written_list(pool, me.id, choice.project.as_deref()).await?;
    let voted = suggestion::voted_list(pool, me.id, choice.project.as_deref()).await?;
    let groups = match choice.tab {
        Tab::Written => group(&written, &HashMap::new(), choice.grouped),
        Tab::Voted => group(&voted.rows, &voted.vias, choice.grouped),
    };
    let empty = groups.is_empty();
    let may_write = access(cx).await?.may_attempt(WRITE_SUGGESTION);
    let project_slug = choice.project.clone();
    let project_name = project_slug.as_deref().and_then(|slug| {
        projects
            .iter()
            .find(|p| p.slug == slug)
            .map(|p| p.name.clone())
    });
    let (empty_title, empty_text) = empty_text(choice.tab, project_name.as_deref());
    Ok(view! {
        vk_page_header(attrs: attributes! { title="My suggestions" },
            if may_write {
                vk_button(variant: VkButtonVariant::Primary, attrs: attributes! { slot="actions" },
                    <a href=(href!(new_suggestion))>
                        vk_icon(attrs: attributes! { name="plus" size="16" })
                        "Suggest a feature"
                    </a>
                )
            }
        )
        vk_tabs(attrs: attributes! { label="My suggestions" class="mine-tabs" },
            <a href=(mine_url(Tab::Written, project_slug.as_deref(), choice.grouped)) data-count=(written.len().to_string())
                aria-current=((choice.tab == Tab::Written).then_some("page"))>"Written"</a>
            <a href=(mine_url(Tab::Voted, project_slug.as_deref(), choice.grouped)) data-count=(voted.rows.len().to_string())
                aria-current=((choice.tab == Tab::Voted).then_some("page"))>"Voted"</a>
        )
        toolbar(choice: choice.clone(), projects: projects.clone())
        if empty {
            vk_empty(attrs: attributes! { title=(empty_title.as_str()) description=(empty_text.as_str()) },
                vk_icon(attrs: attributes! { slot="icon" name=(if choice.tab == Tab::Voted { "arrow_up" } else { "lightbulb" }) size="24" })
                if choice.tab == Tab::Voted && project_slug.is_none() {
                    vk_button(variant: VkButtonVariant::Secondary, size: VkButtonSize::Sm, attrs: attributes! { slot="actions" },
                        <a href="/">"See the suggestions"</a>
                    )
                }
            )
        } else {
            for (status, rows) in &groups {
                <section class="group" aria-label=(status.map(Status::label))>
                    if let Some(status) = status {
                        <h2 class="group__h">
                            status_badge(status: *status, version: None)
                            <span class="mono">(rows.len().to_string())</span>
                        </h2>
                    }
                    <ul class="slist">
                        for (s, via) in rows {
                            suggestion_row(suggestion: s.clone(), via: via.clone())
                        }
                    </ul>
                </section>
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use sqlx::PgPool;
    use topcoat::router::Router;

    use crate::{
        app::suggestions::tests::write,
        member,
        suggestion::{self, StatusChange},
        testing::{self, clerk_with, signed_in_get},
        vote,
    };

    use super::*;

    fn hub(pool: PgPool) -> Router {
        testing::router_with(
            pool,
            clerk_with(&[
                ("user_mk", "mk", "mk@mail.example"),
                ("user_jo", "jo", "jo@mail.example"),
            ]),
        )
    }

    #[test]
    fn urls_leave_out_the_defaults() {
        assert_eq!(mine_url(Tab::Voted, None, true), "/mine");
        assert_eq!(
            mine_url(Tab::Written, Some("pot"), false),
            "/mine?tab=written&project=pot&group=none"
        );
    }

    #[sqlx::test]
    async fn a_guest_is_sent_to_sign_in(pool: PgPool) {
        let (status, _, location) = {
            let router = hub(pool);
            let request = topcoat::router::request::Request::get("/mine?tab=written")
                .body(topcoat::router::Body::default())
                .unwrap();
            let (status, location, body) = testing::send(&router, request).await;
            (status, body, location)
        };
        assert_eq!(status, 307, "{location:?}");
        assert_eq!(
            location.as_deref(),
            Some("/sign-in?redirect_url=%2Fmine%3Ftab%3Dwritten")
        );
    }

    #[sqlx::test]
    async fn my_suggestions_group_votes_and_show_where_they_count(pool: PgPool) {
        let router = hub(pool.clone());
        for user in ["user_mk", "user_jo"] {
            testing::send(&router, signed_in_get("/", user)).await;
        }
        let mk = member::find_by_clerk_id(&pool, "user_mk")
            .await
            .unwrap()
            .unwrap()
            .id;
        let jo = member::find_by_clerk_id(&pool, "user_jo")
            .await
            .unwrap()
            .unwrap()
            .id;
        let original = write(
            &pool,
            mk,
            "Let the host set the chat window's theme",
            &["clown"],
        )
        .await;
        let copy = write(&pool, mk, "Dark theme for the chat window", &["clown"]).await;
        let planned = write(&pool, mk, "Run Pot stacks on macOS", &["pot"]).await;
        let jos = write(&pool, jo, "Jo's own idea", &["pot"]).await;
        let gone = write(&pool, mk, "Deleted one", &["pot"]).await;
        for id in [copy, planned, gone] {
            vote::give(&pool, id, jo).await.unwrap();
        }
        suggestion::set_status(&pool, copy, mk, &StatusChange::Duplicate { of: original })
            .await
            .unwrap();
        suggestion::set_status(&pool, planned, mk, &StatusChange::Roadmap)
            .await
            .unwrap();
        suggestion::delete(&pool, gone).await.unwrap();

        let (status, _, body) = testing::send(&router, signed_in_get("/mine", "user_jo")).await;
        assert_eq!(status, 200);
        for expected in [
            r#"data-count="1" aria-current="page">Written"#,
            r#"data-count="3" aria-current="page">Voted"#,
            &format!(
                "Your vote for <a class=\"link\" href=\"/suggestions/{copy}\">#{copy} Dark theme for the chat window</a> counts here"
            ),
            "Run Pot stacks on macOS",
        ] {
            let found = body.contains(expected)
                || body.contains(&expected.replace(r#" aria-current="page""#, ""));
            assert!(found, "missing {expected}\n{body}");
        }
        assert!(!body.contains("Deleted one"));
        assert!(!body.contains("Jo's own idea"), "Voted only");
        let (roadmap, open, duplicate) = (
            body.find("aria-label=\"On roadmap\"").unwrap(),
            body.find("aria-label=\"Open\"").unwrap(),
            body.find("aria-label=\"Duplicate\"").unwrap(),
        );
        assert!(roadmap < open && open < duplicate, "grouped in order");
        assert!(
            body.contains(r#"value="revoke""#),
            "jo's vote counts on the original and can be revoked there"
        );

        let (_, _, body) = testing::send(
            &router,
            signed_in_get("/mine?tab=written&project=pot&group=none", "user_jo"),
        )
        .await;
        assert!(
            body.contains("Jo&#39;s own idea") || body.contains("Jo's own idea"),
            "{body}"
        );
        assert!(!body.contains("class=\"group__h\""), "one list");
        assert!(body.contains(&format!("/suggestions/{jos}")));

        let (_, _, body) =
            testing::send(&router, signed_in_get("/mine?project=rig", "user_jo")).await;
        assert!(body.contains("No votes for Rig"), "{body}");
    }
}
