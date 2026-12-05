//! `/admin/roles/new`: name a Role, then give it Permissions on the Roles screen.

use serde::Deserialize;
use topcoat::{
    Result,
    context::Cx,
    metadata::Metadata,
    router::{
        content::Form,
        error::{SeeOther, see_other},
        href, page, query_params, route,
    },
    view::{View, attributes, view},
};

use crate::{
    access::{
        Facts, require,
        role::{self, ChangeError},
    },
    app::admin::roles::{MANAGE_ROLES, notice_code, roles},
    components::{
        vk_alert::{VkAlertVariant, vk_alert},
        vk_button::{VkButtonVariant, vk_button},
        vk_input::vk_input,
        vk_link::vk_link,
        vk_page_header::vk_page_header,
    },
    db::db,
};

#[query_params]
pub struct NewRoleQuery {
    pub notice: Option<String>,
    pub name: Option<String>,
    pub description: Option<String>,
}

#[page(with(Metadata::new().title("New role · SlopKit Community")))]
pub async fn new_role(cx: &Cx) -> Result<impl View> {
    require(cx, MANAGE_ROLES, &Facts::default()).await?;
    let query = query_params::<NewRoleQuery>(cx).ok();
    let name = query.and_then(|q| q.name.clone()).unwrap_or_default();
    let description = query
        .and_then(|q| q.description.clone())
        .unwrap_or_default();
    let error = match query.and_then(|q| q.notice.as_deref()) {
        Some("blank_name") => Some("Give the role a name."),
        Some("name_taken") => Some("A role with that name exists already."),
        _ => None,
    };
    Ok(view! {
        vk_page_header(attrs: attributes! {
            title="New role"
            description="Name it for what its Members do. It grants nothing until you add permissions."
        })
        <form method="post" action=(href!(create)) class="role-form">
            if error.is_some() {
                vk_alert(variant: VkAlertVariant::Warning, attrs: attributes! { role="status" }, (error.unwrap_or_default()))
            }
            vk_input(attrs: attributes! { error=(error) },
                <label slot="label" for="role-name">"Name"</label>
                <input id="role-name" name="name" value=(name.as_str()) maxlength="40" required=(true) autocomplete="off">
            )
            vk_input(attrs: attributes! { hint="Shown under the name in the list of roles." },
                <label slot="label" for="role-description">"Description"</label>
                <input id="role-description" name="description" value=(description.as_str()) maxlength="120" autocomplete="off">
            )
            <div class="role-form__actions">
                vk_button(variant: VkButtonVariant::Primary,
                    <button type="submit">"Create role"</button>
                )
                vk_link(attrs: attributes! { href=(href!(roles)) }, "Back to roles")
            </div>
        </form>
    })
}

#[derive(Deserialize)]
pub struct NewRole {
    name: String,
    #[serde(default)]
    description: Option<String>,
}

/// Creates the Role and shows it on the Roles screen.
#[route(POST)]
pub async fn create(cx: &Cx, Form(input): Form<NewRole>) -> Result<SeeOther> {
    require(cx, MANAGE_ROLES, &Facts::default()).await?;
    let description = input.description.unwrap_or_default();
    match role::create(db(cx), &input.name, &description).await {
        Ok(created) => Ok(see_other(format!(
            "{}?role={}",
            href!(roles).resolve(cx),
            created.id
        ))),
        Err(ChangeError::Refused(error)) => {
            let mut url = url::Url::parse("http://hub").expect("static URL");
            url.query_pairs_mut()
                .append_pair("notice", notice_code(&error))
                .append_pair("name", &input.name)
                .append_pair("description", &description);
            Ok(see_other(format!(
                "{}?{}",
                href!(new_role).resolve(cx),
                url.query().unwrap_or_default()
            )))
        }
        Err(ChangeError::Database(error)) => Err(error.into()),
    }
}
