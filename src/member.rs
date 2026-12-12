//! Members: the hub's row per Clerk user (ADR 0002, GLOSSARY "Member").
//!
//! [`current_member`] is the one way handlers learn who is signed in. It
//! creates the row on a person's first authenticated request; Clerk's
//! `user.*` webhooks keep it current afterwards ([`apply_webhook`]).

use chrono::{DateTime, Utc};
use sqlx::{FromRow, PgPool};
use topcoat::context::{Cx, memoize, try_context};
use uuid::Uuid;

use crate::{
    access::role,
    analytics::{self, Event as AnalyticsEvent, MemberFirstSeen},
    api_key::KeyAuth,
    auth::{
        backend::{ClerkUser, user_from_json},
        clerk_backend, signed_in,
        webhook::Event,
    },
    db::db,
};

/// What a deleted Member's content shows instead of a username.
pub const DELETED_MEMBER: &str = "deleted Member";

#[derive(Clone, Debug, PartialEq, Eq, FromRow)]
pub struct Member {
    pub id: Uuid,
    pub clerk_user_id: String,
    /// The public handle; `None` once the Member is deleted.
    pub username: Option<String>,
    /// The verified primary email address, if any.
    pub email: Option<String>,
    pub image_url: Option<String>,
    pub deleted_at: Option<DateTime<Utc>>,
}

impl Member {
    pub fn is_deleted(&self) -> bool {
        self.deleted_at.is_some()
    }

    /// The name shown next to what the Member wrote.
    pub fn display_name(&self) -> &str {
        match (&self.username, self.is_deleted()) {
            (Some(username), false) => username,
            _ => DELETED_MEMBER,
        }
    }
}

const COLUMNS: &str = "id, clerk_user_id, username, email, image_url, deleted_at";

/// The signed-in Member, or `None` for a Guest. Creates the Member row on the
/// person's first authenticated request. Shared by every caller in a request.
pub async fn current_member(cx: &Cx) -> topcoat::Result<Option<&Member>> {
    match load_current_member(cx).await {
        Ok(member) => Ok(member.as_ref()),
        Err(error) => Err(topcoat::Error::msg(error.clone())),
    }
}

#[memoize(as_ref)]
async fn load_current_member(cx: &Cx) -> Result<Option<Member>, String> {
    // An API key names its Member, and `api_key::verify` checked that the
    // Member exists and is not deleted.
    if let Some(key) = try_context::<KeyAuth>(cx) {
        return find(db(cx), key.member_id)
            .await
            .map(|member| member.filter(|m| !m.is_deleted()))
            .map_err(|e| e.to_string());
    }
    let Some(session) = signed_in(cx) else {
        return Ok(None);
    };
    let pool = db(cx);
    if let Some(member) = find_by_clerk_id(pool, &session.user_id)
        .await
        .map_err(|e| e.to_string())?
    {
        return Ok((!member.is_deleted()).then_some(member));
    }
    let Some(user) = clerk_backend(cx)
        .user(&session.user_id)
        .await
        .map_err(|e| format!("{e:#}"))?
    else {
        return Ok(None);
    };
    let (member, inserted) = upsert_new(pool, &user).await.map_err(|e| e.to_string())?;
    if inserted {
        tracing::info!(member = %member.id, "created Member on first sign-in");
        let seen = MemberFirstSeen { via: "sign_in" };
        analytics::track(cx, member.id, &AnalyticsEvent::MemberFirstSeen(seen));
    }
    let admins = &topcoat::context::context::<crate::config::Config>(cx).admin_emails;
    if role::bootstrap_admins(pool, admins)
        .await
        .map_err(|e| e.to_string())?
        > 0
    {
        tracing::info!(member = %member.id, "made an Admin from ADMIN_EMAILS");
    }
    Ok((!member.is_deleted()).then_some(member))
}

/// The Member with `id`, deleted or not.
pub async fn find(pool: &PgPool, id: Uuid) -> sqlx::Result<Option<Member>> {
    sqlx::query_as(&format!("SELECT {COLUMNS} FROM members WHERE id = $1"))
        .bind(id)
        .fetch_optional(pool)
        .await
}

pub async fn find_by_clerk_id(pool: &PgPool, clerk_user_id: &str) -> sqlx::Result<Option<Member>> {
    sqlx::query_as(&format!(
        "SELECT {COLUMNS} FROM members WHERE clerk_user_id = $1"
    ))
    .bind(clerk_user_id)
    .fetch_optional(pool)
    .await
}

/// Creates or refreshes the Member for `user`. Data older than what the row
/// holds is ignored, and a deleted Member stays deleted.
pub async fn upsert(pool: &PgPool, user: &ClerkUser) -> sqlx::Result<Member> {
    Ok(upsert_new(pool, user).await?.0)
}

/// A Member row as an upsert returned it.
#[derive(FromRow)]
struct Upserted {
    #[sqlx(flatten)]
    member: Member,
    /// The row did not exist before.
    inserted: bool,
}

/// [`upsert`], also saying whether the row is new (the Member's first
/// appearance, for `Member First Seen`).
pub async fn upsert_new(pool: &PgPool, user: &ClerkUser) -> sqlx::Result<(Member, bool)> {
    let updated: Option<Upserted> = sqlx::query_as(&format!(
        "INSERT INTO members (clerk_user_id, username, email, image_url, clerk_updated_at)
         VALUES ($1, $2, $3, $4, $5)
         ON CONFLICT (clerk_user_id) DO UPDATE SET
             username = EXCLUDED.username,
             email = EXCLUDED.email,
             image_url = EXCLUDED.image_url,
             clerk_updated_at = EXCLUDED.clerk_updated_at,
             updated_at = now()
         WHERE members.deleted_at IS NULL
           AND members.clerk_updated_at <= EXCLUDED.clerk_updated_at
         RETURNING {COLUMNS}, (xmax = 0) AS inserted"
    ))
    .bind(&user.id)
    .bind(&user.username)
    .bind(&user.email)
    .bind(&user.image_url)
    .bind(user.updated_at)
    .fetch_optional(pool)
    .await?;
    match updated {
        Some(row) => Ok((row.member, row.inserted)),
        None => find_by_clerk_id(pool, &user.id)
            .await?
            .map(|member| (member, false))
            .ok_or(sqlx::Error::RowNotFound),
    }
}

/// Marks the Member deleted and forgets their profile. The row stays so what
/// they wrote and the Votes they gave keep pointing at it. A webhook for a
/// user the hub never saw leaves a deleted row, so a late `user.created`
/// cannot bring them back.
pub async fn mark_deleted(pool: &PgPool, clerk_user_id: &str) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO members (clerk_user_id, deleted_at) VALUES ($1, now())
         ON CONFLICT (clerk_user_id) DO UPDATE SET
             username = NULL, email = NULL, image_url = NULL,
             deleted_at = COALESCE(members.deleted_at, now()),
             updated_at = now()",
    )
    .bind(clerk_user_id)
    .execute(pool)
    .await?;
    Ok(())
}

/// What a webhook delivery did.
#[derive(Debug, PartialEq, Eq)]
pub enum WebhookEffect {
    /// A `user.*` event created the Member's row: Clerk told the hub before
    /// the person's first signed-in request did.
    Created(Uuid),
    Saved,
    Deleted,
    Ignored,
}

/// Applies a verified Clerk webhook event to the Member rows. A Member whose
/// address is in `admin_emails` becomes an Admin.
pub async fn apply_webhook(
    pool: &PgPool,
    event: &Event,
    admin_emails: &[String],
) -> anyhow::Result<WebhookEffect> {
    match event.kind.as_str() {
        "user.created" | "user.updated" => {
            let user = user_from_json(&event.data)?;
            let (member, inserted) = upsert_new(pool, &user).await?;
            role::bootstrap_admins(pool, admin_emails).await?;
            Ok(if inserted {
                WebhookEffect::Created(member.id)
            } else {
                WebhookEffect::Saved
            })
        }
        "user.deleted" => {
            let Some(id) = event.data.get("id").and_then(serde_json::Value::as_str) else {
                anyhow::bail!("user.deleted without an id");
            };
            mark_deleted(pool, id).await?;
            Ok(WebhookEffect::Deleted)
        }
        _ => Ok(WebhookEffect::Ignored),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn user(id: &str, username: &str, updated_at: i64) -> ClerkUser {
        ClerkUser {
            id: id.into(),
            username: Some(username.into()),
            email: Some(format!("{username}@mail.example")),
            image_url: None,
            updated_at,
        }
    }

    #[sqlx::test]
    async fn upsert_creates_then_updates(pool: PgPool) {
        let created = upsert(&pool, &user("user_1", "mk", 10)).await.unwrap();
        assert_eq!(created.username.as_deref(), Some("mk"));
        let renamed = upsert(&pool, &user("user_1", "mkalinowska", 20))
            .await
            .unwrap();
        assert_eq!(renamed.id, created.id);
        assert_eq!(renamed.username.as_deref(), Some("mkalinowska"));
    }

    #[sqlx::test]
    async fn older_data_does_not_overwrite_newer(pool: PgPool) {
        upsert(&pool, &user("user_1", "new", 20)).await.unwrap();
        let after = upsert(&pool, &user("user_1", "old", 10)).await.unwrap();
        assert_eq!(after.username.as_deref(), Some("new"));
    }

    #[sqlx::test]
    async fn deleting_keeps_the_row_and_forgets_the_profile(pool: PgPool) {
        let member = upsert(&pool, &user("user_1", "mk", 10)).await.unwrap();
        mark_deleted(&pool, "user_1").await.unwrap();
        let deleted = find_by_clerk_id(&pool, "user_1").await.unwrap().unwrap();
        assert_eq!(deleted.id, member.id);
        assert!(deleted.is_deleted());
        assert_eq!(deleted.username, None);
        assert_eq!(deleted.email, None);
        assert_eq!(deleted.display_name(), DELETED_MEMBER);
    }

    #[sqlx::test]
    async fn a_deleted_member_stays_deleted(pool: PgPool) {
        upsert(&pool, &user("user_1", "mk", 10)).await.unwrap();
        mark_deleted(&pool, "user_1").await.unwrap();
        let after = upsert(&pool, &user("user_1", "mk", 30)).await.unwrap();
        assert!(after.is_deleted());
        assert_eq!(after.username, None);
    }

    #[sqlx::test]
    async fn a_delete_before_any_create_leaves_a_deleted_row(pool: PgPool) {
        mark_deleted(&pool, "user_9").await.unwrap();
        let late = upsert(&pool, &user("user_9", "ghost", 5)).await.unwrap();
        assert!(late.is_deleted());
    }

    #[sqlx::test]
    async fn webhooks_create_update_and_delete(pool: PgPool) {
        let data = |username: &str, updated_at: i64| {
            json!({
                "id": "user_1", "username": username, "primary_email_address_id": null,
                "email_addresses": [], "image_url": null, "updated_at": updated_at
            })
        };
        let event = |kind: &str, data| Event {
            kind: kind.into(),
            data,
        };

        let created = apply_webhook(&pool, &event("user.created", data("mk", 1)), &[])
            .await
            .unwrap();
        assert!(matches!(created, WebhookEffect::Created(_)), "{created:?}");
        assert_eq!(
            apply_webhook(&pool, &event("user.updated", data("mkal", 2)), &[])
                .await
                .unwrap(),
            WebhookEffect::Saved
        );
        let member = find_by_clerk_id(&pool, "user_1").await.unwrap().unwrap();
        assert_eq!(member.username.as_deref(), Some("mkal"));

        assert_eq!(
            apply_webhook(
                &pool,
                &event("user.deleted", json!({"id": "user_1", "deleted": true})),
                &[]
            )
            .await
            .unwrap(),
            WebhookEffect::Deleted
        );
        assert!(
            find_by_clerk_id(&pool, "user_1")
                .await
                .unwrap()
                .unwrap()
                .is_deleted()
        );

        assert_eq!(
            apply_webhook(&pool, &event("session.created", json!({})), &[])
                .await
                .unwrap(),
            WebhookEffect::Ignored
        );
    }
}
