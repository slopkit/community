//! `/admin/projects`: the list Members pick from, its order, and each
//! Project's fields (design/admin-projects.html). The table reorders by
//! dragging (`vk-sortable`), or with Up and Down buttons without JavaScript.
//! The form beside it adds a Project, or edits the one picked with `?edit=`.
//!
//! Saving a Project also creates or updates its chat room (M2). A room that
//! fails is noted on the Project and can be tried again from the form; the
//! Project is saved either way. Managing rooms is part of editing Projects,
//! so it needs no Operation of its own.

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
    access::{
        Facts, Operation, access,
        permission::{CHANGELOG_REFRESH, PROJECT},
        require,
    },
    app::admin::admin_nav,
    changelog::{self, Changelogs, Kind, Locations, SourceRow},
    components::{
        vk_alert::{VkAlertVariant, vk_alert},
        vk_badge::{VkBadgeSize, VkBadgeVariant, vk_badge},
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
    matrix::chat,
    project::{
        self, ChangelogSource, FieldErrors, Phase, Project, ProjectError, ProjectForm, SaveError,
        Stage,
    },
    ui::{
        changelog::ago,
        project::{accent_style, project_logo, stage_badge},
    },
};
use topcoat::context::context;

/// Change a Project's fields and the order of the list.
pub const MANAGE_PROJECTS: Operation = Operation::new("Edit projects", PROJECT.update());
pub const ADD_PROJECT: Operation = Operation::new("Add a project", PROJECT.create());
pub const DELETE_PROJECT: Operation = Operation::new("Delete a project", PROJECT.delete());
/// Fetch Changelogs now rather than at the next background refresh.
pub const REFRESH_CHANGELOGS: Operation = Operation::new("Refresh changelogs", CHANGELOG_REFRESH);

/// What the form beside the table holds.
#[derive(Clone)]
struct Panel {
    /// The Project being edited; `None` adds a new one.
    editing: Option<Project>,
    form: ProjectForm,
    errors: FieldErrors,
}

#[page([GET, POST], with(Metadata::new().title("Projects · Admin · Mob")))]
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
        "saved_no_room" => Some((
            VkAlertVariant::Warning,
            "Project saved, but its chat room could not be updated. See Chat room below.",
        )),
        "room_ok" => Some((VkAlertVariant::Success, "Chat room is up to date.")),
        "room_failed" => Some((
            VkAlertVariant::Danger,
            "The chat room could not be updated. See Chat room below.",
        )),
        "deleted" => Some((VkAlertVariant::Success, "Project deleted.")),
        "refreshed" => Some((VkAlertVariant::Success, "Changelogs refreshed.")),
        "other_stays" => Some((
            VkAlertVariant::Warning,
            "Other always exists, so it cannot be deleted.",
        )),
        _ => None,
    });
    let all = project::list(pool).await?;
    let may_add = access(cx).await?.may_attempt(ADD_PROJECT);
    let may_delete = access(cx).await?.may_attempt(DELETE_PROJECT);
    let may_refresh = access(cx).await?.may_attempt(REFRESH_CHANGELOGS);
    let sources = changelog::sources(pool).await?;
    let editing_sources: Vec<SourceRow> = panel
        .editing
        .as_ref()
        .map(|p| {
            sources
                .iter()
                .filter(|s| s.project_id == p.id)
                .cloned()
                .collect()
        })
        .unwrap_or_default();

    Ok(view! {
        vk_page_header(attrs: attributes! {
            title="Projects"
            description="The list Members pick from when they write a suggestion. Drag to change the order."
        },
            if may_refresh {
                <form slot="actions" method="post" action=(href!(refresh)) class="inline-form">
                    vk_button(variant: VkButtonVariant::Secondary,
                        <button type="submit">
                            vk_icon(attrs: attributes! { name="history" size="16" })
                            "Refresh changelogs"
                        </button>
                    )
                </form>
            }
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
            project_table(all: all.clone(), editing: panel.editing.as_ref().map(|p| p.id), sources: sources.clone())
            <div class="ppanel-col">
                project_panel(panel: panel.clone(), may_add: may_add, may_delete: may_delete)
                if let Some(p) = &panel.editing {
                    changelog_status(p: p.clone(), sources: editing_sources.clone(), may_refresh: may_refresh)
                }
            </div>
        </div>
    })
}

/// The Projects in order, each with Move and Edit; dragging posts the order.
#[topcoat::view::component]
async fn project_table(
    cx: &Cx,
    all: Vec<Project>,
    editing: Option<Uuid>,
    sources: Vec<SourceRow>,
) -> Result<impl View> {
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
                                <th>"Changelog"</th>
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
                                        <div class="ptable__name" style=(accent_style(p))>
                                            project_logo(project: p.clone(), size: 28)
                                            <div>
                                                <b>(p.name.as_str())</b>
                                                <div class="muted ptable__sub">(p.subtitle.as_str())</div>
                                            </div>
                                        </div>
                                    </td>
                                    <td>stage_badge(stage: p.stage())</td>
                                    <td class="mono">(p.repo_path().unwrap_or_default())</td>
                                    <td>changelog_cell(p: p.clone(), sources: sources.iter().filter(|s| s.project_id == p.id).cloned().collect())</td>
                                    <td>room_cell(p: p.clone())</td>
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

/// The table's Room cell: the short alias linking to the web chat, or why
/// the room is missing.
#[topcoat::view::component]
async fn room_cell(cx: &Cx, p: Project) -> Result<impl View> {
    let short = p
        .matrix_room
        .as_deref()
        .map(|alias| alias.split(':').next().unwrap_or(alias).to_owned());
    Ok(view! {
        if p.matrix_error.is_some() {
            <span class="room-state room-state--failed">
                vk_icon(attrs: attributes! { name="alert_circle" size="14" })
                if p.matrix_room.is_some() { "Out of step" } else { "Not created" }
            </span>
        } else if let (Some(short), Some(url)) = (short, p.chat_url()) {
            <a class="mono room-link" href=(url) rel="noopener">(short)</a>
        } else {
            <span class="muted">"None yet"</span>
        }
    })
}

/// The table's Changelog cell: where it comes from and whether the last
/// fetch worked.
#[topcoat::view::component]
async fn changelog_cell(cx: &Cx, p: Project, sources: Vec<SourceRow>) -> Result<impl View> {
    let failed = sources.iter().find(|s| s.error.is_some()).cloned();
    let checked = sources.iter().filter_map(|s| s.fetched_at).min();
    let reads = Kind::of(p.changelog_source());
    Ok(view! {
        if reads.is_empty() || p.repo_url.is_none() {
            <span class="muted">"None"</span>
        } else {
            <div class="clstatus">
                <span>(reads.iter().map(|k| k.label()).collect::<Vec<_>>().join(" + "))</span>
                if let Some(s) = &failed {
                    vk_badge(variant: VkBadgeVariant::Danger, size: VkBadgeSize::Sm,
                        attrs: attributes! { icon="alert_circle" title=(s.error.clone().unwrap_or_default()) },
                        "Failed")
                } else if let Some(at) = checked {
                    <span class="muted">(format!("fetched {}", ago(at)))</span>
                } else {
                    <span class="muted">"not fetched yet"</span>
                }
            </div>
        }
    })
}

/// Under the form when editing: each source with its address, the last
/// fetch that worked, the last error, and Refresh now.
#[topcoat::view::component]
async fn changelog_status(
    cx: &Cx,
    p: Project,
    sources: Vec<SourceRow>,
    may_refresh: bool,
) -> Result<impl View> {
    let locations = Locations::of(&p);
    let reads: Vec<Kind> = match &locations {
        Some(_) => Kind::of(p.changelog_source()).to_vec(),
        None => Vec::new(),
    };
    Ok(view! {
        <section class="ppanel clpanel" aria-labelledby="clpanel-title">
            <h2 id="clpanel-title">"Changelog"</h2>
            if reads.is_empty() {
                <p class="muted">"This project has no changelog source. Pick one and a source repository above."</p>
            }
            for kind in &reads {
                <div class="clpanel__source">
                    <b>(kind.label())</b>
                    if let Some(at) = &locations {
                        <a class="link mono" href=(at.page_url(*kind)) rel="noopener">(at.page_url(*kind))</a>
                    }
                    if let Some(row) = sources.iter().find(|s| s.kind() == Some(*kind)) {
                        <span class="muted">
                            (match row.fetched_at {
                                Some(at) => format!("Last fetched {}, checked {}.", ago(at), ago(row.checked_at)),
                                None => format!("Never fetched, checked {}.", ago(row.checked_at)),
                            })
                        </span>
                        if let Some(error) = &row.error {
                            vk_alert(variant: VkAlertVariant::Danger,
                                (format!("Last attempt failed: {error}. The page keeps showing the last good copy.")))
                        }
                    } else {
                        <span class="muted">"Not fetched yet."</span>
                    }
                </div>
            }
            if may_refresh && !reads.is_empty() {
                <form method="post" action=(href!(refresh))>
                    <input type="hidden" name="slug" value=(p.slug.as_str())>
                    vk_button(variant: VkButtonVariant::Secondary, size: VkButtonSize::Sm,
                        <button type="submit">vk_icon(attrs: attributes! { name="history" size="14" }) "Refresh now"</button>
                    )
                </form>
            }
        </section>
    })
}

/// Fetches every Changelog now, or one Project's with `slug`, and comes
/// back with a notice.
#[route(POST "./refresh")]
pub async fn refresh(cx: &Cx, Form(fields): Form<HashMap<String, String>>) -> Result<SeeOther> {
    require(cx, REFRESH_CHANGELOGS, &Facts::default()).await?;
    let pool = db(cx);
    let changelogs = context::<Changelogs>(cx);
    let base = href!(admin_projects).resolve(cx);
    if let Some(slug) = fields.get("slug").filter(|s| !s.is_empty()) {
        let p = project::find_by_slug(pool, slug)
            .await?
            .ok_or_else(|| bad_request("no such project"))?;
        changelogs
            .refresh(pool, &p)
            .await
            .map_err(std::io::Error::other)?;
        return Ok(see_other(format!(
            "{base}?edit={}&notice=refreshed",
            p.slug
        )));
    }
    changelogs
        .refresh_all(pool)
        .await
        .map_err(std::io::Error::other)?;
    Ok(see_other(format!("{base}?notice=refreshed")))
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
        Ok(p) => {
            let notice = match chat(cx) {
                Some(chat) => match chat.sync_project_now(pool, &p).await? {
                    Ok(()) => "saved",
                    Err(_) => "saved_no_room",
                },
                None => "saved",
            };
            Err(see_other(format!(
                "{}?edit={}&notice={notice}",
                href!(admin_projects).resolve(cx),
                p.slug
            ))
            .into())
        }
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

/// The Phase a Project is listed under on `/projects`.
#[topcoat::view::component]
async fn phase_select(cx: &Cx, phase: String, error: Option<String>) -> Result<impl View> {
    Ok(view! {
        vk_select(attrs: attributes! { error=(error.as_deref()) hint="The group it is listed under on Projects, as on slopkit.dev." },
            <label slot="label" for="p-phase">"Phase"</label>
            <select id="p-phase" name="phase">
                <option value="" selected=(phase.is_empty())>"No phase (listed last)"</option>
                for p in Phase::ALL {
                    <option value=(p.as_str()) selected=(phase == p.as_str())>(p.name())</option>
                }
            </select>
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
    let e_phase = errors.get("phase").cloned();
    let e_site_url = errors.get("site_url").cloned();
    let e_repo_url = errors.get("repo_url").cloned();
    let e_changelog_source = errors.get("changelog_source").cloned();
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
                    phase_select(phase: form.phase.clone(), error: e_phase)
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
                    if editing.is_none() {
                        <div class="room-field">
                            <span class="room-field__label">"Chat room"</span>
                            <span class="muted">"Created with the project, at #address:slopkit.dev."</span>
                        </div>
                    }
                    brand_fields(accent: form.accent.clone(), logo: form.logo.clone(), errors: errors.clone())
                    panel_actions(editing: editing.is_some())
                </form>
                if let Some(p) = &editing {
                    room_panel(p: p.clone())
                    panel_footer(p: p.clone(), may_delete: may_delete)
                }
            </section>
        }
    })
}

/// The edited Project's chat room: its links, or why it is missing with a
/// button to try again.
#[topcoat::view::component]
async fn room_panel(cx: &Cx, p: Project) -> Result<impl View> {
    let configured = chat(cx).is_some();
    Ok(view! {
        <section class="room-field" aria-labelledby="room-title">
            <h3 id="room-title" class="room-field__label">"Chat room"</h3>
            if let (Some(alias), Some(web), Some(matrix_to)) = (p.matrix_room.clone(), p.chat_url(), p.matrix_to_url()) {
                <span class="mono">(alias)</span>
                <span class="room-field__links">
                    <a class="link" href=(web) rel="noopener">"Open in the web chat"</a>
                    <a class="link" href=(matrix_to) rel="noopener">"matrix.to"</a>
                </span>
                if p.is_other() {
                    <span class="muted">"Other has no room of its own; it uses #community."</span>
                }
            } else if p.matrix_error.is_none() {
                <span class="muted">
                    if configured { "Not created yet." } else { "Rooms are not managed: the hub has no Matrix settings." }
                </span>
            }
            if let Some(error) = p.matrix_error.clone() {
                vk_alert(variant: VkAlertVariant::Danger, attrs: attributes! { role="status" },
                    (format!("The last update failed: {error}"))
                )
            }
            if configured && (p.matrix_error.is_some() || p.matrix_room.is_none()) {
                <form method="post" action=(href!(room))>
                    <input type="hidden" name="id" value=(p.id.to_string())>
                    vk_button(variant: VkButtonVariant::Secondary, size: VkButtonSize::Sm,
                        <button type="submit">"Try again"</button>
                    )
                </form>
            }
        </section>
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

/// Creates or updates one Project's chat room again, after a failure.
#[route(POST "./room")]
pub async fn room(cx: &Cx, Form(fields): Form<HashMap<String, String>>) -> Result<SeeOther> {
    require(cx, MANAGE_PROJECTS, &Facts::default()).await?;
    let pool = db(cx);
    let p = match fields.get("id").and_then(|id| Uuid::parse_str(id).ok()) {
        Some(id) => project::find(pool, id).await?,
        None => None,
    }
    .ok_or_else(|| bad_request("no such project"))?;
    let base = href!(admin_projects).resolve(cx);
    let notice = match chat(cx) {
        Some(chat) => match chat.sync_project_now(pool, &p).await? {
            Ok(()) => "room_ok",
            Err(_) => "room_failed",
        },
        None => "room_failed",
    };
    Ok(see_other(format!("{base}?edit={}&notice={notice}", p.slug)))
}

/// Deletes a Project. "Other" stays; a deleted Project's room stays too.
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
        assert_eq!(quill.matrix_room, None, "no homeserver in this test");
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
        assert!(page.contains("One task, every repo"));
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
    async fn an_admin_refreshes_changelogs_and_sees_errors(pool: PgPool) {
        let gitlab = crate::changelog::tests::gitlab_with_fixtures();
        let router = testing::router_with_gitlab(
            pool.clone(),
            clerk_with(&[
                ("user_admin", "slopkit", ADMIN_EMAIL),
                ("user_mk", "mkalinowska", "mk@mail.example"),
            ]),
            gitlab.clone(),
        );
        let (status, _, _) = testing::send(
            &router,
            signed_in_post("/admin/projects/refresh", "user_mk", &[]),
        )
        .await;
        assert_eq!(status, 403, "a Member may not refresh");
        assert!(gitlab.requests.lock().unwrap().is_empty());

        let (status, location, _) = testing::send(
            &router,
            signed_in_post("/admin/projects/refresh", "user_admin", &[]),
        )
        .await;
        assert_eq!(
            (status, location.as_deref()),
            (303, Some("/admin/projects?notice=refreshed"))
        );
        assert_eq!(gitlab.requests.lock().unwrap().len(), 16);

        let (_, _, body) = testing::send(
            &router,
            signed_in_get("/admin/projects?notice=refreshed", "user_admin"),
        )
        .await;
        assert!(body.contains("Changelogs refreshed."));
        assert!(body.contains("Refresh changelogs"));
        assert!(body.contains("fetched just now"), "pot worked");
        assert!(body.contains(">Failed<"), "rig isn't served by the fake");

        let (_, _, body) = testing::send(
            &router,
            signed_in_get("/admin/projects?edit=rig", "user_admin"),
        )
        .await;
        assert!(
            body.contains("Last attempt failed: HTTP 404 Not Found."),
            "{body}"
        );
        assert!(
            body.contains("https://gitlab.techtailors.net/slopkit/rig/-/blob/HEAD/CHANGELOG.md")
        );

        let (status, location, _) = testing::send(
            &router,
            signed_in_post("/admin/projects/refresh", "user_admin", &[("slug", "pot")]),
        )
        .await;
        assert_eq!(
            (status, location.as_deref()),
            (303, Some("/admin/projects?edit=pot&notice=refreshed"))
        );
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

    fn hub_with_chat(pool: PgPool, hs: &crate::matrix::fake::FakeHomeserver) -> Router {
        testing::router_with_rooms(
            pool,
            clerk_with(&[("user_admin", "slopkit", ADMIN_EMAIL)]),
            crate::matrix::Rooms(Some(std::sync::Arc::new(crate::matrix::Chat::new(
                hs.client(),
                url::Url::parse("https://community.slopkit.dev").unwrap(),
            )))),
        )
    }

    const QUILL: [(&str, &str); 5] = [
        ("id", ""),
        ("name", "Quill"),
        ("subtitle", "Docs that write back"),
        ("stage", "alpha"),
        ("changelog_source", "none"),
    ];

    #[sqlx::test]
    async fn adding_a_project_creates_its_room(pool: PgPool) {
        let hs = crate::matrix::fake::FakeHomeserver::start().await;
        let router = hub_with_chat(pool.clone(), &hs);
        let (status, location, _) = testing::send(
            &router,
            signed_in_post("/admin/projects", "user_admin", &QUILL),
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
        let (room_id, room) = hs.room("#quill:slopkit.dev").unwrap();
        assert_eq!(quill.matrix_room_id.as_deref(), Some(room_id.as_str()));
        assert_eq!(room.get("m.room.name", "").unwrap()["name"], "Quill");
        let (_, space) = hs.room("#slopkit:slopkit.dev").unwrap();
        assert!(space.get("m.space.child", &room_id).is_some());

        let (_, _, page) = testing::send(
            &router,
            signed_in_get("/admin/projects?edit=quill", "user_admin"),
        )
        .await;
        for expected in [
            r#"href="https://chat.slopkit.dev/home/%23quill%3Aslopkit.dev/""#,
            r#"href="https://matrix.to/#/%23quill%3Aslopkit.dev""#,
            ">#quill</a>",
        ] {
            assert!(page.contains(expected), "missing {expected}");
        }
        let (_, public) = testing::get(&router, "/projects/quill").await;
        assert!(public.contains("Chat room"));
        assert!(public.contains("#quill:slopkit.dev"));
        assert!(public.contains("matrix.to"));
    }

    #[sqlx::test]
    async fn a_room_failure_keeps_the_project_and_can_be_retried(pool: PgPool) {
        let hs = crate::matrix::fake::FakeHomeserver::start().await;
        hs.set_down(true);
        let router = hub_with_chat(pool.clone(), &hs);
        let (status, location, _) = testing::send(
            &router,
            signed_in_post("/admin/projects", "user_admin", &QUILL),
        )
        .await;
        assert_eq!(status, 303);
        assert_eq!(
            location.as_deref(),
            Some("/admin/projects?edit=quill&notice=saved_no_room")
        );
        let quill = project::find_by_slug(&pool, "quill")
            .await
            .unwrap()
            .unwrap();
        assert_eq!(quill.matrix_room, None);
        assert!(quill.matrix_error.is_some());

        let (_, _, page) = testing::send(
            &router,
            signed_in_get(
                "/admin/projects?edit=quill&notice=saved_no_room",
                "user_admin",
            ),
        )
        .await;
        assert!(page.contains("could not be updated"));
        assert!(page.contains("Not created"));
        assert!(page.contains("The last update failed"));
        assert!(page.contains("Try again"));

        hs.set_down(false);
        let (_, location, _) = testing::send(
            &router,
            signed_in_post(
                "/admin/projects/room",
                "user_admin",
                &[("id", &quill.id.to_string())],
            ),
        )
        .await;
        assert_eq!(
            location.as_deref(),
            Some("/admin/projects?edit=quill&notice=room_ok")
        );
        let quill = project::find_by_slug(&pool, "quill")
            .await
            .unwrap()
            .unwrap();
        assert_eq!(quill.matrix_error, None);
        assert_eq!(quill.matrix_room.as_deref(), Some("#quill:slopkit.dev"));
    }

    #[sqlx::test]
    async fn members_cannot_retry_rooms(pool: PgPool) {
        let quill = project::find_by_slug(&pool, "pot").await.unwrap().unwrap();
        let (status, _, _) = testing::send(
            &hub(pool),
            signed_in_post(
                "/admin/projects/room",
                "user_mk",
                &[("id", &quill.id.to_string())],
            ),
        )
        .await;
        assert_eq!(status, 403);
    }
}
