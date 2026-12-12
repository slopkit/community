//! `GET /api/v1/projects`: the Projects a Suggestion can name, by slug.

use serde_json::json;
use topcoat::{Result, context::Cx, router::route};

use super::{Answer, allow, ok, try_answer};
use crate::{access::Facts, app::projects::READ_PROJECTS, db::db, project};

#[route(GET)]
async fn projects(cx: &Cx) -> Result<Answer> {
    try_answer!(allow(cx, READ_PROJECTS, &Facts::default()).await?);
    let list: Vec<_> = project::list(db(cx))
        .await?
        .into_iter()
        .map(|p| json!({ "slug": p.slug, "name": p.name, "subtitle": p.subtitle }))
        .collect();
    Ok(ok(json!({ "projects": list })))
}
