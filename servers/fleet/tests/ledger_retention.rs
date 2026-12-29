//! Finished orders against a real ledger (ADR-077 ⑧): the writer says which
//! finished orders it holds, so memory can let go of them, and orders past the
//! retention period leave the ledger, the status queue and the duplicate check.
//!
//! Gated like `ledger_schema.rs`: `TEST_FLEET_DATABASE_URL` (a `_test`
//! database) or skip, and `PROBE_REQUIRE_DB` turns a skip into a failure. Rows
//! use external ids under `t-retain-` and the previous run's are reclaimed on
//! the way in.

#![allow(clippy::expect_used, clippy::unwrap_used)]
#![cfg(feature = "serve")]

mod common;

use std::time::Duration;

use probe_fleet_server::fleet_core::OrderLedgerRow;
use probe_fleet_server::host_queue::QueuedHost;
use probe_fleet_server::ledger::{
    Admission, EVENT_CANCEL_REQUESTED, EVENT_ORDER_STATUS, Ledger, Withdrawal,
};
use probe_fleet_server::order::{OrderSource, OrderState};
use probe_fleet_server::{ledger_outbox, ledger_restore, ledger_retention};
use probe_host_interface::{
    HostInterfacePort, HostOrder, HostOrderState, HostSystem, OrderStatusReport,
};
use sqlx::PgPool;
use tokio::sync::{Mutex, OnceCell};
use uuid::Uuid;

use common::db::database_url;
use common::ledger::external_id;

const PREFIX: &str = "t-retain-";
/// Rows left with an undelivered event are filed under their own upstream, so
/// another suite's restart never announces them.
const APART: &str = "retention_test";
const WAIT: Duration = Duration::from_secs(20);

static RECLAIMED: OnceCell<()> = OnceCell::const_new();
/// The sweep deletes every expired row, so the tests that age rows run one at
/// a time.
static SWEEP: Mutex<()> = Mutex::const_new(());

async fn ledger() -> Option<PgPool> {
    let url = database_url()?;
    let pool = Ledger::connect(&url)
        .await
        .expect("connect + migrate test database")
        .pool()
        .clone();
    RECLAIMED
        .get_or_init(|| async {
            sqlx::query("DELETE FROM ledger.orders WHERE external_id LIKE $1")
                .bind(format!("{PREFIX}%"))
                .execute(&pool)
                .await
                .expect("reclaim the previous run's rows");
        })
        .await;
    Some(pool)
}

/// An order recorded as the intake does from `host_system`, under a fresh id.
async fn recorded_from(ledger: &Ledger, host_system: &str, external_id: &str) -> Uuid {
    let order_id = Uuid::new_v4();
    let admission = ledger
        .record_order(
            &HostOrder::new(external_id, "A", "B", "tote").with_order_id(order_id),
            host_system,
            "order_simulator",
            None,
        )
        .await
        .unwrap();
    assert_eq!(admission, Admission::Recorded(order_id));
    order_id
}

async fn recorded(ledger: &Ledger, external_id: &str) -> Uuid {
    recorded_from(ledger, "simulator", external_id).await
}

fn row(order_id: Uuid, external_id: &str, state: OrderState) -> OrderLedgerRow {
    OrderLedgerRow {
        order_id,
        external_id: external_id.to_owned(),
        source: OrderSource::OrderSimulator,
        state,
        cancel_kind: None,
        record: serde_json::json!({"order": {"state": format!("{state:?}")}}),
        missions: serde_json::json!([]),
        bindings: serde_json::json!({}),
        moves: Vec::new(),
    }
}

/// An order finished `days_ago` days back, with one status event, sent or not.
/// One left unsent is filed under [`APART`].
async fn finished_order(pool: &PgPool, external_id: &str, days_ago: i32, sent: bool) -> Uuid {
    let host_system = if sent { "simulator" } else { APART };
    let order_id = recorded_from(&Ledger::from_pool(pool.clone()), host_system, external_id).await;
    sqlx::query(
        "UPDATE ledger.orders SET state = 'completed', \
                finished_at = now() - make_interval(days => $2) \
          WHERE order_id = $1",
    )
    .bind(order_id)
    .bind(days_ago)
    .execute(pool)
    .await
    .unwrap();
    let report = OrderStatusReport::new(external_id, order_id, HostOrderState::Completed, 0);
    sqlx::query(
        "INSERT INTO ledger.order_events (order_id, kind, body, upstream_sent_at) \
         VALUES ($1, 'OrderStatus', $2, CASE WHEN $3 THEN now() END)",
    )
    .bind(order_id)
    .bind(serde_json::to_value(&report).unwrap())
    .bind(sent)
    .execute(pool)
    .await
    .unwrap();
    order_id
}

async fn exists(pool: &PgPool, order_id: Uuid) -> (bool, i64) {
    let (rows,): (i64,) = sqlx::query_as("SELECT count(*) FROM ledger.orders WHERE order_id = $1")
        .bind(order_id)
        .fetch_one(pool)
        .await
        .unwrap();
    let (events,): (i64,) =
        sqlx::query_as("SELECT count(*) FROM ledger.order_events WHERE order_id = $1")
            .bind(order_id)
            .fetch_one(pool)
            .await
            .unwrap();
    (rows == 1, events)
}

async fn committed_within(outbox: &mut ledger_outbox::OutboxHandle, wait: Duration) -> Vec<Uuid> {
    let mut seen = Vec::new();
    let _ = tokio::time::timeout(wait, async {
        loop {
            seen.extend(outbox.take_committed());
            if !seen.is_empty() {
                return;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await;
    seen
}

/// Only a finished order whose final snapshot is committed is handed back; a
/// live one never is.
#[tokio::test]
async fn the_writer_hands_back_finished_orders_once_committed() {
    let Some(pool) = ledger().await else {
        return;
    };
    let ledger = Ledger::from_pool(pool.clone());
    let (live_ext, done_ext) = (external_id(PREFIX), external_id(PREFIX));
    let live = recorded(&ledger, &live_ext).await;
    let done = recorded(&ledger, &done_ext).await;
    let host = QueuedHost::new("order-sim", HostSystem::Simulator);
    let (mut port, mut outbox) = ledger_outbox::spawn(&ledger, host.clone());

    // A tick that took both in.
    for (id, ext) in [(live, &live_ext), (done, &done_ext)] {
        port.report_status(&OrderStatusReport::new(
            ext,
            id,
            HostOrderState::Processing,
            200,
        ))
        .unwrap();
    }
    outbox.offer(vec![
        row(live, &live_ext, OrderState::Processing),
        row(done, &done_ext, OrderState::Processing),
    ]);
    // A tick in which one finished; its report is made, the tick not ended.
    port.report_status(&OrderStatusReport::new(
        &done_ext,
        done,
        HostOrderState::Completed,
        400,
    ))
    .unwrap();
    assert!(
        committed_within(&mut outbox, Duration::from_millis(500))
            .await
            .is_empty(),
        "nothing finished is committed before its tick ends"
    );

    outbox.offer(vec![
        row(live, &live_ext, OrderState::Processing),
        row(done, &done_ext, OrderState::Completed),
    ]);
    assert_eq!(committed_within(&mut outbox, WAIT).await, [done]);
    let (record_state, finished): (Option<String>, bool) = sqlx::query_as(
        "SELECT record->'order'->>'state', finished_at IS NOT NULL \
           FROM ledger.orders WHERE order_id = $1",
    )
    .bind(done)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(
        (record_state.as_deref(), finished),
        (Some("Completed"), true),
        "handed back means the final record is written"
    );
    assert_eq!(
        host.status_of(&done_ext).unwrap().state,
        HostOrderState::Completed
    );

    // The core lets go of it: it is not offered again, and nothing more comes back.
    outbox.offer(vec![row(live, &live_ext, OrderState::Processing)]);
    assert!(
        committed_within(&mut outbox, Duration::from_millis(500))
            .await
            .is_empty()
    );
}

/// The sweep removes finished orders past the retention period with their
/// events, and nothing else: not a newer finished order, not an unfinished
/// one however old, not one whose final status the upstream was never sent.
/// A removed order's id is free again and its status is gone from the queue.
#[tokio::test]
async fn the_sweep_removes_only_orders_finished_past_retention() {
    let Some(pool) = ledger().await else {
        return;
    };
    let _one_at_a_time = SWEEP.lock().await;
    let ledger = Ledger::from_pool(pool.clone()).with_retention_days(90);
    let expired_ext = external_id(PREFIX);
    let expired = finished_order(&pool, &expired_ext, 91, true).await;
    let recent = finished_order(&pool, &external_id(PREFIX), 89, true).await;
    let unsent = finished_order(&pool, &external_id(PREFIX), 200, false).await;
    let old_live = recorded(&ledger, &external_id(PREFIX)).await;
    sqlx::query(
        "UPDATE ledger.orders SET received_at = now() - make_interval(days => 400) \
          WHERE order_id = $1",
    )
    .bind(old_live)
    .execute(&pool)
    .await
    .unwrap();

    // Before the sweep the id is held: a new order under it is refused.
    let reuse = HostOrder::new(&expired_ext, "A", "M", "tote").with_order_id(Uuid::new_v4());
    assert_eq!(
        ledger
            .record_order(&reuse, "simulator", "order_simulator", None)
            .await
            .unwrap(),
        Admission::Conflict
    );
    let host = QueuedHost::new("order-sim", HostSystem::Simulator);
    host.clone()
        .report_status(&OrderStatusReport::new(
            &expired_ext,
            expired,
            HostOrderState::Completed,
            0,
        ))
        .unwrap();

    let removed = ledger_retention::prune(&ledger, &host).await.unwrap();
    assert!(removed >= 1);
    assert_eq!(
        exists(&pool, expired).await,
        (false, 0),
        "row and events go"
    );
    // Received and status events for the finished ones, the receipt alone for
    // the unfinished one.
    assert_eq!(exists(&pool, recent).await, (true, 2));
    assert_eq!(exists(&pool, unsent).await, (true, 2));
    assert_eq!(exists(&pool, old_live).await, (true, 1));
    assert!(host.status_of(&expired_ext).is_none());

    // The id is free again.
    assert!(matches!(
        ledger
            .record_order(&reuse, "simulator", "order_simulator", None)
            .await
            .unwrap(),
        Admission::Recorded(_)
    ));
}

/// `GetOrderStatus`'s ledger answer keeps to the retention period, so an order
/// past it reads as unknown whether or not the sweep has run yet.
#[tokio::test]
async fn a_finished_order_is_answered_within_retention_only() {
    let Some(pool) = ledger().await else {
        return;
    };
    let _one_at_a_time = SWEEP.lock().await;
    let (old_ext, new_ext) = (external_id(PREFIX), external_id(PREFIX));
    finished_order(&pool, &old_ext, 40, true).await;
    let new_id = finished_order(&pool, &new_ext, 20, true).await;
    let month = Ledger::from_pool(pool.clone()).with_retention_days(30);
    let year = Ledger::from_pool(pool.clone()).with_retention_days(365);

    assert!(
        ledger_restore::status_of(&month, "simulator", &old_ext)
            .await
            .unwrap()
            .is_none()
    );
    let answer = ledger_restore::status_of(&year, "simulator", &old_ext)
        .await
        .unwrap()
        .expect("inside a year");
    assert_eq!(answer.report.state, HostOrderState::Completed);
    let answer = ledger_restore::status_of(&month, "simulator", &new_ext)
        .await
        .unwrap()
        .expect("inside a month");
    assert_eq!(answer.report.order_id, new_id);
}

/// A period saved from the console stands over the host's shorter one before the
/// first sweep, so a restart deletes nothing the site chose to keep. A shorter one
/// is answered by at once and swept by next, and takes no unfinished order.
#[tokio::test]
async fn the_sweep_goes_by_the_saved_period_as_it_is_then() {
    let Some(pool) = ledger().await else {
        return;
    };
    let _one_at_a_time = SWEEP.lock().await;
    let save = async |value: serde_json::Value| {
        sqlx::query(
            "INSERT INTO ledger.fleet_settings (key, value) VALUES ('retention', $1) \
             ON CONFLICT (key) DO UPDATE SET value = EXCLUDED.value",
        )
        .bind(value)
        .execute(&pool)
        .await
        .unwrap();
    };
    save(serde_json::json!({
        "ops_history_retention_days": 30,
        "rewind_retention_hours": 24,
        "order_retention_days": 365,
    }))
    .await;
    let ledger = Ledger::from_pool(pool.clone()).with_retention_days(90);
    let clone = ledger.clone();
    let host = QueuedHost::new("order-sim", HostSystem::Simulator);
    let ext = external_id(PREFIX);
    let finished = finished_order(&pool, &ext, 100, true).await;
    let unfinished = recorded(&ledger, &external_id(PREFIX)).await;
    sqlx::query(
        "UPDATE ledger.orders SET received_at = now() - make_interval(days => 400) \
          WHERE order_id = $1",
    )
    .bind(unfinished)
    .execute(&pool)
    .await
    .unwrap();

    ledger_restore::load(&ledger, "simulator").await.unwrap();
    ledger_retention::prune(&clone, &host).await.unwrap();
    assert!(exists(&pool, finished).await.0, "kept for a year");
    let known = ledger_restore::status_of(&clone, "simulator", &ext).await;
    assert!(known.unwrap().is_some());

    ledger.retention().apply(95).unwrap();
    let known = ledger_restore::status_of(&clone, "simulator", &ext).await;
    assert!(known.unwrap().is_none(), "answered by the new period");
    ledger_retention::prune(&clone, &host).await.unwrap();
    assert!(!exists(&pool, finished).await.0, "swept by it");
    assert!(exists(&pool, unfinished).await.0);
    sqlx::query("DELETE FROM ledger.fleet_settings WHERE key = 'retention'")
        .execute(&pool)
        .await
        .unwrap();
}

/// The ledger vouches for its orders only back to where its retention
/// reaches, so a tally over twice that window is not read as two whole
/// periods; with a longer retention it reaches back past its oldest order.
#[tokio::test]
async fn the_ledger_says_how_far_back_it_holds_every_order() {
    const DAY_MS: i64 = 86_400_000;
    /// Room for the database's clock and the test's to differ.
    const SLACK_MS: i64 = 60_000;
    let Some(pool) = ledger().await else {
        return;
    };
    let _one_at_a_time = SWEEP.lock().await;
    let order_id = finished_order(&pool, &external_id(PREFIX), 10, true).await;
    sqlx::query(
        "UPDATE ledger.orders SET received_at = now() - make_interval(days => 10) \
          WHERE order_id = $1",
    )
    .bind(order_id)
    .execute(&pool)
    .await
    .unwrap();
    let now_ms = i64::try_from(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_millis(),
    )
    .unwrap();

    let week = Ledger::from_pool(pool.clone()).with_retention_days(7);
    let held = week.held_since_ms().await.unwrap();
    assert!(
        (held - (now_ms - 7 * DAY_MS)).abs() < SLACK_MS,
        "held back to the sweep, not 14 days: {held}"
    );
    let year = Ledger::from_pool(pool.clone()).with_retention_days(365);
    let held = year.held_since_ms().await.unwrap();
    assert!(
        held <= now_ms - 10 * DAY_MS + SLACK_MS,
        "back to its oldest order: {held}"
    );
}

/// A sweep under a shorter retention than today's took orders the longer one
/// would keep: the ledger then vouches only for orders that ended after the
/// latest it took, not back to an older order that outlived the sweep.
#[tokio::test]
async fn raising_the_retention_does_not_claim_what_a_sweep_took() {
    const DAY_MS: i64 = 86_400_000;
    const SLACK_MS: i64 = 60_000;
    let Some(pool) = ledger().await else {
        return;
    };
    let _one_at_a_time = SWEEP.lock().await;
    // The mark this sweep raises is the database's, which the other tests
    // read: it is put back as found.
    let before: Option<i64> = sqlx::query_scalar(
        "SELECT (extract(epoch FROM finished_at) * 1000)::bigint FROM ledger.pruned_through",
    )
    .fetch_optional(&pool)
    .await
    .unwrap();
    let swept = finished_order(&pool, &external_id(PREFIX), 8, true).await;
    let open = recorded(&Ledger::from_pool(pool.clone()), &external_id(PREFIX)).await;
    sqlx::query(
        "UPDATE ledger.orders SET received_at = now() - make_interval(days => 15) \
          WHERE order_id = ANY($1)",
    )
    .bind([swept, open])
    .execute(&pool)
    .await
    .unwrap();

    let week = Ledger::from_pool(pool.clone()).with_retention_days(7);
    let pruned = week.prune_finished(1_000).await.unwrap();
    let month = Ledger::from_pool(pool.clone()).with_retention_days(30);
    let held = month.held_since_ms().await.unwrap();
    let now_ms = i64::try_from(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_millis(),
    )
    .unwrap();
    let kept_open = exists(&pool, open).await.0;
    match before {
        Some(ms) => sqlx::query(
            "UPDATE ledger.pruned_through \
                SET finished_at = to_timestamp($1::double precision / 1000)",
        )
        .bind(ms),
        None => sqlx::query("DELETE FROM ledger.pruned_through"),
    }
    .execute(&pool)
    .await
    .unwrap();

    assert!(pruned.iter().any(|p| p.order_id == swept));
    assert!(kept_open, "an open order is kept");
    assert!(
        held >= now_ms - 8 * DAY_MS - SLACK_MS,
        "an order that ended 8 days ago was swept, yet held from {} days back",
        (now_ms - held) / DAY_MS
    );
}

/// The same order sent again is answered under the id it is held by, open until
/// it finishes: an open one is handed on again, a finished one never is.
#[tokio::test]
async fn a_resent_order_is_open_until_it_finishes() {
    let Some(pool) = ledger().await else {
        return;
    };
    let ledger = Ledger::from_pool(pool.clone());
    let external = external_id(PREFIX);
    let order_id = recorded(&ledger, &external).await;
    let copy = HostOrder::new(external.as_str(), "A", "B", "tote").with_order_id(Uuid::new_v4());
    let resend = || ledger.record_order(&copy, "simulator", "order_simulator", None);
    assert_eq!(
        resend().await.unwrap(),
        Admission::Resubmitted {
            order_id,
            open: true
        }
    );

    sqlx::query(
        "UPDATE ledger.orders SET state = 'completed', finished_at = now() WHERE order_id = $1",
    )
    .bind(order_id)
    .execute(&pool)
    .await
    .unwrap();
    assert_eq!(
        resend().await.unwrap(),
        Admission::Resubmitted {
            order_id,
            open: false
        }
    );
}

/// A withdrawal request sent again adds no row: it is pending until a tick
/// carries the first out, and then not. Another request is a new withdrawal,
/// and an order that ended has nothing to withdraw.
#[tokio::test]
async fn a_withdrawal_request_sent_again_is_recognised_by_its_message_id() {
    let Some(pool) = ledger().await else {
        return;
    };
    let ledger = Ledger::from_pool(pool.clone());
    let external = external_id(PREFIX);
    let order_id = recorded(&ledger, &external).await;
    let withdraw = |message_id: &'static str| {
        let (ledger, external) = (ledger.clone(), external.clone());
        async move {
            ledger
                .record_withdrawal("simulator", &external, message_id)
                .await
                .unwrap()
        }
    };
    assert_eq!(withdraw("m1").await, Withdrawal::Recorded);
    assert_eq!(withdraw("m1").await, Withdrawal::Repeated { pending: true });

    sqlx::query(
        "INSERT INTO ledger.order_events (order_id, kind, body) \
         VALUES ($1, $2, jsonb_build_object('end_reason', 'UpstreamCancel'))",
    )
    .bind(order_id)
    .bind(EVENT_ORDER_STATUS)
    .execute(&pool)
    .await
    .unwrap();
    assert_eq!(
        withdraw("m1").await,
        Withdrawal::Repeated { pending: false }
    );
    assert_eq!(withdraw("m2").await, Withdrawal::Recorded);
    let (rows,): (i64,) = sqlx::query_as(
        "SELECT count(*) FROM ledger.order_events WHERE order_id = $1 AND kind = $2",
    )
    .bind(order_id)
    .bind(EVENT_CANCEL_REQUESTED)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(rows, 2, "one row per request");

    sqlx::query(
        "UPDATE ledger.orders SET state = 'cancelled', finished_at = now() WHERE order_id = $1",
    )
    .bind(order_id)
    .execute(&pool)
    .await
    .unwrap();
    assert_eq!(withdraw("m3").await, Withdrawal::NothingOpen);
}
