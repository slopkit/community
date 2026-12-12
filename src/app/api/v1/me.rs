//! `GET /api/v1/me`: who the key acts as and what it may use. A quick way
//! for a client to check its key before it writes anything.

use serde_json::json;
use topcoat::{
    Result,
    context::{Cx, try_context},
    router::route,
};

use super::{Answer, member, ok, try_answer};
use crate::api_key::{KeyAuth, SCOPES};

#[route(GET)]
async fn me(cx: &Cx) -> Result<Answer> {
    let member = try_answer!(member(cx).await?);
    let scopes: Vec<String> = try_context::<KeyAuth>(cx)
        .map(|key| {
            SCOPES
                .iter()
                .filter(|p| key.permits(**p))
                .map(|p| p.name())
                .collect()
        })
        .unwrap_or_default();
    Ok(ok(json!({
        "member": { "id": member.id, "username": member.display_name() },
        "scopes": scopes,
    })))
}
