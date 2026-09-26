//! The pool's statement timeout: the database cancels a statement past it, and migrations,
//! which run before the pool, are not bound by it.

#![allow(clippy::expect_used)]

use std::time::Duration;

use probe_solution_server::config::PoolConfig;
use probe_solution_server::connect_and_migrate_with;

mod common;

#[tokio::test]
async fn a_statement_past_the_timeout_is_cancelled() {
    let Some(url) = common::require_database_url() else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let pool = connect_and_migrate_with(
        &url,
        &PoolConfig {
            statement_timeout: Duration::from_secs(1),
            ..PoolConfig::default()
        },
    )
    .await
    .expect("connect + migrate");

    let err = sqlx::query("SELECT pg_sleep(3)")
        .execute(&pool)
        .await
        .expect_err("the database must cancel it");
    let code = err
        .as_database_error()
        .and_then(|e| e.code().map(|c| c.to_string()));
    assert_eq!(code.as_deref(), Some("57014"), "query_canceled, got {err}");

    // A statement under the limit runs.
    sqlx::query("SELECT pg_sleep(0.1)")
        .execute(&pool)
        .await
        .expect("under the limit");
}
