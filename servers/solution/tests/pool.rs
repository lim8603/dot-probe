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

    // One connection for both statements: a pool opens a fresh one after a cancelled
    // statement, and a fresh backend's first statement can stall past a second on a
    // loaded database host.
    let mut conn = pool.acquire().await.expect("acquire");
    let err = sqlx::query("SELECT pg_sleep(3)")
        .execute(&mut *conn)
        .await
        .expect_err("the database must cancel it");
    let code = err
        .as_database_error()
        .and_then(|e| e.code().map(|c| c.to_string()));
    assert_eq!(code.as_deref(), Some("57014"), "query_canceled, got {err}");

    // The limit is the configured one, not a unit slip that would cancel everything.
    // Read rather than timed, so a stalled host cannot fail it.
    let limit: String = sqlx::query_scalar("SHOW statement_timeout")
        .fetch_one(&mut *conn)
        .await
        .expect("the connection still serves");
    assert_eq!(limit, "1s");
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

/// The sweep of abandoned scratch databases takes only what it can prove is
/// abandoned: a name older than an hour with nothing connected. A name without a
/// creation time stays, since a run that just created it has not connected yet
/// and a moment without connections proves nothing; a recent name stays too.
#[tokio::test]
async fn the_scratch_sweep_takes_only_old_named_unused_databases() {
    let Some(url) = common::require_database_url() else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let (base, _) = url.rsplit_once('/').expect("database url carries a path");
    let maintenance = sqlx::PgPool::connect(&format!("{base}/postgres"))
        .await
        .expect("maintenance connection");
    let hex = || uuid::Uuid::new_v4().simple().to_string();
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("after 1970")
        .as_secs();
    let legacy = format!("probe_scratch_sweep_{}", &hex()[..12]);
    let recent = format!("probe_scratch_sweep_{now}_{}", &hex()[..8]);
    let old = format!("probe_scratch_sweep_{}_{}", now - 7200, &hex()[..8]);
    for name in [&legacy, &recent, &old] {
        sqlx::query(&format!("CREATE DATABASE {name}"))
            .execute(&maintenance)
            .await
            .expect("create");
    }

    common::sweep_abandoned_scratch(&maintenance).await;

    let exists = |name: String| {
        let maintenance = maintenance.clone();
        async move {
            sqlx::query_scalar::<_, bool>(
                "SELECT EXISTS (SELECT 1 FROM pg_database WHERE datname = $1)",
            )
            .bind(name)
            .fetch_one(&maintenance)
            .await
            .expect("look up")
        }
    };
    let kept_legacy = exists(legacy.clone()).await;
    let kept_recent = exists(recent.clone()).await;
    let kept_old = exists(old.clone()).await;
    for name in [&legacy, &recent, &old] {
        let _ = sqlx::query(&format!("DROP DATABASE IF EXISTS {name}"))
            .execute(&maintenance)
            .await;
    }
    assert!(
        kept_legacy,
        "a name without a creation time may belong to a run that has not connected yet"
    );
    assert!(
        kept_recent,
        "a recent name belongs to a run that may still use it"
    );
    assert!(!kept_old, "an old name with nothing connected is abandoned");
}
