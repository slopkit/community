//! `/suggestions/{id}`: one Suggestion (design/suggestion.html): its
//! Status note, description, Projects and author; Edit and Delete for whoever
//! may; and for Admins the status panel and the link to its Revisions. The
//! panel posts to this page, so its errors show in place without JavaScript.
//! Every vote button posts to `./vote` here. Under the description, the
//! Comments: the composer and reply forms post here too (`intent=comment`),
//! so a refused Comment comes back in place with what was typed.

pub mod edit;
pub mod revisions;

use topcoat::{
    Result,
    context::Cx,
    metadata::{Metadata, OpenGraph, OpenGraphType},
    router::{
        Body,
        content::Json,
        error::{SeeOther, bad_request, forbidden, not_found, see_other},
        module_param, page, query_params,
        request::{Bytes, method},
        route,
    },
    view::{Unescaped, View, attributes, component, view},
};

use crate::{
    access::{
        Facts, Operation, access, can,
        permission::{REVISION, SUGGESTION, SUGGESTION_STATUS, VOTE},
        require,
    },
    analytics::{self, CommentPosted, Event, SuggestionStatusChanged, SuggestionVote},
    app::{
        comments::{READ_COMMENTS, WRITE_COMMENT, rate},
        suggestions::{READ_SUGGESTIONS, new::pairs},
        uploads::{PostedFile, form_limit, insert_posted, read_form},
    },
    comment::{self, Refused},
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
    suggestion::{self, REASON_MAX, Status, StatusChange, StatusForm, Suggestion, VERSION_MAX},
    ui::{
        auth::{safe_next, with_next},
        comment::{Draft, Viewer, comment_url, comments_section},
        suggestion::{
            author, day, home_url, project_tags, status_badge, status_note, suggestion_url,
            vote_button,
        },
    },
    vote::{self, Tally},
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
/// Vote for a Suggestion while its voting is open (Rule `voting_open`).
pub const GIVE_VOTE: Operation = Operation::new("Vote for a suggestion", VOTE.create());
/// Revoke one's own Vote while voting is open (Rules `own`, `voting_open`).
pub const REVOKE_VOTE: Operation = Operation::new("Revoke a vote", VOTE.delete());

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

/// What the vote Rules read: whose Vote it is and whether `s` takes Votes.
pub fn vote_facts(s: &Suggestion, voter: uuid::Uuid) -> Facts {
    Facts {
        owner: Some(voter),
        voting_open: Some(s.status().voting_open()),
        ..Facts::default()
    }
}

#[query_params]
pub struct PageQuery {
    pub notice: Option<String>,
    /// The Comment whose reply form is open (`?reply=34#form`).
    pub reply: Option<i64>,
}

/// The page title (`#12 Title · Mob`), its description and
/// the link preview: the first lines of the Suggestion, its Status and
/// Projects.
async fn title(cx: &Cx) -> Result<Metadata> {
    let Ok(s) = current(cx).await else {
        return Ok(Metadata::new().title("Suggestion · Mob"));
    };
    let excerpt = markdown::excerpt(&s.body, 200);
    let about = format!(
        "{} · {} · {} votes",
        s.status().label(),
        s.project_names.join(", "),
        s.votes
    );
    let description = if excerpt.is_empty() {
        about
    } else {
        format!("{excerpt} ({about})")
    };
    Ok(Metadata::new()
        .title(format!("#{} {} · Mob", s.id, s.title))
        .description(description)
        .canonical(crate::ui::suggestion::suggestion_url(s.id))
        .open_graph(
            OpenGraph::new()
                .title(s.title.clone())
                .url(crate::ui::suggestion::suggestion_url(s.id))
                .kind(OpenGraphType::Article),
        ))
}

#[page([GET, POST], with(Metadata::from_fn(title)), with(form_limit()))]
pub async fn suggestion_page(cx: &Cx, body: Body) -> Result<impl View> {
    require(cx, READ_SUGGESTIONS, &Facts::default()).await?;
    let s = current(cx).await?;
    let pool = db(cx);

    let (form, errors, draft) = if method(cx) == "POST" {
        let posted = read_form(cx, body).await?;
        handle_post(cx, &s, &posted.pairs, posted.files).await?
    } else {
        (
            StatusForm::from_suggestion(&s),
            FieldErrors::new(),
            Draft::default(),
        )
    };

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
    let query = query_params::<PageQuery>(cx).ok();
    let notice = match query.and_then(|q| q.notice.as_deref()) {
        Some("saved") => Some("Changes saved."),
        Some("status") => Some("Status saved."),
        Some("comment-deleted") => Some("Comment deleted."),
        _ => None,
    };
    let reply = draft.parent.or(query.and_then(|q| q.reply));
    let (comments, viewer) = thread(cx, &s).await?;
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
                if let Some(viewer) = viewer {
                    comments_section(suggestion: s.id, thread: comments, viewer: viewer, reply: reply, draft: draft)
                }
            </article>
            <aside class="side sside">
                vk_card(variant: VkCardVariant::Outlined,
                    <dl class="facts">
                        <div><dt>"Status"</dt><dd>status_badge(status: s.status(), version: s.shipped_version.clone())</dd></div>
                        <div><dt>"Projects"</dt><dd>project_tags(suggestion: s.clone())</dd></div>
                        <div><dt>"Votes"</dt><dd><span class="mono facts__votes" data-votes-of=(s.id.to_string())>(s.votes.to_string())</span></dd></div>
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

/// A post to the page: a Comment (`intent=comment`) or a Status. Returns
/// what the forms show again when it was refused.
async fn handle_post(
    cx: &Cx,
    s: &Suggestion,
    posted: &[(String, String)],
    files: Vec<PostedFile>,
) -> Result<(StatusForm, FieldErrors, Draft)> {
    let field = |name: &str| {
        posted
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.clone())
    };
    if field("intent").as_deref() == Some("comment") {
        let text = field("body").unwrap_or_default();
        let draft = post_comment(cx, s, field("parent"), text, files).await?;
        Ok((StatusForm::from_suggestion(s), FieldErrors::new(), draft))
    } else {
        let (form, errors) = post_status(cx, s, posted).await?;
        Ok((form, errors, Draft::default()))
    }
}

/// Sets the Status posted from the Admin panel and goes back to the page,
/// or returns the form with its errors.
async fn post_status(
    cx: &Cx,
    s: &Suggestion,
    posted: &[(String, String)],
) -> Result<(StatusForm, FieldErrors)> {
    require(cx, CHANGE_STATUS, &Facts::default()).await?;
    let me = current_member(cx).await?.ok_or_else(forbidden)?;
    let pool = db(cx);
    let form = StatusForm::from_pairs(posted);
    match suggestion::check_status(pool, s.id, &form).await? {
        Ok(change) => {
            suggestion::set_status(pool, s.id, me.id, &change).await?;
            let changed = SuggestionStatusChanged {
                suggestion_id: s.id,
                projects: s.project_slugs.clone(),
                from: s.status().as_str(),
                to: change.status().as_str(),
                votes: s.votes,
                age_days: (chrono::Utc::now() - s.created_at).num_days(),
                original_id: match &change {
                    StatusChange::Duplicate { of } => Some(*of),
                    _ => None,
                },
                shipped_version: match &change {
                    StatusChange::Shipped { version } => Some(version.clone()),
                    _ => None,
                },
            };
            analytics::track(cx, me.id, &Event::SuggestionStatusChanged(changed));
            Err(see_other(format!("{}?notice=status", suggestion_url(s.id))).into())
        }
        Err(errors) => Ok((form, errors)),
    }
}

/// The Comments as a thread, how many are shown, and what the viewer may
/// do; no Viewer when the actor may not read Comments.
async fn thread(cx: &Cx, s: &Suggestion) -> Result<(comment::Thread, Option<Viewer>)> {
    if !can(cx, READ_COMMENTS, &Facts::default()).await? {
        return Ok((comment::Thread::default(), None));
    }
    let pool = db(cx);
    let me = current_member(cx).await?.map(|m| m.id);
    let thread = comment::thread(comment::for_suggestion(pool, s.id, me).await?);
    let access = access(cx).await?;
    let may_write = me.is_some() && access.may_attempt(WRITE_COMMENT);
    let limited_until = match me {
        Some(me) if may_write => {
            let written = comment::written_last_hour(pool, me).await?;
            if access.allows(WRITE_COMMENT, &rate(written)) {
                None
            } else {
                comment::next_allowed_at(pool, me).await?
            }
        }
        _ => None,
    };
    let viewer = Viewer {
        member: me,
        may_write,
        limited_until,
        may_revisions: can(cx, READ_REVISIONS, &Facts::default()).await?,
    };
    Ok((thread, Some(viewer)))
}

/// Writes a Comment (or a reply) posted to the page and goes to it. When it
/// is refused, returns what was typed with the reason, for the form to show
/// again in place.
async fn post_comment(
    cx: &Cx,
    s: &Suggestion,
    parent: Option<String>,
    mut body: String,
    files: Vec<PostedFile>,
) -> Result<Draft> {
    let Some(me) = current_member(cx).await? else {
        // Sends a Guest to sign in.
        require(cx, WRITE_COMMENT, &Facts::default()).await?;
        return Err(forbidden().into());
    };
    let access = access(cx).await?;
    if !access.may_attempt(WRITE_COMMENT) {
        return Err(forbidden().into());
    }
    let parent = match parent.as_deref().map(str::trim) {
        None | Some("") => None,
        Some(id) => Some(
            id.parse::<i64>()
                .map_err(|_| topcoat::Error::from(not_found()))?,
        ),
    };
    // Images posted without JS are stored and added to the text first.
    let refused = insert_posted(cx, me.id, files, &mut body).await?;
    let mut draft = Draft {
        parent,
        body: body.clone(),
        error: None,
    };
    if refused.is_some() {
        draft.error = refused;
        return Ok(draft);
    }
    let valid = match comment::check_body(&body) {
        Ok(valid) => valid,
        Err(e) => {
            draft.error = Some(e);
            return Ok(draft);
        }
    };
    let pool = db(cx);
    let decide = |n| access.allows(WRITE_COMMENT, &rate(n));
    match comment::create(pool, s.id, parent, me.id, &valid, decide).await? {
        Ok(id) => {
            let posted = CommentPosted {
                comment_id: id,
                suggestion_id: s.id,
                projects: s.project_slugs.clone(),
                status: s.status().as_str(),
                reply: parent.is_some(),
                body_chars: analytics::chars(&valid),
                images: analytics::images(&valid),
                by_author: s.author_id == me.id,
            };
            analytics::track(cx, me.id, &Event::CommentPosted(posted));
            Err(see_other(comment_url(s.id, id)).into())
        }
        Err(Refused::Limit) => {
            let when = comment::next_allowed_at(pool, me.id)
                .await?
                .map_or_else(|| "soon".to_owned(), crate::ui::comment::until);
            draft.error = Some(format!(
                "You have written {} comments in the last hour, the most a Member can. You can comment again {when}. What you wrote is still here.",
                crate::access::rule::COMMENTS_PER_HOUR
            ));
            Ok(draft)
        }
        Err(Refused::Parent) => {
            draft.parent = None;
            draft.error = Some(
                "The comment you answered was deleted. Post it as a comment on the suggestion instead."
                    .into(),
            );
            Ok(draft)
        }
    }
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

/// `POST /suggestions/{id}/vote` with `vote=up` gives the Member's Vote and
/// `vote=revoke` takes it back. A form post returns to `next` (the page the
/// button was on); a `fetch` asking for JSON gets the new [`Tally`].
#[route(POST "./vote")]
pub async fn cast_vote(cx: &Cx, body: Bytes) -> Result<Json<Tally>> {
    let s = current(cx).await?;
    let form = pairs(&body);
    let field = |name: &str| {
        form.iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
    };
    let back = field("next").map_or_else(|| suggestion_url(s.id), |next| safe_next(Some(next)));
    let Some(me) = current_member(cx).await? else {
        // The sign-in returns to the page, not to this POST-only address.
        return Err(see_other(with_next("/sign-in", &back, None)).into());
    };
    let facts = vote_facts(&s, me.id);
    let pool = db(cx);
    // `(given, removed)` once a row actually changed.
    let changed = match field("vote") {
        Some("up") => {
            require(cx, GIVE_VOTE, &facts).await?;
            let given = vote::give(pool, s.id, me.id).await?;
            if given {
                tracing::info!(suggestion = s.id, "vote given");
            }
            given.then_some((true, 1))
        }
        Some("revoke") => {
            require(cx, REVOKE_VOTE, &facts).await?;
            let removed = vote::revoke(pool, s.id, me.id).await?;
            if removed > 0 {
                tracing::info!(suggestion = s.id, removed, "vote revoked");
            }
            (removed > 0).then_some((false, removed))
        }
        _ => return Err(bad_request("vote is up or revoke").into()),
    };
    let via = analytics::via(cx);
    let tally = if via == "js" {
        Some(vote::tally(pool, s.id, Some(me.id)).await?)
    } else if changed.is_some() {
        // Only for the event: a failure here must not fail the vote.
        vote::tally(pool, s.id, Some(me.id)).await.ok()
    } else {
        None
    };
    if let Some((given, removed)) = changed {
        let event = SuggestionVote {
            suggestion_id: s.id,
            projects: s.project_slugs.clone(),
            status: s.status().as_str(),
            count_after: tally.as_ref().map_or(-1, |t| t.count),
            removed,
            via,
        };
        let event = if given {
            Event::SuggestionVoted(event)
        } else {
            Event::VoteRevoked(event)
        };
        analytics::track(cx, me.id, &event);
    }
    match tally {
        Some(tally) if via == "js" => Ok(Json(tally)),
        _ => Err(see_other(back).into()),
    }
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

    fn vote(id: i64, user: &str, value: &str, next: &str) -> topcoat::router::request::Request {
        signed_in_post(
            &format!("/suggestions/{id}/vote"),
            user,
            &[("vote", value), ("next", next)],
        )
    }

    fn vote_json(id: i64, user: &str, value: &str) -> topcoat::router::request::Request {
        let mut request = vote(id, user, value, "/");
        request
            .headers_mut()
            .insert("accept", "application/json".parse().unwrap());
        request
    }

    #[sqlx::test]
    async fn a_member_votes_with_a_form_and_comes_back(pool: PgPool) {
        let router = hub(pool.clone());
        let id = setup(&pool, &router).await;
        let (_, _, home) = testing::send(&router, signed_in_get("/?sort=new", "user_jo")).await;
        assert!(
            home.contains(&format!(r#"action="/suggestions/{id}/vote""#)),
            "{home}"
        );
        assert!(home.contains(&format!(r#"name="next" value="/?sort=new#s-{id}""#)));
        assert!(home.contains(r#"value="up" aria-pressed="false""#));

        let (status, location, _) = testing::send(
            &router,
            vote(id, "user_jo", "up", &format!("/?sort=new#s-{id}")),
        )
        .await;
        assert_eq!(
            (status, location),
            (303, Some(format!("/?sort=new#s-{id}")))
        );
        let (_, _, page) = testing::send(
            &router,
            signed_in_get(&format!("/suggestions/{id}"), "user_jo"),
        )
        .await;
        assert!(
            page.contains(r#"value="revoke" aria-pressed="true""#),
            "{page}"
        );
        assert!(page.contains("Remove your vote for Run Pot stacks on macOS"));
        assert!(page.contains(r#"count="1""#));

        let (status, location, _) = testing::send(
            &router,
            vote(id, "user_jo", "revoke", "https://evil.example/"),
        )
        .await;
        assert_eq!(
            (status, location.as_deref()),
            (303, Some("/")),
            "same-site only"
        );
        assert_eq!(suggestion::find(&pool, id).await.unwrap().unwrap().votes, 0);
    }

    #[sqlx::test]
    async fn script_gets_the_new_count_as_json(pool: PgPool) {
        let router = hub(pool.clone());
        let id = setup(&pool, &router).await;
        let (status, _, json) = testing::send(&router, vote_json(id, "user_jo", "up")).await;
        assert_eq!(status, 200);
        assert_eq!(json, r#"{"voted":true,"count":1,"duplicates":{}}"#);
        let (_, _, json) = testing::send(&router, vote_json(id, "user_mk", "up")).await;
        assert_eq!(json, r#"{"voted":true,"count":2,"duplicates":{}}"#);
        let (_, _, json) = testing::send(&router, vote_json(id, "user_jo", "revoke")).await;
        assert_eq!(json, r#"{"voted":false,"count":1,"duplicates":{}}"#);
        let (status, _, _) = testing::send(&router, vote_json(id, "user_jo", "down")).await;
        assert_eq!(status, 400);
    }

    #[sqlx::test]
    async fn a_guest_is_sent_to_sign_in_and_back_to_the_page(pool: PgPool) {
        let router = hub(pool.clone());
        let id = setup(&pool, &router).await;
        let (_, home) = testing::get(&router, "/").await;
        assert!(
            home.contains(&format!(
                r#"href="/sign-in?redirect_url=%2Fsuggestions%2F{id}""#
            )),
            "{home}"
        );
        assert!(!home.contains("/vote\""));
        let request = topcoat::router::request::Request::post(format!("/suggestions/{id}/vote"))
            .header("content-type", "application/x-www-form-urlencoded")
            .header("origin", crate::auth::session::tests::ORIGIN)
            .header("sec-fetch-site", "same-origin")
            .body(topcoat::router::Body::from("vote=up&next=%2F%3Fsort%3Dnew"))
            .unwrap();
        let (status, location, _) = testing::send(&router, request).await;
        assert_eq!(
            (status, location.as_deref()),
            (303, Some("/sign-in?redirect_url=%2F%3Fsort%3Dnew"))
        );
        assert_eq!(suggestion::find(&pool, id).await.unwrap().unwrap().votes, 0);
    }

    #[sqlx::test]
    async fn closed_voting_shows_the_lock_and_refuses_votes(pool: PgPool) {
        let router = hub(pool.clone());
        let id = setup(&pool, &router).await;
        testing::send(&router, vote(id, "user_jo", "up", "/")).await;
        let shipped = StatusChange::Shipped {
            version: "0.4.0".into(),
        };
        suggestion::set_status(&pool, id, admin_id(&pool).await, &shipped)
            .await
            .unwrap();
        let (_, _, page) = testing::send(
            &router,
            signed_in_get(&format!("/suggestions/{id}"), "user_jo"),
        )
        .await;
        assert!(page.contains(r#"<button type="button" disabled="">1</button>"#));
        assert!(page.contains(r#"label="Run Pot stacks on macOS""#));
        assert!(!page.contains("/vote\""));
        for value in ["up", "revoke"] {
            let (status, _, _) = testing::send(&router, vote(id, "user_mk", value, "/")).await;
            assert_eq!(status, 403, "{value}");
        }
        let (status, _, _) = testing::send(&router, vote(id, "user_jo", "revoke", "/")).await;
        assert_eq!(status, 403, "a closed Vote stays");
        assert_eq!(suggestion::find(&pool, id).await.unwrap().unwrap().votes, 1);
    }

    #[sqlx::test]
    async fn an_original_shows_the_merged_count_and_my_vote_through_its_duplicate(pool: PgPool) {
        let router = hub(pool.clone());
        let dup = setup(&pool, &router).await;
        let mk = member::find_by_clerk_id(&pool, "user_mk")
            .await
            .unwrap()
            .unwrap();
        let original = write(&pool, mk.id, "Test Pot on macOS in CI", &["pot"]).await;
        testing::send(&router, vote(dup, "user_jo", "up", "/")).await;
        testing::send(&router, vote(original, "user_mk", "up", "/")).await;
        testing::send(
            &router,
            signed_in_post(
                &format!("/suggestions/{dup}"),
                "user_admin",
                &[("status", "duplicate"), ("original", &original.to_string())],
            ),
        )
        .await;
        let (_, _, page) = testing::send(
            &router,
            signed_in_get(&format!("/suggestions/{original}"), "user_jo"),
        )
        .await;
        assert!(page.contains(r#"count="2""#), "merged");
        assert!(
            page.contains(r#"value="revoke" aria-pressed="true""#),
            "jo counts here"
        );
        let (_, _, json) = testing::send(&router, vote_json(original, "user_jo", "revoke")).await;
        assert_eq!(
            json,
            format!(r#"{{"voted":false,"count":1,"duplicates":{{"{dup}":0}}}}"#),
            "jo's Vote on the Duplicate went too"
        );
    }

    /// The Roles as seeded, against the vote Operations.
    #[sqlx::test]
    async fn the_seeded_roles_grant_voting_while_it_is_open(pool: PgPool) {
        use super::{GIVE_VOTE, REVOKE_VOTE};
        use crate::access::{Access, Facts, role};
        let me = crate::app::suggestions::tests::member(&pool, "me").await;
        let them = crate::app::suggestions::tests::member(&pool, "them").await;
        let facts = |owner, open| Facts {
            owner: Some(owner),
            voting_open: Some(open),
            ..Facts::default()
        };
        let guest = Access::new(None, role::grants_for(&pool, None).await.unwrap());
        assert!(!guest.allows(GIVE_VOTE, &facts(me, true)));
        assert!(!guest.allows(REVOKE_VOTE, &facts(me, true)));

        let member = Access::new(Some(me), role::grants_for(&pool, Some(me)).await.unwrap());
        assert!(member.allows(GIVE_VOTE, &facts(me, true)));
        assert!(!member.allows(GIVE_VOTE, &facts(me, false)), "closed");
        assert!(member.allows(REVOKE_VOTE, &facts(me, true)));
        assert!(!member.allows(REVOKE_VOTE, &facts(me, false)), "closed");
        assert!(
            !member.allows(REVOKE_VOTE, &facts(them, true)),
            "not theirs"
        );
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

    // ---------- Comments ----------

    async fn post(
        router: &Router,
        id: i64,
        user: &str,
        form: &[(&str, &str)],
    ) -> (u16, Option<String>, String) {
        let mut fields = vec![("intent", "comment")];
        fields.extend_from_slice(form);
        testing::send(
            router,
            signed_in_post(&format!("/suggestions/{id}"), user, &fields),
        )
        .await
    }

    /// The opening `<vk-comment …>` tag of Comment `id`.
    fn comment_tag(page: &str, id: i64) -> String {
        let at = page.find(&format!(r#"id="comment-{id}""#)).unwrap();
        let start = page[..at].rfind("<vk-comment").unwrap();
        let end = page[at..].find('>').unwrap() + at;
        page[start..=end].to_owned()
    }

    async fn latest_comment(pool: &PgPool) -> i64 {
        sqlx::query_scalar("SELECT max(id) FROM comments")
            .fetch_one(pool)
            .await
            .unwrap()
    }

    #[sqlx::test]
    async fn a_member_comments_and_replies_and_the_thread_nests(pool: PgPool) {
        let router = hub(pool.clone());
        let id = setup(&pool, &router).await;
        let (status, location, _) = post(
            &router,
            id,
            "user_jo",
            &[(
                "body",
                "Would **love** it. ![shot](https://evil.example/x.png)",
            )],
        )
        .await;
        let first = latest_comment(&pool).await;
        assert_eq!(
            (status, location),
            (303, Some(format!("/suggestions/{id}#comment-{first}")))
        );
        let (status, _, _) = post(
            &router,
            id,
            "user_admin",
            &[("body", "Planned."), ("parent", &first.to_string())],
        )
        .await;
        assert_eq!(status, 303);
        let reply = latest_comment(&pool).await;

        let (_, page) = testing::get(&router, &format!("/suggestions/{id}")).await;
        assert!(page.contains("Would <strong>love</strong> it."), "{page}");
        assert!(
            !page.contains(r#"src="https://evil.example"#),
            "external images are links"
        );
        assert!(page.contains(r#"href="https://evil.example/x.png""#));
        // The reply is a child of its parent's vk-comment.
        let parent_at = page.find(&format!(r#"id="comment-{first}""#)).unwrap();
        let reply_at = page.find(&format!(r#"id="comment-{reply}""#)).unwrap();
        let parent_end = page[parent_at..].find("</vk-comment>").unwrap() + parent_at;
        assert!(reply_at > parent_at && reply_at < parent_end, "nested");
        assert!(page.contains(r#"role-tag="Admin""#), "the Admin's tag");
        assert!(
            page.contains(r#"<span class="mono muted">2</span>"#),
            "count"
        );
        assert!(
            page.contains("Sign in</a> to comment"),
            "a Guest is asked to sign in"
        );
    }

    #[sqlx::test]
    async fn reply_renders_the_form_in_place_without_javascript(pool: PgPool) {
        let router = hub(pool.clone());
        let id = setup(&pool, &router).await;
        post(&router, id, "user_jo", &[("body", "First")]).await;
        let c = latest_comment(&pool).await;
        let (_, _, page) = testing::send(
            &router,
            signed_in_get(&format!("/suggestions/{id}?reply={c}"), "user_mk"),
        )
        .await;
        let form_at = page.find(r#"id="form""#).expect("reply form");
        let comment_at = page.find(&format!(r#"id="comment-{c}""#)).unwrap();
        assert!(form_at > comment_at);
        assert!(page.contains(&format!(
            r#"<input type="hidden" name="parent" value="{c}">"#
        )));
        assert!(page.contains(&format!(r#"href="/suggestions/{id}?reply={c}#form""#)));
    }

    #[sqlx::test]
    async fn an_empty_comment_comes_back_in_place(pool: PgPool) {
        let router = hub(pool.clone());
        let id = setup(&pool, &router).await;
        post(&router, id, "user_jo", &[("body", "First")]).await;
        let c = latest_comment(&pool).await;
        let (status, _, page) = post(
            &router,
            id,
            "user_mk",
            &[("body", "   "), ("parent", &c.to_string())],
        )
        .await;
        assert_eq!(status, 200);
        assert!(page.contains("Write something first."));
        assert!(page.contains(r#"id="form""#), "the reply form stays open");
    }

    #[sqlx::test]
    async fn comments_stay_open_whatever_the_status(pool: PgPool) {
        let router = hub(pool.clone());
        let id = setup(&pool, &router).await;
        suggestion::set_status(
            &pool,
            id,
            admin_id(&pool).await,
            &StatusChange::Rejected {
                reason: "No.".into(),
            },
        )
        .await
        .unwrap();
        let (status, _, _) = post(&router, id, "user_jo", &[("body", "Why not?")]).await;
        assert_eq!(status, 303);
    }

    #[sqlx::test]
    async fn the_thirty_first_comment_in_an_hour_is_refused_with_the_reason(pool: PgPool) {
        let router = hub(pool.clone());
        let id = setup(&pool, &router).await;
        let jo = member::find_by_clerk_id(&pool, "user_jo")
            .await
            .unwrap()
            .unwrap();
        for _ in 0..crate::access::rule::COMMENTS_PER_HOUR {
            crate::comment::create(&pool, id, None, jo.id, "x", |_| true)
                .await
                .unwrap()
                .unwrap();
        }
        let (status, _, page) = post(&router, id, "user_jo", &[("body", "One more")]).await;
        assert_eq!(status, 200);
        assert!(
            page.contains("You have written 30 comments in the last hour"),
            "{page}"
        );
        assert!(page.contains("One more"), "keeps what was typed");
        assert_eq!(
            crate::comment::written_last_hour(&pool, jo.id)
                .await
                .unwrap(),
            30
        );
        let (_, _, page) = testing::send(
            &router,
            signed_in_get(&format!("/suggestions/{id}"), "user_jo"),
        )
        .await;
        assert!(
            page.contains("composer-limit"),
            "the limit replaces the composer"
        );

        // Admins are exempt.
        let admin = admin_id(&pool).await;
        for _ in 0..crate::access::rule::COMMENTS_PER_HOUR {
            crate::comment::create(&pool, id, None, admin, "x", |_| true)
                .await
                .unwrap()
                .unwrap();
        }
        let (status, _, _) = post(&router, id, "user_admin", &[("body", "Still here")]).await;
        assert_eq!(status, 303);
    }

    #[sqlx::test]
    async fn a_guest_posting_is_sent_to_sign_in(pool: PgPool) {
        let router = hub(pool.clone());
        let id = setup(&pool, &router).await;
        let (status, location, _) = post(&router, id, "nobody", &[("body", "Hi")]).await;
        assert!((300..400).contains(&status));
        assert!(location.unwrap().starts_with("/sign-in"));
    }

    #[sqlx::test]
    async fn a_comment_stops_the_author_deleting_their_suggestion(pool: PgPool) {
        let router = hub(pool.clone());
        let id = setup(&pool, &router).await;
        post(&router, id, "user_jo", &[("body", "Nice")]).await;
        let (_, _, page) = testing::send(
            &router,
            signed_in_get(&format!("/suggestions/{id}"), "user_mk"),
        )
        .await;
        assert!(!page.contains("Delete suggestion"));
        let (status, _, _) = testing::send(
            &router,
            signed_in_post(&format!("/suggestions/{id}/delete"), "user_mk", &[]),
        )
        .await;
        assert_eq!(status, 403);

        // Once the only Comment is deleted, the author may delete again.
        let c = latest_comment(&pool).await;
        testing::send(
            &router,
            signed_in_post(&format!("/comments/{c}/delete"), "user_jo", &[]),
        )
        .await;
        let (status, _, _) = testing::send(
            &router,
            signed_in_post(&format!("/suggestions/{id}/delete"), "user_mk", &[]),
        )
        .await;
        assert_eq!(status, 303);
    }

    #[sqlx::test]
    async fn a_deleted_comment_with_replies_stays_as_a_placeholder(pool: PgPool) {
        let router = hub(pool.clone());
        let id = setup(&pool, &router).await;
        post(&router, id, "user_jo", &[("body", "Secret plan")]).await;
        let parent = latest_comment(&pool).await;
        post(
            &router,
            id,
            "user_mk",
            &[("body", "Answer"), ("parent", &parent.to_string())],
        )
        .await;
        testing::send(
            &router,
            signed_in_post(&format!("/comments/{parent}/delete"), "user_jo", &[]),
        )
        .await;
        let (_, page) = testing::get(&router, &format!("/suggestions/{id}")).await;
        assert!(!page.contains("Secret plan"));
        assert!(page.contains("Answer"));
        let tag = comment_tag(&page, parent);
        assert!(tag.ends_with(" removed>"), "{tag}");
        assert!(
            page.contains(r#"<span class="mono muted">1</span>"#),
            "count skips it"
        );
    }

    #[sqlx::test]
    async fn a_deleted_members_comment_shows_as_such(pool: PgPool) {
        let router = hub(pool.clone());
        let id = setup(&pool, &router).await;
        post(&router, id, "user_jo", &[("body", "Bye")]).await;
        member::mark_deleted(&pool, "user_jo").await.unwrap();
        let (_, page) = testing::get(&router, &format!("/suggestions/{id}")).await;
        assert!(page.contains("Bye"));
        let c = latest_comment(&pool).await;
        let tag = comment_tag(&page, c);
        assert!(tag.ends_with(" deleted>"), "{tag}");
        assert!(tag.contains(r#"deleted-label="Deleted Member""#), "{tag}");
        assert!(!tag.contains(" removed>"), "{tag}");
    }

    #[sqlx::test]
    async fn rows_show_the_comment_count(pool: PgPool) {
        let router = hub(pool.clone());
        let id = setup(&pool, &router).await;
        let (_, home) = testing::get(&router, "/").await;
        assert!(!home.contains("srow__comments"), "none without Comments");
        post(&router, id, "user_jo", &[("body", "One")]).await;
        post(&router, id, "user_admin", &[("body", "Two")]).await;
        let (_, home) = testing::get(&router, "/").await;
        assert!(home.contains(r#"aria-label="2 comments""#), "{home}");
    }

    #[sqlx::test]
    async fn a_long_chain_of_replies_renders(pool: PgPool) {
        let router = hub(pool.clone());
        let id = setup(&pool, &router).await;
        let jo = member::find_by_clerk_id(&pool, "user_jo")
            .await
            .unwrap()
            .unwrap();
        let mut parent = None;
        for n in 0..200 {
            let c =
                crate::comment::create(&pool, id, parent, jo.id, &format!("Level {n}"), |_| true)
                    .await
                    .unwrap()
                    .unwrap();
            parent = Some(c);
        }
        let (status, page) = testing::get(&router, &format!("/suggestions/{id}")).await;
        assert_eq!(status, 200);
        assert!(page.contains("Level 199"));
        assert_eq!(
            page.matches("<vk-comment ").count(),
            page.matches("</vk-comment>").count()
        );
        assert!(
            page.contains("Reply to </span>") || page.contains("Reply to <a"),
            "deep replies name their parent"
        );
    }
}
