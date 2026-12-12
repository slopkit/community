//! `/suggestions/new`: write a Suggestion (design/write.html). A Member who
//! is not a Contributor writes at most three, counting deleted ones; the
//! form says which of the three this is, and at the cap it says why it is
//! gone instead.

use topcoat::{
    Result,
    context::Cx,
    metadata::Metadata,
    router::{
        Body,
        error::{forbidden, see_other},
        page, query_params,
        request::method,
    },
    view::{View, attributes, component, view},
};

use crate::{
    access::{
        Access, Facts, Operation, access, can, permission::SUGGESTION, require,
        rule::SUGGESTION_CAP,
    },
    analytics::{self, Event, SuggestionCreated},
    app::uploads::{UPLOAD_IMAGE, form_limit, insert_posted, read_form},
    components::{
        vk_alert::{VkAlertVariant, vk_alert},
        vk_button::{VkButtonVariant, vk_button},
        vk_chip_select::vk_chip_select,
        vk_icon::vk_icon,
        vk_input::vk_input,
        vk_link::vk_link,
        vk_markdown_editor::vk_markdown_editor,
        vk_page_header::vk_page_header,
    },
    db::db,
    member::current_member,
    project::{self, FieldErrors},
    suggestion::{self, Draft, Hint, Status, TITLE_MAX},
    ui::{
        project::project_name,
        suggestion::{home_url, status_badge, suggestion_url},
    },
    upload,
};

/// Write a Suggestion. The Member Role grants it under the cap; Contributor
/// and Admin grant it without one.
pub const WRITE_SUGGESTION: Operation = Operation::new("Write a suggestion", SUGGESTION.create());

#[query_params]
pub struct NewQuery {
    /// A Project's slug to start with (from its page).
    pub project: Option<String>,
}

/// The facts the cap Rule reads.
pub fn written(n: i64) -> Facts {
    Facts {
        suggestions_written: Some(n),
        ..Facts::default()
    }
}

/// Whether `access` writes without the cap: allowed even at three.
pub fn unlimited(access: &Access) -> bool {
    access.allows(WRITE_SUGGESTION, &written(SUGGESTION_CAP))
}

/// Parses a posted form; `project` repeats.
pub fn pairs(body: &[u8]) -> Vec<(String, String)> {
    url::form_urlencoded::parse(body)
        .map(|(k, v)| (k.into_owned(), v.into_owned()))
        .collect()
}

#[page(
    [GET, POST],
    with(Metadata::new().title("Suggest a feature · Mob")),
    with(form_limit())
)]
pub async fn new_suggestion(cx: &Cx, body: Body) -> Result<impl View> {
    let Some(me) = current_member(cx).await? else {
        // Sends a Guest to sign in and back here.
        require(cx, WRITE_SUGGESTION, &Facts::default()).await?;
        return Err(forbidden().into());
    };
    let access = access(cx).await?;
    if !access.may_attempt(WRITE_SUGGESTION) {
        return Err(forbidden().into());
    }
    let pool = db(cx);
    let count = suggestion::written_by(pool, me.id).await?;
    let allowed = access.allows(WRITE_SUGGESTION, &written(count));

    let mut draft = Draft {
        projects: query_params::<NewQuery>(cx)
            .ok()
            .and_then(|q| q.project.clone())
            .into_iter()
            .collect(),
        ..Draft::default()
    };
    let mut errors = FieldErrors::new();
    let mut at_cap = !allowed;
    let mut refused = None;
    if method(cx) == "POST" && allowed {
        let posted = read_form(cx, body).await?;
        draft = Draft::from_pairs(&posted.pairs);
        refused = insert_posted(cx, me.id, posted.files, &mut draft.body).await?;
        match suggestion::check(pool, &draft).await? {
            Err(e) => errors = e,
            Ok(_) if refused.is_some() => {}
            Ok(valid) => {
                let decide = |n| access.allows(WRITE_SUGGESTION, &written(n));
                match suggestion::create(pool, me.id, &valid, decide).await? {
                    Some(id) => {
                        let created = SuggestionCreated {
                            suggestion_id: id,
                            projects: analytics::project_slugs(pool, id).await,
                            title_chars: analytics::chars(&valid.title),
                            body_chars: analytics::chars(&valid.body),
                            images: analytics::images(&valid.body),
                            nth: count + 1,
                        };
                        analytics::track(cx, me.id, &Event::SuggestionCreated(created));
                        return Err(see_other(suggestion_url(id)).into());
                    }
                    None => at_cap = true,
                }
            }
        }
    }
    if let Some(refused) = refused {
        errors.insert("body", refused);
    }
    let hints = if errors.is_empty() {
        Vec::new()
    } else {
        suggestion::similar(pool, &draft.title, None).await?
    };
    let ordinal = match count + 1 {
        1 => "first",
        2 => "second",
        _ => "third",
    };
    Ok(view! {
        <nav class="crumbs" aria-label="Breadcrumb">
            vk_link(attrs: attributes! { href=(home_url(cx)) }, "Suggestions")
            <span aria-hidden="true">"/"</span>
            <span aria-current="page">"New"</span>
        </nav>
        <div class="page--form">
            vk_page_header(attrs: attributes! {
                title="Suggest a feature"
                description="Say what you want to do and what gets in the way today. Others vote for it; Admins set its Status."
            })
            if at_cap {
                cap_reached()
            } else {
                if !unlimited(access) {
                    vk_alert(variant: VkAlertVariant::Info, attrs: attributes! { class="notice" },
                        "This is your " <b>(format!("{ordinal} of three"))</b> " suggestions. You can vote for as many as you like."
                    )
                }
                suggestion_form(
                    draft: draft,
                    errors: errors,
                    hints: hints,
                    except: None,
                    submit: "Post suggestion".to_owned(),
                    cancel: home_url(cx),
                )
            }
        </div>
    })
}

/// The cap message (design/states.html, "Suggestion limit reached").
#[component]
pub async fn cap_reached(cx: &Cx) -> Result<impl View> {
    Ok(view! {
        vk_alert(variant: VkAlertVariant::Warning, attrs: attributes! { role="status" class="notice" },
            <p><b>"You have written three suggestions,"</b> " the most a Member can write. Deleted ones count too."</p>
            <p class="muted">"You can still vote and comment. Contributors can write more; an Admin grants it."</p>
        )
        vk_button(variant: VkButtonVariant::Secondary,
            <a href=(home_url(cx))>"Back to suggestions"</a>
        )
    })
}

/// The write and edit form: title with similar-title hints, Markdown
/// description, and Projects. Errors show on their fields.
#[component]
pub async fn suggestion_form(
    cx: &Cx,
    draft: Draft,
    errors: FieldErrors,
    hints: Vec<Hint>,
    except: Option<i64>,
    submit: String,
    cancel: String,
) -> Result<impl View> {
    let projects = project::list(db(cx)).await?;
    let e_title = errors.get("title").cloned();
    let e_body = errors.get("body").cloned();
    let e_projects = errors.get("projects").cloned();
    let uploads = may_upload(cx).await?;
    Ok(view! {
        <form method="post" class="sform" novalidate=(true)
            enctype=(uploads.then_some("multipart/form-data"))>
            if !errors.is_empty() {
                vk_alert(variant: VkAlertVariant::Danger, attrs: attributes! { role="alert" }, "Fix the fields marked below.")
            }
            vk_input(attrs: attributes! { error=(e_title.as_deref()) },
                <label slot="label" for="s-title">"Title"</label>
                <input id="s-title" name="title" value=(draft.title.as_str()) maxlength=(TITLE_MAX.to_string())
                    required=(true) autocomplete="off" aria-describedby="similar"
                    data-similar=(true) data-similar-except=(except.map(|id| id.to_string()))>
            )
            no_js_error(error: e_title.clone())
            similar_hints(hints: hints)
            vk_markdown_editor(attrs: attributes! {
                error=(e_body.as_deref())
                hint=(EDITOR_HINT)
                upload-url=(uploads.then_some("/uploads"))
                accept=(upload::ACCEPT)
                upload-hint=(format!("{} Or", upload::HINT))
                data-max-images=(upload::MAX_PER_POST.to_string())
                data-max-bytes=(upload::MAX_BYTES.to_string())
            },
                <label slot="label" for="s-body">"Description"</label>
                <textarea id="s-body" name="body" rows="10" required=(true)>(draft.body.as_str())</textarea>
            )
            no_js_error(error: e_body.clone())
            if uploads {
                image_field(id: "s-images".to_owned())
            }
            vk_chip_select(attrs: attributes! {
                label="Projects"
                hint="Pick every Project it changes. Other is for anything outside them."
                error=(e_projects.as_deref())
            },
                for p in &projects {
                    <label><input type="checkbox" name="project" value=(p.slug.as_str())
                        checked=(draft.projects.contains(&p.slug))> " " project_name(slug: p.slug.clone(), name: p.name.clone())</label>
                }
            )
            <div class="sform__actions">
                vk_button(variant: VkButtonVariant::Primary,
                    <button type="submit">(submit)</button>
                )
                vk_button(variant: VkButtonVariant::Ghost,
                    <a href=(cancel)>"Cancel"</a>
                )
            </div>
        </form>
    })
}

/// The editor's hint where images can be uploaded.
pub const EDITOR_HINT: &str =
    "Markdown. Images are uploaded to the hub; links to images elsewhere show as links.";

/// A field's error as plain text for browsers without JS, where the `vk-*`
/// control cannot show its `error` attribute.
#[component]
pub async fn no_js_error(cx: &Cx, error: Option<String>) -> Result<impl View> {
    Ok(view! {
        if let Some(error) = error {
            <noscript><p class="field-error" role="alert">(error)</p></noscript>
        }
    })
}

/// Whether the Member may upload images here: a bucket is configured and
/// their Roles grant `upload.create`.
pub async fn may_upload(cx: &Cx) -> Result<bool> {
    Ok(upload::store(cx).is_some() && can(cx, UPLOAD_IMAGE, &Facts::default()).await?)
}

/// The file field that uploads images on submit when JS is off. With JS the
/// editor uploads them itself, so the field stays inside `<noscript>`.
#[component]
pub async fn image_field(cx: &Cx, id: String) -> Result<impl View> {
    Ok(view! {
        <noscript>
            <div class="image-field">
                <label for=(id.as_str())>"Add images"</label>
                <input type="file" id=(id.as_str()) name="images" multiple=(true) accept=(upload::ACCEPT)>
                <span class="hint">(format!("{} They are added to the end of the text when you post.", upload::HINT.replace("Drop images here or paste them. ", "")))</span>
            </div>
        </noscript>
    })
}

/// Suggestions with similar titles, under the title field. Filled by
/// `assets/suggestions.js` while typing; without it, after a post.
#[component]
pub async fn similar_hints(cx: &Cx, hints: Vec<Hint>) -> Result<impl View> {
    Ok(view! {
        <div class="similar" id="similar" aria-live="polite" hidden=(hints.is_empty())>
            <h3>"Similar suggestions"</h3>
            <ul>
                for h in &hints {
                    <li>
                        status_badge(status: Status::parse(&h.status).unwrap_or(Status::Open), version: None)
                        <span class="similar__title"><a class="link" href=(suggestion_url(h.id))>(h.title.as_str())</a></span>
                        <span class="mono">(format!("#{}", h.id))</span>
                        <span class="mono similar__votes" aria-label=(format!("{} votes", h.votes))>
                            vk_icon(attrs: attributes! { name="arrow_up" size="13" })
                            (h.votes.to_string())
                        </span>
                    </li>
                }
            </ul>
        </div>
    })
}

#[cfg(test)]
mod tests {
    use sqlx::PgPool;

    use crate::{
        access::role,
        app::suggestions::tests::write,
        member,
        testing::{self, ADMIN_EMAIL, clerk_with, signed_in_get, signed_in_post},
    };

    fn hub(pool: PgPool) -> topcoat::router::Router {
        testing::router_with(
            pool,
            clerk_with(&[
                ("user_mk", "mk", "mk@mail.example"),
                ("user_admin", "boss", ADMIN_EMAIL),
            ]),
        )
    }

    const FORM: &[(&str, &str)] = &[
        ("title", "Run Pot stacks on macOS"),
        ("body", "Tested in CI."),
        ("project", "pot"),
        ("project", "other"),
    ];

    #[sqlx::test]
    async fn a_guest_is_sent_to_sign_in(pool: PgPool) {
        let (status, location, _) = testing::send(
            &testing::router(pool),
            signed_in_get("/suggestions/new", "nobody"),
        )
        .await;
        assert!((300..400).contains(&status), "{status}");
        assert!(location.unwrap().starts_with("/sign-in"));
    }

    #[sqlx::test]
    async fn a_member_writes_a_suggestion_about_two_projects(pool: PgPool) {
        let router = hub(pool.clone());
        let (status, _, body) = testing::send(
            &router,
            signed_in_get("/suggestions/new?project=rig", "user_mk"),
        )
        .await;
        assert_eq!(status, 200);
        assert!(body.contains("<b>first of three</b>"), "{body}");
        assert!(body.contains(r#"value="rig" checked"#), "{body}");

        let (status, location, _) =
            testing::send(&router, signed_in_post("/suggestions/new", "user_mk", FORM)).await;
        assert_eq!(status, 303);
        let url = location.unwrap();
        let (_, _, page) = testing::send(&router, signed_in_get(&url, "user_mk")).await;
        assert!(page.contains("<h1>Run Pot stacks on macOS</h1>"), "{page}");
        assert!(page.contains(r#"<span class="pname__text">Pot</span></a>"#));
        assert!(page.contains(r#"<span class="pname__text">Other</span></a>"#));
    }

    #[sqlx::test]
    async fn errors_come_back_on_their_fields_with_similar_titles(pool: PgPool) {
        let router = hub(pool.clone());
        testing::send(&router, signed_in_get("/", "user_mk")).await;
        let mk = member::find_by_clerk_id(&pool, "user_mk")
            .await
            .unwrap()
            .unwrap();
        write(&pool, mk.id, "Run Pot on macOS", &["pot"]).await;
        let (status, _, body) = testing::send(
            &router,
            signed_in_post(
                "/suggestions/new",
                "user_mk",
                &[("title", "Pot on macOS please"), ("body", "")],
            ),
        )
        .await;
        assert_eq!(status, 200);
        assert!(body.contains("Fix the fields marked below."));
        assert!(body.contains("Say what you want to do"), "body error");
        assert!(body.contains("Pick at least one Project"), "projects error");
        assert!(
            body.contains(r#"value="Pot on macOS please""#),
            "keeps the title"
        );
        assert!(body.contains(">Run Pot on macOS</a>"), "similar hint");
    }

    #[sqlx::test]
    async fn the_fourth_is_refused_with_the_limit_message(pool: PgPool) {
        let router = hub(pool.clone());
        for _ in 0..3 {
            let (status, _, _) =
                testing::send(&router, signed_in_post("/suggestions/new", "user_mk", FORM)).await;
            assert_eq!(status, 303);
        }
        let (status, _, body) =
            testing::send(&router, signed_in_post("/suggestions/new", "user_mk", FORM)).await;
        assert_eq!(status, 200);
        assert!(body.contains("You have written three suggestions,"));
        assert!(!body.contains("Post suggestion"));
        let mk = member::find_by_clerk_id(&pool, "user_mk")
            .await
            .unwrap()
            .unwrap();
        assert_eq!(
            crate::suggestion::written_by(&pool, mk.id).await.unwrap(),
            3
        );
    }

    #[sqlx::test]
    async fn a_contributor_has_no_limit(pool: PgPool) {
        let router = hub(pool.clone());
        testing::send(&router, signed_in_get("/", "user_mk")).await;
        let mk = member::find_by_clerk_id(&pool, "user_mk")
            .await
            .unwrap()
            .unwrap();
        let contributor: uuid::Uuid =
            sqlx::query_scalar("SELECT id FROM roles WHERE key = 'contributor'")
                .fetch_one(&pool)
                .await
                .unwrap();
        role::assign(&pool, mk.id, contributor).await.unwrap();
        for _ in 0..4 {
            let (status, _, _) =
                testing::send(&router, signed_in_post("/suggestions/new", "user_mk", FORM)).await;
            assert_eq!(status, 303);
        }
        let (_, _, body) =
            testing::send(&router, signed_in_get("/suggestions/new", "user_mk")).await;
        assert!(!body.contains("of three"), "no counter for a Contributor");
        assert!(body.contains("Post suggestion"));
    }

    #[sqlx::test]
    async fn an_admin_has_no_limit(pool: PgPool) {
        let router = hub(pool.clone());
        for _ in 0..4 {
            let (status, _, body) = testing::send(
                &router,
                signed_in_post("/suggestions/new", "user_admin", FORM),
            )
            .await;
            assert_eq!(
                status,
                303,
                "{}",
                body.split("<main").nth(1).unwrap_or_default()
            );
        }
    }
}
