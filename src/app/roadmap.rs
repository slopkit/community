//! `/roadmap`: what is planned, what was asked for most, and what shipped
//! last, as a read-only board (design/roadmap.html).

use topcoat::{
    Result,
    context::Cx,
    metadata::Metadata,
    router::{page, query_params},
    view::{View, attributes, view},
};

use crate::{
    access::{Facts, require},
    app::suggestions::READ_SUGGESTIONS,
    components::{
        vk_board::vk_board,
        vk_board_column::vk_board_column,
        vk_button::{VkButtonSize, VkButtonVariant, vk_button},
        vk_page_header::vk_page_header,
        vk_select::vk_select,
    },
    db::db,
    project,
    suggestion::{self, Filter, Sort, Status, Suggestion},
    ui::suggestion::{roadmap_tile, status_badge},
};

/// How many tiles the Open and Shipped columns show.
const SHORT: i64 = 6;

#[query_params]
pub struct RoadmapQuery {
    pub project: Option<String>,
}

#[page(with(Metadata::new().title("Roadmap · SlopKit Community")))]
pub async fn roadmap(cx: &Cx) -> Result<impl View> {
    require(cx, READ_SUGGESTIONS, &Facts::default()).await?;
    let pool = db(cx);
    let project = query_params::<RoadmapQuery>(cx)
        .ok()
        .and_then(|q| q.project.clone())
        .filter(|p| !p.is_empty());
    let column = |status, sort, limit| {
        let filter = Filter {
            status: Some(status),
            project: project.clone(),
            sort,
        };
        async move { suggestion::list(pool, &filter, limit).await }
    };
    let columns: Vec<(Status, &str, Vec<Suggestion>, i64)> = vec![
        {
            let (rows, total) = column(Status::Open, Sort::Top, SHORT).await?;
            (Status::Open, "Most voted, still open", rows, total)
        },
        {
            let (rows, total) = column(Status::Roadmap, Sort::Top, 100).await?;
            (Status::Roadmap, "Planned", rows, total)
        },
        {
            let (rows, total) = column(Status::Shipped, Sort::StatusChanged, SHORT).await?;
            (Status::Shipped, "Shipped last", rows, total)
        },
    ];
    let projects = project::list(pool).await?;
    Ok(view! {
        vk_page_header(attrs: attributes! {
            title="Roadmap"
            description="What is planned, what was asked for most, and what shipped last."
        },
            <form method="get" slot="actions" class="roadmap-filter" data-autosubmit=(true)>
                vk_select(
                    <label slot="label" class="sr" for="r-project">"Project"</label>
                    <select id="r-project" name="project">
                        <option value="" selected=(project.is_none())>"All projects"</option>
                        for p in &projects {
                            <option value=(p.slug.as_str()) selected=(project.as_deref() == Some(p.slug.as_str()))>(p.name.as_str())</option>
                        }
                    </select>
                )
                <noscript>
                    vk_button(variant: VkButtonVariant::Secondary, size: VkButtonSize::Sm,
                        <button type="submit">"Filter"</button>
                    )
                </noscript>
            </form>
        )
        vk_board(attrs: attributes! { aria-label="Roadmap" class="roadmap" },
            for (status, heading, rows, total) in &columns {
                vk_board_column(
                    <h2 slot="heading">
                        status_badge(status: *status, version: None)
                        if *status == Status::Open {
                            <span class="roadmap__sub">(*heading)</span>
                        } else {
                            <span class="sr">(*heading)</span>
                        }
                    </h2>
                    <span slot="count" class="mono">(total.to_string())</span>
                    for s in rows {
                        roadmap_tile(suggestion: s.clone())
                    }
                    if rows.is_empty() {
                        <p class="muted roadmap__empty">"Nothing here yet."</p>
                    }
                )
            }
        )
    })
}

#[cfg(test)]
mod tests {
    use sqlx::PgPool;

    use crate::{
        app::suggestions::tests::{member, write},
        suggestion::{self, StatusChange},
        testing,
    };

    #[sqlx::test]
    async fn the_board_has_open_planned_and_shipped(pool: PgPool) {
        let mk = member(&pool, "mk").await;
        let open = write(&pool, mk, "Run Pot stacks on macOS", &["pot"]).await;
        let planned = write(&pool, mk, "Pin a comment to a diff line", &["roast"]).await;
        let shipped = write(&pool, mk, "Manage worktrees with plain git", &["pot"]).await;
        let rejected = write(&pool, mk, "Deploy to Nomad", &["hurl"]).await;
        suggestion::set_status(&pool, planned, mk, &StatusChange::Roadmap)
            .await
            .unwrap();
        suggestion::set_status(
            &pool,
            shipped,
            mk,
            &StatusChange::Shipped {
                version: "0.5.0".into(),
            },
        )
        .await
        .unwrap();
        suggestion::set_status(
            &pool,
            rejected,
            mk,
            &StatusChange::Rejected {
                reason: "No.".into(),
            },
        )
        .await
        .unwrap();

        let router = testing::router(pool);
        let (status, body) = testing::get(&router, "/roadmap").await;
        assert_eq!(status, 200);
        for id in [open, planned, shipped] {
            assert!(
                body.contains(&format!(r#"href="/suggestions/{id}""#)),
                "missing {id}"
            );
        }
        assert!(!body.contains(&format!(r#"href="/suggestions/{rejected}""#)));
        assert!(body.contains("0.5.0"));
        assert!(
            body.find(&format!("/suggestions/{open}\""))
                < body.find(&format!("/suggestions/{planned}\""))
        );

        let (_, body) = testing::get(&router, "/roadmap?project=roast").await;
        assert!(body.contains(&format!("/suggestions/{planned}\"")));
        assert!(!body.contains(&format!("/suggestions/{open}\"")));
    }
}
