//! `/admin/roles`: what each Role grants, and which Members hold which Roles
//! (design/admin-roles.html). Every change is a plain form post, so the
//! screen works without JavaScript; each answers 303 back to the screen.

pub mod new;

use std::collections::HashMap;

use topcoat::{
    Result,
    context::Cx,
    metadata::Metadata,
    router::{
        content::Form,
        error::{SeeOther, bad_request, see_other},
        href, page, query_params, route,
    },
    view::{View, attributes, view},
};
use uuid::Uuid;

use crate::{
    access::{
        CATALOG, Facts, Operation, Permission, Rule,
        permission::ROLES_MANAGE,
        require,
        role::{self, ChangeError, MemberRoles, Role, RoleError, StoredGrant},
    },
    app::admin::admin_nav,
    components::{
        vk_alert::{VkAlertVariant, vk_alert},
        vk_avatar::{VkAvatarSize, vk_avatar},
        vk_button::{VkButtonSize, VkButtonVariant, vk_button},
        vk_checkbox::vk_checkbox,
        vk_icon::vk_icon,
        vk_input::vk_input,
        vk_page_header::vk_page_header,
        vk_select::vk_select,
        vk_sidebar::{VkSidebarStrip, vk_sidebar},
        vk_table::vk_table,
        vk_tag::vk_tag,
    },
    db::db,
    ui::{auth::safe_next, header::initials},
};

/// Give and take Roles, and change what they grant.
pub const MANAGE_ROLES: Operation = Operation::new("Manage roles", ROLES_MANAGE);

/// How many Members the screen lists at once.
const MEMBER_LIMIT: i64 = 50;

#[query_params]
pub struct RolesQuery {
    /// The Role shown, by id; Member when absent.
    pub role: Option<String>,
    /// Find Members whose username contains this.
    pub q: Option<String>,
    /// A refusal to show, by [`notice_code`].
    pub notice: Option<String>,
}

#[page(with(Metadata::new().title("Roles · SlopKit Community")))]
pub async fn roles(cx: &Cx) -> Result<impl View> {
    require(cx, MANAGE_ROLES, &Facts::default()).await?;
    let query = query_params::<RolesQuery>(cx).ok();
    let pool = db(cx);

    let all = role::list(pool).await?;
    let wanted = query
        .and_then(|q| q.role.as_deref())
        .and_then(|id| Uuid::parse_str(id).ok());
    let Some(selected) = wanted
        .and_then(|id| all.iter().find(|r| r.id == id))
        .or_else(|| all.iter().find(|r| r.key.as_deref() == Some(role::MEMBER)))
        .or_else(|| all.first())
        .cloned()
    else {
        return Err(topcoat::Error::msg("no Roles are seeded"));
    };
    let grants = role::grants_of(pool, selected.id).await?;
    let inherited = if selected.key.as_deref() == Some(role::MEMBER) {
        match all.iter().find(|r| r.key.as_deref() == Some(role::GUEST)) {
            Some(guest) => role::grants_of(pool, guest.id).await?,
            None => Vec::new(),
        }
    } else {
        Vec::new()
    };
    let search = query.and_then(|q| q.q.as_deref()).unwrap_or("").to_owned();
    let members = role::members(pool, &search, MEMBER_LIMIT).await?;
    let notice = query
        .and_then(|q| q.notice.as_deref())
        .and_then(notice_message);
    let assignable: Vec<Role> = all.iter().filter(|r| !r.is_implicit()).cloned().collect();
    let back = here(cx);

    Ok(view! {
        vk_page_header(attrs: attributes! {
            title="Roles"
            description="A Role only grants. A Member can do what any of their Roles allows, and everyone holds Guest."
        },
            vk_button(variant: VkButtonVariant::Secondary, attrs: attributes! { slot="actions" },
                <a href=(href!(new::new_role))>
                    vk_icon(attrs: attributes! { name="plus" size="16" })
                    "New role"
                </a>
            )
        )
        admin_nav()
        if let Some(message) = notice {
            vk_alert(variant: VkAlertVariant::Warning, attrs: attributes! { class="notice" role="status" }, (message))
        }
        <div class="roles-grid">
            vk_sidebar(strip: VkSidebarStrip::Md, attrs: attributes! { label="Roles" class="rolelist" },
                for r in &all {
                    <a href=(role_url(cx, r.id)) aria-current=((r.id == selected.id).then_some("page"))>
                        <b>(r.name.as_str())</b>
                        <span>(r.description.as_str())</span>
                        <span class="rolelist__count">(permissions_label(r.grant_count))</span>
                    </a>
                }
            )
            <div class="roles-main">
                <div class="toolbar">
                    <h2>(selected.name.as_str())</h2>
                    <span class="muted">(selected.held_by())</span>
                </div>
                grant_table(selected: selected.clone(), grants: grants.clone(), inherited: inherited.clone(), back: back.clone())
                grant_form(selected: selected.clone(), granted: grants.clone(), back: back.clone())

                <div class="toolbar toolbar--members">
                    <h2>"Members and their roles"</h2>
                    <span class="toolbar__grow"></span>
                    <form method="get" action=(href!(roles)) class="member-search" role="search">
                        <input type="hidden" name="role" value=(selected.id.to_string())>
                        vk_input(
                            <label slot="label" for="member-q" class="sr">"Find a member"</label>
                            <input id="member-q" name="q" type="search" value=(search.as_str()) placeholder="Find a member by username" autocomplete="off">
                        )
                    </form>
                </div>
                member_table(members: members.clone(), assignable: assignable.clone(), back: back.clone(), searched: !search.is_empty())
            </div>
        </div>
    })
}

/// The selected Role's grants, inherited ones first and marked.
#[topcoat::view::component]
async fn grant_table(
    cx: &Cx,
    selected: Role,
    grants: Vec<StoredGrant>,
    inherited: Vec<StoredGrant>,
    back: String,
) -> Result<impl View> {
    Ok(view! {
        if grants.is_empty() && inherited.is_empty() {
            <p class="muted roles-empty">"This role grants nothing yet. Add a permission below."</p>
        } else {
            vk_table(stack_sm: true,
                <table>
                    <thead><tr><th>"Permission"</th><th>"Rules: allowed only if"</th><th></th></tr></thead>
                    <tbody>
                        for item in &inherited {
                            <tr>
                                <td><code class="perm">(item.permission.as_str())</code></td>
                                <td>rules_cell(stored: item.clone())</td>
                                <td class="cell-end"><span class="inherit">"from Guest"</span></td>
                            </tr>
                        }
                        for item in &grants {
                            <tr>
                                <td><code class="perm">(item.permission.as_str())</code></td>
                                <td>rules_cell(stored: item.clone())</td>
                                <td class="cell-end">
                                    if selected.key.as_deref() == Some(role::ADMIN) && item.permission == ROLES_MANAGE.name() {
                                        <span class="inherit">"always"</span>
                                    } else {
                                        <form method="post" action=(href!(revoke_permission))>
                                            <input type="hidden" name="role" value=(selected.id.to_string())>
                                            <input type="hidden" name="permission" value=(item.permission.as_str())>
                                            <input type="hidden" name="back" value=(back.as_str())>
                                            vk_button(variant: VkButtonVariant::Ghost, size: VkButtonSize::Sm,
                                                <button type="submit" aria-label=(format!("Remove {} from {}", item.permission, selected.name))>
                                                    vk_icon(attrs: attributes! { name="close" size="16" })
                                                </button>
                                            )
                                        </form>
                                    }
                                </td>
                            </tr>
                        }
                    </tbody>
                </table>
            )
        }
    })
}

/// The Rules of one grant, or "none".
#[topcoat::view::component]
async fn rules_cell(cx: &Cx, stored: StoredGrant) -> Result<impl View> {
    let permission = stored.parsed();
    let described: Vec<String> = stored
        .rules
        .iter()
        .map(|rule| match permission {
            Some(permission) => rule.describe(permission),
            None => rule.key().to_owned(),
        })
        .collect();
    Ok(view! {
        if described.is_empty() {
            <span class="muted">"none"</span>
        } else {
            for text in &described {
                <span class="rule">(text.as_str())</span>
            }
        }
    })
}

/// Grant a Permission, with any Rules, through the selected Role.
#[topcoat::view::component]
async fn grant_form(
    cx: &Cx,
    selected: Role,
    granted: Vec<StoredGrant>,
    back: String,
) -> Result<impl View> {
    let offered: Vec<Permission> = CATALOG
        .iter()
        .copied()
        .filter(|p| !granted.iter().any(|g| g.permission == p.name()))
        .collect();
    Ok(view! {
        <form method="post" action=(href!(grant_permission)) class="grant-form">
            <h3>"Add a permission"</h3>
            <input type="hidden" name="role" value=(selected.id.to_string())>
            <input type="hidden" name="back" value=(back.as_str())>
            vk_select(attrs: attributes! { class="grant-form__permission" },
                <label slot="label" for="grant-permission">"Permission"</label>
                <select id="grant-permission" name="permission" required=(true)>
                    for permission in &offered {
                        <option value=(permission.name())>(permission.name())</option>
                    }
                </select>
            )
            <fieldset class="grant-form__rules">
                <legend>"Allowed only if"</legend>
                for rule in Rule::ALL {
                    vk_checkbox(
                        <input type="checkbox" name=(format!("rule.{}", rule.key())) value="on">
                        (rule_label(&rule))
                    )
                }
            </fieldset>
            vk_button(variant: VkButtonVariant::Primary,
                <button type="submit">"Add permission"</button>
            )
        </form>
    })
}

/// A Rule in the grant form, before the Permission is known.
fn rule_label(rule: &Rule) -> String {
    match rule {
        Rule::Own => "the Member wrote it (or gave it, for a Vote)".into(),
        other => other.describe(ROLES_MANAGE),
    }
}

/// Members with the Roles given to them, each removable, and a picker to give one more.
#[topcoat::view::component]
async fn member_table(
    cx: &Cx,
    members: Vec<MemberRoles>,
    assignable: Vec<Role>,
    back: String,
    searched: bool,
) -> Result<impl View> {
    Ok(view! {
        if members.is_empty() {
            <p class="muted roles-empty">
                if searched { "No Member has a username like that." } else { "No Members yet." }
            </p>
        } else {
            vk_table(stack_sm: true,
                <table class="member-table">
                    <thead><tr><th>"Member"</th><th>"Roles"</th><th></th></tr></thead>
                    <tbody>
                        for member in &members {
                            <tr>
                                <td>
                                    <div class="member">
                                        vk_avatar(size: VkAvatarSize::Md, attrs: attributes! {
                                            src=(member.image_url.as_deref())
                                            initials=(initials(&member.username))
                                            alt=""
                                        })
                                        <div>
                                            <b>(member.username.as_str())</b>
                                            <small>(format!("joined {}", member.joined.format("%-d %b %Y")))</small>
                                        </div>
                                    </div>
                                </td>
                                <td>
                                    <div class="rolechips">
                                        vk_tag(attrs: attributes! { class="rolechip rolechip--fixed" }, "Member")
                                        for (role_id, name) in &member.roles {
                                            vk_tag(attrs: attributes! { class="rolechip" },
                                                (name.as_str())
                                                <form method="post" action=(href!(take_role))>
                                                    <input type="hidden" name="member" value=(member.id.to_string())>
                                                    <input type="hidden" name="role" value=(role_id.to_string())>
                                                    <input type="hidden" name="back" value=(back.as_str())>
                                                    <button type="submit" class="rolechip__remove" aria-label=(format!("Remove {name} from {}", member.username))>
                                                        vk_icon(attrs: attributes! { name="close" size="12" })
                                                    </button>
                                                </form>
                                            )
                                        }
                                    </div>
                                </td>
                                <td class="cell-end">
                                    assign_form(member: member.clone(), assignable: assignable.clone(), back: back.clone())
                                </td>
                            </tr>
                        }
                    </tbody>
                </table>
            )
        }
    })
}

/// Give one of the Roles `member` does not hold yet.
#[topcoat::view::component]
async fn assign_form(
    cx: &Cx,
    member: MemberRoles,
    assignable: Vec<Role>,
    back: String,
) -> Result<impl View> {
    let missing: Vec<Role> = assignable
        .into_iter()
        .filter(|r| !member.roles.iter().any(|(id, _)| *id == r.id))
        .collect();
    let select_id = format!("give-{}", member.id);
    Ok(view! {
        if !missing.is_empty() {
            <form method="post" action=(href!(give_role)) class="assign-form">
                <input type="hidden" name="member" value=(member.id.to_string())>
                <input type="hidden" name="back" value=(back.as_str())>
                vk_select(
                    <label slot="label" for=(select_id.as_str()) class="sr">(format!("Role to give {}", member.username))</label>
                    <select id=(select_id.as_str()) name="role">
                        for r in &missing {
                            <option value=(r.id.to_string())>(r.name.as_str())</option>
                        }
                    </select>
                )
                vk_button(variant: VkButtonVariant::Secondary, size: VkButtonSize::Sm,
                    <button type="submit" aria-label=(format!("Add role to {}", member.username))>
                        vk_icon(attrs: attributes! { name="plus" size="14" })
                        "Add role"
                    </button>
                )
            </form>
        }
    })
}

fn permissions_label(count: i64) -> String {
    match count {
        1 => "1 permission".into(),
        n => format!("{n} permissions"),
    }
}

fn role_url(cx: &Cx, id: Uuid) -> String {
    format!("{}?role={id}", href!(roles).resolve(cx))
}

/// This page's path and query, to come back to after a change.
fn here(cx: &Cx) -> String {
    topcoat::router::request::uri(cx)
        .path_and_query()
        .map_or_else(|| "/admin/roles".to_owned(), |p| p.as_str().to_owned())
}

/// Back to `back` (a same-site path), with `notice` set when a change was refused.
fn back_to(back: Option<&String>, notice: Option<&RoleError>) -> SeeOther {
    let path = safe_next(back.map(String::as_str));
    let path = if path.starts_with("/admin/roles") {
        path
    } else {
        "/admin/roles".to_owned()
    };
    let mut url = url::Url::parse("http://hub")
        .expect("static URL")
        .join(&path)
        .expect("path");
    let pairs: Vec<(String, String)> = url
        .query_pairs()
        .filter(|(k, _)| k != "notice")
        .map(|(k, v)| (k.into_owned(), v.into_owned()))
        .collect();
    {
        let mut query = url.query_pairs_mut();
        query.clear();
        for (k, v) in &pairs {
            query.append_pair(k, v);
        }
        if let Some(error) = notice {
            query.append_pair("notice", notice_code(error));
        }
    }
    let query = url.query().filter(|q| !q.is_empty());
    see_other(match query {
        Some(q) => format!("{}?{q}", url.path()),
        None => url.path().to_owned(),
    })
}

/// Refusals travel back to the screen as a code, never as text.
pub fn notice_code(error: &RoleError) -> &'static str {
    match error {
        RoleError::BlankName => "blank_name",
        RoleError::NameTaken => "name_taken",
        RoleError::NoSuchRole => "no_such_role",
        RoleError::Implicit => "implicit",
        RoleError::LastWayIn => "last_way_in",
    }
}

fn notice_message(code: &str) -> Option<String> {
    [
        RoleError::BlankName,
        RoleError::NameTaken,
        RoleError::NoSuchRole,
        RoleError::Implicit,
        RoleError::LastWayIn,
    ]
    .into_iter()
    .find(|e| notice_code(e) == code)
    .map(|e| e.to_string())
}

/// The outcome of a change: back to the screen, with a notice when refused.
fn finish(
    back: Option<&String>,
    outcome: std::result::Result<(), ChangeError>,
) -> Result<SeeOther> {
    match outcome {
        Ok(()) => Ok(back_to(back, None)),
        Err(ChangeError::Refused(error)) => Ok(back_to(back, Some(&error))),
        Err(ChangeError::Database(error)) => Err(error.into()),
    }
}

fn uuid_field(fields: &HashMap<String, String>, name: &str) -> Result<Uuid> {
    fields
        .get(name)
        .and_then(|v| Uuid::parse_str(v).ok())
        .ok_or_else(|| bad_request(format!("{name} is missing or not an id")).into())
}

/// Grants a Permission, with the ticked Rules, through a Role.
#[route(POST "./grant")]
pub async fn grant_permission(
    cx: &Cx,
    Form(fields): Form<HashMap<String, String>>,
) -> Result<SeeOther> {
    require(cx, MANAGE_ROLES, &Facts::default()).await?;
    let role_id = uuid_field(&fields, "role")?;
    let permission = fields
        .get("permission")
        .and_then(|name| Permission::parse(name))
        .ok_or_else(|| bad_request("unknown permission"))?;
    let rules: Vec<Rule> = Rule::ALL
        .into_iter()
        .filter(|rule| fields.contains_key(&format!("rule.{}", rule.key())))
        .collect();
    finish(
        fields.get("back"),
        role::set_grant(db(cx), role_id, permission, &rules).await,
    )
}

/// Stops a Role granting a Permission.
#[route(POST "./revoke")]
pub async fn revoke_permission(
    cx: &Cx,
    Form(fields): Form<HashMap<String, String>>,
) -> Result<SeeOther> {
    require(cx, MANAGE_ROLES, &Facts::default()).await?;
    let role_id = uuid_field(&fields, "role")?;
    let permission = fields
        .get("permission")
        .ok_or_else(|| bad_request("permission is missing"))?;
    finish(
        fields.get("back"),
        role::remove_grant(db(cx), role_id, permission).await,
    )
}

/// Gives a Member a Role.
#[route(POST "./assign")]
pub async fn give_role(cx: &Cx, Form(fields): Form<HashMap<String, String>>) -> Result<SeeOther> {
    require(cx, MANAGE_ROLES, &Facts::default()).await?;
    let member = uuid_field(&fields, "member")?;
    let role_id = uuid_field(&fields, "role")?;
    finish(
        fields.get("back"),
        role::assign(db(cx), member, role_id).await,
    )
}

/// Takes a Role from a Member.
#[route(POST "./unassign")]
pub async fn take_role(cx: &Cx, Form(fields): Form<HashMap<String, String>>) -> Result<SeeOther> {
    require(cx, MANAGE_ROLES, &Facts::default()).await?;
    let member = uuid_field(&fields, "member")?;
    let role_id = uuid_field(&fields, "role")?;
    finish(
        fields.get("back"),
        role::unassign(db(cx), member, role_id)
            .await
            .map_err(ChangeError::from),
    )
}

#[cfg(test)]
mod tests {
    use sqlx::PgPool;
    use topcoat::router::{Body, Router, request::Request};

    use crate::{
        access::role,
        testing::{self, ADMIN_EMAIL, clerk_with, signed_in_get, signed_in_post},
    };

    /// A router where `user_admin` is an Admin (by `ADMIN_EMAIL`) and
    /// `user_mk` is a plain Member.
    fn hub(pool: PgPool) -> Router {
        testing::router_with(
            pool,
            clerk_with(&[
                ("user_admin", "slopkit", ADMIN_EMAIL),
                ("user_mk", "mkalinowska", "mk@mail.example"),
            ]),
        )
    }

    async fn id_of(pool: &PgPool, key: &str) -> String {
        role::by_key(pool, key)
            .await
            .unwrap()
            .unwrap()
            .id
            .to_string()
    }

    #[sqlx::test]
    async fn a_guest_is_sent_to_sign_in(pool: PgPool) {
        let request = Request::get("/admin/roles").body(Body::default()).unwrap();
        let (status, location, _) = testing::send(&hub(pool), request).await;
        assert_eq!(status, 307);
        assert_eq!(
            location.as_deref(),
            Some("/sign-in?redirect_url=%2Fadmin%2Froles")
        );
    }

    #[sqlx::test]
    async fn a_member_without_roles_manage_is_forbidden(pool: PgPool) {
        let router = hub(pool);
        let (status, _, _) = testing::send(&router, signed_in_get("/admin/roles", "user_mk")).await;
        assert_eq!(status, 403);
        let (_, _, home) = testing::send(&router, signed_in_get("/", "user_mk")).await;
        assert!(!home.contains(">Admin</a>"), "Admin shown to a Member");
    }

    #[sqlx::test]
    async fn an_admin_sees_roles_and_grants(pool: PgPool) {
        let router = hub(pool);
        let (status, _, body) =
            testing::send(&router, signed_in_get("/admin/roles", "user_admin")).await;
        assert_eq!(status, 200, "{body}");
        for expected in [
            r#"title="Roles""#,
            "Guest",
            "Contributor",
            "suggestion.delete",
            "the Member wrote it",
            "it is Open and has no Comments",
            "from Guest",
            "Members and their roles",
            "Add permission",
            ">Admin</a>",
        ] {
            assert!(body.contains(expected), "missing {expected}");
        }
    }

    #[sqlx::test]
    async fn admin_redirects_to_its_first_section(pool: PgPool) {
        let (status, location, _) =
            testing::send(&hub(pool), signed_in_get("/admin", "user_admin")).await;
        assert_eq!(status, 307);
        assert_eq!(location.as_deref(), Some("/admin/roles"));
    }

    #[sqlx::test]
    async fn an_admin_grants_and_revokes_a_permission(pool: PgPool) {
        let router = hub(pool.clone());
        let contributor = id_of(&pool, role::CONTRIBUTOR).await;
        let back = format!("/admin/roles?role={contributor}");
        let (status, location, _) = testing::send(
            &router,
            signed_in_post(
                "/admin/roles/grant",
                "user_admin",
                &[
                    ("role", &contributor),
                    ("permission", "comment.update"),
                    ("rule.own", "on"),
                    ("back", &back),
                ],
            ),
        )
        .await;
        assert_eq!(status, 303);
        assert_eq!(location.as_deref(), Some(back.as_str()));
        let grants = role::grants_of(&pool, contributor.parse().unwrap())
            .await
            .unwrap();
        let added = grants
            .iter()
            .find(|g| g.permission == "comment.update")
            .unwrap();
        assert_eq!(added.rules, [crate::access::Rule::Own]);

        let (status, _, _) = testing::send(
            &router,
            signed_in_post(
                "/admin/roles/revoke",
                "user_admin",
                &[
                    ("role", &contributor),
                    ("permission", "comment.update"),
                    ("back", &back),
                ],
            ),
        )
        .await;
        assert_eq!(status, 303);
        let grants = role::grants_of(&pool, contributor.parse().unwrap())
            .await
            .unwrap();
        assert!(!grants.iter().any(|g| g.permission == "comment.update"));
    }

    #[sqlx::test]
    async fn a_member_cannot_post_changes(pool: PgPool) {
        let router = hub(pool.clone());
        let admin = id_of(&pool, role::ADMIN).await;
        let (_, _, _) = testing::send(&router, signed_in_get("/", "user_mk")).await;
        let mk = crate::member::find_by_clerk_id(&pool, "user_mk")
            .await
            .unwrap()
            .unwrap();
        let (status, _, _) = testing::send(
            &router,
            signed_in_post(
                "/admin/roles/assign",
                "user_mk",
                &[("member", &mk.id.to_string()), ("role", &admin)],
            ),
        )
        .await;
        assert_eq!(status, 403);
        let grants = role::grants_for(&pool, Some(mk.id)).await.unwrap();
        assert!(
            !grants
                .iter()
                .any(|g| g.permission == crate::access::permission::ROLES_MANAGE)
        );
    }

    #[sqlx::test]
    async fn admin_keeps_roles_manage_with_a_notice(pool: PgPool) {
        let admin = id_of(&pool, role::ADMIN).await;
        let back = format!("/admin/roles?role={admin}");
        let (status, location, _) = testing::send(
            &hub(pool),
            signed_in_post(
                "/admin/roles/revoke",
                "user_admin",
                &[
                    ("role", &admin),
                    ("permission", "roles.manage"),
                    ("back", &back),
                ],
            ),
        )
        .await;
        assert_eq!(status, 303);
        assert_eq!(location, Some(format!("{back}&notice=last_way_in")));
    }

    #[sqlx::test]
    async fn an_admin_gives_and_takes_a_role(pool: PgPool) {
        let router = hub(pool.clone());
        testing::send(&router, signed_in_get("/", "user_mk")).await;
        let mk = crate::member::find_by_clerk_id(&pool, "user_mk")
            .await
            .unwrap()
            .unwrap();
        let contributor = id_of(&pool, role::CONTRIBUTOR).await;
        let form = [
            ("member", mk.id.to_string()),
            ("role", contributor.clone()),
            ("back", "/admin/roles?q=mk".to_owned()),
        ];
        let form: Vec<(&str, &str)> = form.iter().map(|(k, v)| (*k, v.as_str())).collect();

        let (status, location, _) = testing::send(
            &router,
            signed_in_post("/admin/roles/assign", "user_admin", &form),
        )
        .await;
        assert_eq!(
            (status, location.as_deref()),
            (303, Some("/admin/roles?q=mk"))
        );
        let (_, _, body) =
            testing::send(&router, signed_in_get("/admin/roles?q=mk", "user_admin")).await;
        assert!(body.contains("Remove Contributor from mkalinowska"));

        testing::send(
            &router,
            signed_in_post("/admin/roles/unassign", "user_admin", &form),
        )
        .await;
        let (_, _, body) =
            testing::send(&router, signed_in_get("/admin/roles?q=mk", "user_admin")).await;
        assert!(!body.contains("Remove Contributor from mkalinowska"));
    }

    #[sqlx::test]
    async fn changes_only_return_to_the_roles_screen(pool: PgPool) {
        let contributor = id_of(&pool, role::CONTRIBUTOR).await;
        let (_, location, _) = testing::send(
            &hub(pool),
            signed_in_post(
                "/admin/roles/grant",
                "user_admin",
                &[
                    ("role", &contributor),
                    ("permission", "upload.create"),
                    ("back", "https://evil.example/"),
                ],
            ),
        )
        .await;
        assert_eq!(location.as_deref(), Some("/admin/roles"));
    }

    #[sqlx::test]
    async fn an_admin_creates_a_role(pool: PgPool) {
        let router = hub(pool.clone());
        let (status, _, page) =
            testing::send(&router, signed_in_get("/admin/roles/new", "user_admin")).await;
        assert_eq!(status, 200);
        assert!(page.contains("Create role"));

        let (status, location, _) = testing::send(
            &router,
            signed_in_post(
                "/admin/roles/new",
                "user_admin",
                &[
                    ("name", "Moderator"),
                    ("description", "Keeps threads civil"),
                ],
            ),
        )
        .await;
        assert_eq!(status, 303);
        let made = role::list(&pool)
            .await
            .unwrap()
            .into_iter()
            .find(|r| r.name == "Moderator")
            .unwrap();
        assert_eq!(location, Some(format!("/admin/roles?role={}", made.id)));

        let (_, location, _) = testing::send(
            &router,
            signed_in_post("/admin/roles/new", "user_admin", &[("name", "moderator")]),
        )
        .await;
        let location = location.unwrap();
        assert!(
            location.starts_with("/admin/roles/new?notice=name_taken"),
            "{location}"
        );
        let (_, _, page) = testing::send(&router, signed_in_get(&location, "user_admin")).await;
        assert!(page.contains("A role with that name exists already."));
    }
}
