//! The pool's statement timeout: the database cancels a statement past it, and migrations,
//! which run before the pool, are not bound by it. Also the scratch databases the suites
//! borrow (`common::scratch_database`): each is gone once its test ends, however it ends.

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

#[tokio::test]
async fn a_scratch_database_is_dropped_even_when_its_test_panics() {
    let Some(url) = common::require_database_url() else {
        return;
    };
    let shared = sqlx::PgPool::connect(&url).await.expect("connect");
    let exists = |name: String| {
        let shared = shared.clone();
        async move {
            sqlx::query_scalar::<_, bool>(
                "SELECT EXISTS(SELECT 1 FROM pg_database WHERE datname = $1)",
            )
            .bind(name)
            .fetch_one(&shared)
            .await
            .expect("look up the database")
        }
    };

    let Some(db) = common::scratch_database().await else {
        return;
    };
    let name = db.name().to_owned();
    assert!(exists(name.clone()).await, "created");
    drop(db);
    assert!(!exists(name).await, "dropped at the end of its scope");

    let (tx, rx) = tokio::sync::oneshot::channel();
    // A local task: the setup future is not `Send`, and the runtime is single-threaded anyway.
    let tasks = tokio::task::LocalSet::new();
    let test = tasks.spawn_local(async move {
        let db = common::scratch_database()
            .await
            .expect("the gate passed above");
        tx.send(db.name().to_owned()).expect("report the name");
        panic!("a failing assertion, on purpose");
    });
    assert!(tasks.run_until(test).await.is_err(), "the task panicked");
    let name = rx.await.expect("the task reported its database");
    assert!(!exists(name).await, "dropped while the panic unwound");
}
