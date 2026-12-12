//! Access control (ADR 0001): grant-only Roles of Permissions with Rules.
//!
//! - [`permission`]: the entity and named factories and the [`CATALOG`].
//! - [`rule`]: the conditions a grant can carry and the [`Facts`] they read.
//! - [`engine`]: [`Operation`]s, grants and the decision, with no I/O.
//! - [`role`]: Roles in the database, and the `ADMIN_EMAILS` bootstrap.
//!
//! In a handler, declare the Operation and ask:
//!
//! ```ignore
//! const EDIT: Operation = Operation::new("Edit a suggestion", SUGGESTION.update());
//!
//! let facts = Facts { owner: Some(s.author), open: Some(s.is_open()), comments: Some(n), ..Facts::default() };
//! require(cx, EDIT, &facts).await?;   // or `if can(cx, EDIT, &facts).await? { … }`
//! ```

pub mod engine;
pub mod permission;
pub mod role;
pub mod rule;

pub use engine::{Access, Grant, Operation};
pub use permission::{CATALOG, Entity, Permission};
pub use rule::{Facts, Rule};

use topcoat::{
    context::{Cx, memoize, try_context},
    router::{
        error::{forbidden, redirect, see_other},
        request::{method, uri},
    },
};

use crate::{api_key::KeyAuth, db::db, member::current_member, ui::auth::with_next};

/// What the request's actor may do: Guest's grants, plus Member's and their
/// given Roles' once signed in. A request made with an API key keeps only the
/// grants its scopes name, so a key narrows what its Member may do and never
/// widens it. Loaded once per request.
pub async fn access(cx: &Cx) -> topcoat::Result<&Access> {
    match load_access(cx).await {
        Ok(access) => Ok(access),
        Err(error) => Err(topcoat::Error::msg(error.clone())),
    }
}

#[memoize(as_ref)]
async fn load_access(cx: &Cx) -> Result<Access, String> {
    let member = current_member(cx)
        .await
        .map_err(|e| e.to_string())?
        .map(|member| member.id);
    let mut grants = role::grants_for(db(cx), member)
        .await
        .map_err(|e| e.to_string())?;
    if let Some(key) = try_context::<KeyAuth>(cx) {
        grants.retain(|grant| key.permits(grant.permission));
    }
    Ok(Access::new(member, grants))
}

/// Whether the actor may perform `operation` on a thing described by `facts`.
pub async fn can(cx: &Cx, operation: Operation, facts: &Facts) -> topcoat::Result<bool> {
    Ok(access(cx).await?.allows(operation, facts))
}

/// Stops the request unless the actor may perform `operation`: a Guest is
/// sent to sign in and brought back, a Member gets 403 Forbidden.
pub async fn require(cx: &Cx, operation: Operation, facts: &Facts) -> topcoat::Result<()> {
    let access = access(cx).await?;
    if access.allows(operation, facts) {
        return Ok(());
    }
    if access.actor.is_none() {
        let back = uri(cx)
            .path_and_query()
            .map_or("/", |path| path.as_str())
            .to_owned();
        let sign_in = with_next("/sign-in", &back, None);
        return Err(if method(cx) == "GET" || method(cx) == "HEAD" {
            redirect(sign_in).into()
        } else {
            see_other(sign_in).into()
        });
    }
    tracing::info!(operation = operation.name, "denied");
    Err(forbidden().into())
}
