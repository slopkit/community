//! `/suggestions/…`: writing (`new`), each Suggestion's page with editing
//! and Revisions (`id`), the list every list page shares, and two small JSON
//! endpoints: similar-title hints for the write form and the Duplicate
//! picker's search.

pub mod id;
pub mod new;

use serde::Serialize;
use topcoat::{
    Result,
    context::Cx,
    router::{content::Json, query_params, route},
    view::{View, attributes, component, view},
};

use crate::{
    access::{Facts, Operation, permission::SUGGESTION, require},
    app::suggestions::id::CHANGE_STATUS,
    components::{
        vk_button::{VkButtonSize, VkButtonVariant, vk_button},
        vk_empty::vk_empty,
        vk_icon::vk_icon,
        vk_segmented::vk_segmented,
        vk_select::vk_select,
    },
    db::db,
    project,
    suggestion::{self, Filter, Sort, Status, Suggestion},
    ui::suggestion::{list_url, suggestion_row},
};

/// See the lists, the Roadmap and a Suggestion's page.
pub const READ_SUGGESTIONS: Operation = Operation::new("Read suggestions", SUGGESTION.read());

/// How many rows a list shows at first, and how many more each step.
pub const PAGE: i64 = 20;

/// The choices of a list, from its query string.
#[query_params]
pub struct ListQuery {
    pub sort: Option<String>,
    pub status: Option<String>,
    pub project: Option<String>,
    pub show: Option<i64>,
    pub notice: Option<String>,
}

/// The filter and the number of rows `ListQuery` asks for. `project` fixes
/// the Project (on a Project's page).
pub fn filter_from(cx: &Cx, project: Option<&str>) -> (Filter, i64) {
    let query = query_params::<ListQuery>(cx).ok();
    let filter = Filter {
        status: query
            .and_then(|q| q.status.as_deref())
            .and_then(Status::parse),
        project: project.map(str::to_owned).or_else(|| {
            query
                .and_then(|q| q.project.clone())
                .filter(|p| !p.is_empty())
        }),
        sort: Sort::parse(query.and_then(|q| q.sort.as_deref()).unwrap_or("top")),
    };
    let show = query
        .and_then(|q| q.show)
        .unwrap_or(PAGE)
        .clamp(PAGE, 10 * PAGE);
    (filter, show)
}

/// The toolbar (Top or New, Status, Project) over the rows, and a link to
/// show more. Without JavaScript the filters apply with their button.
#[component]
pub async fn suggestion_list(
    cx: &Cx,
    base: String,
    filter: Filter,
    show: i64,
    pick_project: bool,
    title: Option<String>,
    // Where "Suggest a feature" leads from an empty list, for whoever may write.
    write_url: Option<String>,
) -> Result<impl View> {
    let pool = db(cx);
    let (rows, total): (Vec<Suggestion>, i64) = suggestion::list(pool, &filter, show).await?;
    let projects = if pick_project {
        project::list(pool).await?
    } else {
        Vec::new()
    };
    let sort = if filter.sort == Sort::New {
        "new"
    } else {
        "top"
    };
    let project = if pick_project {
        filter.project.clone()
    } else {
        None
    };
    let more = list_url(&base, filter.status, project.as_deref(), sort);
    let more = format!(
        "{more}{}show={}",
        if more.contains('?') { '&' } else { '?' },
        show + PAGE
    );
    let filtered = filter.status.is_some() || project.is_some();
    Ok(view! {
        <form method="get" action=(base.as_str()) class="toolbar" data-autosubmit=(true)>
            if let Some(title) = &title {
                <h2>(title.as_str())</h2>
            }
            vk_segmented(attrs: attributes! { label="Sort" },
                <a href=(list_url(&base, filter.status, project.as_deref(), "top")) aria-current=((sort == "top").then_some("page"))>"Top"</a>
                <a href=(list_url(&base, filter.status, project.as_deref(), "new")) aria-current=((sort == "new").then_some("page"))>"New"</a>
            )
            if sort == "new" {
                <input type="hidden" name="sort" value="new">
            }
            <span class="toolbar__grow"></span>
            vk_select(attrs: attributes! { class="toolbar__select" },
                <label slot="label" class="sr" for="f-status">"Status"</label>
                <select id="f-status" name="status">
                    <option value="" selected=(filter.status.is_none())>"All statuses"</option>
                    for status in Status::ALL {
                        <option value=(status.as_str()) selected=(filter.status == Some(status))>(status.label())</option>
                    }
                </select>
            )
            if pick_project {
                vk_select(attrs: attributes! { class="toolbar__select" },
                    <label slot="label" class="sr" for="f-project">"Project"</label>
                    <select id="f-project" name="project">
                        <option value="" selected=(project.is_none())>"All projects"</option>
                        for p in &projects {
                            <option value=(p.slug.as_str()) selected=(project.as_deref() == Some(p.slug.as_str()))>(p.name.as_str())</option>
                        }
                    </select>
                )
            }
            <noscript>
                vk_button(variant: VkButtonVariant::Secondary, size: VkButtonSize::Sm,
                    <button type="submit">"Filter"</button>
                )
            </noscript>
        </form>
        if rows.is_empty() {
            empty_list(clear: list_url(&base, None, None, sort), filtered: filtered, write_url: write_url)
        } else {
            <ul class="slist">
                for s in &rows {
                    suggestion_row(suggestion: s.clone())
                }
            </ul>
            <div class="listfoot">
                <span>(format!("Showing {} of {total}", rows.len()))</span>
                if total > show {
                    vk_button(variant: VkButtonVariant::Secondary, size: VkButtonSize::Sm,
                        <a href=(more.as_str())>(format!("Show the next {}", PAGE.min(total - show)))</a>
                    )
                }
            </div>
        }
    })
}

/// What an empty list says: how to widen a filter, or, on a fresh install,
/// how to write the first Suggestion.
#[component]
async fn empty_list(
    cx: &Cx,
    clear: String,
    filtered: bool,
    write_url: Option<String>,
) -> Result<impl View> {
    Ok(view! {
        if filtered {
            vk_empty(attrs: attributes! {
                title="No suggestions match"
                description="Nothing here has that Status or Project yet. Try another, or see them all."
            },
                vk_icon(attrs: attributes! { slot="icon" name="lightbulb" size="24" })
                vk_button(variant: VkButtonVariant::Secondary, size: VkButtonSize::Sm, attrs: attributes! { slot="actions" },
                    <a href=(clear.as_str())>"Show all suggestions"</a>
                )
            )
        } else {
            vk_empty(attrs: attributes! {
                title="No suggestions yet"
                description="Ask for the change you miss in a SlopKit tool. Members vote, and the most wanted goes on the roadmap."
            },
                vk_icon(attrs: attributes! { slot="icon" name="lightbulb" size="24" })
                if let Some(url) = &write_url {
                    vk_button(variant: VkButtonVariant::Primary, size: VkButtonSize::Sm, attrs: attributes! { slot="actions" },
                        <a href=(url.as_str())>
                            vk_icon(attrs: attributes! { name="plus" size="16" })
                            "Suggest a feature"
                        </a>
                    )
                }
            )
        }
    })
}

#[query_params]
pub struct SearchQuery {
    pub q: Option<String>,
    /// A Suggestion to leave out: the one being edited, or the Duplicate.
    pub except: Option<i64>,
}

/// A similar Suggestion, for the hints under the title field.
#[derive(Serialize)]
pub struct SimilarHint {
    id: i64,
    title: String,
    status: &'static str,
    label: &'static str,
    icon: &'static str,
    votes: i64,
    url: String,
}

/// `GET /suggestions/similar?q=…`: Suggestions whose titles share words
/// with `q`, best first. The write form calls it while the title is typed.
#[route(GET "./similar")]
pub async fn similar(cx: &Cx) -> Result<Json<Vec<SimilarHint>>> {
    require(cx, READ_SUGGESTIONS, &Facts::default()).await?;
    let query = query_params::<SearchQuery>(cx).ok();
    let text = query.and_then(|q| q.q.clone()).unwrap_or_default();
    let except = query.and_then(|q| q.except);
    let hints = suggestion::similar(db(cx), &text, except).await?;
    Ok(Json(
        hints
            .into_iter()
            .map(|h| {
                let status = Status::parse(&h.status).unwrap_or(Status::Open);
                SimilarHint {
                    url: crate::ui::suggestion::suggestion_url(h.id),
                    id: h.id,
                    title: h.title,
                    status: status.as_str(),
                    label: status.label(),
                    icon: status.icon(),
                    votes: h.votes,
                }
            })
            .collect(),
    ))
}

/// An option of the Duplicate picker (`vk-combobox`).
#[derive(Serialize)]
pub struct PickerOption {
    value: String,
    meta: String,
    label: String,
}

/// `GET /suggestions/originals?q=…&except=12`: Suggestions that can be the
/// original of Duplicate `except`. Admins only.
#[route(GET "./originals")]
pub async fn originals(cx: &Cx) -> Result<Json<Vec<PickerOption>>> {
    require(cx, CHANGE_STATUS, &Facts::default()).await?;
    let query = query_params::<SearchQuery>(cx).ok();
    let text = query.and_then(|q| q.q.clone()).unwrap_or_default();
    let of = query.and_then(|q| q.except).unwrap_or_default();
    let hints = suggestion::originals(db(cx), of, &text, 8).await?;
    Ok(Json(
        hints
            .into_iter()
            .map(|h| PickerOption {
                value: h.id.to_string(),
                meta: format!("#{}", h.id),
                label: h.title,
            })
            .collect(),
    ))
}

#[cfg(test)]
pub(crate) mod tests {
    use sqlx::PgPool;
    use uuid::Uuid;

    use crate::{
        suggestion::{self, Draft},
        testing,
    };

    /// Writes a Suggestion about `projects` by the Member `member_id`.
    pub(crate) async fn write(
        pool: &PgPool,
        member_id: Uuid,
        title: &str,
        projects: &[&str],
    ) -> i64 {
        let draft = Draft {
            title: title.into(),
            body: "Because **it** would help.".into(),
            projects: projects.iter().map(|p| (*p).to_owned()).collect(),
        };
        let valid = suggestion::check(pool, &draft).await.unwrap().unwrap();
        suggestion::create(pool, member_id, &valid, |_| true)
            .await
            .unwrap()
            .unwrap()
    }

    /// A Member row for tests that do not sign in.
    pub(crate) async fn member(pool: &PgPool, name: &str) -> Uuid {
        sqlx::query_scalar(
            "INSERT INTO members (clerk_user_id, username) VALUES ($1, $1) RETURNING id",
        )
        .bind(name)
        .fetch_one(pool)
        .await
        .unwrap()
    }

    #[sqlx::test]
    async fn the_front_page_lists_filters_and_sorts(pool: PgPool) {
        let mk = member(&pool, "mk").await;
        let pot = write(&pool, mk, "Run Pot stacks on macOS", &["pot"]).await;
        let rig = write(&pool, mk, "Resume the agent's own session", &["rig"]).await;
        let router = testing::router(pool);

        let (status, body) = testing::get(&router, "/").await;
        assert_eq!(status, 200);
        for expected in [
            "Run Pot stacks on macOS",
            "Resume the agent's own session",
            &format!(r#"href="/suggestions/{pot}""#),
            r#"href="/projects/pot""#,
            "Because it would help.",
            "Showing 2 of 2",
            r#"icon="lightbulb""#,
        ] {
            assert!(body.contains(expected), "missing {expected}");
        }

        let (_, body) = testing::get(&router, "/?project=rig").await;
        assert!(body.contains(&format!("/suggestions/{rig}")));
        assert!(!body.contains(&format!("/suggestions/{pot}\"")));

        let (_, body) = testing::get(&router, "/?sort=new").await;
        let (first, second) = (
            body.find(&format!("/suggestions/{rig}\"")).unwrap(),
            body.find(&format!("/suggestions/{pot}\"")).unwrap(),
        );
        assert!(first < second, "newest first");

        let (_, body) = testing::get(&router, "/?status=shipped").await;
        assert!(body.contains("No suggestions match"));
    }

    #[sqlx::test]
    async fn similar_titles_come_back_as_json(pool: PgPool) {
        let mk = member(&pool, "mk").await;
        let id = write(
            &pool,
            mk,
            "Show a CPU profile next to its trace",
            &["stalker"],
        )
        .await;
        let router = testing::router(pool);
        let (status, body) = testing::get(&router, "/suggestions/similar?q=cpu%20prof").await;
        assert_eq!(status, 200);
        assert!(body.contains(&format!(r#""id":{id}"#)), "{body}");
        assert!(body.contains(r#""icon":"lightbulb""#), "{body}");
        let (_, body) =
            testing::get(&router, &format!("/suggestions/similar?q=cpu&except={id}")).await;
        assert_eq!(body, "[]");
    }

    /// The Roles as seeded, against every Suggestion Operation.
    #[sqlx::test]
    async fn the_seeded_roles_grant_the_suggestion_operations(pool: PgPool) {
        use crate::{
            access::{Access, Facts, role},
            app::suggestions::{
                READ_SUGGESTIONS,
                id::{CHANGE_STATUS, DELETE_SUGGESTION, EDIT_SUGGESTION, READ_REVISIONS},
                new::{WRITE_SUGGESTION, written},
            },
        };
        let me = member(&pool, "me").await;
        let them = member(&pool, "them").await;
        let access = |roles: &'static [&'static str]| {
            let pool = pool.clone();
            async move {
                for key in roles {
                    let role = role::by_key(&pool, key).await.unwrap().unwrap();
                    role::assign(&pool, me, role.id).await.unwrap();
                }
                Access::new(Some(me), role::grants_for(&pool, Some(me)).await.unwrap())
            }
        };
        let facts = |owner, open, comments| Facts {
            owner: Some(owner),
            open: Some(open),
            comments: Some(comments),
            ..Facts::default()
        };
        let none = Facts::default();

        let guest = Access::new(None, role::grants_for(&pool, None).await.unwrap());
        assert!(guest.allows(READ_SUGGESTIONS, &none));
        assert!(!guest.allows(WRITE_SUGGESTION, &written(0)));
        assert!(!guest.allows(EDIT_SUGGESTION, &facts(me, true, 0)));
        assert!(!guest.allows(DELETE_SUGGESTION, &facts(me, true, 0)));
        assert!(!guest.allows(CHANGE_STATUS, &none));
        assert!(!guest.allows(READ_REVISIONS, &none));

        let member = access(&[]).await;
        assert!(member.allows(READ_SUGGESTIONS, &none));
        assert!(member.allows(WRITE_SUGGESTION, &written(2)));
        assert!(!member.allows(WRITE_SUGGESTION, &written(3)), "the cap");
        assert!(
            member.allows(EDIT_SUGGESTION, &facts(me, false, 4)),
            "own, any Status"
        );
        assert!(!member.allows(EDIT_SUGGESTION, &facts(them, true, 0)));
        assert!(member.allows(DELETE_SUGGESTION, &facts(me, true, 0)));
        assert!(
            !member.allows(DELETE_SUGGESTION, &facts(me, false, 0)),
            "not Open"
        );
        assert!(
            !member.allows(DELETE_SUGGESTION, &facts(me, true, 1)),
            "has a Comment"
        );
        assert!(!member.allows(DELETE_SUGGESTION, &facts(them, true, 0)));
        assert!(!member.allows(CHANGE_STATUS, &none));
        assert!(!member.allows(READ_REVISIONS, &none));

        let contributor = access(&["contributor"]).await;
        assert!(contributor.allows(WRITE_SUGGESTION, &written(40)));
        assert!(!contributor.allows(CHANGE_STATUS, &none));
        assert!(!contributor.allows(DELETE_SUGGESTION, &facts(them, true, 0)));

        let admin = access(&["admin"]).await;
        assert!(admin.allows(WRITE_SUGGESTION, &written(40)));
        assert!(admin.allows(EDIT_SUGGESTION, &facts(them, false, 9)));
        assert!(admin.allows(DELETE_SUGGESTION, &facts(them, false, 9)));
        assert!(admin.allows(CHANGE_STATUS, &none));
        assert!(admin.allows(READ_REVISIONS, &none));
    }

    #[sqlx::test]
    async fn only_admins_search_for_originals(pool: PgPool) {
        let router = testing::router(pool);
        let (status, _) = testing::get(&router, "/suggestions/originals?q=x&except=1").await;
        assert_ne!(status, 200);
    }
}
