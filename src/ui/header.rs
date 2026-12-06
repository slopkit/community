//! The site header: brand, the main navigation and the actions slot.

use topcoat::{
    Result,
    context::Cx,
    router::href,
    view::{View, attributes, component, view},
};

use crate::{
    components::{
        vk_avatar::{VkAvatarSize, vk_avatar},
        vk_button::{VkButtonSize, VkButtonVariant, vk_button},
        vk_navbar::vk_navbar,
    },
    member::current_member,
    ui::auth::with_next,
};

/// One entry of the main navigation.
struct NavItem {
    label: &'static str,
    url: String,
    current: bool,
}

/// Builds a [`NavItem`] from an `href!`.
macro_rules! nav_item {
    ($cx:expr, $label:literal, $href:expr) => {{
        let href = $href;
        let url = href.resolve($cx);
        // A section stays current on its own sub-pages (/projects/pot).
        let path = topcoat::router::request::uri($cx).path();
        NavItem {
            label: $label,
            current: href.is_current($cx)
                || (url != "/"
                    && path
                        .strip_prefix(url.as_str())
                        .is_some_and(|rest| rest.starts_with('/'))),
            url,
        }
    }};
}

/// The pages in the main navigation, in order. A section joins the list in
/// the slice that builds its page.
fn nav_items(cx: &Cx) -> Vec<NavItem> {
    let on_suggestion = topcoat::router::request::uri(cx)
        .path()
        .starts_with("/suggestions/");
    let mut items = vec![
        nav_item!(cx, "Suggestions", href!(crate::app::home)),
        nav_item!(cx, "Roadmap", href!(crate::app::roadmap::roadmap)),
        nav_item!(
            cx,
            "Changelog",
            href!(crate::app::changelog::changelog_page)
        ),
        nav_item!(cx, "Chat", href!(crate::app::chat::chat)),
        nav_item!(cx, "Projects", href!(crate::app::projects::projects)),
    ];
    // A Suggestion's pages belong to the Suggestions section.
    items[0].current |= on_suggestion;
    items
}

/// `<vk-navbar>` with the hub's brand mark, navigation and, at the end,
/// Sign in for a Guest, or My suggestions and the account link for a Member.
#[component]
pub async fn header(cx: &Cx) -> Result<impl View> {
    let mut items = nav_items(cx);
    if let Some(url) = crate::app::admin::first_section(cx).await? {
        let path = topcoat::router::request::uri(cx).path();
        items.push(NavItem {
            label: "Admin",
            current: path == "/admin" || path.starts_with("/admin/"),
            url,
        });
    }
    let member = current_member(cx).await?;
    let path = topcoat::router::request::uri(cx).path();
    let sign_in = if path.starts_with("/sign-") || path == "/reset" || path == "/sso-callback" {
        "/sign-in".to_owned()
    } else {
        with_next("/sign-in", path, None)
    };
    Ok(view! {
        vk_navbar(sticky: true, attrs: attributes! { label="Main" },
            <a slot="brand" class="mark" href=(href!(crate::app::home)) aria-label="SlopKit Community, Suggestions">
                <span class="mark__sq" aria-hidden="true">"SK"</span>
                <span class="mark__name">"SlopKit " <span>"Community"</span></span>
            </a>
            for item in &items {
                <a href=(item.url.as_str()) aria-current=(item.current.then_some("page"))>(item.label)</a>
            }
            if member.is_some() {
                // In the phone menu, where the actions slot has room only for the avatar.
                <a class="menu-only" href=(href!(crate::app::mine::mine))
                    aria-current=((path == "/mine").then_some("page"))>"My suggestions"</a>
            }
            if let Some(member) = member {
                <a slot="actions" class="navlink" href=(href!(crate::app::mine::mine))
                    aria-current=((path == "/mine").then_some("page"))>"My suggestions"</a>
                <a slot="actions" class="me" href="/account" aria-label=(format!("Account: {}", member.display_name()))
                    aria-current=((path == "/account").then_some("page"))>
                    vk_avatar(size: VkAvatarSize::Sm, attrs: attributes! {
                        src=(member.image_url.as_deref())
                        initials=(initials(member.display_name()))
                        alt=""
                    })
                    <span class="me__name">(member.display_name())</span>
                </a>
            } else {
                vk_button(variant: VkButtonVariant::Secondary, size: VkButtonSize::Sm, attrs: attributes! { slot="actions" },
                    <a href=(sign_in.as_str())>"Sign in"</a>
                )
            }
        )
    })
}

/// The first two letters of a username, for an avatar without a picture.
pub fn initials(name: &str) -> String {
    name.chars()
        .filter(|c| c.is_alphanumeric())
        .take(2)
        .collect()
}

#[cfg(test)]
mod tests {
    use sqlx::PgPool;

    use crate::{
        auth::backend::ClerkUser,
        member,
        testing::{self, FakeClerk},
    };

    fn clerk_with(user_id: &str, username: &str) -> FakeClerk {
        let mut clerk = FakeClerk::default();
        clerk.users.insert(
            user_id.into(),
            ClerkUser {
                id: user_id.into(),
                username: Some(username.into()),
                email: Some(format!("{username}@mail.example")),
                image_url: None,
                updated_at: 1,
            },
        );
        clerk
    }

    #[sqlx::test]
    async fn a_guest_sees_sign_in(pool: PgPool) {
        let (status, body) = testing::get(&testing::router(pool), "/").await;
        assert_eq!(status, 200);
        assert!(body.contains(r#"<a href="/sign-in">Sign in</a>"#), "{body}");
    }

    #[sqlx::test]
    async fn the_first_signed_in_request_creates_the_member(pool: PgPool) {
        let router = testing::router_with(pool.clone(), clerk_with("user_1", "mkalinowska"));
        let (status, _, body) = testing::send(&router, testing::signed_in_get("/", "user_1")).await;
        assert_eq!(status, 200);
        assert!(
            body.contains(r#"aria-label="Account: mkalinowska""#),
            "{body}"
        );
        assert!(!body.contains(">Sign in</a>"));
        assert!(
            body.contains(r#"href="/mine">My suggestions</a>"#),
            "{body}"
        );
        let member = member::find_by_clerk_id(&pool, "user_1")
            .await
            .unwrap()
            .unwrap();
        assert_eq!(member.email.as_deref(), Some("mkalinowska@mail.example"));
    }

    #[sqlx::test]
    async fn a_deleted_member_is_treated_as_a_guest(pool: PgPool) {
        let router = testing::router_with(pool.clone(), clerk_with("user_1", "mk"));
        testing::send(&router, testing::signed_in_get("/", "user_1")).await;
        member::mark_deleted(&pool, "user_1").await.unwrap();
        let (_, _, body) = testing::send(&router, testing::signed_in_get("/", "user_1")).await;
        assert!(body.contains(">Sign in</a>"), "{body}");
    }
}
