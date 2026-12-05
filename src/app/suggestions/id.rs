//! `/suggestions/{id}`: one Suggestion (design/suggestion.html): its
//! Status note, description, Projects and author; Edit and Delete for whoever
//! may; and for Admins the status panel and the link to its Revisions. The
//! panel posts to this page, so its errors show in place without JavaScript.
//! Comments join the page in H7.

pub mod edit;
pub mod revisions;

use topcoat::{
    Result,
    context::Cx,
    metadata::Metadata,
    router::{
        error::{SeeOther, forbidden, not_found, see_other},
        module_param, page, query_params,
        request::{Bytes, method},
        route,
    },
    view::{Unescaped, View, attributes, component, view},
};

use crate::{
    access::{
        Facts, Operation, can,
        permission::{REVISION, SUGGESTION, SUGGESTION_STATUS},
        require,
    },
    app::suggestions::{READ_SUGGESTIONS, new::pairs},
    components::{
        vk_alert::{VkAlertVariant, vk_alert},
        vk_button::{VkButtonSize, VkButtonVariant, vk_button},
        vk_card::{VkCardVariant, vk_card},
        vk_combobox::{VkComboboxFilter, vk_combobox},
        vk_icon::vk_icon,
        vk_input::vk_input,
        vk_link::vk_link,
        vk_textarea::vk_textarea,
    },
    db::db,
    markdown,
    member::current_member,
    project::FieldErrors,
    suggestion::{self, REASON_MAX, Status, StatusForm, Suggestion, VERSION_MAX},
    ui::suggestion::{
        author, day, home_url, project_tags, status_badge, status_note, suggestion_url, vote_button,
    },
};

module_param!(pub id);

/// Edit a Suggestion: its author (Member grant, Rule `own`) or an Admin.
pub const EDIT_SUGGESTION: Operation = Operation::new("Edit a suggestion", SUGGESTION.update());
/// Delete a Suggestion: its author while it is Open and has no Comments
/// (Rules `own`, `open_without_comments`), or an Admin at any time.
pub const DELETE_SUGGESTION: Operation = Operation::new("Delete a suggestion", SUGGESTION.delete());
/// Set any Status at any time, with its version, reason or original. Admins.
pub const CHANGE_STATUS: Operation =
    Operation::new("Change a suggestion's status", SUGGESTION_STATUS);
/// See a Suggestion's Revisions and Status history. Admins.
pub const READ_REVISIONS: Operation = Operation::new("Read revisions", REVISION.read());

/// The Suggestion this request is about, or 404.
pub async fn current(cx: &Cx) -> Result<Suggestion> {
    let id = id(cx)
        .parse::<i64>()
        .map_err(|_| topcoat::Error::from(not_found()))?;
    suggestion::find(db(cx), id)
        .await?
        .ok_or_else(|| not_found().into())
}

/// What the edit and delete Rules read about `s`.
pub async fn facts(cx: &Cx, s: &Suggestion) -> Result<Facts> {
    Ok(Facts {
        owner: Some(s.author_id),
        open: Some(s.status() == Status::Open),
        comments: Some(suggestion::comment_count(db(cx), s.id).await?),
        ..Facts::default()
    })
}

#[query_params]
pub struct PageQuery {
    pub notice: Option<String>,
}

/// The page title: `#12 Title · SlopKit Community`.
async fn title(cx: &Cx) -> Result<Metadata> {
    let title = match current(cx).await {
        Ok(s) => format!("#{} {} · SlopKit Community", s.id, s.title),
        Err(_) => "Suggestion · SlopKit Community".to_owned(),
    };
    Ok(Metadata::new().title(title))
}

#[page([GET, POST], with(Metadata::from_fn(title)))]
pub async fn suggestion_page(cx: &Cx, body: Bytes) -> Result<impl View> {
    require(cx, READ_SUGGESTIONS, &Facts::default()).await?;
    let s = current(cx).await?;
    let pool = db(cx);

    let mut form = StatusForm::from_suggestion(&s);
    let mut errors = FieldErrors::new();
    if method(cx) == "POST" {
        require(cx, CHANGE_STATUS, &Facts::default()).await?;
        let me = current_member(cx).await?.ok_or_else(forbidden)?;
        form = StatusForm::from_pairs(&pairs(&body));
        match suggestion::check_status(pool, s.id, &form).await? {
            Ok(change) => {
                suggestion::set_status(pool, s.id, me.id, &change).await?;
                return Err(see_other(format!("{}?notice=status", suggestion_url(s.id))).into());
            }
            Err(e) => errors = e,
        }
    }

    let facts = facts(cx, &s).await?;
    let may_edit = can(cx, EDIT_SUGGESTION, &facts).await?;
    let may_delete = can(cx, DELETE_SUGGESTION, &facts).await?;
    let may_status = can(cx, CHANGE_STATUS, &Facts::default()).await?;
    let may_revisions = can(cx, READ_REVISIONS, &Facts::default()).await?;
    let revision_count = if may_revisions {
        suggestion::revision_count(pool, s.id).await?
    } else {
        0
    };
    let notice = match query_params::<PageQuery>(cx)
        .ok()
        .and_then(|q| q.notice.as_deref())
    {
        Some("saved") => Some("Changes saved."),
        Some("status") => Some("Status saved."),
        _ => None,
    };
    let body_html = Unescaped::new_unchecked(markdown::render(&s.body));
    let edited = s.updated_at > s.created_at && revision_count > 0;

    Ok(view! {
        <nav class="crumbs" aria-label="Breadcrumb">
            vk_link(attrs: attributes! { href=(home_url(cx)) }, "Suggestions")
            <span aria-hidden="true">"/"</span>
            <span aria-current="page">(format!("#{}", s.id))</span>
        </nav>
        if let Some(text) = notice {
            vk_alert(variant: VkAlertVariant::Success, attrs: attributes! { class="notice" role="status" }, (text))
        }
        <div class="split">
            <article class="sarticle">
                <div class="shead">
                    vote_button(suggestion: s.clone(), large: true)
                    <div>
                        <h1>(s.title.as_str())</h1>
                        <div class="shead__meta">
                            status_badge(status: s.status(), version: s.shipped_version.clone())
                            project_tags(suggestion: s.clone())
                            <span class="byline">author(suggestion: s.clone(), avatar: true) (format!(", {}", day(s.created_at)))</span>
                            if edited {
                                <span>"edited"</span>
                            }
                        </div>
                    </div>
                </div>
                status_note(suggestion: s.clone())
                <div class="prose">(body_html)</div>
            </article>
            <aside class="side sside">
                vk_card(variant: VkCardVariant::Outlined,
                    <dl class="facts">
                        <div><dt>"Status"</dt><dd>status_badge(status: s.status(), version: s.shipped_version.clone())</dd></div>
                        <div><dt>"Projects"</dt><dd>project_tags(suggestion: s.clone())</dd></div>
                        <div><dt>"Votes"</dt><dd><span class="mono facts__votes">(s.votes.to_string())</span></dd></div>
                        <div><dt>"Written by"</dt><dd><span class="byline">author(suggestion: s.clone(), avatar: true) (format!(", {}", day(s.created_at)))</span></dd></div>
                    </dl>
                    if may_edit || may_delete {
                        <div class="sactions">
                            if may_edit {
                                vk_button(variant: VkButtonVariant::Secondary, size: VkButtonSize::Sm,
                                    <a href=(format!("{}/edit", suggestion_url(s.id)))>
                                        vk_icon(attrs: attributes! { name="edit" size="14" }) "Edit"
                                    </a>
                                )
                            }
                            if may_delete {
                                delete_control(suggestion: s.clone())
                            }
                        </div>
                    }
                )
                if may_status {
                    status_panel(suggestion: s.clone(), form: form, errors: errors, revisions: may_revisions.then_some(revision_count))
                } else if may_revisions {
                    revisions_link(id: s.id, count: revision_count)
                }
            </aside>
        </div>
    })
}

/// Delete, behind a confirmation that works without JavaScript.
#[component]
async fn delete_control(cx: &Cx, suggestion: Suggestion) -> Result<impl View> {
    let mine = current_member(cx)
        .await?
        .is_some_and(|m| m.id == suggestion.author_id);
    Ok(view! {
        <details class="sdelete">
            <summary>vk_icon(attrs: attributes! { name="trash" size="14" }) "Delete"</summary>
            <form method="post" action=(format!("{}/delete", suggestion_url(suggestion.id)))>
                <p>
                    if mine {
                        "It still counts toward your three suggestions."
                    } else {
                        "It disappears from every list. Its Revisions and Votes stay."
                    }
                </p>
                vk_button(variant: VkButtonVariant::Danger, size: VkButtonSize::Sm,
                    <button type="submit">"Delete suggestion"</button>
                )
            </form>
        </details>
    })
}

#[component]
async fn revisions_link(cx: &Cx, id: i64, count: i64) -> Result<impl View> {
    Ok(view! {
        <a class="link srevisions" href=(format!("{}/revisions", suggestion_url(id)))>
            vk_icon(attrs: attributes! { name="history" size="14" })
            (format!("Revisions ({count})"))
        </a>
    })
}

/// The Admin status panel (design/suggestion.html, states.html): Status
/// radios, then the version, reason or original the chosen one needs.
/// Without JavaScript every detail field shows; with `:has()` only the one
/// for the chosen Status does.
#[component]
async fn status_panel(
    cx: &Cx,
    suggestion: Suggestion,
    form: StatusForm,
    errors: FieldErrors,
    revisions: Option<i64>,
) -> Result<impl View> {
    let s = suggestion;
    let current = s.status();
    let e_status = errors.get("status").cloned();
    let e_version = errors.get("version").cloned();
    let e_reason = errors.get("reason").cloned();
    let e_original = errors.get("original").cloned();
    Ok(view! {
        vk_card(variant: VkCardVariant::Outlined, attrs: attributes! { class="admin-panel" },
            <div class="admin-panel__head">
                <h2 id="status-h">"Status"</h2>
                <span class="admin-panel__tag">"Admin"</span>
            </div>
            if current == Status::Duplicate {
                <form method="post" class="admin-panel__unmark">
                    <input type="hidden" name="status" value="open">
                    <p class="muted">"Unmarking sets it back to Open; its Votes count here again."</p>
                    vk_button(variant: VkButtonVariant::Secondary, size: VkButtonSize::Sm,
                        <button type="submit">vk_icon(attrs: attributes! { name="copy" size="14" }) "Unmark duplicate"</button>
                    )
                </form>
            }
            <form method="post" class="status-form" aria-labelledby="status-h" novalidate=(true)>
                if !errors.is_empty() {
                    vk_alert(variant: VkAlertVariant::Danger, attrs: attributes! { role="alert" },
                        (e_status.clone().unwrap_or_else(|| "Fill in what this Status needs.".into()))
                    )
                }
                <fieldset class="radios">
                    <legend class="sr">"Status"</legend>
                    for status in Status::ALL {
                        <label class="radio">
                            <input type="radio" name="status" value=(status.as_str()) checked=(form.status == status.as_str())>
                            vk_icon(attrs: attributes! { name=(status.icon()) size="14" })
                            (status.label())
                            if status == current {
                                <span class="radio__now">"now"</span>
                            }
                        </label>
                    }
                </fieldset>
                <div class="status-form__detail status-form__detail--shipped">
                    vk_input(attrs: attributes! { error=(e_version.as_deref()) },
                        <label slot="label" for="st-version">"Shipped in version"</label>
                        <input id="st-version" name="version" class="mono" value=(form.version.as_str())
                            maxlength=(VERSION_MAX.to_string()) placeholder="0.4.0" autocomplete="off">
                    )
                </div>
                <div class="status-form__detail status-form__detail--rejected">
                    vk_textarea(attrs: attributes! { error=(e_reason.as_deref()) hint="Shown at the top of the suggestion." },
                        <label slot="label" for="st-reason">"Reason"</label>
                        <textarea id="st-reason" name="reason" rows="3" maxlength=(REASON_MAX.to_string())>(form.reason.as_str())</textarea>
                    )
                </div>
                <div class="status-form__detail status-form__detail--duplicate">
                    original_picker(suggestion: s.clone(), original: form.original.clone(), error: e_original)
                </div>
                vk_button(variant: VkButtonVariant::Primary, attrs: attributes! { block=(true) },
                    <button type="submit">
                        <span class="status-form__verb status-form__verb--any">"Save status"</span>
                        <span class="status-form__verb status-form__verb--open">"Set to Open"</span>
                        <span class="status-form__verb status-form__verb--roadmap">"Put on roadmap"</span>
                        <span class="status-form__verb status-form__verb--shipped">"Mark as shipped"</span>
                        <span class="status-form__verb status-form__verb--duplicate">"Mark as duplicate"</span>
                        <span class="status-form__verb status-form__verb--rejected">"Reject suggestion"</span>
                    </button>
                )
            </form>
            if let Some(count) = revisions {
                revisions_link(id: s.id, count: count)
            }
        )
    })
}

/// The Duplicate picker: an inline `vk-combobox` that searches as the
/// Admin types (number in mono, then the title), over a native `<select>`
/// of the first 100 candidates for use without JavaScript.
#[component]
async fn original_picker(
    cx: &Cx,
    suggestion: Suggestion,
    original: String,
    error: Option<String>,
) -> Result<impl View> {
    let s = suggestion;
    let candidates = suggestion::originals(db(cx), s.id, "", 100).await?;
    let original_id = original.parse::<i64>().ok();
    // Keep the chosen original listed even when it is not among the first 100.
    let chosen = match original_id {
        Some(id) if !candidates.iter().any(|h| h.id == id) => {
            suggestion::find(db(cx), id).await?.map(|o| (o.id, o.title))
        }
        _ => None,
    };
    Ok(view! {
        vk_combobox(inline: true, filter: VkComboboxFilter::Remote, attrs: attributes! {
            label="Original suggestion"
            placeholder="Search by title or #number"
            value=(original_id.map(|id| id.to_string()))
            data-search=(format!("/suggestions/originals?except={}", s.id))
        },
            <select name="original" aria-label="Original suggestion">
                <option value="" selected=(original_id.is_none())></option>
                if let Some((id, title)) = &chosen {
                    <option value=(id.to_string()) data-meta=(format!("#{id}")) selected=(true)>(title.as_str())</option>
                }
                for h in &candidates {
                    <option value=(h.id.to_string()) data-meta=(format!("#{}", h.id)) selected=(original_id == Some(h.id))>(h.title.as_str())</option>
                }
            </select>
        )
        if let Some(error) = &error {
            <p class="field-error" role="alert">(error.as_str())</p>
        }
        <p class="hint">(format!("Its {} Votes count toward the original. A Member who voted for both counts once.", s.votes))</p>
    })
}

/// Deletes the Suggestion and returns to the list.
#[route(POST "./delete")]
pub async fn delete(cx: &Cx) -> Result<SeeOther> {
    let s = current(cx).await?;
    let facts = facts(cx, &s).await?;
    require(cx, DELETE_SUGGESTION, &facts).await?;
    suggestion::delete(db(cx), s.id).await?;
    Ok(see_other(format!("{}?notice=deleted", home_url(cx))))
}

#[cfg(test)]
mod tests {
    use sqlx::PgPool;
    use topcoat::router::Router;

    use crate::{
        app::suggestions::tests::write,
        member,
        suggestion::{self, Status, StatusChange},
        testing::{self, ADMIN_EMAIL, clerk_with, signed_in_get, signed_in_post},
    };

    fn hub(pool: PgPool) -> Router {
        testing::router_with(
            pool,
            clerk_with(&[
                ("user_mk", "mk", "mk@mail.example"),
                ("user_jo", "jo", "jo@mail.example"),
                ("user_admin", "boss", ADMIN_EMAIL),
            ]),
        )
    }

    /// Signs everyone in once, then writes a Suggestion by mk.
    async fn setup(pool: &PgPool, router: &Router) -> i64 {
        for user in ["user_mk", "user_jo", "user_admin"] {
            testing::send(router, signed_in_get("/", user)).await;
        }
        let mk = member::find_by_clerk_id(pool, "user_mk")
            .await
            .unwrap()
            .unwrap();
        write(pool, mk.id, "Run Pot stacks on macOS", &["pot"]).await
    }

    async fn admin_id(pool: &PgPool) -> uuid::Uuid {
        member::find_by_clerk_id(pool, "user_admin")
            .await
            .unwrap()
            .unwrap()
            .id
    }

    #[sqlx::test]
    async fn anyone_reads_a_suggestion_with_its_markdown_rendered(pool: PgPool) {
        let router = hub(pool.clone());
        let id = setup(&pool, &router).await;
        let (status, body) = testing::get(&router, &format!("/suggestions/{id}")).await;
        assert_eq!(status, 200);
        assert!(body.contains("<h1>Run Pot stacks on macOS</h1>"));
        assert!(body.contains("Because <strong>it</strong> would help."));
        assert!(body.contains("<b>Open.</b>"));
        assert!(!body.contains("Delete"), "a Guest deletes nothing");
        assert!(!body.contains("admin-panel"), "a Guest has no status panel");
        let (status, _) = testing::get(&router, "/suggestions/999").await;
        assert_eq!(status, 404);
        let (status, _) = testing::get(&router, "/suggestions/abc").await;
        assert_eq!(status, 404);
    }

    #[sqlx::test]
    async fn a_deleted_author_is_shown_as_such(pool: PgPool) {
        let router = hub(pool.clone());
        let id = setup(&pool, &router).await;
        member::mark_deleted(&pool, "user_mk").await.unwrap();
        let (_, body) = testing::get(&router, &format!("/suggestions/{id}")).await;
        assert!(body.contains("deleted Member"), "{body}");
        assert!(!body.contains(">mk<"));
    }

    #[sqlx::test]
    async fn the_author_deletes_while_open_and_it_still_counts(pool: PgPool) {
        let router = hub(pool.clone());
        let id = setup(&pool, &router).await;
        let (_, _, page) = testing::send(
            &router,
            signed_in_get(&format!("/suggestions/{id}"), "user_mk"),
        )
        .await;
        assert!(page.contains("Delete suggestion"));

        let (status, _, _) = testing::send(
            &router,
            signed_in_post(&format!("/suggestions/{id}/delete"), "user_jo", &[]),
        )
        .await;
        assert_eq!(status, 403, "not the author");

        let (status, location, _) = testing::send(
            &router,
            signed_in_post(&format!("/suggestions/{id}/delete"), "user_mk", &[]),
        )
        .await;
        assert_eq!(
            (status, location.as_deref()),
            (303, Some("/?notice=deleted"))
        );
        let (status, _) = testing::get(&router, &format!("/suggestions/{id}")).await;
        assert_eq!(status, 404);
        let mk = member::find_by_clerk_id(&pool, "user_mk")
            .await
            .unwrap()
            .unwrap();
        assert_eq!(suggestion::written_by(&pool, mk.id).await.unwrap(), 1);
    }

    #[sqlx::test]
    async fn the_author_cannot_delete_once_it_left_open_but_an_admin_can(pool: PgPool) {
        let router = hub(pool.clone());
        let id = setup(&pool, &router).await;
        suggestion::set_status(&pool, id, admin_id(&pool).await, &StatusChange::Roadmap)
            .await
            .unwrap();
        let (_, _, page) = testing::send(
            &router,
            signed_in_get(&format!("/suggestions/{id}"), "user_mk"),
        )
        .await;
        assert!(!page.contains("Delete suggestion"));
        assert!(page.contains("/edit"), "the author still edits");
        let (status, _, _) = testing::send(
            &router,
            signed_in_post(&format!("/suggestions/{id}/delete"), "user_mk", &[]),
        )
        .await;
        assert_eq!(status, 403);
        let (status, _, _) = testing::send(
            &router,
            signed_in_post(&format!("/suggestions/{id}/delete"), "user_admin", &[]),
        )
        .await;
        assert_eq!(status, 303);
    }

    #[sqlx::test]
    async fn only_an_admin_sets_the_status(pool: PgPool) {
        let router = hub(pool.clone());
        let id = setup(&pool, &router).await;
        let url = format!("/suggestions/{id}");
        let (status, _, _) = testing::send(
            &router,
            signed_in_post(&url, "user_mk", &[("status", "roadmap")]),
        )
        .await;
        assert_eq!(status, 403);
        let (status, location, _) = testing::send(
            &router,
            signed_in_post(&url, "user_admin", &[("status", "roadmap")]),
        )
        .await;
        assert_eq!(
            (status, location),
            (303, Some(format!("{url}?notice=status")))
        );
        let s = suggestion::find(&pool, id).await.unwrap().unwrap();
        assert_eq!(s.status(), Status::Roadmap);
    }

    #[sqlx::test]
    async fn status_errors_show_in_the_panel(pool: PgPool) {
        let router = hub(pool.clone());
        let id = setup(&pool, &router).await;
        let url = format!("/suggestions/{id}");
        let (status, _, body) = testing::send(
            &router,
            signed_in_post(
                &url,
                "user_admin",
                &[("status", "shipped"), ("version", "")],
            ),
        )
        .await;
        assert_eq!(status, 200);
        assert!(body.contains("Say which version shipped it."), "{body}");
        assert!(
            body.contains(r#"value="shipped" checked"#),
            "keeps the choice"
        );
        let (_, _, body) = testing::send(
            &router,
            signed_in_post(
                &url,
                "user_admin",
                &[("status", "duplicate"), ("original", &id.to_string())],
            ),
        )
        .await;
        assert!(body.contains("cannot be a duplicate of itself"));
    }

    #[sqlx::test]
    async fn a_duplicate_links_its_original_and_can_be_unmarked(pool: PgPool) {
        let router = hub(pool.clone());
        let dup = setup(&pool, &router).await;
        let mk = member::find_by_clerk_id(&pool, "user_mk")
            .await
            .unwrap()
            .unwrap();
        let original = write(&pool, mk.id, "Test Pot on macOS in CI", &["pot"]).await;
        let url = format!("/suggestions/{dup}");
        let (status, _, _) = testing::send(
            &router,
            signed_in_post(
                &url,
                "user_admin",
                &[
                    ("status", "duplicate"),
                    ("original", &format!("#{original}")),
                ],
            ),
        )
        .await;
        assert_eq!(status, 303);
        let (_, _, body) = testing::send(&router, signed_in_get(&url, "user_admin")).await;
        assert!(
            body.contains(&format!("#{original} Test Pot on macOS in CI")),
            "{body}"
        );
        assert!(body.contains("Unmark duplicate"));
        let (_, home) = testing::get(&router, "/").await;
        assert!(
            home.contains(&format!(
                r#"of <a class="link" href="/suggestions/{original}""#
            )),
            "{home}"
        );

        testing::send(
            &router,
            signed_in_post(&url, "user_admin", &[("status", "open")]),
        )
        .await;
        let s = suggestion::find(&pool, dup).await.unwrap().unwrap();
        assert_eq!((s.status(), s.duplicate_of), (Status::Open, None));
    }

    #[sqlx::test]
    async fn the_admin_panel_lists_originals_but_not_itself(pool: PgPool) {
        let router = hub(pool.clone());
        let id = setup(&pool, &router).await;
        let mk = member::find_by_clerk_id(&pool, "user_mk")
            .await
            .unwrap()
            .unwrap();
        let other = write(&pool, mk.id, "Another idea", &["rig"]).await;
        let (_, _, body) = testing::send(
            &router,
            signed_in_get(&format!("/suggestions/{id}"), "user_admin"),
        )
        .await;
        assert!(
            body.contains(&format!(
                r##"<option value="{other}" data-meta="#{other}""##
            )),
            "{body}"
        );
        assert!(!body.contains(&format!(r#"<option value="{id}""#)));
        assert!(body.contains("Revisions (0)"));

        let (status, _, json) = testing::send(
            &router,
            signed_in_get(
                &format!("/suggestions/originals?q=another&except={id}"),
                "user_admin",
            ),
        )
        .await;
        assert_eq!(status, 200);
        assert!(
            json.contains(&format!(
                r##"{{"value":"{other}","meta":"#{other}","label":"Another idea"}}"##
            )),
            "{json}"
        );
    }
}
