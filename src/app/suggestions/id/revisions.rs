//! `/suggestions/{id}/revisions`: every earlier version of a Suggestion,
//! with who replaced it and when, and its Status history. Admins only.

use topcoat::{
    Result,
    context::Cx,
    metadata::Metadata,
    router::page,
    view::{Unescaped, View, attributes, view},
};

use crate::{
    access::{Facts, require},
    app::suggestions::id::{READ_REVISIONS, current},
    components::{
        vk_empty::vk_empty, vk_icon::vk_icon, vk_link::vk_link, vk_page_header::vk_page_header,
    },
    db::db,
    markdown,
    suggestion::{self, Status},
    ui::suggestion::{ago, home_url, status_badge, suggestion_url},
};

#[page(with(Metadata::new().title("Revisions · SlopKit Community")))]
pub async fn revisions_page(cx: &Cx) -> Result<impl View> {
    require(cx, READ_REVISIONS, &Facts::default()).await?;
    let s = current(cx).await?;
    let pool = db(cx);
    let revisions = suggestion::revisions(pool, s.id).await?;
    let history = suggestion::status_history(pool, s.id).await?;
    let back = suggestion_url(s.id);
    Ok(view! {
        <nav class="crumbs" aria-label="Breadcrumb">
            vk_link(attrs: attributes! { href=(home_url(cx)) }, "Suggestions")
            <span aria-hidden="true">"/"</span>
            vk_link(attrs: attributes! { href=(back.as_str()) }, (format!("#{}", s.id)))
            <span aria-hidden="true">"/"</span>
            <span aria-current="page">"Revisions"</span>
        </nav>
        vk_page_header(attrs: attributes! {
            title="Revisions"
            description=(format!("Earlier versions of #{} {}, newest first. Only Admins see this page.", s.id, s.title))
        })
        <div class="revisions">
            <section aria-labelledby="rev-h">
                <h2 id="rev-h" class="revisions__h">"Edits"</h2>
                if revisions.is_empty() {
                    vk_empty(attrs: attributes! { title="Never edited" description="It reads as it was written." },
                        vk_icon(attrs: attributes! { slot="icon" name="history" size="24" })
                    )
                } else {
                    <ol class="revlist">
                        for r in &revisions {
                            <li class="rev">
                                <details>
                                    <summary>
                                        <b>(r.editor())</b>
                                        " edited it on "
                                        <time datetime=(r.edited_at.to_rfc3339())>(r.edited_at.format("%-d %b %Y, %H:%M UTC").to_string())</time>
                                    </summary>
                                    <div class="rev__body">
                                        <p class="rev__label">"The version it replaced"</p>
                                        <h3>(r.title.as_str())</h3>
                                        <p class="rev__projects">
                                            for name in &r.projects {
                                                <span class="proj">(name.as_str())</span>
                                            }
                                        </p>
                                        <div class="prose">(Unescaped::new_unchecked(markdown::render(&r.body)))</div>
                                    </div>
                                </details>
                            </li>
                        }
                    </ol>
                }
            </section>
            <section aria-labelledby="hist-h">
                <h2 id="hist-h" class="revisions__h">"Status history"</h2>
                if history.is_empty() {
                    <p class="muted">"Open since it was written."</p>
                } else {
                    <ol class="histlist">
                        for e in &history {
                            <li>
                                status_badge(status: e.status(), version: e.shipped_version.clone())
                                <span>
                                    <b>(e.actor())</b>
                                    " "
                                    <time datetime=(e.changed_at.to_rfc3339())>(ago(e.changed_at))</time>
                                </span>
                                if let Some(of) = e.duplicate_of.filter(|_| e.status() == Status::Duplicate) {
                                    <span>"of " <a class="link" href=(suggestion_url(of))>(format!("#{of}"))</a></span>
                                }
                                if let Some(reason) = e.rejected_reason.as_deref() {
                                    <p class="histlist__reason">(reason)</p>
                                }
                            </li>
                        }
                    </ol>
                }
            </section>
        </div>
    })
}

#[cfg(test)]
mod tests {
    use sqlx::PgPool;

    use crate::{
        app::suggestions::tests::write,
        member,
        suggestion::{self, Draft, StatusChange},
        testing::{self, ADMIN_EMAIL, clerk_with, signed_in_get},
    };

    #[sqlx::test]
    async fn only_admins_see_revisions_and_status_history(pool: PgPool) {
        let router = testing::router_with(
            pool.clone(),
            clerk_with(&[
                ("user_mk", "mk", "mk@mail.example"),
                ("user_admin", "boss", ADMIN_EMAIL),
            ]),
        );
        for user in ["user_mk", "user_admin"] {
            testing::send(&router, signed_in_get("/", user)).await;
        }
        let mk = member::find_by_clerk_id(&pool, "user_mk")
            .await
            .unwrap()
            .unwrap();
        let admin = member::find_by_clerk_id(&pool, "user_admin")
            .await
            .unwrap()
            .unwrap();
        let id = write(&pool, mk.id, "Run Pot on macOS", &["pot"]).await;
        let draft = Draft {
            title: "Run Pot stacks on macOS".into(),
            body: "New body".into(),
            projects: vec!["pot".into()],
        };
        let valid = suggestion::check(&pool, &draft).await.unwrap().unwrap();
        suggestion::update(&pool, id, mk.id, &valid).await.unwrap();
        suggestion::set_status(
            &pool,
            id,
            admin.id,
            &StatusChange::Rejected {
                reason: "Out of scope.".into(),
            },
        )
        .await
        .unwrap();

        let url = format!("/suggestions/{id}/revisions");
        let (status, _, _) = testing::send(&router, signed_in_get(&url, "user_mk")).await;
        assert_eq!(status, 403, "the author does not see Revisions");
        let (status, location, _) = testing::send(&router, signed_in_get(&url, "nobody")).await;
        assert!(status >= 300 && location.unwrap().starts_with("/sign-in"));

        let (status, _, body) = testing::send(&router, signed_in_get(&url, "user_admin")).await;
        assert_eq!(status, 200);
        assert!(body.contains("<b>mk</b> edited it"), "{body}");
        assert!(body.contains("<h3>Run Pot on macOS</h3>"));
        assert!(body.contains("Because <strong>it</strong> would help."));
        assert!(body.contains("Out of scope."));
        assert!(body.contains("<b>boss</b>"));

        let (_, _, page) = testing::send(
            &router,
            signed_in_get(&format!("/suggestions/{id}"), "user_admin"),
        )
        .await;
        assert!(page.contains("Revisions (1)"));
        let (_, _, page) = testing::send(
            &router,
            signed_in_get(&format!("/suggestions/{id}"), "user_mk"),
        )
        .await;
        assert!(!page.contains("Revisions ("));
    }
}
