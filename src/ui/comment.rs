//! The Comments under a Suggestion (design/suggestion.html, COMPONENTS.md
//! "vk-comment-thread"): the thread of `vk-comment`s, each with its score,
//! Reply, Edit and Delete, and the composer.
//!
//! Everything posts without JavaScript. Reply is a link to
//! `?reply=<id>#form`, which renders the reply form in place under that
//! Comment; `assets/comments.js` opens the same form inline instead and
//! sends Comment Votes with `fetch`.

use chrono::{DateTime, Utc};
use topcoat::{
    Result,
    context::Cx,
    view::{Unescaped, View, attributes, component, view},
};
use uuid::Uuid;

use crate::{
    access::can,
    app::{
        comments::{DELETE_COMMENT, EDIT_COMMENT, facts},
        suggestions::new::{EDITOR_HINT, image_field, may_upload, no_js_error},
    },
    comment::{BODY_MAX, Comment, Entry, MAX_NESTING, Thread},
    components::{
        vk_alert::{VkAlertVariant, vk_alert},
        vk_button::{VkButtonSize, VkButtonVariant, vk_button},
        vk_comment_thread::vk_comment_thread,
        vk_icon::vk_icon,
        vk_markdown_editor::vk_markdown_editor,
        vk_score::{VkScoreValue, vk_score},
    },
    markdown,
    ui::{
        auth::with_next,
        suggestion::{ago, suggestion_url},
    },
    upload,
};

/// The address of Comment `id` on its Suggestion's page.
pub fn comment_url(suggestion: i64, id: i64) -> String {
    format!("{}#comment-{id}", suggestion_url(suggestion))
}

/// What the viewer may do in a thread, worked out once per page.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Viewer {
    /// The signed-in Member; `None` for a Guest.
    pub member: Option<Uuid>,
    /// Some grant of Write a comment exists (Members, Admins).
    pub may_write: bool,
    /// While the hourly limit holds: when it lifts.
    pub limited_until: Option<DateTime<Utc>>,
    /// Admins: links to each edited Comment's Revisions.
    pub may_revisions: bool,
}

/// What a composer shows: after a failed post, what was typed and why it
/// failed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Draft {
    /// The Comment being answered; `None` for the composer on top.
    pub parent: Option<i64>,
    pub body: String,
    pub error: Option<String>,
}

/// "in 12 minutes", rounded up, for the hourly-limit message.
pub fn until(at: DateTime<Utc>) -> String {
    let minutes = ((at - Utc::now()).num_seconds().max(1) + 59) / 60;
    if minutes == 1 {
        "in a minute".into()
    } else {
        format!("in {minutes} minutes")
    }
}

/// Escapes text for an HTML attribute value or text.
fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(ch),
        }
    }
    out
}

/// The opening `<vk-comment …>` tag of `c`, every value escaped.
///
/// The thread is written as a flat list of Comments in page order, each
/// opening its `vk-comment` and closing the ones that end before it
/// ([`crate::comment::thread`]), so a long chain of replies never recurses while
/// rendering. `view!` cannot leave an element open, so the tags are
/// written here.
pub fn open_tag(c: &Comment) -> String {
    let mut tag = format!(
        r##"<vk-comment id="comment-{id}" author="{author}" time="{time}" datetime="{datetime}" href="#comment-{id}" deleted-label="Deleted Member" removed-label="This comment was deleted.""##,
        id = c.id,
        author = escape(c.author()),
        time = escape(&ago(c.created_at)),
        datetime = c.created_at.to_rfc3339(),
    );
    if let Some(src) = &c.author_image {
        tag.push_str(r#" avatar=""#);
        tag.push_str(&escape(src));
        tag.push('"');
    }
    if c.author_admin {
        tag.push_str(r#" role-tag="Admin""#);
    }
    if c.edited_at.is_some() && !c.is_deleted() {
        tag.push_str(" edited");
    }
    if c.is_deleted() {
        tag.push_str(" removed");
    } else if c.author_name.is_none() {
        tag.push_str(" deleted");
    }
    tag.push('>');
    tag
}

/// `n` closing `</vk-comment>` tags.
fn closes(n: usize) -> Unescaped<String> {
    Unescaped::new_unchecked("</vk-comment>".repeat(n))
}

/// The section under a Suggestion: heading with the count, composer, and
/// the thread. `reply` is the Comment whose reply form is open.
#[component]
pub async fn comments_section(
    cx: &Cx,
    suggestion: i64,
    thread: Thread,
    viewer: Viewer,
    reply: Option<i64>,
    draft: Draft,
) -> Result<impl View> {
    let top = if draft.parent.is_none() {
        draft.clone()
    } else {
        Draft::default()
    };
    let count = thread.count();
    Ok(view! {
        <section class="comments" id="comments" aria-labelledby="comments-h">
            <h2 id="comments-h" class="comments__h">"Comments " <span class="mono muted">(count.to_string())</span></h2>
            composer(suggestion: suggestion, draft: top, viewer: viewer.clone(), anchor: "compose".to_owned())
            if thread.entries.is_empty() {
                <p class="muted comments__empty">"No comments yet."</p>
            } else {
                vk_comment_thread(attrs: attributes! { label="Comments" max-indent=(MAX_NESTING.to_string()) },
                    for e in &thread.entries {
                        (closes(e.close_before))
                        (Unescaped::new_unchecked(open_tag(&e.comment)))
                        comment_content(suggestion: suggestion, entry: e.clone(), viewer: viewer.clone(), reply: reply, draft: draft.clone())
                    }
                    (closes(thread.close_after))
                )
            }
            if viewer.may_write && viewer.limited_until.is_none() {
                <template id="reply-template">
                    composer(suggestion: suggestion, draft: Draft { parent: Some(0), ..Draft::default() }, viewer: viewer.clone(), anchor: "form".to_owned())
                </template>
            }
        </section>
    })
}

/// What goes inside a Comment's `vk-comment`, before its replies: the body
/// and the actions row (score, Reply, Edit, Revisions, Delete), with the
/// reply form when it is open.
#[component]
pub async fn comment_content(
    cx: &Cx,
    suggestion: i64,
    entry: Entry,
    viewer: Viewer,
    reply: Option<i64>,
    draft: Draft,
) -> Result<impl View> {
    let c = entry.comment.clone();
    let removed = c.is_deleted();
    let body = (!removed).then(|| Unescaped::new_unchecked(markdown::render(&c.body)));
    let may_edit = !removed && can(cx, EDIT_COMMENT, &facts(&c)).await?;
    let may_delete = !removed && can(cx, DELETE_COMMENT, &facts(&c)).await?;
    let replying = !removed && reply == Some(c.id);
    let reply_draft = if draft.parent == Some(c.id) {
        draft.clone()
    } else {
        Draft {
            parent: Some(c.id),
            ..Draft::default()
        }
    };
    let may_reply = !removed && (viewer.member.is_none() || viewer.may_write);
    let reply_href = format!("{}?reply={}#form", suggestion_url(suggestion), c.id);
    let reply_href = if viewer.member.is_none() {
        with_next("/sign-in", &reply_href, None)
    } else {
        reply_href
    };
    let edited = c.edited_at.is_some();
    Ok(view! {
        if let Some((id, name)) = &entry.reply_to {
            <p class="creplyto">
                vk_icon(attrs: attributes! { name="corner_down_right" size="13" })
                "Reply to " <a href=(format!("#comment-{id}"))>(name.as_str())</a>
            </p>
        }
        if let Some(body) = body {
            (body)
        }
        if !removed {
            <div slot="actions" class="cactions">
                score(suggestion: suggestion, comment: c.clone(), viewer: viewer.clone())
                if may_reply {
                    <a href=(reply_href.as_str()) data-reply=(c.id.to_string()) aria-label=(format!("Reply to {}", c.author()))>
                        vk_icon(attrs: attributes! { name="reply" size="14" }) "Reply"
                    </a>
                }
                if may_edit {
                    <a href=(format!("/comments/{}/edit", c.id))>vk_icon(attrs: attributes! { name="edit" size="14" }) "Edit"</a>
                }
                if viewer.may_revisions && edited {
                    <a href=(format!("/comments/{}/revisions", c.id))>vk_icon(attrs: attributes! { name="history" size="14" }) "Revisions"</a>
                }
                if may_delete {
                    delete_comment(comment: c.clone(), mine: viewer.member == Some(c.author_id), replies: entry.has_replies)
                }
                if replying {
                    <div class="creply">
                        composer(suggestion: suggestion, draft: reply_draft, viewer: viewer.clone(), anchor: "form".to_owned())
                    </div>
                }
            </div>
        }
    })
}

/// The up/down score. It posts without JavaScript; a Guest's buttons lead
/// to Sign in and back; a Member's own Comment shows its score unpressable.
#[component]
pub async fn score(
    cx: &Cx,
    suggestion: i64,
    comment: Comment,
    viewer: Viewer,
) -> Result<impl View> {
    let c = comment;
    let value = match c.my_vote {
        Some(1) => Some(VkScoreValue::Up),
        Some(-1) => Some(VkScoreValue::Down),
        _ => None,
    };
    let up = if value == Some(VkScoreValue::Up) {
        "none"
    } else {
        "up"
    };
    let down = if value == Some(VkScoreValue::Down) {
        "none"
    } else {
        "down"
    };
    let own = viewer.member == Some(c.author_id);
    let label = format!("Score of {}'s comment", c.author());
    Ok(view! {
        if viewer.member.is_none() {
            <form method="get" action="/sign-in" class="cscore">
                <input type="hidden" name="redirect_url" value=(comment_url(suggestion, c.id))>
                vk_score(attrs: attributes! { score=(c.score.to_string()) label=(label.as_str()) label-up="Sign in to vote up" label-down="Sign in to vote down" },
                    <button slot="up" type="submit" aria-pressed="false">"Vote up"</button>
                    <button slot="down" type="submit" aria-pressed="false">"Vote down"</button>
                )
            </form>
        } else {
            <form method="post" action=(format!("/comments/{}/score", c.id)) class="cscore">
                vk_score(value: value, disabled: own, attrs: attributes! {
                    score=(c.score.to_string())
                    label=(label.as_str())
                    title=(own.then_some("Your comment"))
                },
                    <button slot="up" type="submit" name="score" value=(up) aria-pressed=(if value == Some(VkScoreValue::Up) { "true" } else { "false" }) disabled=(own)>"Vote up"</button>
                    <button slot="down" type="submit" name="score" value=(down) aria-pressed=(if value == Some(VkScoreValue::Down) { "true" } else { "false" }) disabled=(own)>"Vote down"</button>
                )
            </form>
        }
    })
}

/// Delete, behind a confirmation that works without JavaScript.
#[component]
async fn delete_comment(cx: &Cx, comment: Comment, mine: bool, replies: bool) -> Result<impl View> {
    Ok(view! {
        <details class="cdelete">
            <summary>vk_icon(attrs: attributes! { name="trash" size="14" }) "Delete"</summary>
            <form method="post" action=(format!("/comments/{}/delete", comment.id))>
                <p>
                    if replies {
                        "Its replies stay, under “This comment was deleted.”"
                    } else if mine {
                        "It disappears from the thread."
                    } else {
                        (format!("{}'s comment disappears from the thread. Admins still see it in its Revisions.", comment.author()))
                    }
                </p>
                vk_button(variant: VkButtonVariant::Danger, size: VkButtonSize::Sm,
                    <button type="submit">"Delete comment"</button>
                )
            </form>
        </details>
    })
}

/// The Markdown composer, on top of the thread or (with a parent) under the
/// Comment it answers. A Guest gets a sign-in link; a Member over the hourly
/// limit gets the reason and when it lifts.
#[component]
pub async fn composer(
    cx: &Cx,
    suggestion: i64,
    draft: Draft,
    viewer: Viewer,
    anchor: String,
) -> Result<impl View> {
    let back = match draft.parent {
        Some(parent) => format!("{}?reply={parent}#form", suggestion_url(suggestion)),
        None => format!("{}#compose", suggestion_url(suggestion)),
    };
    let field = match draft.parent {
        Some(parent) => format!("c-reply-{parent}"),
        None => "c-new".to_owned(),
    };
    let cancel = draft.parent.map(|p| comment_url(suggestion, p));
    // Over the limit, the reason replaces the form, unless the Member just
    // typed something: then the form stays with it, and the reason as error.
    let limited = viewer
        .limited_until
        .filter(|_| draft.body.trim().is_empty());
    let uploads = viewer.member.is_some() && may_upload(cx).await?;
    let images = format!("{field}-images");
    Ok(view! {
        if viewer.member.is_none() {
            if draft.parent.is_none() {
                <p class="composer-guest" id=(anchor.as_str())>
                    <a class="link" href=(with_next("/sign-in", &back, None))>"Sign in"</a>
                    " to comment and vote on comments."
                </p>
            }
        } else if !viewer.may_write {
        } else if let Some(at) = limited {
            vk_alert(variant: VkAlertVariant::Warning, attrs: attributes! { id=(anchor.as_str()) class="composer-limit" role="status" },
                (format!(
                    "You have written {} comments in the last hour, the most a Member can. You can comment again {}.",
                    crate::access::rule::COMMENTS_PER_HOUR,
                    until(at)
                ))
            )
        } else {
            <form method="post" action=(back.as_str()) class="composer" id=(anchor.as_str()) novalidate=(true)
                enctype=(uploads.then_some("multipart/form-data"))>
                <input type="hidden" name="intent" value="comment">
                if let Some(parent) = draft.parent {
                    <input type="hidden" name="parent" value=(parent.to_string())>
                }
                vk_markdown_editor(attrs: attributes! {
                    error=(draft.error.as_deref())
                    hint=(if uploads { EDITOR_HINT } else { "Markdown. Links to images show as links." })
                    upload-url=(uploads.then_some("/uploads"))
                    accept=(upload::ACCEPT)
                    upload-hint=(format!("{} Or", upload::HINT))
                    data-max-images=(upload::MAX_PER_POST.to_string())
                    data-max-bytes=(upload::MAX_BYTES.to_string())
                },
                    <label slot="label" class="sr" for=(field.as_str())>
                        (if draft.parent.is_some() { "Write a reply" } else { "Write a comment" })
                    </label>
                    <textarea id=(field.as_str()) name="body" rows=(if draft.parent.is_some() { "3" } else { "4" })
                        maxlength=(BODY_MAX.to_string()) required=(true)
                        placeholder=(if draft.parent.is_some() { "Write a reply in Markdown" } else { "Write a comment in Markdown" })>(draft.body.as_str())</textarea>
                    <div slot="actions" class="composer__actions">
                        if let Some(cancel) = &cancel {
                            vk_button(variant: VkButtonVariant::Ghost, size: VkButtonSize::Sm,
                                <a href=(cancel.as_str()) data-reply-cancel=(true)>"Cancel"</a>
                            )
                        }
                        vk_button(variant: VkButtonVariant::Primary, size: VkButtonSize::Sm,
                            <button type="submit">(if draft.parent.is_some() { "Post reply" } else { "Post comment" })</button>
                        )
                    </div>
                )
                no_js_error(error: draft.error.clone())
                if uploads {
                    image_field(id: images.clone())
                }
            </form>
        }
    })
}

#[cfg(test)]
mod tests {
    use chrono::Duration;

    use super::*;

    #[test]
    fn the_opening_tag_escapes_what_members_control() {
        let c = Comment {
            id: 7,
            suggestion_id: 1,
            parent_id: None,
            author_id: Uuid::nil(),
            author_name: Some(r#"a"><script>"#.into()),
            author_image: Some("https://img.example/a?b=1&c=2".into()),
            author_admin: true,
            body: String::new(),
            score: 0,
            my_vote: None,
            created_at: Utc::now(),
            edited_at: Some(Utc::now()),
            deleted_at: None,
        };
        let tag = open_tag(&c);
        assert!(
            tag.contains(r#"author="a&quot;&gt;&lt;script&gt;""#),
            "{tag}"
        );
        assert!(tag.contains(r#"avatar="https://img.example/a?b=1&amp;c=2""#));
        assert!(tag.contains(r#"role-tag="Admin""#));
        assert!(tag.ends_with(" edited>"));
    }

    #[test]
    fn the_limit_says_when_it_lifts() {
        let now = Utc::now();
        assert_eq!(until(now + Duration::seconds(20)), "in a minute");
        assert_eq!(until(now + Duration::seconds(90)), "in 2 minutes");
        assert_eq!(until(now + Duration::minutes(12)), "in 12 minutes");
    }
}
