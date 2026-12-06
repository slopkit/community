//! `POST /webhooks/clerk`: Clerk's `user.*` events keep Member rows current.

use topcoat::{
    Result,
    context::{Cx, context},
    router::{
        OriginPolicy, StatusCode,
        request::{Bytes, headers},
        route,
    },
};

use crate::{
    analytics::{self, Event as AnalyticsEvent, MemberFirstSeen},
    auth::webhook::{Event, SvixHeaders, verify},
    config::Config,
    db::db,
    member::{WebhookEffect, apply_webhook},
};

/// Verifies the Svix signature, then applies the event. Svix retries any
/// answer other than 2xx, so a database failure answers 500.
#[route(POST, with(OriginPolicy::dangerous_disable()))]
async fn clerk_webhook(cx: &Cx, body: Bytes) -> Result<(StatusCode, &'static str)> {
    let Some(secret) = context::<Config>(cx).clerk.webhook_secret.as_deref() else {
        tracing::warn!("Clerk webhook received but CLERK_WEBHOOK_SECRET is not set");
        return Ok((
            StatusCode::SERVICE_UNAVAILABLE,
            "webhook secret not configured",
        ));
    };
    let headers = headers(cx);
    let header = |name: &str| headers.get(name).and_then(|value| value.to_str().ok());
    let svix = SvixHeaders {
        id: header("svix-id"),
        timestamp: header("svix-timestamp"),
        signature: header("svix-signature"),
    };
    if let Err(error) = verify(secret, svix, &body, chrono::Utc::now().timestamp()) {
        tracing::warn!(%error, "refused a Clerk webhook");
        return Ok((StatusCode::UNAUTHORIZED, "invalid signature"));
    }
    let Ok(event) = serde_json::from_slice::<Event>(&body) else {
        return Ok((StatusCode::BAD_REQUEST, "not a Clerk event"));
    };
    let admins = &context::<Config>(cx).admin_emails;
    match apply_webhook(db(cx), &event, admins).await {
        Ok(effect) => {
            tracing::info!(kind = %event.kind, ?effect, "applied Clerk webhook");
            if let WebhookEffect::Created(member) = effect {
                let seen = MemberFirstSeen { via: "webhook" };
                analytics::track(cx, member, &AnalyticsEvent::MemberFirstSeen(seen));
            }
            Ok((StatusCode::OK, "ok"))
        }
        Err(error) => {
            tracing::error!(kind = %event.kind, error = %format!("{error:#}"), "Clerk webhook failed");
            Ok((
                StatusCode::INTERNAL_SERVER_ERROR,
                "could not apply the event",
            ))
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use sqlx::PgPool;
    use topcoat::router::{Body, request::Request};

    use crate::{auth::webhook::tests::sign, member, testing};

    pub(crate) fn delivery(body: &str, signature: &str, timestamp: i64) -> Request {
        Request::post("/webhooks/clerk")
            .header("content-type", "application/json")
            .header("svix-id", "msg_1")
            .header("svix-timestamp", timestamp.to_string())
            .header("svix-signature", signature)
            .body(Body::from(body.to_owned()))
            .unwrap()
    }

    const CREATED: &str = r#"{"type":"user.created","object":"event","data":{"id":"user_7","username":"ostap","primary_email_address_id":null,"email_addresses":[],"image_url":null,"updated_at":5}}"#;

    #[sqlx::test]
    async fn a_signed_event_saves_the_member(pool: PgPool) {
        let now = testing::now();
        let signature = sign(testing::WEBHOOK_SECRET, "msg_1", now, CREATED.as_bytes());
        let (status, _, _) = testing::send(
            &testing::router(pool.clone()),
            delivery(CREATED, &signature, now),
        )
        .await;
        assert_eq!(status, 200);
        let member = member::find_by_clerk_id(&pool, "user_7")
            .await
            .unwrap()
            .unwrap();
        assert_eq!(member.username.as_deref(), Some("ostap"));
    }

    #[sqlx::test]
    async fn an_unsigned_event_is_refused(pool: PgPool) {
        let now = testing::now();
        let signature = sign(
            "whsec_c2VjcmV0LW9mLWFub3RoZXItZW5kcG9pbnQ=",
            "msg_1",
            now,
            CREATED.as_bytes(),
        );
        let (status, _, _) = testing::send(
            &testing::router(pool.clone()),
            delivery(CREATED, &signature, now),
        )
        .await;
        assert_eq!(status, 401);
        assert!(
            member::find_by_clerk_id(&pool, "user_7")
                .await
                .unwrap()
                .is_none()
        );
    }
}
