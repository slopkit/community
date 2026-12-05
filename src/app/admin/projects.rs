//! `/admin/projects`: the list Members pick from, its order, and each
//! Project's fields (design/admin-projects.html). The table reorders by
//! dragging (`vk-sortable`), or with Up and Down buttons without JavaScript.
//! The form beside it adds a Project, or edits the one picked with `?edit=`.

use std::collections::HashMap;

use topcoat::{
    Result,
    context::Cx,
    metadata::Metadata,
    router::{
        content::Form,
        error::{SeeOther, bad_request, see_other},
        href, page,
        request::{Bytes, method},
        route,
    },
    view::{View, attributes, view},
};
use uuid::Uuid;

use crate::{
    access::{Facts, Operation, access, permission::PROJECT, require},
    app::admin::admin_nav,
    components::{
        vk_alert::{VkAlertVariant, vk_alert},
        vk_button::{VkButtonSize, VkButtonVariant, vk_button},
        vk_icon::vk_icon,
        vk_input::vk_input,
        vk_page_header::vk_page_header,
        vk_select::vk_select,
        vk_sortable::vk_sortable,
        vk_table::vk_table,
        vk_textarea::vk_textarea,
    },
    db::db,
    project::{
        self, ChangelogSource, FieldErrors, Project, ProjectError, ProjectForm, SaveError, Stage,
    },
    ui::project::{project_logo, stage_badge},
};

/// Change a Project's fields and the order of the list.
pub const MANAGE_PROJECTS: Operation = Operation::new("Edit projects", PROJECT.update());
pub const ADD_PROJECT: Operation = Operation::new("Add a project", PROJECT.create());
pub const DELETE_PROJECT: Operation = Operation::new("Delete a project", PROJECT.delete());

/// What the form beside the table holds.
#[derive(Clone)]
struct Panel {
    /// The Project being edited; `None` adds a new one.
    editing: Option<Project>,
    form: ProjectForm,
    errors: FieldErrors,
}

#[page([GET, POST], with(Metadata::new().title("Projects · Admin · SlopKit Community")))]
pub async fn admin_projects(
    cx: &Cx,
    Form(fields): Form<HashMap<String, String>>,
) -> Result<impl View> {
    require(cx, MANAGE_PROJECTS, &Facts::default()).await?;
    let pool = db(cx);
    let panel = if method(cx) == "POST" {
        save(cx, &fields).await?
    } else {
        match fields.get("edit") {
            Some(slug) => match project::find_by_slug(pool, slug).await? {
                Some(p) => Panel {
                    form: ProjectForm::from_project(&p),
                    editing: Some(p),
                    errors: FieldErrors::new(),
                },
                None => blank(),
            },
            None => blank(),
        }
    };
    let notice = fields.get("notice").and_then(|code| match code.as_str() {
        "saved" => Some((VkAlertVariant::Success, "Project saved.")),
        "deleted" => Some((VkAlertVariant::Success, "Project deleted.")),
        "other_stays" => Some((
            VkAlertVariant::Warning,
            "Other always exists, so it cannot be deleted.",
        )),
        _ => None,
    });
    let all = project::list(pool).await?;
    let may_add = access(cx).await?.may_attempt(ADD_PROJECT);
    let may_delete = access(cx).await?.may_attempt(DELETE_PROJECT);

    Ok(view! {
        vk_page_header(attrs: attributes! {
            title="Projects"
            description="The list Members pick from when they write a suggestion. Drag to change the order."
        },
            if may_add && panel.editing.is_some() {
                vk_button(variant: VkButtonVariant::Secondary, attrs: attributes! { slot="actions" },
                    <a href=(href!(admin_projects))>
                        vk_icon(attrs: attributes! { name="plus" size="16" })
                        "Add a project"
                    </a>
                )
            }
        )
        admin_nav()
        if let Some((variant, text)) = notice {
            vk_alert(variant: variant, attrs: attributes! { class="notice" role="status" }, (text))
        }
        <div class="split-edit">
            project_table(all: all.clone(), editing: panel.editing.as_ref().map(|p| p.id))
            project_panel(panel: panel.clone(), may_add: may_add, may_delete: may_delete)
        </div>
    })
}

/// The Projects in order, each with Move and Edit; dragging posts the order.
#[topcoat::view::component]
async fn project_table(cx: &Cx, all: Vec<Project>, editing: Option<Uuid>) -> Result<impl View> {
    Ok(view! {
        <form method="post" action=(href!(order)) class="order-form">
            vk_sortable(auto_submit: true, attrs: attributes! { label="project" },
                vk_table(stack_sm: true,
                    <table class="ptable">
                        <thead>
                            <tr>
                                <th></th>
                                <th>"Project"</th>
                                <th>"Stage"</th>
                                <th>"Repository"</th>
                                <th>"Room"</th>
                                <th data-sort-fallback=(true)></th>
                                <th></th>
                            </tr>
                        </thead>
                        <tbody>
                            for p in &all {
                                <tr data-label=(p.name.as_str())
                                    data-sort-locked=(p.is_other())
                                    aria-current=((editing == Some(p.id)).then_some("true"))>
                                    <td data-sort-grip=(true) class="ptable__grip">
                                        if !p.is_other() {
                                            <input type="hidden" name="order" value=(p.slug.as_str())>
                                        }
                                    </td>
                                    <td>
                                        <div class="ptable__name">
                                            project_logo(project: p.clone(), size: 28)
                                            <div>
                                                <b>(p.name.as_str())</b>
                                                <div class="muted ptable__sub">(p.subtitle.as_str())</div>
                                            </div>
                                        </div>
                                    </td>
                                    <td>stage_badge(stage: p.stage())</td>
                                    <td class="mono">(p.repo_path().unwrap_or_default())</td>
                                    <td class="mono">(p.matrix_room.clone().unwrap_or_default())</td>
                                    <td data-sort-fallback=(true) class="ptable__move">
                                        if !p.is_other() {
                                            <button type="submit" name="move" value=(format!("{}:up", p.slug)) aria-label=(format!("Move {} up", p.name))>
                                                vk_icon(attrs: attributes! { name="arrow_up" size="14" })
                                            </button>
                                            <button type="submit" name="move" value=(format!("{}:down", p.slug)) aria-label=(format!("Move {} down", p.name))>
                                                vk_icon(attrs: attributes! { name="arrow_down" size="14" })
                                            </button>
                                        }
                                    </td>
                                    <td class="cell-end">
                                        vk_button(variant: VkButtonVariant::Ghost, size: VkButtonSize::Sm,
                                            <a href=(format!("{}?edit={}", href!(admin_projects).resolve(cx), p.slug)) aria-label=(format!("Edit {}", p.name))>
                                                vk_icon(attrs: attributes! { name="edit" size="14" })
                                                "Edit"
                                            </a>
                                        )
                                    </td>
                                </tr>
                            }
                        </tbody>
                    </table>
                )
            )
        </form>
    })
}

fn blank() -> Panel {
    Panel {
        editing: None,
        form: ProjectForm::blank(),
        errors: FieldErrors::new(),
    }
}

/// Saves the posted form. Success redirects to the saved Project; field
/// errors come back as a panel to show again.
async fn save(cx: &Cx, fields: &HashMap<String, String>) -> Result<Panel> {
    let pool = db(cx);
    let form = ProjectForm::from_fields(fields);
    let editing = if let Some(id) = fields.get("id").filter(|id| !id.is_empty()) {
        let id = Uuid::parse_str(id).map_err(|_| bad_request("id is not an id"))?;
        Some(
            project::find(pool, id)
                .await?
                .ok_or_else(|| bad_request("no such project"))?,
        )
    } else {
        require(cx, ADD_PROJECT, &Facts::default()).await?;
        None
    };
    let saved = match &editing {
        Some(p) => project::update(pool, p.id, &form).await,
        None => project::create(pool, &form).await,
    };
    match saved {
        Ok(p) => Err(see_other(format!(
            "{}?edit={}&notice=saved",
            href!(admin_projects).resolve(cx),
            p.slug
        ))
        .into()),
        Err(SaveError::Refused(ProjectError::Invalid(errors))) => Ok(Panel {
            editing,
            form,
            errors,
        }),
        Err(SaveError::Refused(_)) => Err(bad_request("no such project").into()),
        Err(SaveError::Database(error)) => Err(error.into()),
    }
}

/// Save (or Add) and, while editing, Cancel.
#[topcoat::view::component]
async fn panel_actions(cx: &Cx, editing: bool) -> Result<impl View> {
    Ok(view! {
        <div class="ppanel__actions">
            vk_button(variant: VkButtonVariant::Primary,
                <button type="submit">if editing { "Save project" } else { "Add project" }</button>
            )
            if editing {
                vk_button(variant: VkButtonVariant::Ghost,
                    <a href=(href!(admin_projects))>"Cancel"</a>
                )
            }
        </div>
    })
}

/// The accent colour and logo fields of the Project form.
#[topcoat::view::component]
async fn brand_fields(
    cx: &Cx,
    accent: String,
    logo: String,
    errors: FieldErrors,
) -> Result<impl View> {
    let e_accent = errors.get("accent").cloned();
    let e_logo = errors.get("logo").cloned();
    Ok(view! {
        vk_input(attrs: attributes! { error=(e_accent.as_deref()) hint="Its brand colour, for the logo tile and borders." },
            <label slot="label" for="p-accent">"Accent colour"</label>
            <input id="p-accent" name="accent" type="color" value=(accent.as_str())>
        )
        vk_textarea(attrs: attributes! { error=(e_logo.as_deref()) hint="SVG markup, square, up to 20 kB. Left empty, the initial shows on the accent colour." },
            <label slot="label" for="p-logo">"Logo"</label>
            <textarea id="p-logo" name="logo" rows="4" spellcheck="false" class="mono">(logo.as_str())</textarea>
        )
    })
}

/// The Add or Edit form.
#[topcoat::view::component]
async fn project_panel(
    cx: &Cx,
    panel: Panel,
    may_add: bool,
    may_delete: bool,
) -> Result<impl View> {
    let Panel {
        editing,
        form,
        errors,
    } = panel;
    let e_name = errors.get("name").cloned();
    let e_slug = errors.get("slug").cloned();
    let e_subtitle = errors.get("subtitle").cloned();
    let e_description = errors.get("description").cloned();
    let e_stage = errors.get("stage").cloned();
    let e_site_url = errors.get("site_url").cloned();
    let e_repo_url = errors.get("repo_url").cloned();
    let e_changelog_source = errors.get("changelog_source").cloned();
    let e_matrix_room = errors.get("matrix_room").cloned();
    let has_errors = !errors.is_empty();
    let is_other = editing.as_ref().is_some_and(Project::is_other);
    let title = match &editing {
        Some(p) => format!("Edit {}", p.name),
        None => "Add a project".to_owned(),
    };
    let show = editing.is_some() || may_add;
    Ok(view! {
        if show {
            <section class="ppanel" aria-labelledby="panel-title">
                <form method="post" action=(href!(admin_projects)) class="ppanel__form" novalidate=(true)>
                    <div class="ppanel__title">
                        if let Some(p) = &editing {
                            project_logo(project: p.clone(), size: 32)
                        }
                        <h2 id="panel-title">(title)</h2>
                    </div>
                    if has_errors {
                        vk_alert(variant: VkAlertVariant::Danger, attrs: attributes! { role="alert" }, "Fix the fields marked below.")
                    }
                    <input type="hidden" name="id" value=(editing.as_ref().map(|p| p.id.to_string()).unwrap_or_default())>
                    vk_input(attrs: attributes! { error=(e_name.as_deref()) },
                        <label slot="label" for="p-name">"Name"</label>
                        <input id="p-name" name="name" value=(form.name.as_str()) maxlength="40" required=(true) autocomplete="off">
                    )
                    if !is_other {
                        vk_input(attrs: attributes! { error=(e_slug.as_deref()) hint="The address of its page, /projects/… Left empty, it comes from the name." },
                            <label slot="label" for="p-slug">"Address"</label>
                            <input id="p-slug" name="slug" value=(form.slug.as_str()) maxlength="40" pattern="[a-z0-9][a-z0-9-]*" autocomplete="off">
                        )
                    }
                    vk_input(attrs: attributes! { error=(e_subtitle.as_deref()) },
                        <label slot="label" for="p-subtitle">"Subtitle"</label>
                        <input id="p-subtitle" name="subtitle" value=(form.subtitle.as_str()) maxlength="80" autocomplete="off">
                    )
                    vk_textarea(attrs: attributes! { error=(e_description.as_deref()) },
                        <label slot="label" for="p-description">"Description"</label>
                        <textarea id="p-description" name="description" rows="3" maxlength="400">(form.description.as_str())</textarea>
                    )
                    vk_select(attrs: attributes! { error=(e_stage.as_deref()) },
                        <label slot="label" for="p-stage">"Stage"</label>
                        <select id="p-stage" name="stage">
                            <option value="" selected=(form.stage.is_empty())>"No stage"</option>
                            for stage in Stage::ALL {
                                <option value=(stage.as_str()) selected=(form.stage == stage.as_str())>(stage.as_str())</option>
                            }
                        </select>
                    )
                    vk_input(attrs: attributes! { error=(e_site_url.as_deref()) },
                        <label slot="label" for="p-site">"Website"</label>
                        <input id="p-site" name="site_url" type="url" value=(form.site_url.as_str()) placeholder="https://pot.slopkit.dev/" autocomplete="off">
                    )
                    vk_input(attrs: attributes! { error=(e_repo_url.as_deref()) hint="Its CHANGELOG.md and GitLab Releases feed the Changelog." },
                        <label slot="label" for="p-repo">"Source repository"</label>
                        <input id="p-repo" name="repo_url" type="url" value=(form.repo_url.as_str()) placeholder="https://gitlab.techtailors.net/slopkit/pot" autocomplete="off">
                    )
                    vk_select(attrs: attributes! { error=(e_changelog_source.as_deref()) },
                        <label slot="label" for="p-changelog">"Changelog from"</label>
                        <select id="p-changelog" name="changelog_source">
                            for source in ChangelogSource::ALL {
                                <option value=(source.as_str()) selected=(form.changelog_source == source.as_str())>(source.label())</option>
                            }
                        </select>
                    )
                    vk_input(attrs: attributes! { error=(e_matrix_room.as_deref()) hint="The room alias, once the room exists." },
                        <label slot="label" for="p-room">"Chat room"</label>
                        <input id="p-room" name="matrix_room" value=(form.matrix_room.as_str()) placeholder="#pot:slopkit.dev" autocomplete="off">
                    )
                    brand_fields(accent: form.accent.clone(), logo: form.logo.clone(), errors: errors.clone())
                    panel_actions(editing: editing.is_some())
                </form>
                if let Some(p) = &editing {
                    panel_footer(p: p.clone(), may_delete: may_delete)
                }
            </section>
        }
    })
}

/// Under the form: Delete, or why "Other" has none.
#[topcoat::view::component]
async fn panel_footer(cx: &Cx, p: Project, may_delete: bool) -> Result<impl View> {
    Ok(view! {
        if may_delete && !p.is_other() {
            <form method="post" action=(href!(remove)) class="ppanel__delete">
                <input type="hidden" name="id" value=(p.id.to_string())>
                vk_button(variant: VkButtonVariant::Danger, size: VkButtonSize::Sm,
                    <button type="submit">vk_icon(attrs: attributes! { name="trash" size="14" }) (format!("Delete {}", p.name))</button>
                )
            </form>
        }
        if p.is_other() {
            <p class="muted ppanel__note">"Other always exists and always lists last."</p>
        }
    })
}

/// Saves a new order: every `order` value in the posted sequence, or one
/// `move=<slug>:up|down` from the no-JavaScript buttons.
#[route(POST "./order")]
pub async fn order(cx: &Cx, body: Bytes) -> Result<SeeOther> {
    require(cx, MANAGE_PROJECTS, &Facts::default()).await?;
    let pairs: Vec<(String, String)> = url::form_urlencoded::parse(&body)
        .map(|(k, v)| (k.into_owned(), v.into_owned()))
        .collect();
    let pool = db(cx);
    if let Some((_, value)) = pairs.iter().find(|(k, _)| k == "move") {
        let (slug, direction) = value
            .rsplit_once(':')
            .ok_or_else(|| bad_request("move is slug:up or slug:down"))?;
        project::move_one(pool, slug, direction == "up").await?;
    } else {
        let slugs: Vec<String> = pairs
            .into_iter()
            .filter(|(k, _)| k == "order")
            .map(|(_, v)| v)
            .collect();
        project::reorder(pool, &slugs).await?;
    }
    Ok(see_other(href!(admin_projects).resolve(cx)))
}

/// Deletes a Project. "Other" stays.
#[route(POST "./delete")]
pub async fn remove(cx: &Cx, Form(fields): Form<HashMap<String, String>>) -> Result<SeeOther> {
    require(cx, DELETE_PROJECT, &Facts::default()).await?;
    let id = fields
        .get("id")
        .and_then(|id| Uuid::parse_str(id).ok())
        .ok_or_else(|| bad_request("id is missing"))?;
    let base = href!(admin_projects).resolve(cx);
    match project::delete(db(cx), id).await {
        Ok(()) => Ok(see_other(format!("{base}?notice=deleted"))),
        Err(SaveError::Refused(ProjectError::OtherStays)) => {
            Ok(see_other(format!("{base}?notice=other_stays")))
        }
        Err(SaveError::Refused(_)) => Ok(see_other(base)),
        Err(SaveError::Database(error)) => Err(error.into()),
    }
}

#[cfg(test)]
mod tests {
    use sqlx::PgPool;
    use topcoat::router::{Body, Router, request::Request};

    use crate::{
        project,
        testing::{self, ADMIN_EMAIL, clerk_with, signed_in_get, signed_in_post},
    };

    fn hub(pool: PgPool) -> Router {
        testing::router_with(
            pool,
            clerk_with(&[
                ("user_admin", "slopkit", ADMIN_EMAIL),
                ("user_mk", "mkalinowska", "mk@mail.example"),
            ]),
        )
    }

    fn fields<'a>(pairs: &'a [(&'a str, &'a str)]) -> Vec<(&'a str, &'a str)> {
        pairs.to_vec()
    }

    #[sqlx::test]
    async fn guests_and_members_are_kept_out(pool: PgPool) {
        let router = hub(pool);
        let guest = Request::get("/admin/projects")
            .body(Body::default())
            .unwrap();
        let (status, _, _) = testing::send(&router, guest).await;
        assert_eq!(status, 307);
        let (status, _, _) =
            testing::send(&router, signed_in_get("/admin/projects", "user_mk")).await;
        assert_eq!(status, 403);
        let (status, _, _) = testing::send(
            &router,
            signed_in_post("/admin/projects", "user_mk", &[("name", "Sneaky")]),
        )
        .await;
        assert_eq!(status, 403);
    }

    #[sqlx::test]
    async fn an_admin_sees_the_list_and_the_add_form(pool: PgPool) {
        let (status, _, body) =
            testing::send(&hub(pool), signed_in_get("/admin/projects", "user_admin")).await;
        assert_eq!(status, 200, "{body}");
        for expected in [
            "<vk-sortable",
            "slopkit/ui",
            "Move Pot up",
            "Add a project",
            "Add project",
            r#"aria-label="Edit Other""#,
        ] {
            assert!(body.contains(expected), "missing {expected}");
        }
        assert!(!body.contains("Move Other up"), "Other moved");
        assert!(body.contains("Projects</a>"), "admin nav lacks Projects");
    }

    #[sqlx::test]
    async fn an_admin_adds_a_project(pool: PgPool) {
        let (status, location, _) = testing::send(
            &hub(pool.clone()),
            signed_in_post(
                "/admin/projects",
                "user_admin",
                &fields(&[
                    ("id", ""),
                    ("name", "Quill"),
                    ("slug", ""),
                    ("subtitle", "Docs that write back"),
                    ("stage", "alpha"),
                    ("repo_url", "https://gitlab.techtailors.net/slopkit/quill"),
                    ("changelog_source", "releases"),
                    ("matrix_room", "#quill:slopkit.dev"),
                ]),
            ),
        )
        .await;
        assert_eq!(status, 303);
        assert_eq!(
            location.as_deref(),
            Some("/admin/projects?edit=quill&notice=saved")
        );
        let quill = project::find_by_slug(&pool, "quill")
            .await
            .unwrap()
            .unwrap();
        assert_eq!(quill.matrix_room.as_deref(), Some("#quill:slopkit.dev"));
        let all = project::list(&pool).await.unwrap();
        assert_eq!(all[all.len() - 2].slug, "quill");
    }

    #[sqlx::test]
    async fn invalid_fields_come_back_with_what_was_typed(pool: PgPool) {
        let (status, _, body) = testing::send(
            &hub(pool),
            signed_in_post(
                "/admin/projects",
                "user_admin",
                &fields(&[
                    ("id", ""),
                    ("name", "Quill"),
                    ("site_url", "quill dot dev"),
                    ("stage", "alpha"),
                    ("changelog_source", "none"),
                ]),
            ),
        )
        .await;
        assert_eq!(status, 200);
        assert!(body.contains("Enter a full http(s) address."));
        assert!(body.contains(r#"value="quill dot dev""#));
        assert!(body.contains(r#"value="Quill""#));
    }

    #[sqlx::test]
    async fn an_admin_edits_a_project(pool: PgPool) {
        let router = hub(pool.clone());
        let (_, _, page) = testing::send(
            &router,
            signed_in_get("/admin/projects?edit=pot", "user_admin"),
        )
        .await;
        assert!(page.contains("Edit Pot"));
        assert!(page.contains("Stack orchestrator"));
        assert!(page.contains(r##"name="accent" type="color" value="#d946ef""##));
        let pot = project::find_by_slug(&pool, "pot").await.unwrap().unwrap();
        let id = pot.id.to_string();
        let (status, _, _) = testing::send(
            &router,
            signed_in_post(
                "/admin/projects",
                "user_admin",
                &fields(&[
                    ("id", &id),
                    ("name", "Pot"),
                    ("slug", "pot"),
                    ("subtitle", "Stack orchestrator"),
                    ("stage", "beta"),
                    ("site_url", "https://pot.slopkit.dev/"),
                    ("repo_url", "https://gitlab.techtailors.net/slopkit/pot"),
                    ("changelog_source", "changelog"),
                    ("matrix_room", ""),
                    ("accent", "#A21CAF"),
                    ("logo", "<svg viewBox=\"0 0 1 1\"></svg>"),
                ]),
            ),
        )
        .await;
        assert_eq!(status, 303);
        let pot = project::find_by_slug(&pool, "pot").await.unwrap().unwrap();
        assert_eq!(pot.stage.as_deref(), Some("beta"));
        assert_eq!(pot.changelog_source, "changelog");
        assert_eq!(pot.accent.as_deref(), Some("#a21caf"));
        assert_eq!(pot.logo.as_deref(), Some("<svg viewBox=\"0 0 1 1\"></svg>"));
    }

    #[sqlx::test]
    async fn the_order_posts_by_drag_or_by_button(pool: PgPool) {
        let router = hub(pool.clone());
        let (status, location, _) = testing::send(
            &router,
            signed_in_post(
                "/admin/projects/order",
                "user_admin",
                &[("order", "pot"), ("order", "clown"), ("order", "other")],
            ),
        )
        .await;
        assert_eq!(
            (status, location.as_deref()),
            (303, Some("/admin/projects"))
        );
        let first: Vec<String> = project::list(&pool)
            .await
            .unwrap()
            .into_iter()
            .map(|p| p.slug)
            .collect();
        assert_eq!(&first[..2], ["pot", "clown"]);
        assert_eq!(first.last().unwrap(), "other");

        testing::send(
            &router,
            signed_in_post(
                "/admin/projects/order",
                "user_admin",
                &[("move", "clown:up")],
            ),
        )
        .await;
        let first: Vec<String> = project::list(&pool)
            .await
            .unwrap()
            .into_iter()
            .map(|p| p.slug)
            .collect();
        assert_eq!(&first[..2], ["clown", "pot"]);
    }

    #[sqlx::test]
    async fn other_cannot_be_deleted_but_others_can(pool: PgPool) {
        let router = hub(pool.clone());
        let other = project::find_by_slug(&pool, "other")
            .await
            .unwrap()
            .unwrap();
        let (_, location, _) = testing::send(
            &router,
            signed_in_post(
                "/admin/projects/delete",
                "user_admin",
                &[("id", &other.id.to_string())],
            ),
        )
        .await;
        assert_eq!(
            location.as_deref(),
            Some("/admin/projects?notice=other_stays")
        );
        assert!(
            project::find_by_slug(&pool, "other")
                .await
                .unwrap()
                .is_some()
        );

        let decoy = project::find_by_slug(&pool, "decoy")
            .await
            .unwrap()
            .unwrap();
        let (_, location, _) = testing::send(
            &router,
            signed_in_post(
                "/admin/projects/delete",
                "user_admin",
                &[("id", &decoy.id.to_string())],
            ),
        )
        .await;
        assert_eq!(location.as_deref(), Some("/admin/projects?notice=deleted"));
        assert!(
            project::find_by_slug(&pool, "decoy")
                .await
                .unwrap()
                .is_none()
        );
    }
}
