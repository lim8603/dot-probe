//! How orders ended, counted from a real ledger (TASK-169): final state × end
//! reason × cancel stage × payload place, and people's acts on held orders by
//! what held them.
//!
//! Gated like `ledger_schema.rs`: `TEST_FLEET_DATABASE_URL` (a `_test`
//! database) or skip, and `PROBE_REQUIRE_DB` turns a skip into a failure. Rows
//! use external ids under `t-endings-` and an end reason of their own, so the
//! counts are this suite's whatever other suites write meanwhile.

#![allow(clippy::expect_used, clippy::unwrap_used)]
#![cfg(feature = "serve")]

use probe_fleet_server::ledger::{
    ActCount, EVENT_PAYLOAD_RESUMED, EVENT_PAYLOAD_SETTLED, EndingCount, Ledger,
};
use uuid::Uuid;

const PREFIX: &str = "t-endings-";

fn database_url() -> Option<String> {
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
        "TEST_FLEET_DATABASE_URL names `{database}`; the suite writes for real, so it must \
         end in `_test`"
    );
    Some(url)
}

/// A finished order row, `days_ago` days back.
async fn finished(
    ledger: &Ledger,
    reason: &str,
    state: &str,
    payload: Option<&str>,
    days_ago: i32,
) -> Uuid {
    let order_id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ledger.orders \
             (order_id, host_system, external_id, source, state, end_reason, payload_location, \
              record, finished_at) \
         VALUES ($1, 'endings_test', $2, 'order_simulator', $3, $4, $5, '{}'::jsonb, \
                 now() - make_interval(days => $6))",
    )
    .bind(order_id)
    .bind(format!("{PREFIX}{order_id}"))
    .bind(state)
    .bind(reason)
    .bind(payload.map(|kind| serde_json::json!({ "kind": kind })))
    .bind(days_ago)
    .execute(ledger.pool())
    .await
    .expect("insert a finished order");
    order_id
}

async fn act(ledger: &Ledger, order_id: Uuid, kind: &str, cause: &str) {
    sqlx::query(
        "INSERT INTO ledger.order_events (order_id, kind, body, upstream_sent_at) \
         VALUES ($1, $2, $3, now())",
    )
    .bind(order_id)
    .bind(kind)
    .bind(serde_json::json!({ "cause": cause }))
    .execute(ledger.pool())
    .await
    .expect("insert an act");
}

#[tokio::test]
async fn endings_are_counted_by_state_reason_and_payload_place() {
    let Some(url) = database_url() else { return };
    let ledger = Ledger::connect(&url).await.expect("connect + migrate");
    sqlx::query("DELETE FROM ledger.orders WHERE external_id LIKE $1")
        .bind(format!("{PREFIX}%"))
        .execute(ledger.pool())
        .await
        .expect("reclaim the previous run's rows");
    let reason = format!("t_{}", Uuid::new_v4().simple());

    let a = finished(&ledger, &reason, "failed", Some("named"), 0).await;
    finished(&ledger, &reason, "failed", Some("named"), 1).await;
    finished(&ledger, &reason, "completed", Some("destination"), 2).await;
    // Outside a three-day window.
    let old = finished(&ledger, &reason, "failed", Some("named"), 10).await;
    act(&ledger, a, EVENT_PAYLOAD_RESUMED, &reason).await;
    act(&ledger, a, EVENT_PAYLOAD_RESUMED, &reason).await;
    act(&ledger, a, EVENT_PAYLOAD_SETTLED, &reason).await;
    act(&ledger, old, "OrderStatus", &reason).await;

    let (endings, acts) = ledger.ending_tally(3).await.expect("tally");
    let mine: Vec<EndingCount> = endings
        .into_iter()
        .filter(|e| e.end_reason.as_deref() == Some(reason.as_str()))
        .collect();
    assert_eq!(
        mine,
        [
            EndingCount {
                state: "failed".into(),
                end_reason: Some(reason.clone()),
                cancel_kind: None,
                payload: Some("named".into()),
                orders: 2,
            },
            EndingCount {
                state: "completed".into(),
                end_reason: Some(reason.clone()),
                cancel_kind: None,
                payload: Some("destination".into()),
                orders: 1,
            },
        ]
    );
    let mine: Vec<ActCount> = acts
        .into_iter()
        .filter(|a| a.cause.as_deref() == Some(reason.as_str()))
        .collect();
    assert_eq!(
        mine,
        [
            ActCount {
                kind: EVENT_PAYLOAD_RESUMED.into(),
                cause: Some(reason.clone()),
                acts: 2,
            },
            ActCount {
                kind: EVENT_PAYLOAD_SETTLED.into(),
                cause: Some(reason.clone()),
                acts: 1,
            },
        ],
        "only people's acts count"
    );

    let (wider, _) = ledger.ending_tally(30).await.expect("tally");
    let failed = wider
        .iter()
        .find(|e| e.end_reason.as_deref() == Some(reason.as_str()) && e.state == "failed")
        .expect("failed cell");
    assert_eq!(failed.orders, 3, "a wider window reaches the older order");

    sqlx::query("DELETE FROM ledger.orders WHERE external_id LIKE $1")
        .bind(format!("{PREFIX}%"))
        .execute(ledger.pool())
        .await
        .expect("clean up");
}
