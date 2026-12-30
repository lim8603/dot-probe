//! Order intake and the tick's reports against a real ledger (ADR-077): an
//! order is written before it is accepted, and a report reaches the upstream
//! only once it is committed.
//!
//! Gated like `ledger_schema.rs`: `TEST_FLEET_DATABASE_URL` (a `_test`
//! database) or skip, and `PROBE_REQUIRE_DB` turns a skip into a failure. Rows
//! use external ids under `t-intake-` (console orders under host `console`) and
//! the previous run's are reclaimed on the way in.

#![allow(clippy::expect_used, clippy::unwrap_used)]
#![cfg(feature = "serve")]

mod common;

use std::net::SocketAddr;
use std::str::FromStr as _;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use probe_fleet_interface::{Capabilities, Interrupt, capability};
use probe_fleet_interface_stub::{StubAdapter, StubAdapterConfig};
use probe_fleet_server::host_queue::QueuedHost;
use probe_fleet_server::ledger::{Admission, Intake, Ledger};
use probe_fleet_server::ledger_outbox;
use probe_fleet_server::serve::{
    EXTERNAL_ID_CONFLICT_MESSAGE, FleetServerHandle, OrderGrpc, ReplaySources, spawn_fleet_loop,
    ws_router,
};
use probe_fleet_server::ws_auth::WsAuth;
use probe_fleet_server::{FleetRuntime, RobotSession};
use probe_host_interface::{
    HostInterfacePort, HostOrder, HostOrderState, HostSystem, HostWithdrawal, OrderStatusReport,
};
use probe_proto::common::MessageEnvelope;
use probe_proto::order::order_service_server::OrderService;
use probe_proto::order::{
    OrderKind, RejectionReason as ProtoRejectionReason, SubmitOrderRequest, SubmitOrderResponse,
};
use probe_router_astar::AstarRouter;
use probe_scheduler_greedy::GreedyScheduler;
use probe_traffic_basic::BasicTrafficManager;
use probe_world::RouteGraph;
use sqlx::PgPool;
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::sync::OnceCell;
use tonic::Request;
use uuid::Uuid;

use common::auth::{SECRET, token};
use common::db::database_url;
use common::ledger::{WAIT, external_id, transport, wait_until};
use common::reports::first_reports;
use common::world::{link, node, zone};

const PREFIX: &str = "t-intake-";
static RECLAIMED: OnceCell<()> = OnceCell::const_new();

async fn ledger() -> Option<(String, PgPool)> {
    let url = database_url()?;
    let pool = Ledger::connect(&url)
        .await
        .expect("connect + migrate test database")
        .pool()
        .clone();
    RECLAIMED
        .get_or_init(|| async {
            sqlx::query(
                "DELETE FROM ledger.orders WHERE external_id LIKE $1 OR host_system = 'console'",
            )
            .bind(format!("{PREFIX}%"))
            .execute(&pool)
            .await
            .expect("reclaim the previous run's rows");
        })
        .await;
    Some((url, pool))
}

// ───────────────────────── world and fleet ─────────────────────────

/// `A(0) — M(10) — B(20)`, one zone per node.
fn runtime(with_robot: bool) -> FleetRuntime {
    let graph = RouteGraph::from_nodes_and_links(
        vec![node("A", 0.0), node("M", 10.0), node("B", 20.0)],
        &[link("AM", "A", "M"), link("MB", "M", "B")].concat(),
    );
    let zones = vec![
        zone("ZA", -5.0, 5.0),
        zone("ZM", 5.0, 15.0),
        zone("ZB", 15.0, 25.0),
    ];
    let mut rt = FleetRuntime::new(
        Box::new(GreedyScheduler::new()),
        Box::new(AstarRouter::new(graph.clone())),
        Box::new(BasicTrafficManager::new()),
    )
    .with_world(graph, zones);
    if with_robot {
        let mut caps = Capabilities::new();
        caps.add(capability::NAVIGATION);
        let cfg = StubAdapterConfig::new(Uuid::new_v4(), caps, 7)
            .with_position(0.0, 0.0, 0.0)
            .with_max_velocity(8.0);
        rt.register_robot(RobotSession::new(Box::new(StubAdapter::new(cfg))));
    }
    rt
}

/// [`runtime`] with its robot in emergency stop: it takes orders in, and they wait for a robot
/// for as long as the test lasts.
async fn runtime_with_its_robot_stopped() -> FleetRuntime {
    let rt = runtime(true);
    first_reports(&rt).await;
    let robot = rt.robot_snapshots()[0].robot_id;
    assert!(rt.interrupt_robot(robot, Interrupt::EmergencyStop).await);
    wait_until("the robot to stop", || {
        !rt.robot_snapshots()[0].is_available()
    })
    .await;
    rt
}

struct Fleet {
    host: QueuedHost,
    grpc: OrderGrpc,
    handle: FleetServerHandle,
    intake: Intake,
}

/// A running fleet whose intake and reports go through the ledger at `pool`.
async fn fleet(pool: &PgPool, with_robot: bool) -> Fleet {
    fleet_with(pool, runtime(with_robot)).await
}

/// [`fleet`] around a runtime the caller prepared.
async fn fleet_with(pool: &PgPool, mut rt: FleetRuntime) -> Fleet {
    first_reports(&rt).await;
    let host = QueuedHost::new("order-sim", HostSystem::Simulator);
    let ledger = Ledger::from_pool(pool.clone());
    let (port, outbox) = ledger_outbox::spawn(&ledger, host.clone());
    rt.set_host(Box::new(port));
    let handle = spawn_fleet_loop(
        rt,
        Duration::from_millis(50),
        None,
        None,
        None,
        Some(outbox),
    );
    let intake = Intake::Ledger(ledger);
    Fleet {
        grpc: OrderGrpc::new(host.clone(), intake.clone()),
        host,
        handle,
        intake,
    }
}

async fn submit(grpc: &OrderGrpc, request: SubmitOrderRequest) -> SubmitOrderResponse {
    grpc.submit_order(Request::new(request))
        .await
        .expect("submit answers")
        .into_inner()
}

async fn orders_for(pool: &PgPool, external_id: &str) -> Vec<(Uuid, String)> {
    sqlx::query_as(
        "SELECT order_id, state FROM ledger.orders WHERE external_id = $1 ORDER BY received_at",
    )
    .bind(external_id)
    .fetch_all(pool)
    .await
    .unwrap()
}

/// `(kind, body, upstream sent)` of an order's events, in sequence order.
async fn events_of(pool: &PgPool, order_id: Uuid) -> Vec<(String, serde_json::Value, bool)> {
    sqlx::query_as(
        "SELECT kind, body, upstream_sent_at IS NOT NULL FROM ledger.order_events \
         WHERE order_id = $1 ORDER BY seq",
    )
    .bind(order_id)
    .fetch_all(pool)
    .await
    .unwrap()
}

// ───────────────────────── intake ─────────────────────────

#[tokio::test]
async fn an_accepted_order_is_in_the_ledger_before_the_receipt() {
    let Some((_, pool)) = ledger().await else {
        return;
    };
    // Nothing drains this queue: what the ledger holds is the handler's doing.
    let host = QueuedHost::new("order-sim", HostSystem::Simulator);
    let grpc = OrderGrpc::new(
        host.clone(),
        Intake::Ledger(Ledger::from_pool(pool.clone())),
    );
    let ext = external_id(PREFIX);

    let receipt = submit(&grpc, transport(&ext, "B")).await;
    assert!(receipt.success, "{}", receipt.error_message);
    assert_eq!(receipt.order_id, ext, "the receipt names the upstream's id");

    let rows = orders_for(&pool, &ext).await;
    assert_eq!(rows.len(), 1);
    let (order_id, state) = &rows[0];
    assert_eq!(state, "received");
    let (host_system, source): (String, String) =
        sqlx::query_as("SELECT host_system, source FROM ledger.orders WHERE order_id = $1")
            .bind(order_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(
        (host_system.as_str(), source.as_str()),
        ("simulator", "order_simulator")
    );

    let events = events_of(&pool, *order_id).await;
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].0, "OrderReceived");
    assert_eq!(events[0].1["external_id"], ext.as_str());
    assert_eq!(events[0].1["destination"], "B");

    // The queued order carries the ledger's id, so the tick takes it in under it.
    let queued = host.clone().poll_orders().unwrap();
    assert_eq!(queued.len(), 1);
    assert_eq!(queued[0].order_id, Some(*order_id));
}

#[tokio::test]
async fn the_same_resubmission_gets_the_same_receipt_and_writes_nothing() {
    let Some((_, pool)) = ledger().await else {
        return;
    };
    let host = QueuedHost::new("order-sim", HostSystem::Simulator);
    let grpc = OrderGrpc::new(
        host.clone(),
        Intake::Ledger(Ledger::from_pool(pool.clone())),
    );
    let ext = external_id(PREFIX);

    let first = submit(&grpc, transport(&ext, "B")).await;
    let again = submit(&grpc, transport(&ext, "B")).await;
    assert!(first.success && again.success, "{}", again.error_message);
    assert_eq!(first.order_id, again.order_id);

    let rows = orders_for(&pool, &ext).await;
    assert_eq!(rows.len(), 1);
    assert_eq!(events_of(&pool, rows[0].0).await.len(), 1);
    assert_eq!(host.counts(), (1, 1), "the resubmission is not handed on");
}

/// A receipt lost to a restart or a failover: the next run reads the same
/// ledger and answers the resend as it answered the first time.
#[tokio::test]
async fn a_resend_after_a_restart_gets_the_first_receipt() {
    let Some((_, pool)) = ledger().await else {
        return;
    };
    let ext = external_id(PREFIX);
    let run = |host: &QueuedHost| {
        OrderGrpc::new(
            host.clone(),
            Intake::Ledger(Ledger::from_pool(pool.clone())),
        )
    };
    let before = QueuedHost::new("order-sim", HostSystem::Simulator);
    let first = submit(&run(&before), transport(&ext, "B")).await;
    assert!(first.success, "{}", first.error_message);

    let after = QueuedHost::new("order-sim", HostSystem::Simulator);
    let again = submit(&run(&after), transport(&ext, "B")).await;
    assert!(again.success, "{}", again.error_message);
    assert_eq!(again.order_id, first.order_id);
    // Unfinished, so handed on again for the tick to match against what it
    // restored, which it takes once; not counted as a new publication.
    assert_eq!(after.counts(), (0, 1));
    assert_eq!(orders_for(&pool, &ext).await.len(), 1);
}

/// A different order under a live external id is refused on its own; the held
/// order keeps its status. Before the ledger the duplicate reached the tick,
/// whose refusal report overwrote the held order's status.
#[tokio::test]
async fn a_different_order_under_a_live_id_is_refused_and_the_held_one_keeps_its_status() {
    let Some((_, pool)) = ledger().await else {
        return;
    };
    let fleet = fleet_with(&pool, runtime_with_its_robot_stopped().await).await;
    let ext = external_id(PREFIX);

    assert!(submit(&fleet.grpc, transport(&ext, "B")).await.success);
    wait_until("the order to be taken in", || {
        fleet.host.status_of(&ext).is_some()
    })
    .await;
    let held = fleet.host.status_of(&ext).unwrap();
    assert_eq!(held.state, HostOrderState::Processing);

    let refused = submit(&fleet.grpc, transport(&ext, "M")).await;
    assert!(!refused.success);
    assert_eq!(refused.error_message, EXTERNAL_ID_CONFLICT_MESSAGE);
    assert_eq!(
        refused.rejection_reason,
        ProtoRejectionReason::RejectionExternalIdConflict as i32
    );

    // Give the tick every chance to report on the duplicate, had it got there.
    tokio::time::sleep(Duration::from_millis(600)).await;
    let now = fleet.host.status_of(&ext).unwrap();
    assert_eq!(
        now.order_id, held.order_id,
        "the held order's status is untouched"
    );
    assert_ne!(now.state, HostOrderState::Rejected);
    let rows = orders_for(&pool, &ext).await;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].0, held.order_id);
    drop(fleet.handle);
}

#[tokio::test]
async fn an_order_the_tick_refused_frees_its_external_id() {
    let Some((_, pool)) = ledger().await else {
        return;
    };
    // No robots: every order is refused `FleetNotReady`.
    let fleet = fleet(&pool, false).await;
    let ext = external_id(PREFIX);

    assert!(submit(&fleet.grpc, transport(&ext, "B")).await.success);
    wait_until("the refusal", || fleet.host.status_of(&ext).is_some()).await;
    assert_eq!(
        fleet.host.status_of(&ext).unwrap().state,
        HostOrderState::Rejected
    );

    // Published only after commit, so the ledger already says so.
    let first: (String, bool) = sqlx::query_as(
        "SELECT state, finished_at IS NOT NULL FROM ledger.orders WHERE external_id = $1",
    )
    .bind(&ext)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(first, ("rejected".to_owned(), true));

    let resent = submit(&fleet.grpc, transport(&ext, "B")).await;
    assert!(resent.success, "{}", resent.error_message);
    let rows = orders_for(&pool, &ext).await;
    assert_eq!(rows.len(), 2, "the resend is a new order");
    assert_ne!(rows[0].0, rows[1].0);
    drop(fleet.handle);
}

/// A withdrawal of an order the ledger has no unfinished row for is answered,
/// but not queued: before the handover a queued one would wait in the core
/// for an order that is never coming. One of an accepted order is queued.
#[tokio::test]
async fn a_withdrawal_of_no_order_is_answered_and_not_queued() {
    use probe_proto::order::CancelOrderRequest;
    let Some((_, pool)) = ledger().await else {
        return;
    };
    let host = QueuedHost::new("order-sim", HostSystem::Simulator);
    let grpc = OrderGrpc::new(
        host.clone(),
        Intake::Ledger(Ledger::from_pool(pool.clone())),
    );
    let cancel = |external_id: String| {
        grpc.cancel_order(Request::new(CancelOrderRequest {
            envelope: None,
            external_id,
        }))
    };

    let answer = cancel(external_id(PREFIX)).await.unwrap().into_inner();
    assert!(
        answer.accepted,
        "an unknown id is not an error to the upstream"
    );
    let mut queue = host.clone();
    assert!(queue.poll_cancellations().unwrap().is_empty());

    let ext = external_id(PREFIX);
    let receipt = submit(&grpc, transport(&ext, "B")).await;
    assert!(receipt.success, "{}", receipt.error_message);
    cancel(ext.clone()).await.unwrap();
    assert_eq!(
        queue.poll_cancellations().unwrap(),
        [HostWithdrawal::new(ext, "")]
    );
}

#[tokio::test]
async fn without_a_ledger_an_order_is_refused_and_nothing_is_queued() {
    let host = QueuedHost::new("order-sim", HostSystem::Simulator);
    let grpc = OrderGrpc::new(host.clone(), Intake::Unavailable);
    let receipt = submit(&grpc, transport(&external_id(PREFIX), "B")).await;
    assert_not_ready(&receipt);
    assert_eq!(host.counts(), (0, 0));
}

/// A stream asked to resume after a cursor is resumed from the ledger or not
/// at all: with no ledger it is refused, and with one that cannot be read it
/// ends unavailable, so the upstream comes back with the same cursor rather
/// than taking a snapshot that would skip what the ledger holds after it.
#[tokio::test]
async fn a_cursor_the_ledger_cannot_answer_is_not_answered_with_a_snapshot() {
    let host = QueuedHost::new("order-sim", HostSystem::Simulator);
    let refused = OrderGrpc::new(host.clone(), Intake::Unavailable)
        .stream_order_status(Request::new(probe_proto::order::StreamOrderStatusRequest {
            envelope: None,
            order_id: String::new(),
            after_seq: 5,
        }))
        .await
        .err()
        .expect("refused");
    assert_eq!(refused.code(), tonic::Code::Unavailable);

    // Nothing listens on port 1; the cursor check fails on first use.
    let pool = PgPoolOptions::new()
        .acquire_timeout(Duration::from_millis(500))
        .connect_lazy("postgresql://probe:probe@127.0.0.1:1/probe_fleet_test")
        .unwrap();
    let grpc = OrderGrpc::new(host, Intake::Ledger(Ledger::from_pool(pool)));
    let mut stream = open_stream(&grpc, "", 5).await;
    let first = tokio::time::timeout(WAIT, futures_util::StreamExt::next(&mut stream))
        .await
        .expect("an answer")
        .expect("the stream says why it ends");
    assert_eq!(
        first
            .expect_err("no snapshot in place of the cursor")
            .code(),
        tonic::Code::Unavailable
    );
}

/// The refusal of an order the ledger cannot take: a reason the upstream acts
/// on, not a transport error.
fn assert_not_ready(receipt: &SubmitOrderResponse) {
    assert!(!receipt.success);
    assert_eq!(
        receipt.rejection_reason,
        ProtoRejectionReason::RejectionFleetNotReady as i32
    );
    assert_eq!(receipt.error_message, "order ledger unavailable");
}

#[tokio::test]
async fn an_unreachable_ledger_refuses_intake() {
    // Nothing listens on port 1; the pool fails on first use.
    let pool = PgPoolOptions::new()
        .acquire_timeout(Duration::from_millis(500))
        .connect_lazy("postgresql://probe:probe@127.0.0.1:1/probe_fleet_test")
        .unwrap();
    let host = QueuedHost::new("order-sim", HostSystem::Simulator);
    let grpc = OrderGrpc::new(host.clone(), Intake::Ledger(Ledger::from_pool(pool)));
    let receipt = submit(&grpc, transport(&external_id(PREFIX), "B")).await;
    assert_not_ready(&receipt);
    assert_eq!(host.counts(), (0, 0));
}

/// A ledger already known to be down refuses at once: no order waits out the
/// acquire timeout to learn what the fleet already knows.
#[tokio::test]
async fn a_ledger_known_down_refuses_at_once() {
    let pool = PgPoolOptions::new()
        .acquire_timeout(Duration::from_secs(5))
        .connect_lazy("postgresql://probe:probe@127.0.0.1:1/probe_fleet_test")
        .unwrap();
    let ledger = Ledger::from_pool(pool);
    ledger.health().writer_failing(true);
    let host = QueuedHost::new("order-sim", HostSystem::Simulator);
    let grpc = OrderGrpc::new(host.clone(), Intake::Ledger(ledger));
    let started = std::time::Instant::now();
    let receipt = submit(&grpc, transport(&external_id(PREFIX), "B")).await;
    assert_not_ready(&receipt);
    assert!(
        started.elapsed() < Duration::from_secs(1),
        "{:?}",
        started.elapsed()
    );
    assert_eq!(host.counts(), (0, 0));
}

// ───────────────────────── the tick's reports ─────────────────────────

#[tokio::test]
async fn a_full_lifecycle_is_written_in_order_and_published_after_commit() {
    let Some((_, pool)) = ledger().await else {
        return;
    };
    let fleet = fleet(&pool, true).await;
    let ext = external_id(PREFIX);

    assert!(submit(&fleet.grpc, transport(&ext, "B")).await.success);
    wait_until("completion", || {
        fleet
            .host
            .status_of(&ext)
            .is_some_and(|r| r.state == HostOrderState::Completed)
    })
    .await;
    let order_id = fleet.host.status_of(&ext).unwrap().order_id;

    // The upstream has seen `Completed`, so its event is already committed.
    let events = events_of(&pool, order_id).await;
    let kinds: Vec<&str> = events.iter().map(|e| e.0.as_str()).collect();
    assert_eq!(kinds, ["OrderReceived", "OrderStatus", "OrderStatus"]);
    assert_eq!(events[1].1["state"], "Processing");
    assert_eq!(events[2].1["state"], "Completed");
    let (state, finished, reason, place): (String, bool, Option<String>, Option<String>) =
        sqlx::query_as(
            "SELECT state, finished_at IS NOT NULL, end_reason, payload_location->>'kind' \
             FROM ledger.orders WHERE order_id = $1",
        )
        .bind(order_id)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!((state.as_str(), finished), ("completed", true));
    // A plain completion names no reason; the payload is at the destination.
    assert_eq!((reason, place.as_deref()), (None, Some("destination")));

    // The snapshot and the sent marks follow in the writer's next rounds.
    let settled = tokio::time::timeout(WAIT, async {
        loop {
            let (record_state, missions): (Option<String>, i32) = sqlx::query_as(
                "SELECT record->'order'->>'state', jsonb_array_length(missions) \
                 FROM ledger.orders WHERE order_id = $1",
            )
            .bind(order_id)
            .fetch_one(&pool)
            .await
            .unwrap();
            let sent = events_of(&pool, order_id).await.iter().all(|e| e.2);
            if record_state.as_deref() == Some("Completed") && missions == 1 && sent {
                return;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    })
    .await;
    assert!(
        settled.is_ok(),
        "record, missions and sent marks never caught up"
    );
    drop(fleet.handle);
}

/// Once a finished order's status has left the queue's memory, the ledger
/// answers `GetOrderStatus` for it with the same final status.
#[tokio::test]
async fn a_finished_order_is_answered_from_the_ledger_once_memory_lets_go() {
    let Some((_, pool)) = ledger().await else {
        return;
    };
    let fleet = fleet(&pool, true).await;
    let ext = external_id(PREFIX);
    assert!(submit(&fleet.grpc, transport(&ext, "B")).await.success);
    wait_until("completion", || {
        fleet
            .host
            .status_of(&ext)
            .is_some_and(|r| r.state == HostOrderState::Completed)
    })
    .await;
    let order_id = fleet.host.status_of(&ext).unwrap().order_id;

    fleet.host.forget(&ext, order_id);
    assert!(fleet.host.status_of(&ext).is_none());
    let answer = fleet
        .grpc
        .get_order_status(Request::new(probe_proto::order::GetOrderStatusRequest {
            envelope: None,
            order_id: ext.clone(),
        }))
        .await
        .expect("the ledger answers")
        .into_inner();
    assert_eq!(
        answer.state,
        probe_proto::order::OrderState::OrderCompleted as i32
    );
    assert_eq!(answer.order_id, order_id.to_string());

    // A stream opened on that order starts with the same answer rather than
    // waiting for a change that will never come.
    let mut stream = fleet
        .grpc
        .stream_order_status(Request::new(probe_proto::order::StreamOrderStatusRequest {
            envelope: None,
            order_id: ext.clone(),
            after_seq: 0,
        }))
        .await
        .expect("stream opens")
        .into_inner();
    let first = tokio::time::timeout(WAIT, futures_util::StreamExt::next(&mut stream))
        .await
        .expect("an opening status")
        .expect("the stream is open")
        .expect("a status");
    assert_eq!(
        first.state,
        probe_proto::order::OrderState::OrderCompleted as i32
    );
    assert_eq!(first.external_id, ext);
    drop(fleet.handle);
}

/// The `seq` of each status event of `order_id`, oldest first.
async fn status_seqs(pool: &PgPool, order_id: Uuid) -> Vec<u64> {
    let seqs: Vec<i64> = sqlx::query_scalar(
        "SELECT seq FROM ledger.order_events WHERE order_id = $1 AND kind = $2 ORDER BY seq",
    )
    .bind(order_id)
    .bind(probe_fleet_server::ledger::EVENT_ORDER_STATUS)
    .fetch_all(pool)
    .await
    .unwrap();
    seqs.into_iter()
        .map(|s| u64::try_from(s).unwrap())
        .collect()
}

type StatusStream = <OrderGrpc as OrderService>::StreamOrderStatusStream;

async fn open_stream(grpc: &OrderGrpc, external_id: &str, after_seq: u64) -> StatusStream {
    grpc.stream_order_status(Request::new(probe_proto::order::StreamOrderStatusRequest {
        envelope: None,
        order_id: external_id.to_owned(),
        after_seq,
    }))
    .await
    .expect("stream opens")
    .into_inner()
}

/// The next status on `stream`, within [`WAIT`].
async fn next_status(stream: &mut StatusStream, what: &str) -> probe_proto::order::OrderStatus {
    tokio::time::timeout(WAIT, futures_util::StreamExt::next(stream))
        .await
        .unwrap_or_else(|_| panic!("timed out waiting for {what}"))
        .expect("the stream is open")
        .expect("a status")
}

/// A stream resumed after a status the upstream holds sends every status the
/// ledger committed after it, in order, and nothing at or before it — even for
/// an order that left the queue's memory. A cursor the ledger cannot resume
/// from opens with the current status instead.
#[tokio::test]
async fn a_stream_resumes_after_its_cursor() {
    let Some((_, pool)) = ledger().await else {
        return;
    };
    let fleet = fleet(&pool, true).await;
    let ext = external_id(PREFIX);
    assert!(submit(&fleet.grpc, transport(&ext, "B")).await.success);
    wait_until("completion", || {
        fleet
            .host
            .status_of(&ext)
            .is_some_and(|r| r.state == HostOrderState::Completed)
    })
    .await;
    let order_id = fleet.host.status_of(&ext).unwrap().order_id;
    let seqs = status_seqs(&pool, order_id).await;
    assert!(seqs.len() >= 2, "processing, then completed: {seqs:?}");
    fleet.host.forget(&ext, order_id);

    let mut stream = open_stream(&fleet.grpc, &ext, seqs[0]).await;
    let mut resent = Vec::new();
    for _ in 1..seqs.len() {
        resent.push(next_status(&mut stream, "a resent status").await.seq);
    }
    assert_eq!(resent, seqs[1..]);
    assert!(
        tokio::time::timeout(
            Duration::from_millis(300),
            futures_util::StreamExt::next(&mut stream)
        )
        .await
        .is_err(),
        "nothing more"
    );

    let mut stream = open_stream(&fleet.grpc, &ext, u64::MAX).await;
    let current = next_status(&mut stream, "an opening status").await;
    assert_eq!(
        current.state,
        probe_proto::order::OrderState::OrderCompleted as i32
    );
    assert_eq!(Some(&current.seq), seqs.last());
    drop(fleet.handle);
}

/// A subscriber that falls behind the fan-out catches up from the ledger: every
/// status committed after the last one it was sent, once each, in order.
#[tokio::test]
async fn a_lagging_stream_catches_up_from_the_ledger() {
    let Some((_, pool)) = ledger().await else {
        return;
    };
    // Nothing ticks: the statuses below are the only ones.
    let host = QueuedHost::new("order-sim", HostSystem::Simulator);
    let grpc = OrderGrpc::new(
        host.clone(),
        Intake::Ledger(Ledger::from_pool(pool.clone())),
    );
    let ext = external_id(PREFIX);
    let order_id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ledger.orders (order_id, host_system, external_id, source, state, record) \
         VALUES ($1, 'simulator', $2, 'simulator', 'processing', '{}'::jsonb)",
    )
    .bind(order_id)
    .bind(&ext)
    .execute(&pool)
    .await
    .unwrap();

    // Commit a status to the ledger, then publish it as the writer would.
    let commit = |n: u64| {
        let (pool, host, ext) = (pool.clone(), host.clone(), ext.clone());
        async move {
            let report = OrderStatusReport::new(&ext, order_id, HostOrderState::Processing, n);
            let seq: i64 = sqlx::query_scalar(
                "INSERT INTO ledger.order_events (order_id, sim_time_ms, kind, body, \
                                                  upstream_sent_at, stream_sent_at) \
                 VALUES ($1, $2, $3, $4, now(), now()) RETURNING seq",
            )
            .bind(order_id)
            .bind(i64::try_from(n).unwrap())
            .bind(probe_fleet_server::ledger::EVENT_ORDER_STATUS)
            .bind(serde_json::to_value(&report).unwrap())
            .fetch_one(&pool)
            .await
            .unwrap();
            host.publish_committed(&report, seq);
            u64::try_from(seq).unwrap()
        }
    };

    // Resumed from the first status, so what is expected after it is exact.
    let cursor = commit(0).await;
    let mut stream = open_stream(&grpc, &ext, cursor).await;
    // Far past the fan-out's buffer, with nobody reading.
    let mut committed = Vec::new();
    for n in 1..=700 {
        committed.push(commit(n).await);
    }

    let mut received = Vec::new();
    while received.len() < committed.len() {
        received.push(next_status(&mut stream, "the stream to keep up").await.seq);
    }
    assert_eq!(received, committed);
}

/// A person's act on a held order is written with who did it (TASK-169), and
/// is not a status the upstream is owed.
#[tokio::test]
async fn a_persons_act_on_an_order_is_written_with_who() {
    let Some((_, pool)) = ledger().await else {
        return;
    };
    let ledger = Ledger::from_pool(pool.clone());
    let ext = external_id(PREFIX);
    let order_id = Uuid::new_v4();
    let submitted =
        probe_host_interface::HostOrder::new(&ext, "A", "B", "tote").with_order_id(order_id);
    ledger
        .record_order(&submitted, "simulator", "order_simulator", None)
        .await
        .unwrap();
    let actor = probe_fleet_server::ledger::Actor {
        sub: "u-7".to_owned(),
        role: "Operator".to_owned(),
    };
    ledger
        .record_act(
            order_id,
            probe_fleet_server::ledger::EVENT_PAYLOAD_SETTLED,
            &serde_json::json!({ "settlement": { "outcome": "unknown" } }),
            &actor,
        )
        .await
        .unwrap();
    let (kind, sub, role, sent): (String, Option<String>, Option<String>, bool) = sqlx::query_as(
        "SELECT kind, actor_sub, actor_role, upstream_sent_at IS NOT NULL \
           FROM ledger.order_events WHERE order_id = $1 ORDER BY seq DESC LIMIT 1",
    )
    .bind(order_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(kind, "PayloadSettled");
    assert_eq!(sub.as_deref(), Some("u-7"));
    assert_eq!(role.as_deref(), Some("Operator"));
    assert!(sent, "not a status the upstream is owed");
}

/// A person who saw a door closed is written with the door and who said so
/// (ADR-102).
#[tokio::test]
async fn a_door_closure_is_written_with_who() {
    let Some((_, pool)) = ledger().await else {
        return;
    };
    let ledger = Ledger::from_pool(pool.clone());
    let door = format!("DOOR-{}", Uuid::new_v4());
    let actor = probe_fleet_server::ledger::Actor {
        sub: "u-8".to_owned(),
        role: "Operator".to_owned(),
    };
    ledger.record_door_closure(&door, &actor).await.unwrap();
    let (sub, role): (String, String) =
        sqlx::query_as("SELECT actor_sub, actor_role FROM ledger.door_closures WHERE door_id = $1")
            .bind(&door)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(sub, "u-8");
    assert_eq!(role, "Operator");
}

/// A person who released a robot is written with the robot, the failures it had, what held it
/// and who did it. A row of an earlier build tells of none.
#[tokio::test]
async fn a_breaker_release_is_written_with_who() {
    let Some((_, pool)) = ledger().await else {
        return;
    };
    let ledger = Ledger::from_pool(pool.clone());
    let robot = Uuid::new_v4();
    let actor = probe_fleet_server::ledger::Actor {
        sub: "u-9".to_owned(),
        role: "Operator".to_owned(),
    };
    ledger
        .record_breaker_release(robot, 3, &["breaker", "uncommanded"], &actor)
        .await
        .unwrap();
    let (failures, held_for, sub, role): (i64, Vec<String>, String, String) = sqlx::query_as(
        "SELECT failures, held_for, actor_sub, actor_role FROM ledger.breaker_releases \
         WHERE robot_id = $1",
    )
    .bind(robot)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(failures, 3);
    assert_eq!(held_for, ["breaker", "uncommanded"]);
    assert_eq!(sub, "u-9");
    assert_eq!(role, "Operator");

    let held_for: Vec<String> = sqlx::query_scalar(
        "INSERT INTO ledger.breaker_releases (robot_id, failures, actor_sub, actor_role) \
         VALUES ($1, 0, 'u-9', 'Operator') RETURNING held_for",
    )
    .bind(Uuid::new_v4())
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(held_for.is_empty());
}

/// An order an earlier build took with the blanks around its payload's identifier, and one
/// whose answer was lost on the way as the fleet was updated, is the same order sent again:
/// refused as another under a taken id, the upstream would take it for one nobody carries out.
#[tokio::test]
async fn an_order_kept_with_blanks_around_its_payload_is_the_same_sent_again() {
    let Some((_, pool)) = ledger().await else {
        return;
    };
    let ledger = Ledger::from_pool(pool.clone());
    let name = external_id(PREFIX);
    let order = |payload: &str| {
        let mut order = HostOrder::new(&name, "A", "B", "tote");
        order.payload_id = Some(payload.to_owned());
        order
    };
    let record = async |payload: &str| {
        let order = order(payload);
        let taken = ledger.record_order(&order, "simulator", "order_simulator", None);
        taken.await.unwrap()
    };
    let Admission::Recorded(first) = record(" C-1 ").await else {
        panic!("a new order");
    };
    let again = record("C-1").await;
    assert!(
        matches!(again, Admission::Resubmitted { order_id, .. } if order_id == first),
        "{again:?}"
    );
    assert!(matches!(record("C-2").await, Admission::Conflict));
}

/// What a robot calls its access point is written without a NUL, which the database refuses:
/// the drops after it would wait behind it for good.
#[tokio::test]
async fn a_link_drop_is_written_without_a_nul_in_its_access_point() {
    use probe_fleet_interface::LinkSample;
    let Some((_, pool)) = ledger().await else {
        return;
    };
    let robot = Uuid::new_v4();
    let drop = probe_fleet_server::link_drops::LinkDrop {
        robot_id: robot,
        started_wall_ms: 1_795_000_000_000,
        duration: std::time::Duration::from_millis(4_200),
        from: (12.5, 3.0),
        to: (14.0, 3.0),
        link_before: Some(LinkSample {
            attach_id: Some("AP\0-2".into()),
            ..Default::default()
        }),
        map: None,
        rebooted: false,
    };
    Ledger::from_pool(pool.clone())
        .record_link_drop(&drop)
        .await
        .unwrap();
    let attach: Option<String> =
        sqlx::query_scalar("SELECT attach_id FROM ledger.link_drops WHERE robot_id = $1")
            .bind(robot)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(attach.as_deref(), Some("AP-2"));
}

/// A gap in a robot's reports is written with where it was last heard and
/// heard again and the link it last reported (ADR-110).
#[tokio::test]
async fn a_link_drop_is_written_with_its_place_and_last_link() {
    use probe_fleet_interface::{LinkMedium, LinkSample};
    use probe_fleet_server::link_drops::LinkDrop;
    let Some((_, pool)) = ledger().await else {
        return;
    };
    let ledger = Ledger::from_pool(pool.clone());
    let robot = Uuid::new_v4();
    ledger
        .record_link_drop(&LinkDrop {
            robot_id: robot,
            started_wall_ms: 1_795_000_000_000,
            duration: std::time::Duration::from_millis(4_200),
            from: (12.5, 3.0),
            to: (14.0, 3.0),
            link_before: Some(LinkSample {
                medium: LinkMedium::Wifi,
                signal_dbm: Some(-83),
                attach_id: Some("AP2".into()),
                ..Default::default()
            }),
            map: None,
            rebooted: false,
        })
        .await
        .unwrap();
    let (duration, from_x, to_x, medium, signal, attach): (
        i64,
        f64,
        f64,
        Option<String>,
        Option<i32>,
        Option<String>,
    ) = sqlx::query_as(
        "SELECT duration_ms, from_x, to_x, medium, signal_dbm, attach_id \
         FROM ledger.link_drops WHERE robot_id = $1",
    )
    .bind(robot)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(duration, 4_200);
    assert!((from_x - 12.5).abs() < 1e-9 && (to_x - 14.0).abs() < 1e-9);
    assert_eq!(medium.as_deref(), Some("wifi"));
    assert_eq!(signal, Some(-83));
    assert_eq!(attach.as_deref(), Some("AP2"));
}

/// The fleet keeps every counters row a robot reported, byte for byte, even
/// one numbered lower than the row before; the same row again is held once
/// (ADR-091).
#[tokio::test]
async fn a_robots_counters_rows_are_all_kept_and_a_repeat_is_held_once() {
    use probe_fleet_interface::{CounterRowKind, RobotCounters};
    use probe_fleet_server::robot_counters::CountersKept;
    use probe_fleet_server::serve::COUNTERS_PAGE;
    let Some((_, pool)) = ledger().await else {
        return;
    };
    let ledger = Ledger::from_pool(pool);
    let robot = Uuid::new_v4();
    let row = |seq: u64, kind, body: &[u8]| RobotCounters {
        robot_id: robot,
        seq,
        kind,
        body: body.to_vec(),
        hash: vec![u8::try_from(seq).unwrap(); 32],
    };
    let first = row(4, CounterRowKind::Report, b"\x08\x04body");
    assert_eq!(
        ledger.record_robot_counters(&first).await.unwrap(),
        CountersKept::New
    );
    assert_eq!(
        ledger.record_robot_counters(&first).await.unwrap(),
        CountersKept::Same,
        "a row delivered twice is held once"
    );
    let second = row(5, CounterRowKind::PartReplaced, b"\x08\x05");
    assert_eq!(
        ledger.record_robot_counters(&second).await.unwrap(),
        CountersKept::New
    );
    // A store that started over counts from the start: kept, for the Solution
    // to judge.
    let again = row(1, CounterRowKind::Other(9), b"\x08\x01");
    assert_eq!(
        ledger.record_robot_counters(&again).await.unwrap(),
        CountersKept::New
    );
    let (held, more) = ledger
        .take_and_list_robot_counters(&[], &[robot], COUNTERS_PAGE)
        .await
        .unwrap();
    assert!(!more);
    let held: Vec<(u64, &str, &[u8], &[u8])> = held
        .iter()
        .map(|(_, r)| (r.seq, r.kind.as_str(), r.body.as_slice(), r.hash.as_slice()))
        .collect();
    assert_eq!(
        held,
        vec![
            (4, "report", &b"\x08\x04body"[..], &[4; 32][..]),
            (5, "part_replaced", &b"\x08\x05"[..], &[5; 32][..]),
            (1, "kind_9", &b"\x08\x01"[..], &[1; 32][..]),
        ],
        "in the order received"
    );
}

/// Seeds `count` rows of `robot` numbered from 1, in one statement. The wall
/// clock the rows carry runs backwards against their arrival, so only the
/// arrival number says which row came last.
async fn seed_counter_rows(pool: &PgPool, robot: Uuid, count: i64) {
    sqlx::query(
        "INSERT INTO ledger.robot_counter_rows (robot_id, seq, kind, body, hash, received_at) \
         SELECT $1, n, 'report', '\\x08'::bytea, decode(lpad(to_hex(n), 64, '0'), 'hex'), \
                now() - make_interval(secs => n) \
           FROM generate_series(1, $2::bigint) AS n",
    )
    .bind(robot)
    .bind(count)
    .execute(pool)
    .await
    .unwrap();
}

/// Removes every row `robot` holds, so a test that seeded thousands leaves
/// the shared database as it found it.
async fn drop_counter_rows(pool: &PgPool, robot: Uuid) {
    sqlx::query("DELETE FROM ledger.robot_counter_rows WHERE robot_id = $1")
        .bind(robot)
        .execute(pool)
        .await
        .unwrap();
}

fn taken_of(
    rows: &[probe_proto::fleet::RobotCountersRow],
) -> Vec<probe_proto::fleet::RobotCountersTaken> {
    rows.iter()
        .map(|r| probe_proto::fleet::RobotCountersTaken {
            robot_id: r.robot_id.clone(),
            seq: r.seq,
            hash: r.hash.clone(),
        })
        .collect()
}

/// A row the Solution names as taken is deleted and not listed again; other
/// robots' rows and rows not named stay; a taken row the fleet does not hold
/// is ignored.
#[tokio::test]
async fn a_taken_row_is_deleted_and_the_others_stay() {
    use probe_fleet_interface::{CounterRowKind, RobotCounters};
    use probe_fleet_server::serve::FleetGrpc;
    use probe_proto::fleet::fleet_service_server::FleetService as _;
    use probe_proto::fleet::{ListRobotCountersRequest, RobotCountersTaken};
    let Some((_, pool)) = ledger().await else {
        return;
    };
    let ledger = Ledger::from_pool(pool);
    let (one, two) = (Uuid::new_v4(), Uuid::new_v4());
    for (robot, seq) in [(one, 1_u64), (one, 2), (one, 3), (two, 1), (two, 2)] {
        ledger
            .record_robot_counters(&RobotCounters {
                robot_id: robot,
                seq,
                kind: CounterRowKind::Report,
                body: vec![0x08, u8::try_from(seq).unwrap()],
                hash: vec![u8::try_from(seq).unwrap(); 32],
            })
            .await
            .unwrap();
    }
    let grpc =
        FleetGrpc::new(tokio::sync::mpsc::channel(1).0, None).with_counters(Intake::Ledger(ledger));
    let ask = |robots: Vec<Uuid>, taken: Vec<RobotCountersTaken>| {
        grpc.list_robot_counters(Request::new(ListRobotCountersRequest {
            envelope: None,
            robot_ids: robots.iter().map(ToString::to_string).collect(),
            taken,
        }))
    };
    let taken = |robot: Uuid, seq: u64, fill: u8| RobotCountersTaken {
        robot_id: robot.to_string(),
        seq,
        hash: vec![fill; 32],
    };

    // Rows 1 and 2 of `one`, one row held by nobody, and a row of `two` named
    // while only `one` is asked for.
    let rows = ask(
        vec![one],
        vec![
            taken(one, 1, 1),
            taken(one, 2, 2),
            taken(one, 99, 99),
            taken(two, 1, 1),
        ],
    )
    .await
    .expect("answered")
    .into_inner()
    .rows;
    assert_eq!(
        rows.iter().map(|r| r.seq).collect::<Vec<_>>(),
        vec![3],
        "the taken rows are gone, the untaken one stays"
    );
    let rows = ask(vec![two], Vec::new())
        .await
        .expect("answered")
        .into_inner()
        .rows;
    assert_eq!(
        rows.iter().map(|r| r.seq).collect::<Vec<_>>(),
        vec![2],
        "a taking by id of another robot deletes that robot's row too"
    );
    // The same row named by a wrong hash is not the row.
    let rows = ask(vec![one], vec![taken(one, 3, 7)])
        .await
        .expect("answered")
        .into_inner()
        .rows;
    assert_eq!(rows.len(), 1, "a row is named by its seq and its hash");
}

/// A taken row naming a robot that is not a UUID is refused.
#[tokio::test]
async fn a_taken_row_of_a_robot_that_is_not_a_uuid_is_refused() {
    use probe_fleet_server::serve::FleetGrpc;
    use probe_proto::fleet::fleet_service_server::FleetService as _;
    use probe_proto::fleet::{ListRobotCountersRequest, RobotCountersTaken};
    let Some((_, pool)) = ledger().await else {
        return;
    };
    let grpc = FleetGrpc::new(tokio::sync::mpsc::channel(1).0, None)
        .with_counters(Intake::Ledger(Ledger::from_pool(pool)));
    let status = grpc
        .list_robot_counters(Request::new(ListRobotCountersRequest {
            taken: vec![RobotCountersTaken {
                robot_id: "not-a-uuid".into(),
                seq: 1,
                hash: vec![1; 32],
            }],
            ..Default::default()
        }))
        .await
        .expect_err("refused");
    assert_eq!(status.code(), tonic::Code::InvalidArgument);
}

/// More rows than one answer carries: `more` is true, and asking again with
/// the first page named as taken returns the rest with `more` false.
#[tokio::test]
async fn rows_beyond_one_answer_come_on_the_next_ask() {
    use probe_fleet_server::serve::{COUNTERS_PAGE, FleetGrpc};
    use probe_proto::fleet::ListRobotCountersRequest;
    use probe_proto::fleet::fleet_service_server::FleetService as _;
    let Some((_, pool)) = ledger().await else {
        return;
    };
    let robot = Uuid::new_v4();
    let total = i64::try_from(COUNTERS_PAGE).unwrap() + 1;
    seed_counter_rows(&pool, robot, total).await;
    let grpc = FleetGrpc::new(tokio::sync::mpsc::channel(1).0, None)
        .with_counters(Intake::Ledger(Ledger::from_pool(pool.clone())));
    let ask = |taken| {
        grpc.list_robot_counters(Request::new(ListRobotCountersRequest {
            robot_ids: vec![robot.to_string()],
            taken,
            ..Default::default()
        }))
    };

    let first = ask(Vec::new()).await.expect("answered").into_inner();
    assert_eq!(first.rows.len(), COUNTERS_PAGE);
    assert!(first.more, "a row remains beyond the page");
    assert_eq!(first.rows[0].seq, 1, "in the order received");

    let rest = ask(taken_of(&first.rows))
        .await
        .expect("answered")
        .into_inner();
    assert_eq!(
        rest.rows.iter().map(|r| r.seq).collect::<Vec<_>>(),
        vec![total.cast_unsigned()]
    );
    assert!(!rest.more);
    drop_counter_rows(&pool, robot).await;
}

/// Above the cap a robot loses the rows that arrived first, the newest stay,
/// whatever wall clock the rows carry.
#[tokio::test]
async fn a_robot_above_the_cap_loses_its_oldest_rows() {
    use probe_fleet_interface::{CounterRowKind, RobotCounters};
    use probe_fleet_server::robot_counters::ROW_CAP;
    let Some((_, pool)) = ledger().await else {
        return;
    };
    let robot = Uuid::new_v4();
    seed_counter_rows(&pool, robot, i64::try_from(ROW_CAP).unwrap()).await;
    let ledger = Ledger::from_pool(pool.clone());
    let newest = u64::try_from(ROW_CAP).unwrap() + 1;
    ledger
        .record_robot_counters(&RobotCounters {
            robot_id: robot,
            seq: newest,
            kind: CounterRowKind::Report,
            body: vec![0x08],
            hash: vec![0xEE; 32],
        })
        .await
        .unwrap();
    let (count, oldest, highest): (i64, i64, i64) = sqlx::query_as(
        "SELECT count(*), min(seq), max(seq) FROM ledger.robot_counter_rows WHERE robot_id = $1",
    )
    .bind(robot)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(count, i64::try_from(ROW_CAP).unwrap());
    assert_eq!(oldest, 2, "the oldest row went");
    assert_eq!(highest, i64::try_from(newest).unwrap(), "the newest stays");

    // A replaced controller restarts its numbering: the row that arrives last
    // stays whatever its seq, and the row that arrived first goes.
    ledger
        .record_robot_counters(&RobotCounters {
            robot_id: robot,
            seq: 1,
            kind: CounterRowKind::Report,
            body: vec![0x08],
            hash: vec![0xDD; 32],
        })
        .await
        .unwrap();
    let (count, restarted): (i64, i64) = sqlx::query_as(
        "SELECT count(*), count(*) FILTER (WHERE seq = 1 AND hash = $2) \
           FROM ledger.robot_counter_rows WHERE robot_id = $1",
    )
    .bind(robot)
    .bind(vec![0xDD_u8; 32])
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(count, i64::try_from(ROW_CAP).unwrap());
    assert_eq!(
        restarted, 1,
        "the last arrival stays, though its seq is the lowest"
    );
    drop_counter_rows(&pool, robot).await;
}

/// The backlog counts the robots holding a thousand untaken rows or more, and
/// those at the cap; a robot one row short is left out.
#[tokio::test]
async fn the_backlog_counts_robots_holding_a_thousand_rows() {
    use probe_fleet_server::robot_counters::{ALARM_AT, ROW_CAP};
    let Some((_, pool)) = ledger().await else {
        return;
    };
    let ledger = Ledger::from_pool(pool.clone());
    let (short, at_alarm, at_cap) = (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());
    seed_counter_rows(&pool, short, i64::try_from(ALARM_AT - 1).unwrap()).await;
    seed_counter_rows(&pool, at_alarm, i64::try_from(ALARM_AT).unwrap()).await;
    seed_counter_rows(&pool, at_cap, i64::try_from(ROW_CAP).unwrap()).await;
    // Other tests hold rows in the same ledger, so the counts are lower bounds;
    // what is left out is checked on the per-robot counts and, exactly, by the
    // unit test of `backlog_from_counts`.
    let held = ledger.counters_by_robot().await.unwrap();
    assert_eq!(held.get(&short), Some(&(ALARM_AT - 1)));
    let backlog = ledger.counters_backlog().await.unwrap();
    assert!(
        backlog.robots >= 2,
        "the robots at the threshold and the cap"
    );
    assert!(backlog.most >= ROW_CAP);
    assert!(backlog.at_cap >= 1, "the robot at the cap is counted");
    for robot in [short, at_alarm, at_cap] {
        drop_counter_rows(&pool, robot).await;
    }
}

/// A robot holding a whole page of later rows does not keep the rows another
/// robot received earlier off the page, whichever robot id sorts first.
#[tokio::test]
async fn a_robot_with_many_rows_does_not_hide_the_rows_that_arrived_earlier() {
    use probe_fleet_server::serve::COUNTERS_PAGE;
    let Some((_, pool)) = ledger().await else {
        return;
    };
    let ledger = Ledger::from_pool(pool.clone());
    let (small, large) = (Uuid::from_u128(1), Uuid::from_u128(u128::MAX));
    drop_counter_rows(&pool, small).await;
    drop_counter_rows(&pool, large).await;
    seed_counter_rows(&pool, large, 5).await;
    seed_counter_rows(&pool, small, i64::try_from(COUNTERS_PAGE).unwrap()).await;
    let (rows, more) = ledger
        .take_and_list_robot_counters(&[], &[small, large], COUNTERS_PAGE)
        .await
        .unwrap();
    let from_large = rows.iter().filter(|(robot, _)| *robot == large).count();
    assert_eq!(
        from_large, 5,
        "the earlier rows of the larger id are listed"
    );
    assert_eq!(rows.len(), COUNTERS_PAGE);
    assert!(more, "the small id's rows beyond the page remain");
    assert_eq!(rows[0].0, large, "oldest arrival first");
    drop_counter_rows(&pool, small).await;
    drop_counter_rows(&pool, large).await;
}

/// `ListRobotCounters` answers the rows the ledger keeps of each robot asked
/// for, byte for byte, and every robot's when none is named (ADR-091).
#[tokio::test]
async fn the_fleet_service_lists_the_counters_the_ledger_keeps() {
    use probe_fleet_interface::{CounterRowKind, RobotCounters};
    use probe_fleet_server::serve::{COUNTERS_PAGE, FleetGrpc};
    use probe_proto::fleet::ListRobotCountersRequest;
    use probe_proto::fleet::fleet_service_server::FleetService as _;
    let Some((_, pool)) = ledger().await else {
        return;
    };
    let ledger = Ledger::from_pool(pool.clone());
    let (one, two, silent) = (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());
    for (robot, seq) in [(one, 3_u64), (two, 9)] {
        ledger
            .record_robot_counters(&RobotCounters {
                robot_id: robot,
                seq,
                kind: CounterRowKind::Report,
                body: vec![0x08, u8::try_from(seq).unwrap()],
                hash: vec![u8::try_from(seq).unwrap(); 32],
            })
            .await
            .unwrap();
    }
    let grpc =
        FleetGrpc::new(tokio::sync::mpsc::channel(1).0, None).with_counters(Intake::Ledger(ledger));
    let list = |ids: Vec<String>| {
        grpc.list_robot_counters(Request::new(ListRobotCountersRequest {
            envelope: None,
            robot_ids: ids,
            ..Default::default()
        }))
    };

    let named = list(vec![one.to_string(), silent.to_string()])
        .await
        .expect("listed")
        .into_inner()
        .rows;
    assert_eq!(named.len(), 1, "a robot that reported nothing has no row");
    let row = &named[0];
    assert_eq!(
        (
            row.robot_id.as_str(),
            row.seq,
            row.kind.as_str(),
            row.body.as_slice(),
            row.hash.as_slice()
        ),
        (
            one.to_string().as_str(),
            3,
            "report",
            &[0x08, 3][..],
            &[3; 32][..]
        )
    );
    let age = chrono::Utc::now().timestamp_millis() - row.fleet_received_at_ms;
    assert!(
        age.abs() < 60_000,
        "received now, by the database host's clock (a few seconds apart from this one): {age} ms ago"
    );

    // An answer is one page, oldest arrival first, and other tests fill the
    // shared ledger with thousands of rows: the unnamed listing is one page at
    // most, so only its size is asserted.
    let every = list(Vec::new()).await.expect("listed").into_inner().rows;
    assert!(
        !every.is_empty() && every.len() <= COUNTERS_PAGE,
        "no ids lists a page of the rows kept: {}",
        every.len()
    );
    let both = list(vec![one.to_string(), two.to_string()])
        .await
        .expect("listed")
        .into_inner()
        .rows;
    assert_eq!(
        both.len(),
        2,
        "robots named are listed whatever else is held"
    );
    sqlx::query("DELETE FROM ledger.robot_counter_rows WHERE robot_id = ANY($1)")
        .bind(vec![one, two])
        .execute(&pool)
        .await
        .unwrap();
}

/// Every row a robot reported between two of the Solution's reads is listed,
/// not only the newest: the robot's PC may be replaced before the Solution
/// asks it for the rows it missed, and then the fleet's copy is the only one
/// left. See ADR-091.
#[tokio::test]
async fn the_fleet_service_lists_every_row_reported_since_the_last_read() {
    use probe_fleet_interface::{CounterRowKind, RobotCounters};
    use probe_fleet_server::serve::FleetGrpc;
    use probe_proto::fleet::ListRobotCountersRequest;
    use probe_proto::fleet::fleet_service_server::FleetService as _;
    let Some((_, pool)) = ledger().await else {
        return;
    };
    let ledger = Ledger::from_pool(pool);
    let robot = Uuid::new_v4();
    for (seq, kind) in [
        (25_u64, CounterRowKind::Report),
        (26, CounterRowKind::Report),
        (27, CounterRowKind::Baseline),
    ] {
        ledger
            .record_robot_counters(&RobotCounters {
                robot_id: robot,
                seq,
                kind,
                body: vec![0x08, u8::try_from(seq).unwrap()],
                hash: vec![u8::try_from(seq).unwrap(); 32],
            })
            .await
            .unwrap();
    }
    let grpc =
        FleetGrpc::new(tokio::sync::mpsc::channel(1).0, None).with_counters(Intake::Ledger(ledger));

    let rows = grpc
        .list_robot_counters(Request::new(ListRobotCountersRequest {
            envelope: None,
            robot_ids: vec![robot.to_string()],
            ..Default::default()
        }))
        .await
        .expect("listed")
        .into_inner()
        .rows;
    let seqs: Vec<u64> = rows.iter().map(|r| r.seq).collect();
    assert_eq!(
        seqs,
        vec![25, 26, 27],
        "every row not yet taken, oldest first"
    );
}

/// A TCP forwarder to the database that can be cut and restored, or muted:
/// connections stay open and the database's answers are dropped.
struct Proxy {
    addr: SocketAddr,
    down: Arc<AtomicBool>,
    muted: Arc<AtomicBool>,
    /// Mutes once a client sends this query text.
    mute_on: Arc<Mutex<Option<&'static [u8]>>>,
    /// The mute armed by `mute_on` silences only the connection that sent the
    /// query; the others, and new ones, keep answering.
    mute_one: Arc<AtomicBool>,
    links: Arc<Mutex<Vec<tokio::task::JoinHandle<()>>>>,
}

impl Proxy {
    async fn start(upstream: (String, u16)) -> Self {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let down = Arc::new(AtomicBool::new(false));
        let muted = Arc::new(AtomicBool::new(false));
        let mute_on: Arc<Mutex<Option<&'static [u8]>>> = Arc::default();
        let mute_one = Arc::new(AtomicBool::new(false));
        let links = Arc::new(Mutex::new(Vec::new()));
        let (accept_down, accept_muted, accept_mute_on, accept_mute_one, accept_links) = (
            Arc::clone(&down),
            Arc::clone(&muted),
            Arc::clone(&mute_on),
            Arc::clone(&mute_one),
            Arc::clone(&links),
        );
        tokio::spawn(async move {
            while let Ok((client, _)) = listener.accept().await {
                if accept_down.load(Ordering::SeqCst) {
                    continue;
                }
                let upstream = upstream.clone();
                let muted = Arc::clone(&accept_muted);
                let mute_on = Arc::clone(&accept_mute_on);
                let mute_one = Arc::clone(&accept_mute_one);
                let link_muted = Arc::new(AtomicBool::new(false));
                let link = tokio::spawn(async move {
                    use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
                    let Ok(server) =
                        tokio::net::TcpStream::connect((upstream.0.as_str(), upstream.1)).await
                    else {
                        return;
                    };
                    let (mut client_rx, mut client_tx) = client.into_split();
                    let (mut server_rx, mut server_tx) = server.into_split();
                    let asked_muted = Arc::clone(&muted);
                    let asked_link_muted = Arc::clone(&link_muted);
                    let ask = async move {
                        let mut buf = [0u8; 8192];
                        while let Ok(n) = client_rx.read(&mut buf).await {
                            if n == 0 {
                                break;
                            }
                            {
                                let mut armed = mute_on.lock().unwrap();
                                if let Some(text) = *armed
                                    && buf[..n].windows(text.len()).any(|w| w == text)
                                {
                                    if mute_one.load(Ordering::SeqCst) {
                                        asked_link_muted.store(true, Ordering::SeqCst);
                                    } else {
                                        asked_muted.store(true, Ordering::SeqCst);
                                    }
                                    *armed = None;
                                }
                            }
                            if server_tx.write_all(&buf[..n]).await.is_err() {
                                break;
                            }
                        }
                    };
                    let answer = async move {
                        let mut buf = [0u8; 8192];
                        while let Ok(n) = server_rx.read(&mut buf).await {
                            if n == 0 {
                                break;
                            }
                            if !muted.load(Ordering::SeqCst)
                                && !link_muted.load(Ordering::SeqCst)
                                && client_tx.write_all(&buf[..n]).await.is_err()
                            {
                                break;
                            }
                        }
                    };
                    tokio::join!(ask, answer);
                });
                accept_links.lock().unwrap().push(link);
            }
        });
        Self {
            addr,
            down,
            muted,
            mute_on,
            mute_one,
            links,
        }
    }

    /// Once a client sends `query`, keeps that one connection open but drops
    /// what the database sends back on it; every other connection answers.
    fn mute_one_after(&self, query: &'static [u8]) {
        self.mute_one.store(true, Ordering::SeqCst);
        *self.mute_on.lock().unwrap() = Some(query);
    }

    /// Once a client sends `query`, keeps every connection open but drops what
    /// the database sends back, that query's answer included.
    fn mute_after(&self, query: &'static [u8]) {
        *self.mute_on.lock().unwrap() = Some(query);
    }

    fn cut(&self) {
        self.down.store(true, Ordering::SeqCst);
        for link in self.links.lock().unwrap().drain(..) {
            link.abort();
        }
    }

    fn restore(&self) {
        self.down.store(false, Ordering::SeqCst);
        self.muted.store(false, Ordering::SeqCst);
        self.mute_one.store(false, Ordering::SeqCst);
        *self.mute_on.lock().unwrap() = None;
    }
}

#[tokio::test]
async fn a_report_reaches_the_upstream_only_once_it_is_committed() {
    let Some((url, pool)) = ledger().await else {
        return;
    };
    let options = PgConnectOptions::from_str(&url).unwrap();
    let proxy = Proxy::start((options.get_host().to_owned(), options.get_port())).await;
    let proxied = PgPoolOptions::new()
        .max_connections(2)
        .acquire_timeout(Duration::from_millis(500))
        .connect_lazy_with(options.host("127.0.0.1").port(proxy.addr.port()));
    proxy.cut();

    let ext = external_id(PREFIX);
    let order_id = Uuid::new_v4();
    let submitted =
        probe_host_interface::HostOrder::new(&ext, "A", "B", "tote").with_order_id(order_id);
    Ledger::from_pool(pool.clone())
        .record_order(&submitted, "simulator", "order_simulator", None)
        .await
        .unwrap();

    let host = QueuedHost::new("order-sim", HostSystem::Simulator);
    let (mut port, mut outbox) = ledger_outbox::spawn(&Ledger::from_pool(proxied), host.clone());
    port.report_status(&OrderStatusReport::new(
        &ext,
        order_id,
        HostOrderState::Processing,
        1_234,
    ))
    .unwrap();
    // The tick ends.
    outbox.offer(Vec::new());

    tokio::time::sleep(Duration::from_millis(1_500)).await;
    assert!(
        host.status_of(&ext).is_none(),
        "an unwritten report must not reach the upstream"
    );
    assert_eq!(
        events_of(&pool, order_id).await.len(),
        1,
        "OrderReceived only"
    );

    proxy.restore();
    wait_until("the held report to be published", || {
        host.status_of(&ext).is_some()
    })
    .await;
    let events = events_of(&pool, order_id).await;
    assert_eq!(events.len(), 2);
    assert_eq!(events[1].0, "OrderStatus");
    let sim_time: Option<i64> = sqlx::query_scalar(
        "SELECT sim_time_ms FROM ledger.order_events WHERE order_id = $1 AND kind = 'OrderStatus'",
    )
    .bind(order_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(sim_time, Some(1_234));
    let marked = tokio::time::timeout(WAIT, async {
        while !events_of(&pool, order_id).await.iter().all(|e| e.2) {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    })
    .await;
    assert!(marked.is_ok(), "upstream_sent_at never set");
    assert_eq!(orders_for(&pool, &ext).await[0].1, "processing");
}

/// The active lease is one row: the tests that take it run one at a time.
static LEASE: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

const LEASE_TTL: Duration = Duration::from_secs(30);

/// Passes the lease to run `holder`, whoever has it.
async fn pass_lease(pool: &PgPool, holder: Uuid) {
    let ledger = Ledger::from_pool(pool.clone());
    let seen = ledger.lease_holder().await.unwrap().map(|h| h.renewals);
    let taken = tokio::time::timeout(
        Duration::from_secs(5),
        ledger.try_take_lease(holder, "host-t", LEASE_TTL, seen),
    )
    .await
    .expect("taking the lease does not wait for a run that lost it")
    .unwrap();
    assert!(taken.is_some(), "nobody else asks for it");
}

/// A pool of `connections` through a [`Proxy`] to the database at `url`.
async fn proxied(url: &str, connections: u32) -> (Proxy, PgPool) {
    let options = PgConnectOptions::from_str(url).unwrap();
    let proxy = Proxy::start((options.get_host().to_owned(), options.get_port())).await;
    let pool = PgPoolOptions::new()
        .max_connections(connections)
        .acquire_timeout(Duration::from_millis(500))
        .connect_lazy_with(options.host("127.0.0.1").port(proxy.addr.port()));
    (proxy, pool)
}

/// An order the ledger holds as received, under a fresh id.
async fn received(pool: &PgPool) -> (String, Uuid) {
    let ext = external_id(PREFIX);
    let order_id = Uuid::new_v4();
    let order =
        probe_host_interface::HostOrder::new(&ext, "A", "B", "tote").with_order_id(order_id);
    Ledger::from_pool(pool.clone())
        .record_order(&order, "simulator", "order_simulator", None)
        .await
        .unwrap();
    (ext, order_id)
}

fn processing(ext: &str, order_id: Uuid) -> OrderStatusReport {
    OrderStatusReport::new(ext, order_id, HostOrderState::Processing, 1_234)
}

/// What a run held back while it could not write is not written once its lease passed to
/// another: the new holder goes by the rows as it left them, the upstream hears nothing, no
/// robot command finds its order written, and the writer stops rather than try for ever.
#[tokio::test]
async fn a_run_whose_lease_passed_on_writes_nothing_it_held_back() {
    let _serial = LEASE.lock().await;
    let Some((url, pool)) = ledger().await else {
        return;
    };
    let (old, new) = (Uuid::new_v4(), Uuid::new_v4());
    pass_lease(&pool, old).await;
    let (ext, order_id) = received(&pool).await;
    let (proxy, proxied) = proxied(&url, 2).await;
    proxy.cut();

    let host = QueuedHost::new("order-sim", HostSystem::Simulator);
    let fenced = Ledger::from_pool(proxied).fenced_by(old);
    let (mut port, mut outbox) = ledger_outbox::spawn(&fenced, host.clone());
    port.report_status(&processing(&ext, order_id)).unwrap();
    let robot_id = Uuid::new_v4();
    let (done, confirmed) = tokio::sync::oneshot::channel();
    outbox.payload(ledger_outbox::PayloadRow {
        robot_id,
        aboard: true,
        slots: Vec::new(),
        order_id: Some(order_id),
        actor: None,
        of_slots: false,
        done: Some(done),
    });
    outbox.offer(Vec::new());
    wait_until("the writer to find the database gone", || {
        outbox.ledger_down()
    })
    .await;

    pass_lease(&pool, new).await;
    proxy.restore();
    let confirmed = tokio::time::timeout(WAIT, confirmed)
        .await
        .expect("the writer lets go of what it cannot write");
    assert!(confirmed.is_err(), "confirmed with the lease another's");
    assert!(host.status_of(&ext).is_none(), "the upstream heard of it");
    assert_eq!(orders_for(&pool, &ext).await[0].1, "received");
    assert_eq!(events_of(&pool, order_id).await.len(), 1);
    let payloads: i64 =
        sqlx::query_scalar("SELECT count(*) FROM ledger.robot_payload WHERE robot_id = $1")
            .bind(robot_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(payloads, 0, "a payload the new holder never heard of");
    assert!(!outbox.keeps_up(), "nothing says its ticks are written");
    // Taken for down, the fleet would send its robots' own moves without it.
    wait_until("the ledger to be taken as answering", || {
        !outbox.ledger_down()
    })
    .await;
    drop(port);
    tokio::time::timeout(WAIT, outbox.closed())
        .await
        .expect("the writer stopped");
}

/// An outage is not a lost lease: what was held back is written once the database answers.
#[tokio::test]
async fn a_run_that_kept_its_lease_writes_on_after_an_outage() {
    let _serial = LEASE.lock().await;
    let Some((url, pool)) = ledger().await else {
        return;
    };
    let holder = Uuid::new_v4();
    pass_lease(&pool, holder).await;
    let (ext, order_id) = received(&pool).await;
    let (proxy, proxied) = proxied(&url, 2).await;
    proxy.cut();

    let host = QueuedHost::new("order-sim", HostSystem::Simulator);
    let fenced = Ledger::from_pool(proxied).fenced_by(holder);
    let (mut port, mut outbox) = ledger_outbox::spawn(&fenced, host.clone());
    port.report_status(&processing(&ext, order_id)).unwrap();
    outbox.offer(Vec::new());
    wait_until("the writer to find the database gone", || {
        outbox.ledger_down()
    })
    .await;
    assert!(host.status_of(&ext).is_none());

    proxy.restore();
    wait_until("the held report to be published", || {
        host.status_of(&ext).is_some()
    })
    .await;
    wait_until("the tick to be marked", || outbox.keeps_up()).await;
    assert_eq!(orders_for(&pool, &ext).await[0].1, "processing");
    assert!(events_of(&pool, order_id).await[1].2, "marked delivered");
}

/// A long batch holds up neither the lease's renewal nor its passing on, and is not
/// committed when the lease passed on meanwhile.
#[tokio::test]
async fn a_batch_under_way_does_not_hold_the_lease_up() {
    let _serial = LEASE.lock().await;
    let Some((url, pool)) = ledger().await else {
        return;
    };
    let (old, new) = (Uuid::new_v4(), Uuid::new_v4());
    pass_lease(&pool, old).await;
    let (ext, order_id) = received(&pool).await;
    // The writer waits for this row in the middle of its batch.
    let mut busy = pool.begin().await.unwrap();
    sqlx::query("SELECT 1 FROM ledger.orders WHERE order_id = $1 FOR UPDATE")
        .bind(order_id)
        .execute(&mut *busy)
        .await
        .unwrap();
    let host = QueuedHost::new("order-sim", HostSystem::Simulator);
    let fenced = Ledger::connect(&url).await.unwrap().fenced_by(old);
    let (mut port, mut outbox) = ledger_outbox::spawn(&fenced, host.clone());
    port.report_status(&processing(&ext, order_id)).unwrap();
    outbox.offer(Vec::new());
    tokio::time::sleep(Duration::from_millis(500)).await;

    let ledger = Ledger::from_pool(pool.clone());
    let renewal = ledger.renew_lease(old, LEASE_TTL);
    let renewed = tokio::time::timeout(Duration::from_secs(5), renewal)
        .await
        .expect("a renewal does not wait for the batch");
    assert!(renewed.unwrap());
    pass_lease(&pool, new).await;

    busy.commit().await.unwrap();
    drop(port);
    tokio::time::timeout(WAIT, outbox.closed())
        .await
        .expect("the writer stopped");
    assert!(host.status_of(&ext).is_none(), "the upstream heard of it");
    assert_eq!(orders_for(&pool, &ext).await[0].1, "received");
}

/// A run that freezes while it takes an order in, the lease row held for it, keeps the new
/// holder from the lease for moments only: the database ends its transaction.
#[tokio::test]
async fn a_run_frozen_while_it_takes_an_order_in_does_not_keep_the_lease() {
    let _serial = LEASE.lock().await;
    let Some((url, pool)) = ledger().await else {
        return;
    };
    let (old, new) = (Uuid::new_v4(), Uuid::new_v4());
    pass_lease(&pool, old).await;
    let (proxy, frozen) = proxied(&url, 1).await;
    proxy.mute_one_after(b"INSERT INTO ledger.orders");
    let taking_in = tokio::spawn(async move {
        let order = probe_host_interface::HostOrder::new(external_id(PREFIX), "A", "B", "tote");
        Ledger::from_pool(frozen)
            .fenced_by(old)
            .record_order(&order, "simulator", "order_simulator", None)
            .await
    });
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert!(!taking_in.is_finished(), "it froze");
    pass_lease(&pool, new).await;
    assert!(taking_in.await.unwrap().is_err(), "never acknowledged");
}

/// A run that freezes in the middle of a batch keeps the orders it was writing from the new
/// holder for moments only.
#[tokio::test]
async fn a_run_frozen_in_the_middle_of_a_batch_does_not_keep_its_orders() {
    let _serial = LEASE.lock().await;
    let Some((url, pool)) = ledger().await else {
        return;
    };
    let (old, new) = (Uuid::new_v4(), Uuid::new_v4());
    pass_lease(&pool, old).await;
    let (ext, order_id) = received(&pool).await;
    let (proxy, frozen) = proxied(&url, 1).await;
    proxy.mute_one_after(b"INSERT INTO ledger.order_events");
    let host = QueuedHost::new("order-sim", HostSystem::Simulator);
    let fenced = Ledger::from_pool(frozen).fenced_by(old);
    let (mut port, mut outbox) = ledger_outbox::spawn(&fenced, host.clone());
    port.report_status(&processing(&ext, order_id)).unwrap();
    outbox.offer(Vec::new());
    tokio::time::sleep(Duration::from_millis(500)).await;

    pass_lease(&pool, new).await;
    let written = tokio::time::timeout(
        Duration::from_secs(5),
        sqlx::query("UPDATE ledger.orders SET updated_at = now() WHERE order_id = $1")
            .bind(order_id)
            .execute(&pool),
    )
    .await
    .expect("the new holder writes the order the frozen run was writing");
    assert_eq!(written.unwrap().rows_affected(), 1);
    drop(port);
    tokio::time::timeout(WAIT, outbox.closed())
        .await
        .expect("the writer stopped");
    assert!(host.status_of(&ext).is_none(), "the upstream heard of it");
    assert_eq!(orders_for(&pool, &ext).await[0].1, "received");
}

/// A person's act on a held order commits with the tick that carried it out,
/// and its author hears so only then: an act answered but never written would
/// be gone on a restart.
#[tokio::test]
async fn a_persons_act_is_confirmed_only_once_it_is_committed() {
    let Some((url, pool)) = ledger().await else {
        return;
    };
    let options = PgConnectOptions::from_str(&url).unwrap();
    let proxy = Proxy::start((options.get_host().to_owned(), options.get_port())).await;
    let proxied = PgPoolOptions::new()
        .max_connections(2)
        .acquire_timeout(Duration::from_millis(500))
        .connect_lazy_with(options.host("127.0.0.1").port(proxy.addr.port()));
    proxy.cut();

    let ext = external_id(PREFIX);
    let order_id = Uuid::new_v4();
    Ledger::from_pool(pool.clone())
        .record_order(
            &probe_host_interface::HostOrder::new(&ext, "A", "B", "tote").with_order_id(order_id),
            "simulator",
            "order_simulator",
            None,
        )
        .await
        .unwrap();
    let host = QueuedHost::new("order-sim", HostSystem::Simulator);
    let (_port, mut outbox) = ledger_outbox::spawn(&Ledger::from_pool(proxied), host);
    let (done, mut confirmed) = tokio::sync::oneshot::channel();
    outbox.act(ledger_outbox::Act {
        order_id,
        event: Some(ledger_outbox::ActEvent {
            kind: probe_fleet_server::ledger::EVENT_PAYLOAD_SETTLED,
            body: serde_json::json!({ "settlement": { "outcome": "unknown" } }),
            actor: Some(probe_fleet_server::ledger::Actor {
                sub: "u-7".to_owned(),
                role: "Operator".to_owned(),
            }),
        }),
        done: Some(done),
    });
    // The tick that carried it out ends.
    outbox.offer(Vec::new());

    tokio::time::sleep(Duration::from_millis(1_500)).await;
    assert!(
        confirmed.try_recv().is_err(),
        "confirmed while the ledger held nothing of it"
    );
    assert_eq!(
        events_of(&pool, order_id).await.len(),
        1,
        "OrderReceived only"
    );

    proxy.restore();
    tokio::time::timeout(WAIT, &mut confirmed)
        .await
        .expect("confirmed once written")
        .expect("the writer confirms");
    let (kind, sub, role, sent): (String, Option<String>, Option<String>, bool) = sqlx::query_as(
        "SELECT kind, actor_sub, actor_role, upstream_sent_at IS NOT NULL \
           FROM ledger.order_events WHERE order_id = $1 ORDER BY seq DESC LIMIT 1",
    )
    .bind(order_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(kind, "PayloadSettled");
    assert_eq!(sub.as_deref(), Some("u-7"));
    assert_eq!(role.as_deref(), Some("Operator"));
    assert!(sent, "not a status the upstream is owed");
}

/// A tick's reports and its row snapshots commit together: a report made
/// during a tick waits for the tick's end, so a `processing` row never holds
/// the submitted order where the fleet's record belongs.
#[tokio::test]
async fn a_report_waits_for_its_ticks_snapshot() {
    let Some((_, pool)) = ledger().await else {
        return;
    };
    let ext = external_id(PREFIX);
    let order_id = Uuid::new_v4();
    let ledger = Ledger::from_pool(pool.clone());
    ledger
        .record_order(
            &probe_host_interface::HostOrder::new(&ext, "A", "B", "tote").with_order_id(order_id),
            "simulator",
            "order_simulator",
            None,
        )
        .await
        .unwrap();
    let host = QueuedHost::new("order-sim", HostSystem::Simulator);
    let (mut port, mut outbox) = ledger_outbox::spawn(&ledger, host.clone());

    // Mid-tick: the report is made, the tick has not ended.
    port.report_status(&OrderStatusReport::new(
        &ext,
        order_id,
        HostOrderState::Processing,
        200,
    ))
    .unwrap();
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert_eq!(
        events_of(&pool, order_id).await.len(),
        1,
        "nothing of the tick is written before it ends"
    );
    assert!(host.status_of(&ext).is_none());

    // The tick ends with its snapshot of the order.
    outbox.offer(vec![probe_fleet_server::fleet_core::OrderLedgerRow {
        order_id,
        external_id: ext.clone(),
        source: probe_fleet_server::order::OrderSource::OrderSimulator,
        state: probe_fleet_server::order::OrderState::Processing,
        cancel_kind: None,
        record: serde_json::json!({"order": {"state": "Processing"}}),
        missions: serde_json::json!([]),
        bindings: serde_json::json!({}),
        moves: Vec::new(),
    }]);
    wait_until("the tick to be published", || {
        host.status_of(&ext).is_some()
    })
    .await;
    let (state, record_state): (String, Option<String>) = sqlx::query_as(
        "SELECT state, record->'order'->>'state' FROM ledger.orders WHERE order_id = $1",
    )
    .bind(order_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(
        (state.as_str(), record_state.as_deref()),
        ("processing", Some("Processing"))
    );
    assert_eq!(events_of(&pool, order_id).await.len(), 2);
}

// ───────────────────────── console ─────────────────────────

async fn post_order(port: u16, json: &str, bearer: &str) -> (u16, String) {
    let mut socket = tokio::net::TcpStream::connect(("127.0.0.1", port))
        .await
        .unwrap();
    let request = format!(
        "POST /orders HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\
         Content-Type: application/json\r\nContent-Length: {}\r\n\
         Authorization: Bearer {bearer}\r\n\r\n{json}",
        json.len(),
    );
    socket.write_all(request.as_bytes()).await.unwrap();
    let mut raw = Vec::new();
    socket.read_to_end(&mut raw).await.unwrap();
    let text = String::from_utf8_lossy(&raw).into_owned();
    let status = text
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap();
    let body = text
        .split_once("\r\n\r\n")
        .map(|(_, b)| b.to_owned())
        .unwrap_or_default();
    (status, body)
}

#[tokio::test]
async fn a_console_order_is_written_with_who_placed_it() {
    let Some((_, pool)) = ledger().await else {
        return;
    };
    let fleet = fleet(&pool, true).await;
    let app = ws_router(
        fleet.handle.frames.clone(),
        Arc::new(WsAuth::from_secret(SECRET)),
        ReplaySources::default(),
        fleet.handle.commands.clone(),
        fleet.intake.clone(),
        probe_fleet_server::serve::RunInfo::default(),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });

    let sub = Uuid::new_v4();
    let (status, body) = post_order(
        port,
        r#"{"kind":"transport","origin":"A","destination":"B","payload_type":"box"}"#,
        &token(sub, "Operator"),
    )
    .await;
    assert_eq!(status, 200, "{body}");
    let receipt: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(receipt["accepted"], true, "{body}");
    let order_id = Uuid::parse_str(receipt["order_id"].as_str().unwrap()).unwrap();

    let (host_system, source): (String, String) =
        sqlx::query_as("SELECT host_system, source FROM ledger.orders WHERE order_id = $1")
            .bind(order_id)
            .fetch_one(&pool)
            .await
            .expect("the receipt's id is the ledger's");
    assert_eq!(
        (host_system.as_str(), source.as_str()),
        ("console", "console")
    );
    let (actor_sub, actor_role): (Option<String>, Option<String>) = sqlx::query_as(
        "SELECT actor_sub, actor_role FROM ledger.order_events \
         WHERE order_id = $1 AND kind = 'OrderReceived'",
    )
    .bind(order_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(actor_sub, Some(sub.to_string()));
    assert_eq!(actor_role.as_deref(), Some("Operator"));

    // A console order has no upstream report; its state follows the snapshots.
    let followed = tokio::time::timeout(WAIT, async {
        loop {
            let state: String =
                sqlx::query_scalar("SELECT state FROM ledger.orders WHERE order_id = $1")
                    .bind(order_id)
                    .fetch_one(&pool)
                    .await
                    .unwrap();
            if state == "completed" {
                return;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    })
    .await;
    assert!(
        followed.is_ok(),
        "the console order's row never reached completed"
    );
    drop(fleet.handle);
}

/// An order the ledger accepted but the tick could not stand up ends as a
/// committed, reported failure, not a `received` row the upstream never hears
/// about. A template with no steps stands in for such a fault: the wire no
/// longer installs one, so the registry is built directly.
#[tokio::test]
async fn an_order_the_tick_cannot_stand_up_is_closed_and_reported() {
    let Some((_, pool)) = ledger().await else {
        return;
    };
    let rt =
        runtime(true).with_templates(probe_fleet_server::TemplateRegistry::from_templates([(
            "JT-EMPTY".to_owned(),
            probe_fleet_server::JobTemplate::new(Vec::new()),
        )]));
    let fleet = fleet_with(&pool, rt).await;
    let ext = external_id(PREFIX);
    let request = SubmitOrderRequest {
        envelope: Some(MessageEnvelope {
            correlation_id: ext.clone(),
            ..Default::default()
        }),
        kind: OrderKind::JobTemplate as i32,
        template_id: "JT-EMPTY".to_owned(),
        ..Default::default()
    };
    assert!(submit(&fleet.grpc, request).await.success);

    wait_until("a verdict", || fleet.host.status_of(&ext).is_some()).await;
    let report = fleet.host.status_of(&ext).unwrap();
    assert_eq!(report.state, HostOrderState::Failed);

    let (state, finished): (String, bool) = sqlx::query_as(
        "SELECT state, finished_at IS NOT NULL FROM ledger.orders WHERE external_id = $1",
    )
    .bind(&ext)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!((state.as_str(), finished), ("failed", true));
    let events = events_of(&pool, report.order_id).await;
    let kinds: Vec<&str> = events.iter().map(|e| e.0.as_str()).collect();
    assert_eq!(kinds, ["OrderReceived", "OrderStatus"]);
    assert_eq!(events[1].1["state"], "Failed");
    drop(fleet.handle);
}

/// A ledger unreachable at boot is retried: intake refuses while it is away
/// and opens without a restart once it answers (ADR-077 ⑦); the writer starts
/// with it.
#[tokio::test]
async fn intake_opens_once_a_ledger_unreachable_at_boot_answers() {
    let Some((url, _pool)) = ledger().await else {
        return;
    };
    let options = PgConnectOptions::from_str(&url).unwrap();
    let proxy = Proxy::start((options.get_host().to_owned(), options.get_port())).await;
    proxy.cut();
    let authority = format!("{}:{}", options.get_host(), options.get_port());
    let proxied_url = url.replacen(&authority, &format!("127.0.0.1:{}", proxy.addr.port()), 1);
    assert_ne!(proxied_url, url, "the test URL names its host as host:port");

    let connecting = probe_fleet_server::ledger::connect_in_background(proxied_url);
    let host = QueuedHost::new("order-sim", HostSystem::Simulator);
    let (mut port, mut outbox) =
        ledger_outbox::spawn_when_connected(connecting.clone(), host.clone());
    let grpc = OrderGrpc::new(host.clone(), Intake::Connecting(connecting));

    let ext = external_id(PREFIX);
    let refused = submit(&grpc, transport(&ext, "B")).await;
    assert_not_ready(&refused);
    assert_eq!(host.counts(), (0, 0));

    // Past the first background attempt (at 1 s), so a retry has failed.
    tokio::time::sleep(Duration::from_millis(1_500)).await;
    assert_not_ready(&submit(&grpc, transport(&ext, "B")).await);
    proxy.restore();
    let accepted = tokio::time::timeout(WAIT, async {
        loop {
            let receipt = submit(&grpc, transport(&ext, "B")).await;
            if receipt.success {
                return receipt;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    })
    .await
    .expect("intake opens once the ledger answers");
    assert!(accepted.success, "{}", accepted.error_message);
    let order_id = host.clone().poll_orders().unwrap()[0].order_id.unwrap();

    // The writer came up with the ledger: a report is committed, then published.
    port.report_status(&OrderStatusReport::new(
        &ext,
        order_id,
        HostOrderState::Processing,
        1,
    ))
    .unwrap();
    outbox.offer(Vec::new());
    wait_until("the report to be published", || {
        host.status_of(&ext).is_some()
    })
    .await;
}

/// A robot is sent a task of an order only once the ledger holds it: a fleet that
/// died right after sending would otherwise leave the robot on work its successor
/// never hears of (ADR-077 Amendment 2). While the ledger is away nothing is sent;
/// once it answers the task goes out, and the ledger has it.
#[tokio::test]
async fn a_task_reaches_a_robot_only_once_the_ledger_holds_it() {
    let Some((url, pool)) = ledger().await else {
        return;
    };
    let options = PgConnectOptions::from_str(&url).unwrap();
    let proxy = Proxy::start((options.get_host().to_owned(), options.get_port())).await;
    let proxied = PgPoolOptions::new()
        .max_connections(2)
        .acquire_timeout(Duration::from_millis(500))
        .connect_lazy_with(options.host("127.0.0.1").port(proxy.addr.port()));
    proxy.cut();

    let host = QueuedHost::new("order-sim", HostSystem::Simulator);
    let (port, mut outbox) = ledger_outbox::spawn(&Ledger::from_pool(proxied), host.clone());
    let mut rt = runtime(true);
    rt.set_host(Box::new(port));
    first_reports(&rt).await;
    for _ in 0..5 {
        rt.tick_gated(Some(&mut outbox)).await;
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let ext = external_id(PREFIX);
    host.submit(probe_host_interface::HostOrder::new(&ext, "A", "B", "tote"));

    for _ in 0..10 {
        let report = rt.tick_gated(Some(&mut outbox)).await;
        assert_eq!(
            report.dispatched, 0,
            "nothing reaches a robot while the ledger is away"
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }

    proxy.restore();
    let mut sent = 0;
    for _ in 0..100 {
        sent += rt.tick_gated(Some(&mut outbox)).await.dispatched;
        if sent > 0 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(sent > 0, "the task goes out once the ledger answers");
    let missions: serde_json::Value =
        sqlx::query_scalar("SELECT missions FROM ledger.orders WHERE external_id = $1")
            .bind(&ext)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert!(
        missions.as_array().is_some_and(|m| !m.is_empty()),
        "the ledger holds the mission the robot was sent: {missions}"
    );
    rt.shutdown().await;
}

/// A tick as the server's loop does one: what it ends with goes to the ledger
/// after it. Returns how many dispatches robots took.
async fn whole_tick(rt: &mut FleetRuntime, outbox: &mut ledger_outbox::OutboxHandle) -> usize {
    let sent = rt.tick_gated(Some(outbox)).await.dispatched;
    let offer = rt.ledger_offer(|stamps| outbox.wants(stamps));
    outbox.offer_stamped(offer);
    tokio::time::sleep(Duration::from_millis(50)).await;
    sent
}

/// A payload the fleet puts away by the site's word is on record on its order, with where it
/// goes and no person.
#[tokio::test]
async fn a_payload_put_away_is_on_record_with_nobody_named() {
    use probe_fleet_server::fleet_core::{LedgerOffer, SentToPutAway};
    use probe_fleet_server::payload_hold::EndReason;

    let Some((_, pool)) = ledger().await else {
        return;
    };
    let host = QueuedHost::new("order-sim", HostSystem::Simulator);
    let (port, mut outbox) = ledger_outbox::spawn(&Ledger::from_pool(pool.clone()), host.clone());
    let mut rt = runtime(true);
    rt.set_host(Box::new(port));
    first_reports(&rt).await;
    let ext = external_id(PREFIX);
    host.submit(probe_host_interface::HostOrder::new(&ext, "A", "B", "tote"));
    whole_tick(&mut rt, &mut outbox).await;
    let order = rt.orders()[0].order().id().as_uuid();
    let (mission, robot) = (Uuid::new_v4(), Uuid::new_v4());
    let sent = SentToPutAway {
        order,
        mission,
        robot,
        place: "P-9".to_owned(),
        cause: EndReason::PayloadMismatch,
    };
    outbox.offer_stamped(LedgerOffer {
        put_aways: vec![sent],
        ..rt.ledger_offer(|stamps| outbox.wants(stamps))
    });
    let mut told: Vec<(serde_json::Value, Option<String>)> = Vec::new();
    for _ in 0..100 {
        told = sqlx::query_as(
            "SELECT body, actor_sub FROM ledger.order_events \
              WHERE order_id = $1 AND kind = 'PayloadPutAway'",
        )
        .bind(order)
        .fetch_all(&pool)
        .await
        .unwrap();
        if !told.is_empty() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let body = serde_json::json!({
        "mission_id": mission, "robot_id": robot, "place": "P-9", "cause": "payload_mismatch"
    });
    assert_eq!(told, [(body, None)]);
    rt.shutdown().await;
}

/// An order the ledger has held since before it went away says nothing of the
/// robot that takes it later: its work waits all the same, one tick waiting for
/// the ledger and no more. Once the ledger answers the work goes out, and the
/// ledger has which robot may have it by then (ADR-077).
#[tokio::test]
async fn work_of_an_order_held_long_before_waits_for_a_ledger_that_is_away() {
    use probe_fleet_server::runtime::DISPATCH_COMMIT_WAIT;
    use probe_host_interface::HostOrder;

    let Some((url, pool)) = ledger().await else {
        return;
    };
    let options = PgConnectOptions::from_str(&url).unwrap();
    let proxy = Proxy::start((options.get_host().to_owned(), options.get_port())).await;
    let proxied = PgPoolOptions::new()
        .max_connections(2)
        .acquire_timeout(Duration::from_millis(500))
        .connect_lazy_with(options.host("127.0.0.1").port(proxy.addr.port()));

    let host = QueuedHost::new("order-sim", HostSystem::Simulator);
    let (port, mut outbox) = ledger_outbox::spawn(&Ledger::from_pool(proxied), host.clone());
    let mut rt = runtime(true);
    rt.set_host(Box::new(port));
    first_reports(&rt).await;
    for _ in 0..5 {
        whole_tick(&mut rt, &mut outbox).await;
    }
    // The one robot is on the first while the second waits.
    let (first, second) = (external_id(PREFIX), external_id(PREFIX));
    host.submit(HostOrder::moving(&first, "B"));
    host.submit(HostOrder::moving(&second, "A"));
    let mut sent = 0;
    while sent == 0 || !outbox.keeps_up() {
        sent += whole_tick(&mut rt, &mut outbox).await;
    }
    assert_eq!(sent, 1);
    proxy.cut();
    drop(rt.take_events());

    let done = |rt: &mut FleetRuntime| {
        let events = rt.take_events();
        let mut kinds = events.iter().map(|e| serde_json::to_value(e).unwrap());
        kinds.any(|e| e["type"] == "MissionCompleted")
    };
    let mut took = Vec::new();
    let mut after = 0;
    while after < 10 {
        let began = std::time::Instant::now();
        let sent = whole_tick(&mut rt, &mut outbox).await;
        took.push(began.elapsed());
        assert_eq!(sent, 0, "nothing says which robot has the second");
        after += usize::from(after > 0 || done(&mut rt));
        assert!(took.len() < 200, "the first is never done");
    }
    let waited = took.iter().filter(|t| **t >= DISPATCH_COMMIT_WAIT).count();
    assert_eq!(waited, 1, "one tick waits for the ledger: {took:?}");

    proxy.restore();
    let mut sent = 0;
    for _ in 0..200 {
        // What the tick ends with would say the robot answered: the ledger is read before.
        sent = rt.tick_gated(Some(&mut outbox)).await.dispatched;
        if sent > 0 {
            break;
        }
        let offer = rt.ledger_offer(|stamps| outbox.wants(stamps));
        outbox.offer_stamped(offer);
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert_eq!(sent, 1, "the second goes out once the ledger answers");
    let recorded: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM ledger.orders o \
             JOIN ledger.fleet_state s ON s.kind = 'unanswered' \
             WHERE o.external_id = $1 \
               AND o.missions::text LIKE '%' || (s.body->'tasks'->>0) || '%')",
    )
    .bind(&second)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(recorded, "the ledger says a robot may have it");
    rt.shutdown().await;
}

/// A ledger that has fallen behind is waited on once, not on every tick: the
/// task stays held back while the ticks after keep their period (ADR-077
/// Amendment 2).
#[tokio::test]
async fn a_ledger_that_is_away_costs_the_tick_one_wait() {
    use probe_fleet_server::runtime::DISPATCH_COMMIT_WAIT;

    let Some((url, _)) = ledger().await else {
        return;
    };
    let options = PgConnectOptions::from_str(&url).unwrap();
    let proxy = Proxy::start((options.get_host().to_owned(), options.get_port())).await;
    let proxied = PgPoolOptions::new()
        .max_connections(2)
        .acquire_timeout(Duration::from_millis(500))
        .connect_lazy_with(options.host("127.0.0.1").port(proxy.addr.port()));
    proxy.cut();

    let host = QueuedHost::new("order-sim", HostSystem::Simulator);
    let (port, mut outbox) = ledger_outbox::spawn(&Ledger::from_pool(proxied), host.clone());
    let mut rt = runtime(true);
    rt.set_host(Box::new(port));
    first_reports(&rt).await;
    for _ in 0..5 {
        rt.tick_gated(Some(&mut outbox)).await;
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    host.submit(probe_host_interface::HostOrder::new(
        external_id(PREFIX),
        "A",
        "B",
        "tote",
    ));

    let mut took = Vec::new();
    for _ in 0..8 {
        let began = std::time::Instant::now();
        let report = rt.tick_gated(Some(&mut outbox)).await;
        took.push(began.elapsed());
        assert_eq!(report.dispatched, 0, "the ledger is away");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let waited = took.iter().filter(|t| **t >= DISPATCH_COMMIT_WAIT).count();
    assert_eq!(waited, 1, "one tick waits for the ledger: {took:?}");
    rt.shutdown().await;
}

/// A fleet with nothing to write still learns its database is gone: the check
/// raises the stalled alarm, the run state says so, and intake refuses at once;
/// all of it clears once the database answers again.
/// A database that keeps its connections open but stops answering is noticed as
/// promptly as one that went away: the health check has a deadline of its own,
/// beyond the one on borrowing a connection.
#[tokio::test]
async fn a_connected_database_that_stops_answering_stands_as_an_alarm() {
    let Some((url, _)) = ledger().await else {
        return;
    };
    let options = PgConnectOptions::from_str(&url).unwrap();
    let proxy = Proxy::start((options.get_host().to_owned(), options.get_port())).await;
    let proxied = PgPoolOptions::new()
        .max_connections(2)
        .acquire_timeout(Duration::from_millis(500))
        .connect_lazy_with(options.host("127.0.0.1").port(proxy.addr.port()));
    let ledger = Ledger::from_pool(proxied);
    let host = QueuedHost::new("order-sim", HostSystem::Simulator);
    let (port, mut outbox) = ledger_outbox::spawn(&ledger, host.clone());
    let mut rt = runtime(true);
    rt.set_host(Box::new(port));
    rt.tick_gated(Some(&mut outbox)).await;
    assert!(!rt.run_state().ledger_stalled);

    proxy.mute_after(b"SELECT 1");
    let deadline = probe_fleet_server::ledger::HEALTH_CHECK * 3;
    let began = std::time::Instant::now();
    while !rt.run_state().ledger_stalled {
        assert!(
            began.elapsed() < deadline,
            "a connected but mute database was never noticed"
        );
        rt.tick_gated(Some(&mut outbox)).await;
        tokio::time::sleep(Duration::from_millis(100)).await;
    }

    // The muted connections are dropped and new ones answer.
    proxy.cut();
    proxy.restore();
    let began = std::time::Instant::now();
    while rt.run_state().ledger_stalled {
        assert!(
            began.elapsed() < deadline,
            "the database answered but the alarm stayed"
        );
        rt.tick_gated(Some(&mut outbox)).await;
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    rt.shutdown().await;
}

/// A check cut off by its deadline leaves its connection waiting on a database
/// that never answers it; that connection is closed rather than kept, so its
/// place in the pool is free again for connections that do get answers.
#[tokio::test]
async fn a_check_cut_off_by_its_deadline_gives_its_place_in_the_pool_back() {
    let Some((url, _)) = ledger().await else {
        return;
    };
    let options = PgConnectOptions::from_str(&url).unwrap();
    let proxy = Proxy::start((options.get_host().to_owned(), options.get_port())).await;
    let proxied = probe_fleet_server::ledger::pool_options()
        .max_connections(1)
        .acquire_timeout(Duration::from_millis(500))
        .connect_lazy_with(options.host("127.0.0.1").port(proxy.addr.port()));
    let ledger = Ledger::from_pool(proxied.clone());
    sqlx::query("SELECT 2").execute(&proxied).await.unwrap();

    proxy.mute_one_after(b"SELECT 1");
    ledger.spawn_check();
    let deadline = probe_fleet_server::ledger::HEALTH_CHECK * 3;
    let began = std::time::Instant::now();
    while !ledger.health().is_down() {
        assert!(began.elapsed() < deadline, "the mute check never failed");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }

    // The muted connection is left open: only giving it up frees the place.
    let recovered = tokio::time::timeout(deadline, async {
        while sqlx::query("SELECT 2").execute(&proxied).await.is_err() {
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    })
    .await;
    assert!(
        recovered.is_ok(),
        "the connection the check gave up on still holds the pool's one place"
    );
}

#[tokio::test]
async fn a_database_lost_while_idle_stands_as_an_alarm_until_it_answers() {
    let Some((url, _)) = ledger().await else {
        return;
    };
    let options = PgConnectOptions::from_str(&url).unwrap();
    let proxy = Proxy::start((options.get_host().to_owned(), options.get_port())).await;
    let proxied = PgPoolOptions::new()
        .max_connections(2)
        .acquire_timeout(Duration::from_millis(500))
        .connect_lazy_with(options.host("127.0.0.1").port(proxy.addr.port()));
    let ledger = Ledger::from_pool(proxied);
    let host = QueuedHost::new("order-sim", HostSystem::Simulator);
    let (port, mut outbox) = ledger_outbox::spawn(&ledger, host.clone());
    let grpc = OrderGrpc::new(host.clone(), Intake::Ledger(ledger));
    let mut rt = runtime(true);
    rt.set_host(Box::new(port));
    let stalled = |rt: &FleetRuntime| {
        rt.active_alarms()
            .any(|a| a.code.as_str() == probe_fleet_server::fleet_core::LEDGER_STALLED_CODE)
    };
    rt.tick_gated(Some(&mut outbox)).await;
    assert!(!stalled(&rt) && !rt.run_state().ledger_stalled);

    proxy.cut();
    let deadline = probe_fleet_server::ledger::HEALTH_CHECK * 3;
    let began = std::time::Instant::now();
    while !rt.run_state().ledger_stalled {
        assert!(
            began.elapsed() < deadline,
            "the lost database was never noticed"
        );
        rt.tick_gated(Some(&mut outbox)).await;
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert!(stalled(&rt));
    let asked = std::time::Instant::now();
    let refused = submit(&grpc, transport(&external_id(PREFIX), "B")).await;
    assert_not_ready(&refused);
    assert!(
        asked.elapsed() < Duration::from_millis(400),
        "{:?}",
        asked.elapsed()
    );

    proxy.restore();
    let began = std::time::Instant::now();
    while rt.run_state().ledger_stalled {
        assert!(
            began.elapsed() < deadline,
            "the database answered but the alarm stayed"
        );
        rt.tick_gated(Some(&mut outbox)).await;
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert!(!stalled(&rt));
    rt.shutdown().await;
}

async fn ask_priority(
    grpc: &OrderGrpc,
    external_id: &str,
    to: Option<probe_proto::order::OrderPriority>,
) -> Result<probe_proto::order::ChangeOrderPriorityResponse, tonic::Status> {
    grpc.change_order_priority(Request::new(
        probe_proto::order::ChangeOrderPriorityRequest {
            envelope: None,
            external_id: external_id.to_owned(),
            priority: to.map(i32::from),
        },
    ))
    .await
    .map(tonic::Response::into_inner)
}

/// A waiting order's priority changed by the upstream and then by a person is
/// in the ledger by the time each is answered: the order's row has the level,
/// and an event says from what to what and who.
#[tokio::test]
async fn a_changed_priority_is_written_with_who_before_it_is_answered() {
    use probe_fleet_server::fleet_core::OrderKey;
    use probe_fleet_server::order::{OrderPriority, PrioritySetBy};
    use probe_fleet_server::serve::{ActRecord, ServerCommand};
    use probe_proto::order::OrderPriority as Wire;

    let Some((_, pool)) = ledger().await else {
        return;
    };
    let fleet = fleet_with(&pool, runtime_with_its_robot_stopped().await).await;
    let grpc = fleet.grpc.with_commands(fleet.handle.commands.clone());
    let waiting = external_id(PREFIX);
    assert!(submit(&grpc, transport(&waiting, "B")).await.success);
    wait_until("the order to be taken in", || {
        fleet.host.status_of(&waiting).is_some()
    })
    .await;
    let order_id = fleet.host.status_of(&waiting).unwrap().order_id;

    assert_eq!(
        ask_priority(&grpc, &waiting, None)
            .await
            .unwrap_err()
            .code(),
        tonic::Code::InvalidArgument
    );
    // Twice: the second is the first sent again.
    for _ in 0..2 {
        let answer = ask_priority(&grpc, &waiting, Some(Wire::High))
            .await
            .unwrap();
        assert!(answer.accepted);
    }
    let stored = async || -> i64 {
        sqlx::query_scalar(
            "SELECT (record #>> '{order,spec,priority}')::bigint FROM ledger.orders \
              WHERE order_id = $1",
        )
        .bind(order_id)
        .fetch_one(&pool)
        .await
        .unwrap()
    };
    assert_eq!(stored().await, 2);

    let (done, recorded) = tokio::sync::oneshot::channel();
    let (reply, verdict) = tokio::sync::oneshot::channel();
    fleet
        .handle
        .commands
        .send(ServerCommand::ChangePriority {
            order: OrderKey::Id(order_id),
            to: OrderPriority::Urgent,
            by: PrioritySetBy::Person,
            request: None,
            record: Some(ActRecord {
                actor: Some(probe_fleet_server::ledger::Actor {
                    sub: "u-9".to_owned(),
                    role: "Manager".to_owned(),
                }),
                done,
            }),
            reply,
        })
        .await
        .unwrap();
    assert!(verdict.await.unwrap().unwrap().changed);
    recorded.await.unwrap();
    assert_eq!(stored().await, 3);

    let changes: Vec<(serde_json::Value, Option<String>, bool)> = sqlx::query_as(
        "SELECT body, actor_sub, upstream_sent_at IS NOT NULL FROM ledger.order_events \
          WHERE order_id = $1 AND kind = 'PriorityChanged' ORDER BY seq",
    )
    .bind(order_id)
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(
        changes,
        [
            (
                serde_json::json!({"from": 1, "to": 2, "by": "upstream"}),
                None,
                true
            ),
            (
                serde_json::json!({"from": 2, "to": 3, "by": "person"}),
                Some("u-9".to_owned()),
                true
            ),
        ]
    );
}

/// An order the tick has not taken in is told apart from one the fleet never
/// had: the upstream sends the change again for the first alone. One that ended
/// before the fleet came up is told as ended.
#[tokio::test]
async fn a_priority_change_tells_an_order_on_its_way_in_from_an_unknown_one() {
    use probe_proto::order::{OrderPriority as Wire, PriorityRefusal};

    let Some((_, pool)) = ledger().await else {
        return;
    };
    let fleet = fleet(&pool, true).await;
    // Its orders are written to the ledger and queued where no tick drains them.
    let grpc = OrderGrpc::new(
        QueuedHost::new("order-sim", HostSystem::Simulator),
        fleet.intake.clone(),
    )
    .with_commands(fleet.handle.commands.clone());
    let early = external_id(PREFIX);
    assert!(submit(&grpc, transport(&early, "B")).await.success);
    for (ext, why) in [
        (external_id(PREFIX), PriorityRefusal::UnknownOrder),
        (early.clone(), PriorityRefusal::NotTakenIn),
    ] {
        let answer = ask_priority(&grpc, &ext, Some(Wire::Low)).await.unwrap();
        assert!(!answer.accepted);
        assert_eq!(answer.refusal(), why);
    }
    sqlx::query("UPDATE ledger.orders SET finished_at = now() WHERE external_id = $1")
        .bind(&early)
        .execute(&pool)
        .await
        .unwrap();
    let answer = ask_priority(&grpc, &early, Some(Wire::Low)).await.unwrap();
    assert_eq!(answer.refusal(), PriorityRefusal::Ended);
    sqlx::query("DELETE FROM ledger.orders WHERE external_id = $1")
        .bind(&early)
        .execute(&pool)
        .await
        .unwrap();
}

/// A refused order's id may name a newer order still on its way in: the answer
/// is about the newer one.
#[tokio::test]
async fn a_refused_orders_id_taken_again_is_not_told_as_ended() {
    use probe_proto::order::{OrderPriority as Wire, PriorityRefusal};

    let Some((_, pool)) = ledger().await else {
        return;
    };
    // No robots: the first order is refused `FleetNotReady`.
    let fleet = fleet(&pool, false).await;
    let ext = external_id(PREFIX);
    assert!(submit(&fleet.grpc, transport(&ext, "B")).await.success);
    wait_until("the refusal", || fleet.host.status_of(&ext).is_some()).await;
    let grpc = OrderGrpc::new(
        QueuedHost::new("order-sim", HostSystem::Simulator),
        fleet.intake.clone(),
    )
    .with_commands(fleet.handle.commands.clone());
    let refusal = async || {
        ask_priority(&grpc, &ext, Some(Wire::High))
            .await
            .unwrap()
            .refusal()
    };
    assert_eq!(refusal().await, PriorityRefusal::Ended);
    assert!(submit(&grpc, transport(&ext, "B")).await.success);
    assert_eq!(refusal().await, PriorityRefusal::NotTakenIn);
    sqlx::query("DELETE FROM ledger.orders WHERE external_id = $1")
        .bind(&ext)
        .execute(&pool)
        .await
        .unwrap();
}

/// A change of an order is refused at once while the ledger takes no writes: nothing of it
/// reaches the fleet, which could not keep it. So is a request named by more than the ledger
/// keeps of a name, a withdrawal's as well.
#[tokio::test]
async fn a_change_the_ledger_could_not_keep_never_reaches_the_fleet() {
    use probe_proto::order::{
        CancelOrderRequest, ChangeOrderDestinationRequest, ChangeOrderPriorityRequest,
        OrderPriority,
    };

    let pool = PgPoolOptions::new()
        .acquire_timeout(Duration::from_millis(200))
        .connect_lazy("postgresql://probe:probe@127.0.0.1:1/probe_fleet_test")
        .unwrap();
    let ledger = Ledger::from_pool(pool);
    let host = QueuedHost::new("order-sim", HostSystem::Simulator);
    let (commands, mut heard) = tokio::sync::mpsc::channel(4);
    let grpc = OrderGrpc::new(host.clone(), Intake::Ledger(ledger.clone())).with_commands(commands);
    let envelope = |message_id: &str| {
        let message_id = message_id.to_owned();
        Some(MessageEnvelope {
            message_id,
            ..MessageEnvelope::default()
        })
    };
    let destination = |message_id: &str| {
        Request::new(ChangeOrderDestinationRequest {
            envelope: envelope(message_id),
            external_id: "O-1".to_owned(),
            destination: "M".to_owned(),
        })
    };
    let priority = |message_id: &str| {
        Request::new(ChangeOrderPriorityRequest {
            envelope: envelope(message_id),
            external_id: "O-1".to_owned(),
            priority: Some(OrderPriority::Urgent.into()),
        })
    };
    let cancel = |message_id: &str| {
        Request::new(CancelOrderRequest {
            envelope: envelope(message_id),
            external_id: "O-1".to_owned(),
        })
    };
    let at_once = Duration::from_secs(1);
    let long = "m".repeat(65);
    for (message, down, code) in [
        ("m-1", true, tonic::Code::Unavailable),
        (&*long, false, tonic::Code::InvalidArgument),
    ] {
        ledger.health().writer_failing(down);
        let answer = tokio::time::timeout(at_once, async {
            [
                grpc.change_order_destination(destination(message))
                    .await
                    .map(drop),
                grpc.change_order_priority(priority(message))
                    .await
                    .map(drop),
                grpc.cancel_order(cancel(message)).await.map(drop),
            ]
        });
        for answer in answer.await.expect("answered at once") {
            assert_eq!(answer.expect_err("refused").code(), code);
        }
        assert!(heard.try_recv().is_err(), "nothing went to the fleet");
    }
}
