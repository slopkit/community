//! `/comments/{id}/revisions`: every earlier version of a Comment, with who
//! replaced it and when, and who deleted it. Admins only, and a deleted
//! Comment's Revisions stay readable here.

use topcoat::{
    Result,
    context::Cx,
    metadata::Metadata,
    router::{error::not_found, page},
    view::{Unescaped, View, attributes, view},
};

use crate::{
    access::{Facts, require},
    app::{comments::id::id, suggestions::id::READ_REVISIONS},
    comment,
    components::{
        vk_empty::vk_empty, vk_icon::vk_icon, vk_link::vk_link, vk_page_header::vk_page_header,
    },
    db::db,
    markdown,
    ui::{
        comment::comment_url,
        suggestion::{home_url, suggestion_url},
    },
};

#[page(with(Metadata::new().title("Comment revisions · SlopKit Community")))]
pub async fn comment_revisions(cx: &Cx) -> Result<impl View> {
    require(cx, READ_REVISIONS, &Facts::default()).await?;
    let pool = db(cx);
    let c = match id(cx).parse::<i64>() {
        Ok(n) => comment::find(pool, n, None).await?,
        Err(_) => None,
    }
    .ok_or_else(not_found)?;
    let revisions = comment::revisions(pool, c.id).await?;
    let deleted_by = comment::deleted_by(pool, c.id).await?;
    let fmt = |at: chrono::DateTime<chrono::Utc>| at.format("%-d %b %Y, %H:%M UTC").to_string();
    Ok(view! {
        <nav class="crumbs" aria-label="Breadcrumb">
            vk_link(attrs: attributes! { href=(home_url(cx)) }, "Suggestions")
            <span aria-hidden="true">"/"</span>
            vk_link(attrs: attributes! { href=(suggestion_url(c.suggestion_id)) }, (format!("#{}", c.suggestion_id)))
            <span aria-hidden="true">"/"</span>
            <span aria-current="page">"Comment revisions"</span>
        </nav>
        vk_page_header(attrs: attributes! {
            title="Comment revisions"
            description=(format!("Earlier versions of {}'s comment, newest first. Only Admins see this page.", c.author()))
        })
        <div class="revisions">
            <section aria-labelledby="now-h">
                <h2 id="now-h" class="revisions__h">"Now"</h2>
                if let Some(who) = &deleted_by {
                    <p class="muted">
                        (format!("Deleted by {}", who.as_deref().unwrap_or(crate::member::DELETED_MEMBER)))
                        if let Some(at) = c.deleted_at {
                            (format!(" on {}.", fmt(at)))
                        }
                        " Members see “This comment was deleted.” where it had replies."
                    </p>
                } else {
                    <p><a class="link" href=(comment_url(c.suggestion_id, c.id))>"See it in the thread"</a></p>
                }
                <div class="prose">(Unescaped::new_unchecked(markdown::render(&c.body)))</div>
            </section>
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
                                        <time datetime=(r.edited_at.to_rfc3339())>(fmt(r.edited_at))</time>
                                    </summary>
                                    <div class="rev__body">
                                        <p class="rev__label">"The version it replaced"</p>
                                        <div class="prose">(Unescaped::new_unchecked(markdown::render(&r.body)))</div>
                                    </div>
                                </details>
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
        app::comments::id::tests::{hub, id_of, setup},
        comment,
        testing::{self, signed_in_get},
    };

    #[sqlx::test]
    async fn only_admins_see_comment_revisions_even_after_deletion(pool: PgPool) {
        let router = hub(pool.clone());
        let (s, c) = setup(&pool, &router).await;
        let jo = id_of(&pool, "user_jo").await;
        comment::update(&pool, c, jo, "Second thoughts.")
            .await
            .unwrap();
        let url = format!("/comments/{c}/revisions");

        let (status, _, _) = testing::send(&router, signed_in_get(&url, "user_jo")).await;
        assert_eq!(status, 403, "not even the author");
        let (status, _, body) = testing::send(&router, signed_in_get(&url, "user_admin")).await;
        assert_eq!(status, 200);
        assert!(body.contains("<b>jo</b> edited it"), "{body}");
        assert!(body.contains("I would use it <strong>daily</strong>."));

        let (_, _, page) = testing::send(
            &router,
            signed_in_get(&format!("/suggestions/{s}"), "user_admin"),
        )
        .await;
        assert!(page.contains(&format!("/comments/{c}/revisions")));
        let (_, _, page) = testing::send(
            &router,
            signed_in_get(&format!("/suggestions/{s}"), "user_mk"),
        )
        .await;
        assert!(!page.contains("/revisions\""));

        comment::delete(&pool, c, jo).await.unwrap();
        let (status, _, body) = testing::send(&router, signed_in_get(&url, "user_admin")).await;
        assert_eq!(status, 200);
        assert!(body.contains("Deleted by jo"), "{body}");
    }
}
