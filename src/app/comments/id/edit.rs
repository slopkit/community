//! `/comments/{id}/edit`: the author or an Admin changes a Comment. Every
//! saved edit keeps the body it replaced as a Revision.

use topcoat::{
    Result,
    context::Cx,
    metadata::Metadata,
    router::{
        error::{forbidden, see_other},
        page,
        request::{Bytes, method},
    },
    view::{View, attributes, view},
};

use crate::{
    access::require,
    app::{
        comments::{EDIT_COMMENT, facts, id::current},
        suggestions::new::pairs,
    },
    comment::{self, BODY_MAX},
    components::{
        vk_alert::{VkAlertVariant, vk_alert},
        vk_button::{VkButtonVariant, vk_button},
        vk_link::vk_link,
        vk_markdown_editor::vk_markdown_editor,
        vk_page_header::vk_page_header,
    },
    db::db,
    member::current_member,
    ui::{
        comment::comment_url,
        suggestion::{home_url, suggestion_url},
    },
};

#[page([GET, POST], with(Metadata::new().title("Edit comment · SlopKit Community")))]
pub async fn edit_comment(cx: &Cx, body: Bytes) -> Result<impl View> {
    let c = current(cx).await?;
    require(cx, EDIT_COMMENT, &facts(&c)).await?;
    let me = current_member(cx).await?.ok_or_else(forbidden)?;
    let back = comment_url(c.suggestion_id, c.id);

    let mut text = c.body.clone();
    let mut error = None;
    if method(cx) == "POST" {
        text = pairs(&body)
            .into_iter()
            .find(|(k, _)| k == "body")
            .map(|(_, v)| v)
            .unwrap_or_default();
        match comment::check_body(&text) {
            Ok(valid) => {
                comment::update(db(cx), c.id, me.id, &valid).await?;
                return Err(see_other(back).into());
            }
            Err(e) => error = Some(e),
        }
    }
    let someone_elses = c.author_id != me.id;
    Ok(view! {
        <nav class="crumbs" aria-label="Breadcrumb">
            vk_link(attrs: attributes! { href=(home_url(cx)) }, "Suggestions")
            <span aria-hidden="true">"/"</span>
            vk_link(attrs: attributes! { href=(suggestion_url(c.suggestion_id)) }, (format!("#{}", c.suggestion_id)))
            <span aria-hidden="true">"/"</span>
            <span aria-current="page">"Edit comment"</span>
        </nav>
        <div class="page--form">
            vk_page_header(attrs: attributes! {
                title="Edit comment"
                description="Admins can see the version you replace."
            })
            if someone_elses {
                vk_alert(variant: VkAlertVariant::Warning, attrs: attributes! { class="notice" },
                    (format!("You are editing {}'s comment. Your edit is kept as a Revision with your name.", c.author()))
                )
            }
            <form method="post" class="sform" novalidate=(true)>
                vk_markdown_editor(attrs: attributes! {
                    error=(error.as_deref())
                    hint="Markdown. Links to images show as links."
                },
                    <label slot="label" for="c-body">"Comment"</label>
                    <textarea id="c-body" name="body" rows="8" maxlength=(BODY_MAX.to_string()) required=(true)>(text.as_str())</textarea>
                )
                <div class="sform__actions">
                    vk_button(variant: VkButtonVariant::Primary,
                        <button type="submit">"Save changes"</button>
                    )
                    vk_button(variant: VkButtonVariant::Ghost,
                        <a href=(back.as_str())>"Cancel"</a>
                    )
                </div>
            </form>
        </div>
    })
}

#[cfg(test)]
mod tests {
    use sqlx::PgPool;

    use crate::{
        app::comments::id::tests::{hub, setup},
        comment,
        testing::{self, signed_in_get, signed_in_post},
    };

    #[sqlx::test]
    async fn the_author_edits_and_a_revision_is_kept(pool: PgPool) {
        let router = hub(pool.clone());
        let (s, c) = setup(&pool, &router).await;
        let url = format!("/comments/{c}/edit");
        let (status, _, form) = testing::send(&router, signed_in_get(&url, "user_jo")).await;
        assert_eq!(status, 200);
        assert!(form.contains("I would use it **daily**."), "{form}");
        let (status, location, _) = testing::send(
            &router,
            signed_in_post(&url, "user_jo", &[("body", "I would use it hourly.")]),
        )
        .await;
        assert_eq!(
            (status, location),
            (303, Some(format!("/suggestions/{s}#comment-{c}")))
        );
        let revisions = comment::revisions(&pool, c).await.unwrap();
        assert_eq!(revisions.len(), 1);
        assert_eq!(revisions[0].body, "I would use it **daily**.");

        let (_, page) = testing::get(&router, &format!("/suggestions/{s}")).await;
        assert!(page.contains("I would use it hourly."));
        assert!(page.contains(" edited"), "shows edited");
    }

    #[sqlx::test]
    async fn another_member_cannot_edit_but_an_admin_can(pool: PgPool) {
        let router = hub(pool.clone());
        let (_, c) = setup(&pool, &router).await;
        let url = format!("/comments/{c}/edit");
        let (status, _, _) = testing::send(&router, signed_in_get(&url, "user_mk")).await;
        assert_eq!(status, 403);
        let (status, _, _) = testing::send(
            &router,
            signed_in_post(&url, "user_mk", &[("body", "Hijack")]),
        )
        .await;
        assert_eq!(status, 403);

        let (_, _, form) = testing::send(&router, signed_in_get(&url, "user_admin")).await;
        assert!(form.contains("You are editing jo's comment."), "{form}");
        let (status, _, _) = testing::send(
            &router,
            signed_in_post(&url, "user_admin", &[("body", "Tidied.")]),
        )
        .await;
        assert_eq!(status, 303);
        let revisions = comment::revisions(&pool, c).await.unwrap();
        assert_eq!(revisions[0].editor(), "boss");
    }

    #[sqlx::test]
    async fn an_empty_edit_comes_back_with_the_error(pool: PgPool) {
        let router = hub(pool.clone());
        let (_, c) = setup(&pool, &router).await;
        let (status, _, body) = testing::send(
            &router,
            signed_in_post(&format!("/comments/{c}/edit"), "user_jo", &[("body", "  ")]),
        )
        .await;
        assert_eq!(status, 200);
        assert!(body.contains("Write something first."));
        assert_eq!(comment::revisions(&pool, c).await.unwrap(), []);
    }
}
