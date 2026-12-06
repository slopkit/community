//! `POST /uploads`: the endpoint `vk-markdown-editor` posts dropped, pasted
//! and picked images to (multipart, field `file`). It answers JSON
//! `{"url": "/uploads/<id>.<ext>", …}`, or `{"error": "…"}` with a 4xx the
//! editor shows on the file's row. `GET /uploads/{name}` serves them
//! (`uploads::name`).

pub mod name;

use std::fmt::Write as _;

use serde_json::{Value, json};
use topcoat::{
    Result,
    context::Cx,
    router::{
        Body, BodyLimit, StatusCode, body_limit,
        content::{Json, multipart::Multipart},
        request::{FromRequest, content_type},
        route, to_bytes,
    },
};

use crate::{
    access::{Facts, Operation, access, permission::UPLOAD},
    analytics::{self, Event, UploadAdded},
    db::db,
    member::current_member,
    upload::{self, MAX_BYTES, Refusal, Refused},
};

/// Upload an image to a Suggestion or Comment. The Member Role grants it,
/// so Contributors and Admins have it too.
pub const UPLOAD_IMAGE: Operation = Operation::new("Upload an image", UPLOAD.create());

/// The multipart overhead allowed on top of one file.
const ENVELOPE: usize = 64 * 1024;

type Answer = (StatusCode, Json<Value>);

fn error(status: StatusCode, message: impl std::fmt::Display) -> Answer {
    (status, Json(json!({ "error": message.to_string() })))
}

#[route(POST, with(BodyLimit::max(MAX_BYTES + ENVELOPE)))]
async fn upload_image(cx: &Cx, multipart: Option<Multipart>) -> Result<Answer> {
    let Some(me) = current_member(cx).await? else {
        return Ok(error(StatusCode::UNAUTHORIZED, "Sign in to upload images."));
    };
    if !access(cx).await?.allows(UPLOAD_IMAGE, &Facts::default()) {
        return Ok(error(StatusCode::FORBIDDEN, "You cannot upload images."));
    }
    let Some(mut multipart) = multipart else {
        return Ok(error(
            StatusCode::BAD_REQUEST,
            "Send the image as multipart/form-data.",
        ));
    };
    let mut file = None;
    loop {
        let Ok(next) = multipart.next_field().await else {
            return Ok(error(
                StatusCode::BAD_REQUEST,
                "The upload was cut off. Try again.",
            ));
        };
        let Some(mut field) = next else { break };
        if field.name() != Some("file") {
            continue;
        }
        let mut data = Vec::new();
        loop {
            match field.chunk().await {
                Ok(Some(chunk)) => {
                    if data.len() + chunk.len() > MAX_BYTES {
                        return Ok(error(StatusCode::PAYLOAD_TOO_LARGE, Refused::TooLarge));
                    }
                    data.extend_from_slice(&chunk);
                }
                Ok(None) => break,
                Err(_) => {
                    return Ok(error(StatusCode::PAYLOAD_TOO_LARGE, Refused::TooLarge));
                }
            }
        }
        file = Some(data);
        break;
    }
    let Some(file) = file.filter(|f| !f.is_empty()) else {
        return Ok(error(StatusCode::BAD_REQUEST, "Choose an image to upload."));
    };
    let input_bytes = file.len();
    Ok(
        match upload::accept(db(cx), upload::store(cx), me.id, file)
            .await
            .map_err(|e| topcoat::Error::msg(format!("{e:#}")))?
        {
            Ok(up) => {
                track_upload(cx, &up, input_bytes, "editor");
                (
                    StatusCode::CREATED,
                    Json(json!({
                        "url": up.url(),
                        "type": up.content_type,
                        "width": up.width,
                        "height": up.height,
                        "animated": up.animated,
                    })),
                )
            }
            Err(refusal) => {
                let status = match &refusal {
                    Refusal::File(Refused::TooLarge) => StatusCode::PAYLOAD_TOO_LARGE,
                    Refusal::File(_) => StatusCode::UNPROCESSABLE_ENTITY,
                    Refusal::TooMany => StatusCode::TOO_MANY_REQUESTS,
                    Refusal::Unavailable => StatusCode::SERVICE_UNAVAILABLE,
                };
                error(status, refusal)
            }
        },
    )
}

/// Tracks `Upload Added` for a stored image.
fn track_upload(cx: &Cx, up: &upload::Upload, input_bytes: usize, via: &'static str) {
    let added = UploadAdded {
        content_type: up.content_type.clone(),
        bytes: i64::from(up.size),
        input_bytes: i64::try_from(input_bytes).unwrap_or(i64::MAX),
        width: up.width,
        height: up.height,
        animated: up.animated,
        via,
    };
    analytics::track(cx, up.owner_id, &Event::UploadAdded(added));
}

/// A form as posted: URL-encoded, or multipart with image files from its
/// `images` field (how the Suggestion and Comment forms upload without JS).
#[derive(Debug, Default)]
pub struct Posted {
    pub pairs: Vec<(String, String)>,
    pub files: Vec<PostedFile>,
}

/// One file from a posted form's `images` field.
#[derive(Debug)]
pub struct PostedFile {
    pub file_name: String,
    /// The bytes, or [`Refused::TooLarge`] when it was over the limit.
    pub bytes: std::result::Result<Vec<u8>, Refused>,
}

/// The body limit of a form that may carry images: every image a post may
/// show, plus the text.
pub fn form_limit() -> BodyLimit {
    BodyLimit::max(upload::MAX_PER_POST * MAX_BYTES + 1024 * 1024)
}

/// Reads a posted form, whichever way it was encoded.
pub async fn read_form(cx: &Cx, body: Body) -> Result<Posted> {
    let multipart = content_type(cx).is_some_and(|t| t.starts_with("multipart/form-data"));
    if !multipart {
        let bytes = to_bytes(body, body_limit(cx)).await?;
        return Ok(Posted {
            pairs: url::form_urlencoded::parse(&bytes)
                .map(|(k, v)| (k.into_owned(), v.into_owned()))
                .collect(),
            files: Vec::new(),
        });
    }
    let mut multipart = <Multipart as FromRequest>::from_request(cx, body).await?;
    let mut posted = Posted::default();
    while let Some(mut field) = multipart.next_field().await? {
        let name = field.name().unwrap_or_default().to_owned();
        if let Some(file_name) = field.file_name().map(str::to_owned) {
            if name != "images" {
                continue;
            }
            let mut data = Vec::new();
            let mut too_large = false;
            while let Some(chunk) = field.chunk().await? {
                if data.len() + chunk.len() > MAX_BYTES {
                    too_large = true;
                    data.clear();
                } else if !too_large {
                    data.extend_from_slice(&chunk);
                }
            }
            if file_name.is_empty() && data.is_empty() {
                continue; // no file chosen
            }
            posted.files.push(PostedFile {
                file_name,
                bytes: if too_large {
                    Err(Refused::TooLarge)
                } else {
                    Ok(data)
                },
            });
        } else {
            posted.pairs.push((name, field.text().await?));
        }
    }
    Ok(posted)
}

/// Stores `files` for `owner` and appends each as `![name](url)` to
/// `source`. Returns the message for the field when any was refused; the
/// accepted ones are in `source` either way.
pub async fn insert_posted(
    cx: &Cx,
    owner: uuid::Uuid,
    files: Vec<PostedFile>,
    source: &mut String,
) -> Result<Option<String>> {
    if files.is_empty() {
        return Ok(None);
    }
    if !access(cx).await?.allows(UPLOAD_IMAGE, &Facts::default()) {
        return Ok(Some("You cannot upload images.".to_owned()));
    }
    let mut problems = Vec::new();
    for file in files {
        let label = file.file_name.replace(['[', ']', '\n', '\r'], "");
        let mut input_bytes = 0;
        let outcome = match file.bytes {
            Err(refused) => Err(Refusal::File(refused)),
            Ok(bytes) => {
                input_bytes = bytes.len();
                upload::accept(db(cx), upload::store(cx), owner, bytes)
                    .await
                    .map_err(|e| topcoat::Error::msg(format!("{e:#}")))?
            }
        };
        match outcome {
            Ok(up) => {
                track_upload(cx, &up, input_bytes, "form");
                let alt = label
                    .rsplit_once('.')
                    .map_or(label.as_str(), |(stem, _)| stem);
                let trimmed = source.trim_end().len();
                source.truncate(trimmed);
                if !source.is_empty() {
                    source.push_str("\n\n");
                }
                let _ = write!(source, "![{alt}]({})", up.url());
            }
            Err(refusal) => problems.push(format!("{label}: {refusal}")),
        }
    }
    Ok((!problems.is_empty()).then(|| problems.join(" ")))
}

#[cfg(test)]
mod tests {
    use std::{fmt::Write as _, sync::Arc};

    use sqlx::PgPool;
    use topcoat::router::Router;

    use super::UPLOAD_IMAGE;
    use crate::{
        access::{Facts, engine::Access, permission::Permission},
        matrix::Rooms,
        member,
        testing::{self, ADMIN_EMAIL, clerk_with, get_with, signed_in_get, signed_in_multipart},
        upload::{
            self, Store, Uploads,
            encode::tests::{jpeg, png},
            store::Memory,
        },
    };

    fn hub(pool: PgPool) -> (Router, Arc<Memory>) {
        let memory = Arc::new(Memory::default());
        let store: Arc<dyn Store> = memory.clone();
        let router = testing::router_with_uploads(
            pool,
            clerk_with(&[
                ("user_mk", "mk", "mk@mail.example"),
                ("user_jo", "jo", "jo@mail.example"),
                ("user_admin", "boss", ADMIN_EMAIL),
            ]),
            Rooms(None),
            Uploads(Some(store)),
        );
        (router, memory)
    }

    async fn post_image(
        router: &Router,
        user: &str,
        name: &str,
        bytes: &[u8],
    ) -> (u16, serde_json::Value) {
        let (status, _, body) = testing::send(
            router,
            signed_in_multipart("/uploads", user, &[], &[("file", name, bytes)]),
        )
        .await;
        (
            status,
            serde_json::from_str(&body).unwrap_or_else(|_| panic!("{status}: {body}")),
        )
    }

    #[test]
    fn uploading_needs_the_upload_create_permission() {
        assert_eq!(
            UPLOAD_IMAGE.permission,
            Permission::parse("upload.create").unwrap()
        );
        assert!(
            !Access::default().allows(UPLOAD_IMAGE, &Facts::default()),
            "a Guest may not"
        );
    }

    #[sqlx::test]
    async fn members_contributors_and_admins_upload(pool: PgPool) {
        let (router, memory) = hub(pool.clone());
        testing::send(&router, signed_in_get("/", "user_jo")).await;
        let jo = member::find_by_clerk_id(&pool, "user_jo")
            .await
            .unwrap()
            .unwrap();
        let contributor: uuid::Uuid =
            sqlx::query_scalar("SELECT id FROM roles WHERE key = 'contributor'")
                .fetch_one(&pool)
                .await
                .unwrap();
        crate::access::role::assign(&pool, jo.id, contributor)
            .await
            .unwrap();

        for user in ["user_mk", "user_jo", "user_admin"] {
            let (status, json) = post_image(&router, user, "shot.png", &png(40, 30)).await;
            assert_eq!(status, 201, "{user}: {json}");
            let url = json["url"].as_str().unwrap();
            assert!(upload::parse_url(url).is_some(), "{url}");
            assert_eq!(
                (json["width"].as_i64(), json["height"].as_i64()),
                (Some(40), Some(30))
            );
        }
        assert_eq!(memory.keys().len(), 3);
    }

    #[sqlx::test]
    async fn a_guest_cannot_upload(pool: PgPool) {
        let (router, memory) = hub(pool);
        let mut request =
            signed_in_multipart("/uploads", "nobody", &[], &[("file", "a.png", &png(2, 2))]);
        request.headers_mut().remove("cookie");
        let (status, _, body) = testing::send(&router, request).await;
        assert_eq!(status, 401, "{body}");
        assert!(body.contains("Sign in to upload images."));
        assert_eq!(memory.keys().len(), 0);
    }

    #[sqlx::test]
    async fn without_the_grant_a_member_cannot_upload(pool: PgPool) {
        let (router, memory) = hub(pool.clone());
        sqlx::query(
            "DELETE FROM role_grants WHERE permission = 'upload.create'
             AND role_id = (SELECT id FROM roles WHERE key = 'member')",
        )
        .execute(&pool)
        .await
        .unwrap();
        let (status, json) = post_image(&router, "user_mk", "a.png", &png(2, 2)).await;
        assert_eq!(status, 403);
        assert_eq!(json["error"], "You cannot upload images.");
        assert_eq!(memory.keys().len(), 0);
        let (_, _, form) =
            testing::send(&router, signed_in_get("/suggestions/new", "user_mk")).await;
        assert!(!form.contains("upload-url"), "the editor offers no uploads");
        assert!(
            !form.contains(r#"name="images""#),
            "nor does the file field"
        );
    }

    #[sqlx::test]
    async fn the_type_is_sniffed_not_taken_from_the_name(pool: PgPool) {
        let (router, memory) = hub(pool);
        let svg = br#"<svg xmlns="http://www.w3.org/2000/svg" onload="alert(1)"/>"#;
        let (status, json) = post_image(&router, "user_mk", "cat.png", svg).await;
        assert_eq!(status, 422);
        assert_eq!(
            json["error"],
            "Only PNG, JPEG, WebP and GIF images can be uploaded."
        );
        // A JPEG called .png is stored as the JPEG it is.
        let (status, json) = post_image(&router, "user_mk", "photo.png", &jpeg(8, 8)).await;
        assert_eq!(status, 201);
        assert_eq!(json["type"], "image/jpeg");
        assert_eq!(
            json["url"].as_str().unwrap().rsplit('.').next(),
            Some("jpg")
        );
        assert_eq!(memory.keys().len(), 1);
    }

    #[sqlx::test]
    async fn over_five_megabytes_is_refused(pool: PgPool) {
        let (router, memory) = hub(pool);
        let mut big = png(4, 4);
        big.resize(upload::MAX_BYTES + 1, 0);
        let (status, json) = post_image(&router, "user_mk", "big.png", &big).await;
        assert_eq!(status, 413);
        assert_eq!(json["error"], "Images can be up to 5 MB.");
        assert_eq!(memory.keys().len(), 0);
    }

    async fn uploaded(router: &Router) -> String {
        let (_, json) = post_image(router, "user_mk", "shot.png", &png(12, 12)).await;
        json["url"].as_str().unwrap().to_owned()
    }

    #[sqlx::test]
    async fn the_hub_serves_its_uploads_with_safe_headers(pool: PgPool) {
        let (router, _) = hub(pool);
        let url = uploaded(&router).await;
        let response = router
            .handle(get_with(
                &url,
                &[
                    ("sec-fetch-site", "same-origin"),
                    ("sec-fetch-dest", "image"),
                ],
            ))
            .await;
        assert_eq!(response.status(), 200);
        let header = |name: &str| {
            response
                .headers()
                .get(name)
                .unwrap()
                .to_str()
                .unwrap()
                .to_owned()
        };
        assert_eq!(header("content-type"), "image/png");
        assert_eq!(header("x-content-type-options"), "nosniff");
        assert_eq!(
            header("cache-control"),
            "private, max-age=31536000, immutable"
        );
        assert_eq!(header("cross-origin-resource-policy"), "same-origin");
        let (_, body) = testing::read(response).await;
        assert!(body.as_bytes().starts_with(b"\x89PNG") || body.starts_with("\u{fffd}PNG"));
    }

    #[sqlx::test]
    async fn other_sites_cannot_hotlink(pool: PgPool) {
        let (router, _) = hub(pool);
        let url = uploaded(&router).await;
        let status = |headers: &'static [(&'static str, &'static str)]| {
            let router = &router;
            let url = url.clone();
            async move {
                router
                    .handle(get_with(&url, headers))
                    .await
                    .status()
                    .as_u16()
            }
        };
        assert_eq!(status(&[("sec-fetch-site", "same-origin")]).await, 200);
        assert_eq!(
            status(&[("sec-fetch-site", "none")]).await,
            200,
            "opened directly"
        );
        assert_eq!(status(&[("sec-fetch-site", "cross-site")]).await, 403);
        assert_eq!(status(&[("sec-fetch-site", "same-site")]).await, 403);
        // Older browsers: the Referer decides.
        assert_eq!(
            status(&[("referer", "http://localhost:3000/suggestions/1")]).await,
            200
        );
        assert_eq!(
            status(&[("referer", "https://evil.example/page")]).await,
            403
        );
        assert_eq!(
            status(&[("referer", "http://localhost:3000.evil.example/")]).await,
            403
        );
        assert_eq!(status(&[]).await, 200, "no header at all");
        // Sec-Fetch-Site wins over a Referer.
        assert_eq!(
            status(&[
                ("sec-fetch-site", "cross-site"),
                ("referer", "http://localhost:3000/")
            ])
            .await,
            403
        );
    }

    #[sqlx::test]
    async fn unknown_or_mistyped_names_are_404(pool: PgPool) {
        let (router, _) = hub(pool);
        let url = uploaded(&router).await;
        let same = [("sec-fetch-site", "same-origin")];
        let wrong_ext = url.replace(".png", ".gif");
        for path in [
            wrong_ext.as_str(),
            "/uploads/0b9d2f43-6f0a-4a3e-9d55-5c1f3c2b7a10.png",
            "/uploads/nothing",
        ] {
            let response = router.handle(get_with(path, &same)).await;
            assert_eq!(response.status(), 404, "{path}");
        }
    }

    #[sqlx::test]
    async fn without_js_the_form_uploads_on_submit(pool: PgPool) {
        let (router, memory) = hub(pool.clone());
        let (_, _, form) =
            testing::send(&router, signed_in_get("/suggestions/new", "user_mk")).await;
        assert!(form.contains(r#"enctype="multipart/form-data""#), "{form}");
        assert!(form.contains(r#"upload-url="/uploads""#));
        assert!(form.contains(r#"<input type="file" id="s-images" name="images" multiple"#));

        let (status, location, body) = testing::send(
            &router,
            signed_in_multipart(
                "/suggestions/new",
                "user_mk",
                &[
                    ("title", "Show traces"),
                    ("body", "Like this:"),
                    ("project", "pot"),
                ],
                &[
                    ("images", "trace [1].png", &png(20, 10)),
                    ("images", "", b""),
                ],
            ),
        )
        .await;
        assert_eq!(status, 303, "{body}");
        let id: i64 = location
            .unwrap()
            .rsplit('/')
            .next()
            .unwrap()
            .parse()
            .unwrap();
        let s = crate::suggestion::find(&pool, id).await.unwrap().unwrap();
        let up_id = upload::referenced(&s.body)[0];
        assert!(
            s.body.starts_with("Like this:\n\n![trace 1](/uploads/"),
            "{}",
            s.body
        );
        let row = upload::find(&pool, up_id).await.unwrap().unwrap();
        assert!(row.attached_at.is_some(), "saving attaches it");
        assert_eq!(memory.keys(), [row.key()]);

        let (_, page) = testing::get(&router, &format!("/suggestions/{id}")).await;
        assert!(
            page.contains(&format!(r#"<img src="{}" alt="trace 1">"#, row.url())),
            "{page}"
        );
    }

    #[sqlx::test]
    async fn a_refused_file_keeps_the_form_with_its_error(pool: PgPool) {
        let (router, _) = hub(pool.clone());
        let (status, _, body) = testing::send(
            &router,
            signed_in_multipart(
                "/suggestions/new",
                "user_mk",
                &[
                    ("title", "Show traces"),
                    ("body", "Text"),
                    ("project", "pot"),
                ],
                &[
                    ("images", "ok.png", &png(4, 4)),
                    ("images", "notes.txt", b"hello"),
                ],
            ),
        )
        .await;
        assert_eq!(status, 200);
        assert!(
            body.contains("notes.txt: Only PNG, JPEG, WebP and GIF images can be uploaded."),
            "{body}"
        );
        assert!(
            body.contains(r#"<noscript><p class="field-error" role="alert">notes.txt: "#),
            "shown without JS too"
        );
        assert!(
            body.contains("Text\n\n![ok](/uploads/"),
            "the accepted one is kept in the text"
        );
        assert_eq!(
            crate::suggestion::written_by(
                &pool,
                member::find_by_clerk_id(&pool, "user_mk")
                    .await
                    .unwrap()
                    .unwrap()
                    .id
            )
            .await
            .unwrap(),
            0
        );
    }

    #[sqlx::test]
    async fn a_suggestion_shows_at_most_ten_images(pool: PgPool) {
        let (router, _) = hub(pool);
        let mut body = String::from("Many:");
        for _ in 0..11 {
            let _ = write!(body, "\n![x]({})", uploaded(&router).await);
        }
        let (status, _, page) = testing::send(
            &router,
            testing::signed_in_post(
                "/suggestions/new",
                "user_mk",
                &[
                    ("title", "Many images"),
                    ("body", &body),
                    ("project", "pot"),
                ],
            ),
        )
        .await;
        assert_eq!(status, 200);
        assert!(
            page.contains("Use at most 10 images in one post; this one has 11."),
            "{page}"
        );
    }

    #[sqlx::test]
    async fn an_edit_uploads_without_js_too(pool: PgPool) {
        let (router, _) = hub(pool.clone());
        let mk = {
            testing::send(&router, signed_in_get("/", "user_mk")).await;
            member::find_by_clerk_id(&pool, "user_mk")
                .await
                .unwrap()
                .unwrap()
        };
        let id =
            crate::app::suggestions::tests::write(&pool, mk.id, "Run Pot on macOS", &["pot"]).await;
        let (status, _, body) = testing::send(
            &router,
            signed_in_multipart(
                &format!("/suggestions/{id}/edit"),
                "user_mk",
                &[
                    ("title", "Run Pot on macOS"),
                    ("body", "Now with a picture."),
                    ("project", "pot"),
                ],
                &[("images", "mac.png", &png(6, 6))],
            ),
        )
        .await;
        assert_eq!(status, 303, "{body}");
        let s = crate::suggestion::find(&pool, id).await.unwrap().unwrap();
        assert_eq!(upload::referenced(&s.body).len(), 1, "{}", s.body);
    }

    async fn comment_setup(pool: &PgPool, router: &Router) -> i64 {
        for user in ["user_mk", "user_jo"] {
            testing::send(router, signed_in_get("/", user)).await;
        }
        let mk = member::find_by_clerk_id(pool, "user_mk")
            .await
            .unwrap()
            .unwrap();
        crate::app::suggestions::tests::write(pool, mk.id, "Run Pot on macOS", &["pot"]).await
    }

    #[sqlx::test]
    async fn the_comment_composer_uploads_and_shows_images(pool: PgPool) {
        let (router, _) = hub(pool.clone());
        let s = comment_setup(&pool, &router).await;
        let page_url = format!("/suggestions/{s}");
        let (_, _, page) = testing::send(&router, signed_in_get(&page_url, "user_jo")).await;
        assert!(
            page.contains(
                r#"class="composer" id="compose" novalidate="" enctype="multipart/form-data""#
            ),
            "{page}"
        );
        assert!(page.contains(r#"upload-url="/uploads""#));
        assert!(page.contains(r#"id="c-new-images" name="images""#));

        // With JS: uploaded first, then posted as Markdown.
        let url = uploaded(&router).await;
        let (status, _, _) = testing::send(
            &router,
            testing::signed_in_post(
                &page_url,
                "user_jo",
                &[
                    ("intent", "comment"),
                    ("body", &format!("Like ![this]({url})")),
                ],
            ),
        )
        .await;
        assert_eq!(status, 303);
        let (id, _) = upload::parse_url(&url).unwrap();
        assert!(
            upload::find(&pool, id)
                .await
                .unwrap()
                .unwrap()
                .attached_at
                .is_some()
        );
        let (_, page) = testing::get(&router, &page_url).await;
        assert!(
            page.contains(&format!(r#"<img src="{url}" alt="this">"#)),
            "{page}"
        );
    }

    #[sqlx::test]
    async fn without_js_a_comment_uploads_on_submit(pool: PgPool) {
        let (router, _) = hub(pool.clone());
        let s = comment_setup(&pool, &router).await;
        let page_url = format!("/suggestions/{s}");
        let (status, _, body) = testing::send(
            &router,
            signed_in_multipart(
                &page_url,
                "user_jo",
                &[("intent", "comment"), ("body", "Screenshot:")],
                &[("images", "mac.png", &png(8, 8))],
            ),
        )
        .await;
        assert_eq!(status, 303, "{body}");
        let body: String = sqlx::query_scalar("SELECT body FROM comments")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert!(
            body.starts_with("Screenshot:\n\n![mac](/uploads/"),
            "{body}"
        );
        let id = upload::referenced(&body)[0];
        assert!(
            upload::find(&pool, id)
                .await
                .unwrap()
                .unwrap()
                .attached_at
                .is_some()
        );

        // A refused file keeps the text and says why, also without JS.
        let (status, _, page) = testing::send(
            &router,
            signed_in_multipart(
                &page_url,
                "user_jo",
                &[("intent", "comment"), ("body", "Another")],
                &[("images", "notes.txt", b"hello")],
            ),
        )
        .await;
        assert_eq!(status, 200);
        assert!(
            page.contains(r#"<noscript><p class="field-error" role="alert">notes.txt: Only PNG"#),
            "{page}"
        );
        assert!(page.contains(">Another</textarea>"));
    }

    #[sqlx::test]
    async fn a_comment_shows_at_most_ten_images(pool: PgPool) {
        let (router, _) = hub(pool.clone());
        let s = comment_setup(&pool, &router).await;
        let mut body = String::from("Many:");
        for _ in 0..11 {
            let _ = write!(body, "\n![x]({})", uploaded(&router).await);
        }
        let (status, _, page) = testing::send(
            &router,
            testing::signed_in_post(
                &format!("/suggestions/{s}"),
                "user_jo",
                &[("intent", "comment"), ("body", &body)],
            ),
        )
        .await;
        assert_eq!(status, 200);
        assert!(
            page.contains("Use at most 10 images in one post; this one has 11."),
            "{page}"
        );
    }

    #[sqlx::test]
    async fn a_comment_edit_uploads_without_js(pool: PgPool) {
        let (router, _) = hub(pool.clone());
        let s = comment_setup(&pool, &router).await;
        let jo = member::find_by_clerk_id(&pool, "user_jo")
            .await
            .unwrap()
            .unwrap();
        let c = crate::comment::create(&pool, s, None, jo.id, "First.", |_| true)
            .await
            .unwrap()
            .unwrap();
        let url = format!("/comments/{c}/edit");
        let (_, _, form) = testing::send(&router, signed_in_get(&url, "user_jo")).await;
        assert!(form.contains(r#"id="c-images" name="images""#), "{form}");
        let (status, _, body) = testing::send(
            &router,
            signed_in_multipart(
                &url,
                "user_jo",
                &[("body", "First, with a picture.")],
                &[("images", "pic.png", &png(5, 5))],
            ),
        )
        .await;
        assert_eq!(status, 303, "{body}");
        let body: String = sqlx::query_scalar("SELECT body FROM comments WHERE id = $1")
            .bind(c)
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(upload::referenced(&body).len(), 1, "{body}");
    }
}
