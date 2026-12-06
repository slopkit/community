//! `/suggestions/{id}/edit`: the author or an Admin changes the title,
//! description or Projects. Every saved edit keeps the version it replaced
//! as a Revision.

use topcoat::{
    Result,
    context::Cx,
    metadata::Metadata,
    router::{
        Body,
        error::{forbidden, see_other},
        page,
        request::method,
    },
    view::{View, attributes, view},
};

use crate::{
    access::require,
    analytics::{self, Event, SuggestionEdited},
    app::suggestions::{
        id::{EDIT_SUGGESTION, current, facts},
        new::suggestion_form,
    },
    app::uploads::{form_limit, insert_posted, read_form},
    components::{
        vk_alert::{VkAlertVariant, vk_alert},
        vk_link::vk_link,
        vk_page_header::vk_page_header,
    },
    db::db,
    member::current_member,
    project::FieldErrors,
    suggestion::{self, Draft},
    ui::suggestion::{home_url, suggestion_url},
};

#[page(
    [GET, POST],
    with(Metadata::new().title("Edit suggestion · SlopKit Community")),
    with(form_limit())
)]
pub async fn edit_suggestion(cx: &Cx, body: Body) -> Result<impl View> {
    let s = current(cx).await?;
    require(cx, EDIT_SUGGESTION, &facts(cx, &s).await?).await?;
    let me = current_member(cx).await?.ok_or_else(forbidden)?;
    let pool = db(cx);
    let back = suggestion_url(s.id);

    let mut draft = Draft::from_suggestion(&s);
    let mut errors = FieldErrors::new();
    if method(cx) == "POST" {
        let posted = read_form(cx, body).await?;
        draft = Draft::from_pairs(&posted.pairs);
        let refused = insert_posted(cx, me.id, posted.files, &mut draft.body).await?;
        match suggestion::check(pool, &draft).await? {
            Ok(_) if refused.is_some() => {}
            Ok(valid) => {
                let changed = suggestion::update(pool, s.id, me.id, &valid).await?;
                if changed {
                    let projects = analytics::project_slugs(pool, s.id).await;
                    let edited = SuggestionEdited {
                        suggestion_id: s.id,
                        projects_changed: projects != s.project_slugs,
                        projects,
                        status: s.status().as_str(),
                        title_changed: valid.title != s.title,
                        body_changed: valid.body != s.body,
                        body_chars: analytics::chars(&valid.body),
                        images: analytics::images(&valid.body),
                        by_author: s.author_id == me.id,
                    };
                    analytics::track(cx, me.id, &Event::SuggestionEdited(edited));
                }
                let to = if changed {
                    format!("{back}?notice=saved")
                } else {
                    back
                };
                return Err(see_other(to).into());
            }
            Err(e) => errors = e,
        }
        if let Some(refused) = refused {
            errors.insert("body", refused);
        }
    }
    let hints = if errors.is_empty() {
        Vec::new()
    } else {
        suggestion::similar(pool, &draft.title, Some(s.id)).await?
    };
    let someone_elses = s.author_id != me.id;
    Ok(view! {
        <nav class="crumbs" aria-label="Breadcrumb">
            vk_link(attrs: attributes! { href=(home_url(cx)) }, "Suggestions")
            <span aria-hidden="true">"/"</span>
            vk_link(attrs: attributes! { href=(back.as_str()) }, (format!("#{}", s.id)))
            <span aria-hidden="true">"/"</span>
            <span aria-current="page">"Edit"</span>
        </nav>
        <div class="page--form">
            vk_page_header(attrs: attributes! {
                title="Edit suggestion"
                description="Admins can see the version you replace."
            })
            if someone_elses {
                vk_alert(variant: VkAlertVariant::Warning, attrs: attributes! { class="notice" },
                    (format!("You are editing {}'s suggestion. Your edit is kept as a Revision with your name.", s.author()))
                )
            }
            suggestion_form(
                draft: draft,
                errors: errors,
                hints: hints,
                except: Some(s.id),
                submit: "Save changes".to_owned(),
                cancel: back.clone(),
            )
        </div>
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

    async fn setup(pool: &PgPool, router: &Router) -> i64 {
        for user in ["user_mk", "user_jo", "user_admin"] {
            testing::send(router, signed_in_get("/", user)).await;
        }
        let mk = member::find_by_clerk_id(pool, "user_mk")
            .await
            .unwrap()
            .unwrap();
        write(pool, mk.id, "Run Pot on macOS", &["pot"]).await
    }

    const EDIT: &[(&str, &str)] = &[
        ("title", "Run Pot stacks on macOS, tested in CI"),
        ("body", "A macOS job in CI."),
        ("project", "pot"),
    ];

    #[sqlx::test]
    async fn the_author_edits_even_after_it_left_open(pool: PgPool) {
        let router = hub(pool.clone());
        let id = setup(&pool, &router).await;
        let admin = member::find_by_clerk_id(&pool, "user_admin")
            .await
            .unwrap()
            .unwrap();
        suggestion::set_status(&pool, id, admin.id, &StatusChange::Roadmap)
            .await
            .unwrap();

        let url = format!("/suggestions/{id}/edit");
        let (status, _, form) = testing::send(&router, signed_in_get(&url, "user_mk")).await;
        assert_eq!(status, 200);
        assert!(form.contains(r#"value="Run Pot on macOS""#));
        let (status, location, _) =
            testing::send(&router, signed_in_post(&url, "user_mk", EDIT)).await;
        assert_eq!(
            (status, location),
            (303, Some(format!("/suggestions/{id}?notice=saved")))
        );
        let s = suggestion::find(&pool, id).await.unwrap().unwrap();
        assert_eq!(s.title, "Run Pot stacks on macOS, tested in CI");
        let revisions = suggestion::revisions(&pool, id).await.unwrap();
        assert_eq!(revisions.len(), 1);
        assert_eq!(
            (revisions[0].editor(), revisions[0].title.as_str()),
            ("mk", "Run Pot on macOS")
        );
    }

    #[sqlx::test]
    async fn another_member_cannot_edit(pool: PgPool) {
        let router = hub(pool.clone());
        let id = setup(&pool, &router).await;
        let url = format!("/suggestions/{id}/edit");
        let (status, _, _) = testing::send(&router, signed_in_get(&url, "user_jo")).await;
        assert_eq!(status, 403);
        let (status, _, _) = testing::send(&router, signed_in_post(&url, "user_jo", EDIT)).await;
        assert_eq!(status, 403);
        assert_eq!(suggestion::revision_count(&pool, id).await.unwrap(), 0);
    }

    #[sqlx::test]
    async fn an_admin_edits_and_the_revision_names_them(pool: PgPool) {
        let router = hub(pool.clone());
        let id = setup(&pool, &router).await;
        let url = format!("/suggestions/{id}/edit");
        let (_, _, form) = testing::send(&router, signed_in_get(&url, "user_admin")).await;
        assert!(form.contains("You are editing mk's suggestion."), "{form}");
        let (status, _, _) = testing::send(&router, signed_in_post(&url, "user_admin", EDIT)).await;
        assert_eq!(status, 303);
        let revisions = suggestion::revisions(&pool, id).await.unwrap();
        assert_eq!(revisions[0].editor(), "boss");
    }

    #[sqlx::test]
    async fn edit_errors_come_back_on_their_fields(pool: PgPool) {
        let router = hub(pool.clone());
        let id = setup(&pool, &router).await;
        let url = format!("/suggestions/{id}/edit");
        let (status, _, body) = testing::send(
            &router,
            signed_in_post(
                &url,
                "user_mk",
                &[("title", ""), ("body", "x"), ("project", "pot")],
            ),
        )
        .await;
        assert_eq!(status, 200);
        assert!(body.contains("Give the suggestion a title."));
        assert_eq!(suggestion::revision_count(&pool, id).await.unwrap(), 0);
    }
}
