//! `GET /health`: the liveness and readiness probe.

use topcoat::{
    Result,
    context::Cx,
    router::{StatusCode, route},
};

use crate::db::db;

/// `200 ok` when the database answers, `503` otherwise.
#[route(GET)]
async fn health(cx: &Cx) -> Result<(StatusCode, &'static str)> {
    Ok(match sqlx::query("SELECT 1").execute(db(cx)).await {
        Ok(_) => (StatusCode::OK, "ok"),
        Err(error) => {
            tracing::error!(%error, "health check: database unreachable");
            (StatusCode::SERVICE_UNAVAILABLE, "database unreachable")
        }
    })
}

#[cfg(test)]
mod tests {
    use sqlx::PgPool;

    use crate::testing;

    #[sqlx::test]
    async fn answers_ok_while_the_database_is_up(pool: PgPool) {
        assert_eq!(
            testing::get(&testing::router(pool), "/health").await,
            (200, "ok".into())
        );
    }

    #[sqlx::test]
    async fn answers_503_once_the_database_is_gone(pool: PgPool) {
        let router = testing::router(pool.clone());
        pool.close().await;
        assert_eq!(testing::get(&router, "/health").await.0, 503);
    }
}
