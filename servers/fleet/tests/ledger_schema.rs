//! The `ledger` schema against a real database (ADR-077).
//!
//! Gated on `TEST_FLEET_DATABASE_URL`: unset skips, unless `PROBE_REQUIRE_DB`
//! is set, in which case a skip would report green and the suite panics
//! instead. The URL must name a database ending in `_test`.
//!
//! Every row carries a fresh `host_system` under `t-ledger-`, so concurrent
//! tests do not collide. The previous run's rows are reclaimed on the way in
//! (a panicking test never reaches a teardown), so the database stays flat.

#![allow(clippy::expect_used, clippy::unwrap_used)]
#![cfg(feature = "serve")]

use probe_fleet_server::ledger::Ledger;
use sqlx::PgPool;
use tokio::sync::OnceCell;
use uuid::Uuid;

const HOST_PREFIX: &str = "t-ledger-";

static RECLAIMED: OnceCell<()> = OnceCell::const_new();

/// The test database URL, or `None` to skip.
fn require_database_url() -> Option<String> {
    let Ok(url) = std::env::var("TEST_FLEET_DATABASE_URL") else {
        assert!(
            std::env::var("PROBE_REQUIRE_DB").is_err(),
            "PROBE_REQUIRE_DB is set but TEST_FLEET_DATABASE_URL is not — this test would \
             have skipped and reported green"
        );
        eprintln!("skipping: TEST_FLEET_DATABASE_URL is not set");
        return None;
    };
    let database = url
        .rsplit('/')
        .next()
        .and_then(|tail| tail.split('?').next())
        .unwrap_or_default();
    assert!(
        database.ends_with("_test"),
        "TEST_FLEET_DATABASE_URL names `{database}` — the suite writes for real, so the \
         database must end in `_test` (e.g. probe_fleet_test), never the dev database"
    );
    Some(url)
}

async fn ledger() -> Option<PgPool> {
    let url = require_database_url()?;
    let ledger = Ledger::connect(&url)
        .await
        .expect("connect + migrate test database");
    let pool = ledger.pool().clone();
    RECLAIMED
        .get_or_init(|| async {
            sqlx::query("DELETE FROM ledger.orders WHERE host_system LIKE $1")
                .bind(format!("{HOST_PREFIX}%"))
                .execute(&pool)
                .await
                .expect("reclaim the previous run's rows");
        })
        .await;
    Some(pool)
}

/// A host system name no other test or run uses.
fn host() -> String {
    format!("{HOST_PREFIX}{}", Uuid::new_v4().simple())
}

async fn insert_order(
    pool: &PgPool,
    host_system: &str,
    external_id: &str,
    state: &str,
) -> Result<Uuid, sqlx::Error> {
    let order_id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ledger.orders (order_id, host_system, external_id, source, state, record) \
         VALUES ($1, $2, $3, 'order_simulator', $4, '{}'::jsonb)",
    )
    .bind(order_id)
    .bind(host_system)
    .bind(external_id)
    .bind(state)
    .execute(pool)
    .await?;
    Ok(order_id)
}

fn is_unique_violation(err: &sqlx::Error) -> bool {
    err.as_database_error()
        .and_then(sqlx::error::DatabaseError::code)
        .is_some_and(|code| code == "23505")
}

#[tokio::test]
async fn migrations_create_the_ledger_tables() {
    let Some(pool) = ledger().await else { return };
    let tables: Vec<String> = sqlx::query_scalar(
        "SELECT table_name::text FROM information_schema.tables \
         WHERE table_schema = 'ledger' ORDER BY table_name",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(
        tables,
        [
            "breaker_releases",
            "compat",
            "db_promotions",
            "db_rejoins",
            "door_closures",
            "estop_latch",
            "fleet_lease",
            "fleet_runs",
            "fleet_settings",
            "fleet_state",
            "link_drops",
            "order_events",
            "orders",
            "pruned_through",
            "robot_counter_rows",
            "robot_payload"
        ]
    );
}

#[tokio::test]
async fn migrating_twice_is_a_no_op() {
    let Some(first) = ledger().await else { return };
    let Some(_second) = ledger().await else {
        return;
    };
    let applied: i64 = sqlx::query_scalar("SELECT count(*) FROM _sqlx_migrations")
        .fetch_one(&first)
        .await
        .unwrap();
    assert_eq!(
        applied,
        i64::try_from(probe_fleet_server::ledger::MIGRATOR.iter().count()).unwrap()
    );
}

#[tokio::test]
async fn a_live_external_id_is_unique_per_host() {
    let Some(pool) = ledger().await else { return };
    let host = host();
    insert_order(&pool, &host, "ext-1", "received")
        .await
        .unwrap();

    let dup = insert_order(&pool, &host, "ext-1", "processing")
        .await
        .expect_err("second live order with the same external id");
    assert!(is_unique_violation(&dup), "{dup}");

    // Same external id from another host is a different order.
    insert_order(&pool, &format!("{host}-other"), "ext-1", "received")
        .await
        .unwrap();
}

#[tokio::test]
async fn a_rejected_order_does_not_hold_its_external_id() {
    let Some(pool) = ledger().await else { return };
    let host = host();
    insert_order(&pool, &host, "ext-1", "rejected")
        .await
        .unwrap();
    insert_order(&pool, &host, "ext-1", "rejected")
        .await
        .unwrap();
    insert_order(&pool, &host, "ext-1", "received")
        .await
        .expect("a resend after rejections is accepted");

    let dup = insert_order(&pool, &host, "ext-1", "received")
        .await
        .expect_err("but only one live order");
    assert!(is_unique_violation(&dup), "{dup}");
}

#[tokio::test]
async fn deleting_an_order_deletes_its_events() {
    let Some(pool) = ledger().await else { return };
    let host = host();
    let order_id = insert_order(&pool, &host, "ext-1", "completed")
        .await
        .unwrap();
    for kind in ["OrderReceived", "OrderCompleted"] {
        sqlx::query("INSERT INTO ledger.order_events (order_id, kind) VALUES ($1, $2)")
            .bind(order_id)
            .bind(kind)
            .execute(&pool)
            .await
            .unwrap();
    }
    let unsent: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ledger.order_events \
         WHERE order_id = $1 AND upstream_sent_at IS NULL AND stream_sent_at IS NULL",
    )
    .bind(order_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(
        unsent, 2,
        "a new event starts undelivered to both consumers"
    );

    sqlx::query("DELETE FROM ledger.orders WHERE order_id = $1")
        .bind(order_id)
        .execute(&pool)
        .await
        .unwrap();
    let left: i64 =
        sqlx::query_scalar("SELECT count(*) FROM ledger.order_events WHERE order_id = $1")
            .bind(order_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(left, 0);
}

#[tokio::test]
async fn an_event_for_an_unknown_order_is_refused() {
    let Some(pool) = ledger().await else { return };
    let err = sqlx::query("INSERT INTO ledger.order_events (order_id, kind) VALUES ($1, 'X')")
        .bind(Uuid::new_v4())
        .execute(&pool)
        .await
        .expect_err("foreign key");
    let code = err
        .as_database_error()
        .and_then(sqlx::error::DatabaseError::code);
    assert_eq!(code.as_deref(), Some("23503"), "{err}");
}
