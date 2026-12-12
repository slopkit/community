//! `/account/api-keys`: the Member's API keys (`crate::api_key`). Make one
//! with a name, its scopes and a lifetime; the key is shown once, right
//! after. Revoke one with `POST ./revoke`.

use std::collections::BTreeSet;

use topcoat::{
    Result,
    context::{Cx, context},
    metadata::Metadata,
    router::{
        error::{SeeOther, bad_request, not_found, redirect, see_other},
        page,
        request::{Bytes, method},
        route,
    },
    view::{View, attributes, component, view},
};
use uuid::Uuid;

use crate::{
    access::{Facts, Operation, access, can, permission::API_KEY, require},
    api_key::{self, ApiKey, Lifetime, NAME_MAX, SCOPES},
    app::suggestions::new::pairs,
    components::{
        vk_alert::{VkAlertVariant, vk_alert},
        vk_button::{VkButtonSize, VkButtonVariant, vk_button},
        vk_checkbox::vk_checkbox,
        vk_input::vk_input,
        vk_link::vk_link,
        vk_page_header::vk_page_header,
        vk_select::vk_select,
    },
    config::Config,
    db::db,
    member::current_member,
    project::FieldErrors,
    ui::{auth::with_next, changelog::ago},
};

/// Make an API key. The Member Role grants it.
pub const CREATE_API_KEY: Operation = Operation::new("Create an API key", API_KEY.create());
/// See one's API keys (Rule `own`).
pub const READ_API_KEYS: Operation = Operation::new("Read API keys", API_KEY.read());
/// Revoke an API key (Rule `own`).
pub const REVOKE_API_KEY: Operation = Operation::new("Revoke an API key", API_KEY.delete());

const PATH: &str = "/account/api-keys";

/// A key just made: shown once, then gone.
struct Made {
    name: String,
    token: String,
}

/// The new-key form as posted, and the key it made.
struct KeyForm {
    name: String,
    chosen: BTreeSet<String>,
    lifetime: String,
    errors: FieldErrors,
    made: Option<Made>,
}

impl KeyForm {
    fn blank() -> Self {
        Self {
            name: String::new(),
            chosen: BTreeSet::new(),
            lifetime: "365".to_owned(),
            errors: FieldErrors::new(),
            made: None,
        }
    }
}

/// Checks the posted form and makes the key; on success the form is blank
/// again and `made` holds the token to show once.
async fn make_key(cx: &Cx, member: Uuid, body: &[u8]) -> Result<KeyForm> {
    let form = pairs(body);
    let field = |k: &str| {
        form.iter()
            .find(|(key, _)| key == k)
            .map(|(_, v)| v.trim().to_owned())
            .unwrap_or_default()
    };
    let name = field("name");
    let chosen: BTreeSet<String> = form
        .iter()
        .filter(|(k, _)| k == "scope")
        .map(|(_, v)| v.clone())
        .collect();
    let lifetime = field("lifetime");
    let mut errors = FieldErrors::new();
    if name.is_empty() {
        errors.insert(
            "name",
            "Name the key, such as the tool that uses it.".into(),
        );
    } else if name.chars().count() > NAME_MAX {
        errors.insert("name", format!("Keep the name to {NAME_MAX} characters."));
    }
    let scopes = api_key::parse_scopes(chosen.iter().map(String::as_str));
    match &scopes {
        None => {
            errors.insert("scope", "Pick scopes from the list.".into());
        }
        Some(s) if s.is_empty() => {
            errors.insert("scope", "Pick at least one scope.".into());
        }
        Some(_) => {}
    }
    let parsed = Lifetime::parse(&lifetime);
    if parsed.is_none() {
        errors.insert("lifetime", "Pick how long the key lasts.".into());
    }
    let (true, Some(scopes), Some(life)) = (errors.is_empty(), scopes, parsed) else {
        return Ok(KeyForm {
            name,
            chosen,
            lifetime,
            errors,
            made: None,
        });
    };
    let signer = &context::<Config>(cx).api_keys;
    let (key, token) = api_key::create(db(cx), signer, member, &name, &scopes, life)
        .await
        .map_err(|e| topcoat::Error::msg(format!("{e:#}")))?;
    tracing::info!(key = %key.id, "API key created");
    Ok(KeyForm {
        made: Some(Made {
            name: key.name,
            token,
        }),
        ..KeyForm::blank()
    })
}

#[page([GET, POST], with(Metadata::new().title("API keys · Mob")))]
pub async fn api_keys(cx: &Cx, body: Bytes) -> Result<impl View> {
    let Some(me) = current_member(cx).await? else {
        return Err(redirect(with_next("/sign-in", PATH, None)).into());
    };
    let mine = Facts {
        owner: Some(me.id),
        ..Facts::default()
    };
    require(cx, READ_API_KEYS, &mine).await?;
    let may_create = access(cx).await?.allows(CREATE_API_KEY, &Facts::default());
    let pool = db(cx);

    let KeyForm {
        name,
        chosen,
        lifetime,
        errors,
        made,
    } = if method(cx) == "POST" {
        require(cx, CREATE_API_KEY, &Facts::default()).await?;
        make_key(cx, me.id, &body).await?
    } else {
        KeyForm::blank()
    };
    let revoked = method(cx) == "GET"
        && topcoat::router::request::uri(cx)
            .query()
            .is_some_and(|q| q.contains("notice=revoked"));
    let keys = api_key::list(pool, me.id).await?;
    let revoke_url = format!("{PATH}/revoke");

    Ok(view! {
        <nav class="crumbs" aria-label="Breadcrumb">
            vk_link(attrs: attributes! { href="/account" }, "Your account")
            <span aria-hidden="true">"/"</span>
            <span aria-current="page">"API keys"</span>
        </nav>
        <div class="page--form">
            vk_page_header(attrs: attributes! {
                title="API keys"
                description="Let a script or an agent use Mob as you, through the JSON API at /api/v1. A key can only do what you can, and only what its scopes name."
            })
            if revoked {
                vk_alert(variant: VkAlertVariant::Success, attrs: attributes! { class="notice" role="status" }, "API key revoked.")
            }
            if let Some(made) = made {
                made_notice(name: made.name, token: made.token)
            }
            if keys.is_empty() {
                <p class="muted">"You have no API keys."</p>
            } else {
                <ul class="keys">
                    for key in &keys {
                        key_row(key: key.clone(), revoke_url: revoke_url.clone())
                    }
                </ul>
            }
            if may_create {
                <h2>"New key"</h2>
                <form method="post" action=(PATH) class="form">
                    vk_input(attrs: attributes! { error=(errors.get("name").map(String::as_str)) },
                        <label slot="label" for="k-name">"Name"</label>
                        <input id="k-name" name="name" maxlength="80" required=(true) value=(name.as_str())>
                    )
                    <fieldset>
                        <legend>"Scopes"</legend>
                        if let Some(error) = errors.get("scope") {
                            <p class="field-error" role="alert">(error.as_str())</p>
                        }
                        for scope in SCOPES {
                            vk_checkbox(
                                <input type="checkbox" name="scope" value=(scope.name()) checked=(chosen.contains(&scope.name()))>
                                (format!("{} ({})", api_key::describe(*scope), scope.name()))
                            )
                        }
                    </fieldset>
                    vk_select(attrs: attributes! { error=(errors.get("lifetime").map(String::as_str)) },
                        <label slot="label" for="k-life">"Expires"</label>
                        <select id="k-life" name="lifetime">
                            for (value, label, _) in Lifetime::CHOICES {
                                <option value=(value) selected=(lifetime == value)>(label)</option>
                            }
                        </select>
                    )
                    vk_button(variant: VkButtonVariant::Primary,
                        <button type="submit">"Create key"</button>
                    )
                </form>
            }
        </div>
    })
}

/// The key just made, shown this once.
#[component]
async fn made_notice(cx: &Cx, name: String, token: String) -> Result<impl View> {
    Ok(view! {
        vk_alert(variant: VkAlertVariant::Success, attrs: attributes! { class="notice" role="status" },
            <p><b>(format!("Key “{name}” created."))</b> " Copy it now: Mob does not show it again."</p>
            vk_input(
                <label slot="label" for="k-token">"API key"</label>
                <input id="k-token" type="text" readonly=(true) value=(token.as_str()) autocomplete="off" spellcheck="false">
            )
            <p class="muted">"Send it as " <code>"Authorization: Bearer <key>"</code> "."</p>
        )
    })
}

#[component]
async fn key_row(cx: &Cx, key: ApiKey, revoke_url: String) -> Result<impl View> {
    let now = chrono::Utc::now();
    let state = if key.revoked_at.is_some() {
        "revoked".to_owned()
    } else if !key.is_active(now) {
        "expired".to_owned()
    } else {
        key.expires_at.map_or_else(
            || "never expires".to_owned(),
            |at| format!("expires {}", at.format("%Y-%m-%d")),
        )
    };
    let used = key
        .last_used_at
        .map_or_else(|| "never used".to_owned(), |at| format!("used {}", ago(at)));
    Ok(view! {
        <li class="keys__row">
            <div>
                <b>(key.name.as_str())</b>
                <p class="muted">(key.scopes.join(" "))</p>
                <p class="muted">(format!("Created {} · {used} · {state}", key.created_at.format("%Y-%m-%d")))</p>
            </div>
            if key.is_active(now) {
                <form method="post" action=(revoke_url.as_str()) class="inline-form">
                    <input type="hidden" name="key" value=(key.id.to_string())>
                    vk_button(variant: VkButtonVariant::Danger, size: VkButtonSize::Sm,
                        <button type="submit">"Revoke"</button>
                    )
                </form>
            }
        </li>
    })
}

/// Revokes one of the Member's keys and returns to the list.
#[route(POST "./revoke")]
pub async fn revoke(cx: &Cx, body: Bytes) -> Result<SeeOther> {
    let Some(me) = current_member(cx).await? else {
        return Err(see_other(with_next("/sign-in", PATH, None)).into());
    };
    let form = pairs(&body);
    let id = form
        .iter()
        .find(|(k, _)| k == "key")
        .and_then(|(_, v)| Uuid::parse_str(v).ok())
        .ok_or_else(|| topcoat::Error::from(bad_request("key is the API key's id")))?;
    let Some(key) = api_key::find(db(cx), id).await? else {
        return Err(not_found().into());
    };
    let facts = Facts {
        owner: Some(key.member_id),
        ..Facts::default()
    };
    if key.member_id != me.id && !can(cx, REVOKE_API_KEY, &facts).await? {
        return Err(not_found().into());
    }
    require(cx, REVOKE_API_KEY, &facts).await?;
    if api_key::revoke(db(cx), id).await? {
        tracing::info!(key = %id, "API key revoked");
    }
    Err(see_other(format!("{PATH}?notice=revoked")).into())
}

#[cfg(test)]
mod tests {
    use sqlx::PgPool;
    use topcoat::router::{Body, request::Request};

    use crate::testing;

    fn bearer(path: &str, token: &str) -> Request {
        Request::get(path)
            .header("authorization", format!("Bearer {token}"))
            .body(Body::default())
            .unwrap()
    }

    #[sqlx::test]
    async fn a_member_makes_a_key_sees_it_once_and_revokes_it(pool: PgPool) {
        let router = testing::router_with(
            pool.clone(),
            testing::clerk_with(&[("user_mk", "mk", "mk@mail.example")]),
        );
        let (status, _, body) = testing::send(
            &router,
            testing::signed_in_get("/account/api-keys", "user_mk"),
        )
        .await;
        assert_eq!(status, 200, "{body}");
        assert!(body.contains("You have no API keys."));

        let (status, _, body) = testing::send(
            &router,
            testing::signed_in_post(
                "/account/api-keys",
                "user_mk",
                &[
                    ("name", "agency"),
                    ("scope", "suggestion.read"),
                    ("scope", "suggestion.create"),
                    ("lifetime", "never"),
                ],
            ),
        )
        .await;
        assert_eq!(status, 200, "{body}");
        let token = body
            .split(r#"id="k-token""#)
            .nth(1)
            .and_then(|rest| rest.split(r#"value=""#).nth(1))
            .and_then(|rest| rest.split('"').next())
            .expect("the new key is shown")
            .to_owned();
        let (status, _, me) = testing::send(&router, bearer("/api/v1/me", &token)).await;
        assert_eq!(status, 200, "{me}");
        assert!(
            me.contains(r#""scopes":["suggestion.read","suggestion.create"]"#),
            "{me}"
        );

        // Shown once: the list has the key but not the token.
        let (_, _, body) = testing::send(
            &router,
            testing::signed_in_get("/account/api-keys", "user_mk"),
        )
        .await;
        assert!(body.contains("agency"));
        assert!(!body.contains(&token));

        let keys = crate::api_key::list(
            &pool,
            crate::member::find_by_clerk_id(&pool, "user_mk")
                .await
                .unwrap()
                .unwrap()
                .id,
        )
        .await
        .unwrap();
        let (status, location, _) = testing::send(
            &router,
            testing::signed_in_post(
                "/account/api-keys/revoke",
                "user_mk",
                &[("key", &keys[0].id.to_string())],
            ),
        )
        .await;
        assert_eq!(status, 303);
        assert_eq!(
            location.as_deref(),
            Some("/account/api-keys?notice=revoked")
        );
        let (status, _, _) = testing::send(&router, bearer("/api/v1/me", &token)).await;
        assert_eq!(status, 401);
    }

    #[sqlx::test]
    async fn a_scope_outside_the_list_is_refused(pool: PgPool) {
        let router = testing::router_with(
            pool,
            testing::clerk_with(&[("user_mk", "mk", "mk@mail.example")]),
        );
        let (status, _, body) = testing::send(
            &router,
            testing::signed_in_post(
                "/account/api-keys",
                "user_mk",
                &[("name", "x"), ("scope", "roles.manage"), ("lifetime", "30")],
            ),
        )
        .await;
        assert_eq!(status, 200);
        assert!(body.contains("Pick scopes from the list."));
        assert!(!body.contains(r#"id="k-token""#));
    }

    #[sqlx::test]
    async fn someone_elses_key_cannot_be_revoked(pool: PgPool) {
        let router = testing::router_with(
            pool.clone(),
            testing::clerk_with(&[
                ("user_mk", "mk", "mk@mail.example"),
                ("user_jo", "jo", "jo@mail.example"),
            ]),
        );
        testing::send(
            &router,
            testing::signed_in_post(
                "/account/api-keys",
                "user_mk",
                &[
                    ("name", "mine"),
                    ("scope", "suggestion.read"),
                    ("lifetime", "30"),
                ],
            ),
        )
        .await;
        testing::send(&router, testing::signed_in_get("/account", "user_jo")).await;
        let mk = crate::member::find_by_clerk_id(&pool, "user_mk")
            .await
            .unwrap()
            .unwrap()
            .id;
        let key = crate::api_key::list(&pool, mk).await.unwrap().remove(0);
        let (status, _, _) = testing::send(
            &router,
            testing::signed_in_post(
                "/account/api-keys/revoke",
                "user_jo",
                &[("key", &key.id.to_string())],
            ),
        )
        .await;
        assert_eq!(status, 404);
        assert!(
            crate::api_key::find(&pool, key.id)
                .await
                .unwrap()
                .unwrap()
                .revoked_at
                .is_none()
        );
    }
}
