//! A fleet restart against a real ledger (ADR-077 ⑧): every unfinished order
//! comes back, the upstream hears where each stands, and a finished order still
//! answers `GetOrderStatus`.
//!
//! Gated like `ledger_schema.rs`: `TEST_FLEET_DATABASE_URL` (a `_test`
//! database) or skip, and `PROBE_REQUIRE_DB` turns a skip into a failure. A
//! restart reads every unfinished row, so the tests here run one at a time and
//! each closes out the unfinished rows it finds first.

#![allow(clippy::expect_used, clippy::unwrap_used)]
#![cfg(feature = "serve")]

mod common;

use std::net::SocketAddr;
use std::str::FromStr as _;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use probe_fleet_interface::{Capabilities, capability};
use probe_fleet_interface_stub::{StubAdapter, StubAdapterConfig};
use probe_fleet_server::host_queue::QueuedHost;
use probe_fleet_server::ledger::{Intake, Ledger};
use probe_fleet_server::serve::{OrderGrpc, spawn_fleet_loop};
use probe_fleet_server::{FleetRuntime, RobotSession, ledger_outbox, ledger_restore};
use probe_host_interface::{
    HostCancelKind, HostIdentityState, HostOrder, HostOrderState, HostSystem, HostWithdrawal,
    OrderStatusReport,
};
use probe_proto::order::order_service_server::OrderService;
use probe_proto::order::{GetOrderStatusRequest, OrderState};
use probe_router_astar::AstarRouter;
use probe_scheduler_greedy::GreedyScheduler;
use probe_traffic_basic::BasicTrafficManager;
use probe_world::RouteGraph;
use sqlx::PgPool;
use sqlx::postgres::PgConnectOptions;
use tokio::sync::watch;
use tonic::Request;
use uuid::Uuid;

use common::db::clean_ledger as clean_ledger_of;
use common::ledger::{WAIT, external_id, transport, wait_until};
use common::reports::first_reports;
use common::world::{link, node, zone};

const PREFIX: &str = "t-restart-";
/// A restart reads every unfinished row: one test at a time.
static SERIAL: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// The test database with no unfinished order left from anything before.
async fn clean_ledger() -> Option<(String, PgPool)> {
    let (url, ledger) = clean_ledger_of(PREFIX).await?;
    let pool = ledger.pool().clone();
    // Runs dated ahead are a crash-loop fixture a failed test left behind; left in place they
    // would read as the run before every boot.
    sqlx::query("DELETE FROM ledger.fleet_runs WHERE started_at > now()")
        .execute(&pool)
        .await
        .expect("drop runs dated ahead");
    // Saved settings would replace the ones a test's fleet is given.
    sqlx::query("DELETE FROM ledger.fleet_settings")
        .execute(&pool)
        .await
        .expect("drop the saved settings");
    // Robots of the tests before, which no fleet hears again, are kept for good: each boot
    // brings all of them back, and is slower for every run on this database.
    sqlx::query("DELETE FROM ledger.fleet_state")
        .execute(&pool)
        .await
        .expect("drop what is kept of robots");
    Some((url, pool))
}

// ───────────────────────── world and fleet ─────────────────────────

/// `A(0) — M(10) — B(20)` with one nav-only stub robot at `A` moving at
/// `speed` m/s. Nav-only: its binding is one the ledger keeps (ADR-052).
fn runtime(speed: f64) -> FleetRuntime {
    let mut caps = Capabilities::new();
    caps.add(capability::NAVIGATION);
    runtime_with(speed, caps, 0.0)
}

/// The three-node line with one stub robot of `caps` at `x`.
fn runtime_with(speed: f64, caps: Capabilities, x: f64) -> FleetRuntime {
    runtime_of(Uuid::new_v4(), speed, caps, x)
}

/// The three-node line with the stub robot `robot` of `caps` at `x`.
fn runtime_of(robot: Uuid, speed: f64, caps: Capabilities, x: f64) -> FleetRuntime {
    runtime_for(
        StubAdapterConfig::new(robot, caps, 7)
            .with_position(x, 0.0, 0.0)
            .with_max_velocity(speed),
    )
}

/// The three-node line with one stub robot made from `cfg`.
fn runtime_for(cfg: StubAdapterConfig) -> FleetRuntime {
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
    rt.register_robot(RobotSession::new(Box::new(StubAdapter::new(cfg))));
    rt
}

async fn wait_for_row(pool: &PgPool, what: &str, sql: &str, order_id: Uuid) {
    let reached = tokio::time::timeout(WAIT, async {
        loop {
            let hit: bool = sqlx::query_scalar(sql)
                .bind(order_id)
                .fetch_one(pool)
                .await
                .unwrap();
            if hit {
                return;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    })
    .await;
    assert!(reached.is_ok(), "timed out waiting for {what}");
}

async fn get_status(grpc: &OrderGrpc, external_id: &str) -> Result<OrderState, tonic::Status> {
    grpc.get_order_status(Request::new(GetOrderStatusRequest {
        envelope: None,
        order_id: external_id.to_owned(),
    }))
    .await
    .map(|r| r.into_inner().state())
}

/// Every report `host` publishes from now on, collected.
fn record_reports(host: &QueuedHost) -> Arc<Mutex<Vec<OrderStatusReport>>> {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let mut rx = host.subscribe_status();
    let sink = Arc::clone(&seen);
    tokio::spawn(async move {
        while let Ok(published) = rx.recv().await {
            sink.lock().unwrap().push(published.report);
        }
    });
    seen
}

// ───────────────────────── the drill ─────────────────────────

/// The orders fleet A leaves behind when it goes away.
struct LeftBehind {
    under_way: String,
    under_way_id: Uuid,
    refused: String,
    received: String,
    received_id: Uuid,
}

/// Fleet A takes one order under way on a slow robot and one it refuses, the
/// intake writes one more that no tick takes in, and A goes away without a
/// clean shutdown, leaving one committed event undelivered.
async fn fleet_a_goes_away(pool: &PgPool, ledger: &Ledger) -> LeftBehind {
    let host_a = QueuedHost::new("order-sim", HostSystem::Simulator);
    let (port_a, outbox_a) = ledger_outbox::spawn(ledger, host_a.clone());
    // Ten metres short of the pickup at 0.05 m/s: still on its way there when A
    // goes. A robot that reached the pickup may have taken the payload on, and
    // the restart would hold its order for a person instead of failing it.
    let mut caps = Capabilities::new();
    caps.add(capability::NAVIGATION);
    let mut rt_a = runtime_with(0.05, caps, 10.0);
    rt_a.set_host(Box::new(port_a));
    first_reports(&rt_a).await;
    let handle_a = spawn_fleet_loop(
        rt_a,
        Duration::from_millis(50),
        None,
        None,
        None,
        Some(outbox_a),
    );
    let grpc_a = OrderGrpc::new(host_a.clone(), Intake::Ledger(ledger.clone()));

    let under_way = external_id(PREFIX);
    let mut named = transport(&under_way, "B");
    "C-UNDER".clone_into(&mut named.payload_id);
    assert!(
        grpc_a
            .submit_order(Request::new(named))
            .await
            .unwrap()
            .into_inner()
            .success
    );
    let refused = external_id(PREFIX);
    assert!(
        grpc_a
            .submit_order(Request::new(transport(&refused, "NOWHERE")))
            .await
            .unwrap()
            .into_inner()
            .success
    );
    wait_until("the verdicts", || {
        host_a
            .status_of(&under_way)
            .is_some_and(|r| r.state == HostOrderState::Processing)
            && host_a
                .status_of(&refused)
                .is_some_and(|r| r.state == HostOrderState::Rejected)
    })
    .await;
    let under_way_id = host_a.status_of(&under_way).unwrap().order_id;
    wait_for_row(
        pool,
        "the under-way order's mission and pin",
        "SELECT record ? 'order' AND jsonb_array_length(missions) = 1 \
                AND bindings->'tasks' <> '{}'::jsonb \
           FROM ledger.orders WHERE order_id = $1",
        under_way_id,
    )
    .await;
    wait_for_row(
        pool,
        "the Processing event to be marked sent",
        "SELECT bool_and(upstream_sent_at IS NOT NULL) FROM ledger.order_events \
          WHERE order_id = $1",
        under_way_id,
    )
    .await;

    // Accepted by intake, never taken in: written straight to the ledger.
    let received = external_id(PREFIX);
    let received_id = Uuid::new_v4();
    ledger
        .record_order(
            &HostOrder::new(&received, "A", "M", "tote")
                .with_payload_id(Some("C-RECEIVED".to_owned()))
                .with_order_id(received_id),
            "simulator",
            "order_simulator",
            None,
        )
        .await
        .unwrap();

    // A goes away without a clean shutdown.
    drop(grpc_a);
    drop(handle_a);
    tokio::time::sleep(Duration::from_millis(500)).await;

    // An event A committed but whose delivery it never marked.
    sqlx::query(
        "UPDATE ledger.order_events SET upstream_sent_at = NULL \
          WHERE order_id = $1 AND kind = 'OrderStatus'",
    )
    .bind(under_way_id)
    .execute(pool)
    .await
    .unwrap();

    LeftBehind {
        under_way,
        under_way_id,
        refused,
        received,
        received_id,
    }
}

/// Fleet B running: the received order is taken in under its id and
/// finishes; the under-way one's robot never comes back, so it fails after the
/// claim window. Both end committed.
async fn run_restored(
    pool: &PgPool,
    rt_b: FleetRuntime,
    outbox_b: ledger_outbox::OutboxHandle,
    host_b: &QueuedHost,
    left: &LeftBehind,
) {
    let LeftBehind {
        under_way,
        under_way_id,
        received,
        received_id,
        ..
    } = left;
    let (under_way_id, received_id) = (*under_way_id, *received_id);
    let handle_b = spawn_fleet_loop(
        rt_b,
        Duration::from_millis(50),
        None,
        None,
        None,
        Some(outbox_b),
    );
    wait_until(
        "the re-taken order to complete and the lost one to fail",
        || {
            host_b
                .status_of(received)
                .is_some_and(|r| r.state == HostOrderState::Completed)
                && host_b
                    .status_of(under_way)
                    .is_some_and(|r| r.state == HostOrderState::Failed)
        },
    )
    .await;
    assert_eq!(host_b.status_of(received).unwrap().order_id, received_id);
    // The id each order named is still with it, read back from the ledger.
    for (external_id, payload_id) in [(received, "C-RECEIVED"), (under_way, "C-UNDER")] {
        let identity = host_b.status_of(external_id).unwrap().payload_identity;
        let identity = identity.expect("the named payload");
        assert_eq!(identity.expected.as_deref(), Some(payload_id));
        assert_eq!(identity.state, Some(HostIdentityState::NotScanned));
    }
    for (order_id, state) in [(received_id, "completed"), (under_way_id, "failed")] {
        wait_for_row(
            pool,
            state,
            &format!(
                "SELECT state = '{state}' AND finished_at IS NOT NULL \
                   FROM ledger.orders WHERE order_id = $1"
            ),
            order_id,
        )
        .await;
    }
    let events: Vec<(String, Option<String>)> = sqlx::query_as(
        "SELECT kind, body->>'state' FROM ledger.order_events WHERE order_id = $1 ORDER BY seq",
    )
    .bind(received_id)
    .fetch_all(pool)
    .await
    .unwrap();
    assert_eq!(
        events,
        [
            ("OrderReceived".to_owned(), None),
            ("OrderStatus".to_owned(), Some("Processing".to_owned())),
            ("OrderStatus".to_owned(), Some("Completed".to_owned())),
        ]
    );
    drop(handle_b);
}

/// Fleet B on the ledger fleet A left behind brings back the order under way
/// with its mission and pin, queues the one no tick took in, delivers the event
/// A never delivered, announces both, and answers `GetOrderStatus` for the
/// refused one from the ledger; running, it settles both.
#[tokio::test]
async fn a_restarted_fleet_brings_back_every_unfinished_order() {
    let _serial = SERIAL.lock().await;
    let Some((_, pool)) = clean_ledger().await else {
        return;
    };
    let ledger = Ledger::from_pool(pool.clone());

    let left = fleet_a_goes_away(&pool, &ledger).await;
    let LeftBehind {
        under_way,
        under_way_id,
        refused,
        ..
    } = &left;
    let under_way_id = *under_way_id;

    // ── fleet B ──
    let mut host_b = QueuedHost::new("order-sim", HostSystem::Simulator);
    let heard = record_reports(&host_b);
    let (port_b, outbox_b) = ledger_outbox::spawn(&ledger, host_b.clone());
    let mut rt_b = runtime(8.0);
    rt_b.set_host(Box::new(port_b));
    rt_b.set_claim_window_ms(1_000);

    let restored = ledger_restore::restore_at_boot(&ledger, &mut rt_b, &mut host_b)
        .await
        .expect("restore");
    assert_eq!(
        (restored.orders, restored.missions, restored.received),
        (1, 1, 1),
        "{restored}"
    );
    assert!(restored.unreadable.is_empty());
    assert_eq!(restored.republished, 1, "{restored}");
    assert_eq!(restored.announced, 2, "{restored}");
    wait_until("the subscriber to catch up", || {
        heard.lock().unwrap().len() >= 3
    })
    .await;

    // Back in the runtime: the order, its mission, and the pin to A's robot.
    let order = rt_b
        .orders()
        .iter()
        .find(|r| r.order().id().as_uuid() == under_way_id)
        .expect("the under-way order is back");
    assert_eq!(
        order.order().state(),
        probe_fleet_server::order::OrderState::Processing
    );
    assert_eq!(rt_b.missions().len(), 1);

    // The upstream heard the undelivered event, then both current statuses.
    let reports = heard.lock().unwrap().clone();
    let kinds: Vec<(&str, HostOrderState)> = reports
        .iter()
        .map(|r| {
            let which = if r.external_id == *under_way {
                "under way"
            } else {
                "received"
            };
            (which, r.state)
        })
        .collect();
    assert_eq!(
        kinds,
        [
            ("under way", HostOrderState::Processing),
            ("under way", HostOrderState::Processing),
            ("received", HostOrderState::Received),
        ]
    );
    let unsent: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ledger.order_events WHERE order_id = $1 AND upstream_sent_at IS NULL",
    )
    .bind(under_way_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(unsent, 0, "the delivered event is marked");

    // The refused order finished before the restart; the ledger answers for it.
    let grpc_b = OrderGrpc::new(host_b.clone(), Intake::Ledger(ledger.clone()));
    assert!(host_b.status_of(refused).is_none());
    assert_eq!(
        get_status(&grpc_b, refused).await.unwrap(),
        OrderState::OrderRejected
    );
    assert_eq!(
        get_status(&grpc_b, &external_id(PREFIX))
            .await
            .unwrap_err()
            .code(),
        tonic::Code::NotFound
    );

    run_restored(&pool, rt_b, outbox_b, &host_b, &left).await;
}

// ───────────────────────── a ledger reached late ─────────────────────────

/// A TCP forwarder to the database that can be cut and restored.
struct Proxy {
    addr: SocketAddr,
    down: Arc<AtomicBool>,
    links: Arc<Mutex<Vec<tokio::task::JoinHandle<()>>>>,
}

impl Proxy {
    async fn start(upstream: (String, u16)) -> Self {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let down = Arc::new(AtomicBool::new(false));
        let links = Arc::new(Mutex::new(Vec::new()));
        let (accept_down, accept_links) = (Arc::clone(&down), Arc::clone(&links));
        tokio::spawn(async move {
            while let Ok((mut client, _)) = listener.accept().await {
                if accept_down.load(Ordering::SeqCst) {
                    continue;
                }
                let upstream = upstream.clone();
                let link = tokio::spawn(async move {
                    if let Ok(mut server) =
                        tokio::net::TcpStream::connect((upstream.0.as_str(), upstream.1)).await
                    {
                        let _ = tokio::io::copy_bidirectional(&mut client, &mut server).await;
                    }
                });
                accept_links.lock().unwrap().push(link);
            }
        });
        Self { addr, down, links }
    }

    fn cut(&self) {
        self.down.store(true, Ordering::SeqCst);
        for link in self.links.lock().unwrap().drain(..) {
            link.abort();
        }
    }

    fn restore(&self) {
        self.down.store(false, Ordering::SeqCst);
    }
}

/// A ledger unreachable at boot: the unfinished orders are restored through
/// the running tick loop and announced before intake opens, and until then a
/// status the ledger may hold is answered `UNAVAILABLE`, not `NOT_FOUND`.
#[tokio::test]
async fn a_ledger_reached_late_restores_before_intake_opens() {
    let _serial = SERIAL.lock().await;
    let Some((url, pool)) = clean_ledger().await else {
        return;
    };
    let held = external_id(PREFIX);
    let held_id = Uuid::new_v4();
    Ledger::from_pool(pool.clone())
        .record_order(
            &HostOrder::new(&held, "A", "M", "tote").with_order_id(held_id),
            "simulator",
            "order_simulator",
            None,
        )
        .await
        .unwrap();

    let options = PgConnectOptions::from_str(&url).unwrap();
    let proxy = Proxy::start((options.get_host().to_owned(), options.get_port())).await;
    proxy.cut();
    let authority = format!("{}:{}", options.get_host(), options.get_port());
    let proxied_url = url.replacen(&authority, &format!("127.0.0.1:{}", proxy.addr.port()), 1);
    assert_ne!(proxied_url, url, "the test URL names its host as host:port");

    let connected = probe_fleet_server::ledger::connect_in_background(proxied_url);
    let (open, gate) = watch::channel(None);
    let host = QueuedHost::new("order-sim", HostSystem::Simulator);
    let (port, outbox) = ledger_outbox::spawn_when_connected(gate.clone(), host.clone());
    let mut rt = runtime(8.0);
    rt.set_host(Box::new(port));
    first_reports(&rt).await;
    let handle = spawn_fleet_loop(
        rt,
        Duration::from_millis(50),
        None,
        None,
        None,
        Some(outbox),
    );
    let grpc = OrderGrpc::new(host.clone(), Intake::Connecting(gate.clone()));
    let restoring = tokio::spawn(ledger_restore::restore_then_open(
        connected,
        open,
        handle.commands.clone(),
        host.clone(),
        Uuid::new_v4(),
    ));

    // What intake and the upstream see the instant intake opens.
    let at_open = {
        let (mut gate, host, held) = (gate.clone(), host.clone(), held.clone());
        tokio::spawn(async move {
            gate.wait_for(Option::is_some).await.unwrap();
            host.status_of(&held)
        })
    };

    let refused = grpc
        .submit_order(Request::new(transport(&external_id(PREFIX), "B")))
        .await
        .expect("intake answers while the ledger is away")
        .into_inner();
    assert!(
        !refused.success,
        "intake is closed while the ledger is away"
    );
    assert_eq!(
        refused.rejection_reason,
        probe_proto::order::RejectionReason::RejectionFleetNotReady as i32
    );
    assert_eq!(
        get_status(&grpc, &held).await.unwrap_err().code(),
        tonic::Code::Unavailable,
        "the ledger may hold it, so not NOT_FOUND"
    );

    tokio::time::sleep(Duration::from_millis(1_500)).await;
    assert!(
        gate.borrow().is_none(),
        "still closed while the ledger is away"
    );
    proxy.restore();

    let restored = tokio::time::timeout(WAIT, restoring)
        .await
        .expect("restore finishes once the ledger answers")
        .unwrap()
        .expect("restored");
    assert_eq!(restored.received, 1, "{restored}");
    assert!(
        at_open.await.unwrap().is_some(),
        "the held order was announced before intake opened"
    );

    // Open now, and the held order was taken in by the running tick.
    let fresh = external_id(PREFIX);
    assert!(
        grpc.submit_order(Request::new(transport(&fresh, "B")))
            .await
            .unwrap()
            .into_inner()
            .success
    );
    wait_until("the held order to complete", || {
        host.status_of(&held)
            .is_some_and(|r| r.state == HostOrderState::Completed && r.order_id == held_id)
    })
    .await;
    drop(handle);
}

/// A withdrawal the fleet acknowledged stands on the late path too: restored
/// through the running tick loop, the order ends withdrawn and is never run.
#[tokio::test]
async fn a_ledger_reached_late_carries_out_an_acknowledged_withdrawal() {
    let _serial = SERIAL.lock().await;
    let Some((_, pool)) = clean_ledger().await else {
        return;
    };
    let ledger = Ledger::from_pool(pool.clone());
    let withdrawn = external_id(PREFIX);
    ledger
        .record_order(
            &HostOrder::new(&withdrawn, "A", "B", "tote").with_order_id(Uuid::new_v4()),
            "simulator",
            "order_simulator",
            None,
        )
        .await
        .unwrap();
    assert_eq!(
        ledger
            .record_withdrawal("simulator", &withdrawn, "")
            .await
            .unwrap(),
        probe_fleet_server::ledger::Withdrawal::Recorded
    );

    let (open, gate) = watch::channel(None);
    let host = QueuedHost::new("order-sim", HostSystem::Simulator);
    let heard = record_reports(&host);
    let (port, outbox) = ledger_outbox::spawn_when_connected(gate, host.clone());
    let mut rt = runtime(8.0);
    rt.set_host(Box::new(port));
    let handle = spawn_fleet_loop(
        rt,
        Duration::from_millis(50),
        None,
        None,
        None,
        Some(outbox),
    );
    let restored = ledger_restore::restore_then_open(
        watch::channel(Some(ledger)).1,
        open,
        handle.commands.clone(),
        host.clone(),
        Uuid::new_v4(),
    )
    .await
    .expect("restored");
    assert_eq!(restored.received, 1, "{restored}");

    wait_until("the withdrawn order to end", || {
        host.status_of(&withdrawn)
            .is_some_and(|r| r.state.is_final())
    })
    .await;
    let states: Vec<HostOrderState> = heard
        .lock()
        .unwrap()
        .iter()
        .filter(|r| r.external_id == withdrawn)
        .map(|r| r.state)
        .collect();
    assert_eq!(
        states.last(),
        Some(&HostOrderState::Cancelled),
        "{states:?}"
    );
    assert_eq!(
        host.status_of(&withdrawn).and_then(|r| r.cancel_kind),
        Some(HostCancelKind::BeforeStart),
        "no robot was sent its work"
    );
    drop(handle);
}

/// Announcing goes out in `seq` order, whatever order the orders arrived in: a
/// stream already open skips any `seq` at or below the highest it holds, so an
/// order received earlier whose latest status committed later must not go
/// first (review 2026-09-26-001 R1).
#[tokio::test]
async fn announcing_goes_out_in_ledger_order() {
    let _serial = SERIAL.lock().await;
    let Some((_, pool)) = clean_ledger().await else {
        return;
    };
    let ledger = Ledger::from_pool(pool.clone());
    let (first, second) = (external_id(PREFIX), external_id(PREFIX));
    let (first_id, second_id) = (Uuid::new_v4(), Uuid::new_v4());
    for (external, order_id) in [(&first, first_id), (&second, second_id)] {
        ledger
            .record_order(
                &HostOrder::new(external, "A", "B", "tote").with_order_id(order_id),
                "simulator",
                "order_simulator",
                None,
            )
            .await
            .unwrap();
    }
    // The later order's status commits first, the earlier order's after; one
    // more of the later order's is left undelivered, last of all.
    let mut seqs = Vec::new();
    for (external, order_id, sent) in [
        (&second, second_id, true),
        (&first, first_id, true),
        (&second, second_id, false),
    ] {
        let report = OrderStatusReport::new(external, order_id, HostOrderState::Processing, 0);
        let (seq,): (i64,) = sqlx::query_as(
            "INSERT INTO ledger.order_events (order_id, sim_time_ms, kind, body, upstream_sent_at) \
             VALUES ($1, 0, 'OrderStatus', $2, CASE WHEN $3 THEN now() END) RETURNING seq",
        )
        .bind(order_id)
        .bind(serde_json::to_value(&report).unwrap())
        .bind(sent)
        .fetch_one(&pool)
        .await
        .unwrap();
        seqs.push(seq);
    }

    let mut host = QueuedHost::new("order-sim", HostSystem::Simulator);
    let mut rx = host.subscribe_status();
    let (republished, announced) = ledger_restore::announce(&ledger, &mut host).await.unwrap();
    assert_eq!((republished, announced), (1, 2));
    let mut heard = Vec::new();
    while let Ok(published) = rx.try_recv() {
        heard.push(published.seq.unwrap());
    }
    assert_eq!(heard, [seqs[1], seqs[2], seqs[2]], "in ledger order");
}

/// A run that ended without its shutdown sequence is raised on the next boot;
/// one that finished it is not.
#[tokio::test]
async fn a_run_that_ended_unclean_is_raised_on_the_next_boot() {
    let _serial = SERIAL.lock().await;
    let Some((_, pool)) = clean_ledger().await else {
        return;
    };
    let ledger = Ledger::from_pool(pool);
    let (first, second, third) = (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());
    ledger.begin_run(first, "host-a", "test").await.unwrap();

    let previous = ledger.begin_run(second, "host-b", "test").await.unwrap();
    let previous = previous.expect("the first run");
    assert_eq!(
        (previous.epoch, previous.host.as_str(), previous.clean),
        (first, "host-a", false)
    );
    let (code, message, params) =
        probe_fleet_server::ledger::unclean_stop_alarm(Some(&previous)).expect("raised");
    assert_eq!(code, probe_fleet_server::ledger::UNCLEAN_STOP_CODE);
    assert!(message.contains("host-a"), "{message}");
    assert_eq!(params.get("host").map(String::as_str), Some("host-a"));

    ledger.end_run(second).await.unwrap();
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    let previous = ledger.begin_run(third, "host-b", "test").await.unwrap();
    assert!(
        previous
            .as_ref()
            .is_some_and(|p| p.epoch == second && p.clean)
    );
    // No run was alive from the stop to this start. The idle time is read on the
    // database's clock while the 300 ms sleep runs on this host's, and a database in a
    // VM can lag the host by tens of milliseconds, so the lower bound leaves room.
    // The idle time ends when the start's transaction begins, which a loaded host
    // can push seconds past the sleep; the upper bound only rules out a time read
    // from some other row.
    let idle_ms = previous.as_ref().map_or(0, |p| p.idle_ms);
    assert!((200..60_000).contains(&idle_ms), "{idle_ms} ms");
    assert!(probe_fleet_server::ledger::unclean_stop_alarm(previous.as_ref()).is_none());
}

/// Has the ledger refuse the record of run `epoch` once.
async fn refuse_the_record_once(pool: &sqlx::PgPool, epoch: Uuid) {
    let name = format!("refuses_{}", epoch.simple());
    // A sequence goes on though the statement that drew from it fails.
    for statement in [
        format!("CREATE SEQUENCE ledger.{name}"),
        format!(
            "CREATE FUNCTION ledger.{name}() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN
                 IF nextval('ledger.{name}') = 1 THEN RAISE EXCEPTION 'not now'; END IF;
                 RETURN NEW; END $$"
        ),
        format!(
            "CREATE TRIGGER {name} BEFORE INSERT ON ledger.fleet_runs FOR EACH ROW
                 WHEN (NEW.epoch = '{epoch}') EXECUTE FUNCTION ledger.{name}()"
        ),
    ] {
        sqlx::query(&statement).execute(pool).await.unwrap();
    }
}

/// Whether run `epoch` is recorded and has noted that it is alive, within a few seconds;
/// takes down what [`refuse_the_record_once`] put up.
async fn is_recorded(pool: &sqlx::PgPool, epoch: Uuid) -> bool {
    let mut alive = false;
    for _ in 0..100 {
        alive = sqlx::query_scalar(
            "SELECT EXISTS (SELECT FROM ledger.fleet_runs
                             WHERE epoch = $1 AND last_seen_at IS NOT NULL)",
        )
        .bind(epoch)
        .fetch_one(pool)
        .await
        .unwrap();
        if alive {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let name = format!("refuses_{}", epoch.simple());
    for statement in [
        format!("DROP FUNCTION ledger.{name} CASCADE"),
        format!("DROP SEQUENCE ledger.{name}"),
    ] {
        sqlx::query(&statement).execute(pool).await.unwrap();
    }
    alive
}

/// A run its ledger failed to record as it started is recorded all the same: without that no
/// other fleet on the ledger would know that this one drives the robots.
#[tokio::test]
async fn a_run_the_ledger_refused_at_first_is_recorded_after_all() {
    let _serial = SERIAL.lock().await;
    let Some((_, pool)) = clean_ledger().await else {
        return;
    };
    let ledger = Ledger::from_pool(pool.clone());

    // Started on a ledger it had reached.
    let epoch = Uuid::new_v4();
    refuse_the_record_once(&pool, epoch).await;
    let previous = ledger_restore::record_run(&ledger, epoch).await;
    assert!(is_recorded(&pool, epoch).await, "reached at boot");
    let last = sqlx::query_scalar::<_, Uuid>(
        "SELECT epoch FROM ledger.fleet_runs WHERE epoch <> $1 ORDER BY started_at DESC LIMIT 1",
    );
    let last = last.bind(epoch).fetch_optional(&pool).await.unwrap();
    assert_eq!(previous.map(|run| run.epoch), last, "the run before it");

    // Reached after it started.
    let epoch = Uuid::new_v4();
    refuse_the_record_once(&pool, epoch).await;
    let (open, gate) = watch::channel(None);
    let handle = spawn_fleet_loop(
        runtime(8.0),
        Duration::from_millis(50),
        None,
        None,
        None,
        None,
    );
    let restored = ledger_restore::restore_then_open(
        watch::channel(Some(ledger.clone())).1,
        open,
        handle.commands.clone(),
        QueuedHost::new("order-sim", HostSystem::Simulator),
        epoch,
    )
    .await;
    assert!(restored.is_some() && gate.borrow().is_some(), "it opens");
    assert!(is_recorded(&pool, epoch).await, "reached late");
    drop(handle);

    // Its record failed for as long as the start waited for it.
    let epoch = Uuid::new_v4();
    refuse_the_record_once(&pool, epoch).await;
    ledger.spawn_beat(epoch);
    assert!(is_recorded(&pool, epoch).await, "by its beat");
}

/// A run notes the solution it serves, and the next boot reads it to ask for
/// that solution's handover.
#[tokio::test]
async fn the_next_boot_reads_the_solution_the_run_served() {
    use probe_fleet_server::ledger::ServiceNote;
    let _serial = SERIAL.lock().await;
    let Some((_, pool)) = clean_ledger().await else {
        return;
    };
    let ledger = Ledger::from_pool(pool);
    let (first, second) = (Uuid::new_v4(), Uuid::new_v4());
    ledger.begin_run(first, "host-a", "test").await.unwrap();
    let note = ServiceNote {
        serving_solution: Some("sol-1".to_owned()),
        stop_state: None,
        world_hash: Some("h1".to_owned()),
        applied_policy: None,
    };
    assert!(ledger.note_service(first, &note).await.unwrap());
    assert!(
        !ledger.note_service(Uuid::new_v4(), &note).await.unwrap(),
        "a run with no record has nothing to note on"
    );

    let previous = ledger.begin_run(second, "host-a", "test").await.unwrap();
    assert_eq!(
        previous.and_then(|p| p.serving_solution).as_deref(),
        Some("sol-1")
    );
}

/// The policy a hand-over brought is noted on the run, and a later boot reads
/// the latest one any run noted to decide whether to quarantine: a run that
/// died before its hand-over notes none and does not hide the one before it.
#[tokio::test]
async fn a_boot_quarantines_by_the_policy_the_last_hand_over_brought() {
    use probe_fleet_server::ledger::ServiceNote;
    use probe_fleet_server::wire::{BootQuarantineBody, QuarantineFrom};
    let _serial = SERIAL.lock().await;
    let Some((_, pool)) = clean_ledger().await else {
        return;
    };
    let ledger = Ledger::from_pool(pool);
    // The test database keeps other tests' runs, so "none noted" is read on the
    // rule itself rather than on the ledger.
    assert!(
        probe_fleet_server::ledger::restart_quarantine_on(None),
        "none noted: on"
    );

    let off = r#"{"restart": {"quarantine": "off"}}"#;
    let (first, second) = (Uuid::new_v4(), Uuid::new_v4());
    ledger.begin_run(first, "host-a", "test").await.unwrap();
    let note = ServiceNote {
        serving_solution: Some("sol-1".to_owned()),
        applied_policy: Some(off.to_owned()),
        ..ServiceNote::default()
    };
    assert!(ledger.note_service(first, &note).await.unwrap());
    let unchanged = ServiceNote {
        applied_policy: None,
        ..note
    };
    assert!(ledger.note_service(first, &unchanged).await.unwrap());
    ledger.begin_run(second, "host-a", "test").await.unwrap();

    assert_eq!(
        ledger.last_applied_policy().await.unwrap().as_deref(),
        Some(off),
        "kept by a later note without one, and past a run that noted none"
    );
    assert!(!ledger.quarantines_at_boot().await);
    assert!(probe_fleet_server::ledger::restart_quarantine_on(Some(
        r#"{"restart": {"quarantine": "on"}}"#
    )));

    // The decision says what made it, for the run's record to show.
    assert_eq!(
        ledger.boot_quarantine().await,
        BootQuarantineBody {
            on: false,
            from: QuarantineFrom::Policy
        }
    );
    let unset = probe_fleet_server::ledger::restart_quarantine(Some(r#"{"charge": {}}"#));
    assert!(unset.on, "a policy that does not set it: on");
    assert_ne!(unset.from, QuarantineFrom::Policy);
}

/// A clean stop: once the loop has closed, orders are refused as
/// stopping, and every report the run made is committed and delivered — nothing
/// is left in the writer for the next boot to resend.
#[tokio::test]
async fn a_closed_fleet_leaves_nothing_in_the_writer() {
    let _serial = SERIAL.lock().await;
    let Some((url, pool)) = clean_ledger().await else {
        return;
    };
    let ledger = Ledger::connect(&url).await.unwrap();
    let host = QueuedHost::new("order-sim", HostSystem::Simulator);
    let (port, outbox) = ledger_outbox::spawn(&ledger, host.clone());
    let mut rt = runtime(0.05);
    rt.set_host(Box::new(port));
    first_reports(&rt).await;
    let handle = spawn_fleet_loop(
        rt,
        Duration::from_millis(50),
        None,
        None,
        None,
        Some(outbox),
    );
    let grpc = OrderGrpc::new(host.clone(), Intake::Ledger(ledger.clone()))
        .with_status(handle.status.clone());

    let under_way = external_id(PREFIX);
    assert!(
        grpc.submit_order(Request::new(transport(&under_way, "B")))
            .await
            .unwrap()
            .into_inner()
            .success
    );
    let status = handle.status.clone();
    wait_until("the order under way", || status.borrow().under_way == 1).await;

    assert!(handle.close().await);
    assert_eq!(
        handle.status.borrow().phase,
        probe_fleet_server::wire::BootPhase::Stopping
    );
    let refused = grpc
        .submit_order(Request::new(transport(&external_id(PREFIX), "B")))
        .await
        .expect_err("stopping");
    assert_eq!(refused.code(), tonic::Code::Unavailable);
    assert_eq!(
        refused.message(),
        probe_fleet_server::serve::STOPPING_MESSAGE
    );

    let order_id: Uuid =
        sqlx::query_scalar("SELECT order_id FROM ledger.orders WHERE external_id = $1")
            .bind(&under_way)
            .fetch_one(&pool)
            .await
            .unwrap();
    let (events, unsent): (i64, i64) = sqlx::query_as(
        "SELECT count(*) FILTER (WHERE kind = 'OrderStatus'), \
                count(*) FILTER (WHERE upstream_sent_at IS NULL) \
           FROM ledger.order_events WHERE order_id = $1",
    )
    .bind(order_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(events >= 1, "the order's progress is in the ledger");
    assert_eq!(
        unsent, 0,
        "every committed report went out before the close returned"
    );
}

/// Closing the outbox waits for its writer: while the ledger is out of reach it
/// does not return, and once reached it returns when the writer is done.
#[tokio::test]
async fn closing_the_outbox_waits_for_its_writer() {
    let _serial = SERIAL.lock().await;
    let Some((url, _pool)) = clean_ledger().await else {
        return;
    };
    let ledger = Ledger::connect(&url).await.unwrap();
    let (reach, reached) = watch::channel(None);
    let host = QueuedHost::new("order-sim", HostSystem::Simulator);
    let (port, outbox) = ledger_outbox::spawn_when_connected(reached, host);
    drop(port);
    let closing = tokio::spawn(outbox.closed());
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert!(!closing.is_finished(), "the writer has not written yet");

    reach.send(Some(ledger)).unwrap();
    tokio::time::timeout(WAIT, closing)
        .await
        .expect("closed once the writer is done")
        .unwrap();
}

/// Fleet A sends `robot` (on the state stream, far from the pickup) the pickup
/// of a transport to B, then goes away without a clean shutdown. Returns the
/// order's external id, its id and the pickup task.
async fn a_pickup_sent_then_the_fleet_gone(
    pool: &PgPool,
    ledger: &Ledger,
    robot: Uuid,
    caps: &Capabilities,
) -> (String, Uuid, Uuid) {
    let host_a = QueuedHost::new("order-sim", HostSystem::Simulator);
    let (port_a, outbox_a) = ledger_outbox::spawn(ledger, host_a.clone());
    let mut rt_a = runtime_for(
        StubAdapterConfig::new(robot, caps.clone(), 7)
            .with_position(10.0, 0.0, 0.0)
            .with_max_velocity(0.05)
            .with_completions_in_state(Vec::new()),
    );
    rt_a.set_host(Box::new(port_a));
    first_reports(&rt_a).await;
    let handle_a = spawn_fleet_loop(
        rt_a,
        Duration::from_millis(50),
        None,
        None,
        None,
        Some(outbox_a),
    );
    let grpc_a = OrderGrpc::new(host_a.clone(), Intake::Ledger(ledger.clone()));
    let external = external_id(PREFIX);
    assert!(
        grpc_a
            .submit_order(Request::new(transport(&external, "B")))
            .await
            .unwrap()
            .into_inner()
            .success
    );
    wait_until("the order under way", || {
        host_a
            .status_of(&external)
            .is_some_and(|r| r.state == HostOrderState::Processing)
    })
    .await;
    let order_id = host_a.status_of(&external).unwrap().order_id;
    wait_for_row(
        pool,
        "the pickup's pin",
        "SELECT bindings->'tasks' <> '{}'::jsonb FROM ledger.orders WHERE order_id = $1",
        order_id,
    )
    .await;
    let pickup: String = sqlx::query_scalar(
        "SELECT jsonb_object_keys(bindings->'tasks') FROM ledger.orders WHERE order_id = $1",
    )
    .bind(order_id)
    .fetch_one(pool)
    .await
    .unwrap();
    let pickup = Uuid::from_str(&pickup).unwrap();
    drop(grpc_a);
    drop(handle_a);
    tokio::time::sleep(Duration::from_millis(500)).await;
    (external, order_id, pickup)
}

/// A robot on the state stream finishes its pickup while the fleet is down and
/// says so only in the completed list it reports. The fleet restored from the
/// ledger takes that list for the pickup, sends the same robot on to deliver,
/// and the order ends once: one `Completed` in the ledger and upstream, though
/// the robot lists both legs in every report after.
#[tokio::test]
async fn a_pickup_finished_while_the_fleet_was_down_and_told_by_state_ends_the_order_once() {
    let _serial = SERIAL.lock().await;
    let Some((_, pool)) = clean_ledger().await else {
        return;
    };
    let ledger = Ledger::from_pool(pool.clone());
    let robot = Uuid::new_v4();
    let mut caps = Capabilities::new();
    caps.add(capability::NAVIGATION);
    let (external, order_id, pickup) =
        a_pickup_sent_then_the_fleet_gone(&pool, &ledger, robot, &caps).await;

    // ── fleet B: the robot stands at the pickup and lists it done ──
    let mut host_b = QueuedHost::new("order-sim", HostSystem::Simulator);
    let (port_b, outbox_b) = ledger_outbox::spawn(&ledger, host_b.clone());
    let mut rt_b = runtime_for(
        StubAdapterConfig::new(robot, caps, 7)
            .with_position(0.0, 0.0, 0.0)
            .with_max_velocity(8.0)
            .with_completions_in_state(vec![pickup]),
    );
    rt_b.set_host(Box::new(port_b));
    rt_b.set_claim_window_ms(1_000);
    ledger_restore::restore_at_boot(&ledger, &mut rt_b, &mut host_b)
        .await
        .expect("restore");
    let handle_b = spawn_fleet_loop(
        rt_b,
        Duration::from_millis(50),
        None,
        None,
        None,
        Some(outbox_b),
    );
    wait_until("the order to complete", || {
        host_b
            .status_of(&external)
            .is_some_and(|r| r.state == HostOrderState::Completed)
    })
    .await;
    wait_for_row(
        &pool,
        "completed",
        "SELECT state = 'completed' AND finished_at IS NOT NULL FROM ledger.orders WHERE order_id = $1",
        order_id,
    )
    .await;
    // The robot goes on listing both legs; nothing ends a second time.
    tokio::time::sleep(Duration::from_millis(500)).await;
    let completed: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ledger.order_events \
          WHERE order_id = $1 AND kind = 'OrderStatus' AND body->>'state' = 'Completed'",
    )
    .bind(order_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(completed, 1);
    drop(handle_b);
}

/// A running fleet writes what an ending order left aboard its robot to the
/// ledger: a pick-only order leaves its robot carrying the payload.
#[tokio::test]
async fn a_pick_only_order_leaves_its_robot_laden_in_the_ledger() {
    let _serial = SERIAL.lock().await;
    let Some((url, pool)) = clean_ledger().await else {
        return;
    };
    let ledger = Ledger::connect(&url).await.unwrap();
    let host = QueuedHost::new("order-sim", HostSystem::Simulator);
    let (port, outbox) = ledger_outbox::spawn(&ledger, host.clone());
    let mut caps = Capabilities::new();
    caps.add(capability::NAVIGATION);
    caps.add(capability::LOAD_HANDLING);
    let mut rt = runtime_with(5.0, caps, 10.0);
    rt.set_host(Box::new(port));
    first_reports(&rt).await;
    let handle = spawn_fleet_loop(
        rt,
        Duration::from_millis(50),
        None,
        None,
        None,
        Some(outbox),
    );
    let grpc = OrderGrpc::new(host.clone(), Intake::Ledger(ledger.clone()));
    let picked = external_id(PREFIX);
    let mut request = transport(&picked, "M");
    request.source_zone_id = "M".to_owned();
    request.steps = vec![probe_proto::order::OrderStep {
        kind: probe_proto::order::StepKind::StepPick as i32,
        target: "M".to_owned(),
    }];
    assert!(
        grpc.submit_order(Request::new(request))
            .await
            .unwrap()
            .into_inner()
            .success
    );
    wait_until("the pick-only order to complete", || {
        host.status_of(&picked)
            .is_some_and(|r| r.state == HostOrderState::Completed)
    })
    .await;
    let order_id = host.status_of(&picked).unwrap().order_id;
    wait_for_row(
        &pool,
        "the robot's payload row",
        "SELECT bool_and(aboard) FROM ledger.robot_payload WHERE order_id = $1",
        order_id,
    )
    .await;
    let carrier: Uuid =
        sqlx::query_scalar("SELECT robot_id FROM ledger.robot_payload WHERE order_id = $1")
            .bind(order_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert!(
        Ledger::from_pool(pool.clone())
            .laden_robots()
            .await
            .unwrap()
            .contains(&carrier)
    );
    drop(handle);
}

/// What ending orders and a person leave aboard robots reaches the ledger with
/// the tick that carried it; a person's act is confirmed once committed, with
/// who did it; and a restart reads back the robots whose last row leaves them
/// carrying a payload, and those a person last said are empty. An order's
/// ending leaves no evidence a robot is empty.
#[tokio::test]
async fn a_restart_reads_back_the_robots_left_carrying_a_payload() {
    let _serial = SERIAL.lock().await;
    let Some((url, pool)) = clean_ledger().await else {
        return;
    };
    let ledger = Ledger::connect(&url).await.unwrap();
    let (reach, reached) = watch::channel(None);
    let host = QueuedHost::new("order-sim", HostSystem::Simulator);
    let (_port, mut outbox) = ledger_outbox::spawn_when_connected(reached, host);
    reach.send(Some(ledger)).unwrap();

    let (laden, emptied, dropped) = (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());
    let by_order = |robot_id, aboard| ledger_outbox::PayloadRow {
        robot_id,
        aboard,
        slots: Vec::new(),
        order_id: Some(Uuid::new_v4()),
        actor: None,
        of_slots: false,
        done: None,
    };
    outbox.payload(by_order(laden, true));
    outbox.payload(by_order(emptied, true));
    outbox.payload(by_order(dropped, true));
    outbox.payload(by_order(dropped, false));
    let (done, confirmed) = tokio::sync::oneshot::channel();
    outbox.payload(ledger_outbox::PayloadRow {
        robot_id: emptied,
        aboard: false,
        slots: Vec::new(),
        order_id: None,
        actor: Some(probe_fleet_server::ledger::Actor {
            sub: "person-1".to_owned(),
            role: "Operator".to_owned(),
        }),
        of_slots: false,
        done: Some(done),
    });
    outbox.offer(Vec::new());
    tokio::time::timeout(WAIT, confirmed)
        .await
        .expect("confirmed once committed")
        .unwrap();

    let ledger = Ledger::from_pool(pool.clone());
    let robots = ledger.laden_robots().await.unwrap();
    assert!(robots.contains(&laden));
    assert!(!robots.contains(&emptied), "its last row empties it");
    let (snapshot, _) = ledger_restore::load(&ledger, "simulator").await.unwrap();
    assert!(snapshot.laden.contains(&laden));
    assert!(!snapshot.laden.contains(&emptied));
    assert!(!snapshot.laden.contains(&dropped));
    assert!(
        snapshot.confirmed_empty.contains(&emptied),
        "a person's word"
    );
    for robot in [laden, dropped] {
        assert!(
            !snapshot.confirmed_empty.contains(&robot),
            "not an order's ending"
        );
    }
    let (sub, order): (Option<String>, Option<Uuid>) = sqlx::query_as(
        "SELECT actor_sub, order_id FROM ledger.robot_payload           WHERE robot_id = $1 ORDER BY id DESC LIMIT 1",
    )
    .bind(emptied)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(sub.as_deref(), Some("person-1"));
    assert_eq!(order, None);
}

/// Turns `order_id`'s mission into a hold on its robot and writes that robot
/// laden, as a fleet that held it would have left the ledger. Returns the
/// mission and the robot.
async fn hold_on_a_laden_robot(pool: &PgPool, order_id: Uuid) -> (Uuid, Uuid) {
    use probe_fleet_server::order::CancelKind;
    use probe_fleet_server::payload_hold::{
        EndReason, HeldOutcome, Hold, PayloadJudgement, PayloadPlace,
    };

    let (mission, robot): (String, String) = sqlx::query_as(
        "SELECT key, value #>> '{}' FROM ledger.orders, jsonb_each(bindings->'missions') \
          WHERE order_id = $1",
    )
    .bind(order_id)
    .fetch_one(pool)
    .await
    .unwrap();
    let (mission, robot) = (
        Uuid::from_str(&mission).unwrap(),
        Uuid::from_str(&robot).unwrap(),
    );
    let hold = Hold {
        unread: false,
        robot,
        cause: EndReason::UpstreamCancel,
        judgement: PayloadJudgement::Present,
        place: PayloadPlace::OnRobot { robot },
        grounds: None,
        outcome: HeldOutcome::Cancelled {
            stage: CancelKind::InFlight,
        },
        since_ms: 0,
        resumable: false,
        withdrawn: false,
        place_given: false,
        mismatched: false,
        put_away: None,
        refused: None,
        blocked_by: None,
        hangs: false,
        held_with: None,
        kept_by: None,
        word_to_come: false,
    };
    sqlx::query("UPDATE ledger.orders SET bindings = jsonb_set(bindings, '{holds}', $2) WHERE order_id = $1")
        .bind(order_id)
        .bind(serde_json::json!({ mission.to_string(): hold }))
        .execute(pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO ledger.robot_payload (robot_id, aboard, order_id) VALUES ($1, true, $2)",
    )
    .bind(robot)
    .bind(order_id)
    .execute(pool)
    .await
    .unwrap();

    (mission, robot)
}

/// A person saying a robot carries a payload, taken in between the same two
/// ticks as the settlement of the hold that left it empty, is the ledger's last
/// word on that robot: a restart reads back what the fleet remembers.
#[tokio::test]
async fn a_person_settling_a_payload_after_a_hold_is_the_ledgers_last_word() {
    use probe_fleet_server::payload_hold::Settlement;
    use probe_fleet_server::serve::{ActRecord, ServerCommand};

    let _serial = SERIAL.lock().await;
    let Some((_, pool)) = clean_ledger().await else {
        return;
    };
    let ledger = Ledger::from_pool(pool.clone());
    let left = fleet_a_goes_away(&pool, &ledger).await;
    let order_id = left.under_way_id;

    let (mission, robot) = hold_on_a_laden_robot(&pool, order_id).await;

    let mut host = QueuedHost::new("order-sim", HostSystem::Simulator);
    let (port, outbox) = ledger_outbox::spawn(&ledger, host.clone());
    let mut caps = Capabilities::new();
    caps.add(capability::NAVIGATION);
    let mut rt = runtime_of(robot, 8.0, caps, 0.0);
    rt.set_host(Box::new(port));
    ledger_restore::restore_at_boot(&ledger, &mut rt, &mut host)
        .await
        .expect("restore");
    assert!(
        rt.held().values().any(|h| h.robot == robot),
        "the robot is held"
    );

    // The loop takes its commands only after its first sleep, and this test's
    // runtime runs one task at a time: both land between the same two ticks.
    let handle = spawn_fleet_loop(
        rt,
        Duration::from_millis(50),
        None,
        None,
        None,
        Some(outbox),
    );
    let (held_tx, held_rx) = tokio::sync::oneshot::channel();
    let (payload_tx, payload_rx) = tokio::sync::oneshot::channel();
    let (done, recorded) = tokio::sync::oneshot::channel();
    handle
        .commands
        .try_send(ServerCommand::SettleHeld {
            mission_id: mission,
            settlement: Settlement::ReturnedToOrigin,
            record: None,
            reply: held_tx,
        })
        .unwrap();
    handle
        .commands
        .try_send(ServerCommand::SettlePayload {
            robot_id: robot,
            slot: None,
            aboard: true,
            record: Some(ActRecord {
                actor: Some(probe_fleet_server::ledger::Actor {
                    sub: "person-1".to_owned(),
                    role: "Operator".to_owned(),
                }),
                done,
            }),
            reply: payload_tx,
        })
        .unwrap();
    assert!(held_rx.await.unwrap().is_ok());
    assert!(payload_rx.await.unwrap().is_ok());
    tokio::time::timeout(WAIT, recorded)
        .await
        .expect("confirmed once committed")
        .unwrap();
    wait_for_row(
        &pool,
        "the hold's settlement to empty the robot",
        "SELECT COALESCE(bool_or(NOT aboard), false) FROM ledger.robot_payload WHERE order_id = $1",
        order_id,
    )
    .await;

    let last: (bool, Option<String>) = sqlx::query_as(
        "SELECT aboard, actor_sub FROM ledger.robot_payload \
          WHERE robot_id = $1 ORDER BY id DESC LIMIT 1",
    )
    .bind(robot)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(last, (true, Some("person-1".to_owned())));
    assert!(
        Ledger::from_pool(pool.clone())
            .laden_robots()
            .await
            .unwrap()
            .contains(&robot)
    );
    drop(handle);
}

/// Two runs that died young in a row name the unfinished order both were
/// moving as they died; an order only one of them moved, either one, is not
/// named, and one young death alone is no verdict.
#[tokio::test]
async fn two_young_deaths_name_the_order_both_were_moving() {
    let _serial = SERIAL.lock().await;
    let Some((_, pool)) = clean_ledger().await else {
        return;
    };
    let ledger = Ledger::from_pool(pool.clone());
    let (first, second, current) = (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());
    for epoch in [first, second, current] {
        ledger.begin_run(epoch, "host-q", "test").await.unwrap();
    }
    // An hour ahead keeps these three the latest runs; they are removed at the end.
    let at = |secs: i32| format!("now() + make_interval(hours => 1, secs => {secs})");
    for (epoch, secs) in [(first, 0), (second, 30), (current, 60)] {
        sqlx::query(&format!(
            "UPDATE ledger.fleet_runs SET started_at = {} WHERE epoch = $1",
            at(secs)
        ))
        .bind(epoch)
        .execute(&pool)
        .await
        .unwrap();
    }
    let mut ids = Vec::new();
    for _ in 0..3 {
        let id = Uuid::new_v4();
        ledger
            .record_order(
                &HostOrder::new(external_id(PREFIX), "A", "M", "tote").with_order_id(id),
                "simulator",
                "order_simulator",
                None,
            )
            .await
            .unwrap();
        ids.push(id);
    }
    let (both, first_only, second_only) = (ids[0], ids[1], ids[2]);
    // Each run's last moments hold `both` and one order of its own.
    for (order, secs) in [(both, 25), (first_only, 26), (both, 55), (second_only, 56)] {
        sqlx::query(&format!(
            "INSERT INTO ledger.order_events (order_id, at, kind) VALUES ($1, {}, 'OrderStatus')",
            at(secs)
        ))
        .bind(order)
        .execute(&pool)
        .await
        .unwrap();
    }

    assert_eq!(
        ledger.crash_loop_suspects(current).await.unwrap(),
        Some(vec![both])
    );

    sqlx::query("UPDATE ledger.fleet_runs SET clean = true WHERE epoch = $1")
        .bind(first)
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(ledger.crash_loop_suspects(current).await.unwrap(), None);

    sqlx::query("DELETE FROM ledger.fleet_runs WHERE epoch = ANY($1)")
        .bind(vec![first, second, current])
        .execute(&pool)
        .await
        .unwrap();
}

/// A run's life is read from its last beat: a restart that came late does not
/// make two young deaths look old, and a run that beat past the limit is not young.
#[tokio::test]
async fn a_young_death_is_measured_to_its_last_beat_not_to_the_next_start() {
    let _serial = SERIAL.lock().await;
    let Some((_, pool)) = clean_ledger().await else {
        return;
    };
    let ledger = Ledger::from_pool(pool.clone());
    let (first, second, current) = (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());
    for epoch in [first, second, current] {
        ledger.begin_run(epoch, "host-b", "test").await.unwrap();
    }
    let at = |secs: i32| format!("now() + make_interval(hours => 1, secs => {secs})");
    let set = |epoch: Uuid, started: i32, seen: Option<i32>| {
        let pool = pool.clone();
        let seen = seen.map_or_else(|| "NULL".to_owned(), at);
        let sql = format!(
            "UPDATE ledger.fleet_runs SET started_at = {}, last_seen_at = {seen} WHERE epoch = $1",
            at(started)
        );
        async move {
            sqlx::query(&sql).bind(epoch).execute(&pool).await.unwrap();
        }
    };
    // Each lived 100 s and was started again 100 s after it died.
    set(first, 0, Some(100)).await;
    set(second, 200, Some(300)).await;
    set(current, 400, None).await;
    assert_eq!(
        ledger.crash_loop_suspects(current).await.unwrap(),
        Some(vec![])
    );

    set(second, 200, Some(330)).await;
    assert_eq!(ledger.crash_loop_suspects(current).await.unwrap(), None);

    sqlx::query("DELETE FROM ledger.fleet_runs WHERE epoch = ANY($1)")
        .bind(vec![first, second, current])
        .execute(&pool)
        .await
        .unwrap();
}

/// The holds a boot puts on its orders are in the ledger before any tick.
#[tokio::test]
async fn saved_snapshots_carry_the_holds_a_boot_put_on() {
    let _serial = SERIAL.lock().await;
    let Some((_, pool)) = clean_ledger().await else {
        return;
    };
    let ledger = Ledger::from_pool(pool.clone());
    let id = Uuid::new_v4();
    ledger
        .record_order(
            &HostOrder::new(external_id(PREFIX), "A", "M", "tote").with_order_id(id),
            "simulator",
            "order_simulator",
            None,
        )
        .await
        .unwrap();
    let (record, missions): (serde_json::Value, serde_json::Value) =
        sqlx::query_as("SELECT record, missions FROM ledger.orders WHERE order_id = $1")
            .bind(id)
            .fetch_one(&pool)
            .await
            .unwrap();
    let bindings = serde_json::json!({
        "missions": {},
        "tasks": {},
        "holds": { Uuid::new_v4().to_string(): { "cause": "restart_suspect" } },
    });
    ledger
        .save_snapshots(&[probe_fleet_server::fleet_core::OrderLedgerRow {
            order_id: id,
            external_id: String::new(),
            source: probe_fleet_server::order::OrderSource::OrderSimulator,
            state: probe_fleet_server::order::OrderState::Processing,
            cancel_kind: None,
            record,
            missions,
            bindings: bindings.clone(),
            moves: Vec::new(),
        }])
        .await
        .unwrap();
    let stored: serde_json::Value =
        sqlx::query_scalar("SELECT bindings FROM ledger.orders WHERE order_id = $1")
            .bind(id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(stored, bindings);
}

/// The holds a boot puts on are written before the boot goes on, however long the
/// ledger refuses them: once the run takes work, the next boot reads a different pair of
/// runs and may not hold the same orders again.
#[tokio::test]
async fn holds_the_ledger_refuses_are_written_before_the_boot_goes_on() {
    let _serial = SERIAL.lock().await;
    let Some((_, pool)) = clean_ledger().await else {
        return;
    };
    let ledger = Ledger::from_pool(pool.clone());
    let id = Uuid::new_v4();
    ledger
        .record_order(
            &HostOrder::new(external_id(PREFIX), "A", "M", "tote").with_order_id(id),
            "simulator",
            "order_simulator",
            None,
        )
        .await
        .unwrap();
    let (record, missions): (serde_json::Value, serde_json::Value) =
        sqlx::query_as("SELECT record, missions FROM ledger.orders WHERE order_id = $1")
            .bind(id)
            .fetch_one(&pool)
            .await
            .unwrap();
    let bindings = serde_json::json!({
        "missions": {},
        "tasks": {},
        "holds": { Uuid::new_v4().to_string(): { "cause": "restart_suspect" } },
    });
    let rows = vec![probe_fleet_server::fleet_core::OrderLedgerRow {
        order_id: id,
        external_id: String::new(),
        source: probe_fleet_server::order::OrderSource::OrderSimulator,
        state: probe_fleet_server::order::OrderState::Processing,
        cancel_kind: None,
        record,
        missions,
        bindings: bindings.clone(),
        moves: Vec::new(),
    }];

    // The candidates were read; only the write of their holds fails.
    sqlx::raw_sql(&format!(
        "CREATE OR REPLACE FUNCTION ledger.refuse_holds() RETURNS trigger LANGUAGE plpgsql AS \
           $$ BEGIN RAISE EXCEPTION 'holds refused'; END $$; \
         DROP TRIGGER IF EXISTS refuse_holds ON ledger.orders; \
         CREATE TRIGGER refuse_holds BEFORE UPDATE ON ledger.orders FOR EACH ROW \
           WHEN (NEW.order_id = '{id}') EXECUTE FUNCTION ledger.refuse_holds();"
    ))
    .execute(&pool)
    .await
    .unwrap();
    let saving = {
        let ledger = ledger.clone();
        tokio::spawn(async move { ledger_restore::save_holds(&ledger, &rows).await })
    };
    tokio::time::sleep(Duration::from_millis(1_500)).await;
    assert!(
        !saving.is_finished(),
        "the boot went on while its holds were not in the ledger"
    );

    sqlx::raw_sql(
        "DROP TRIGGER refuse_holds ON ledger.orders; DROP FUNCTION ledger.refuse_holds();",
    )
    .execute(&pool)
    .await
    .unwrap();
    tokio::time::timeout(WAIT, saving)
        .await
        .expect("written once the ledger takes it")
        .unwrap();
    let stored: serde_json::Value =
        sqlx::query_scalar("SELECT bindings FROM ledger.orders WHERE order_id = $1")
            .bind(id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(stored, bindings);
}

/// Whether a restart from `snapshot` asks again to withdraw `order`.
fn asks_again(snapshot: &probe_fleet_server::persist::FleetPersistSnapshot, order: &str) -> bool {
    let mut asked = snapshot.withdrawals.iter();
    asked.any(|request| request.external_id == order)
}

/// A withdrawal the fleet acknowledged is in the ledger: a fleet that stops before
/// a tick carries it out leaves it to the next one, which withdraws the order. One
/// a tick already carried out is not asked again, so an order it put on hold stays
/// for a person.
#[tokio::test]
async fn a_withdrawal_acknowledged_before_a_restart_is_carried_out_after_it() {
    use probe_proto::order::CancelOrderRequest;

    let _serial = SERIAL.lock().await;
    let Some((_, pool)) = clean_ledger().await else {
        return;
    };
    let ledger = Ledger::from_pool(pool.clone());
    let host_a = QueuedHost::new("order-sim", HostSystem::Simulator);
    let grpc_a = OrderGrpc::new(host_a.clone(), Intake::Ledger(ledger.clone()));
    let (waiting, carried_out) = (external_id(PREFIX), external_id(PREFIX));
    for ext in [&waiting, &carried_out] {
        let receipt = grpc_a
            .submit_order(Request::new(transport(ext, "B")))
            .await
            .unwrap()
            .into_inner();
        assert!(receipt.success, "{}", receipt.error_message);
        let answer = grpc_a
            .cancel_order(Request::new(CancelOrderRequest {
                envelope: None,
                external_id: ext.clone(),
            }))
            .await
            .unwrap()
            .into_inner();
        assert!(answer.accepted);
    }
    // A tick of fleet A carried out the second withdrawal and reported it.
    sqlx::query(
        "INSERT INTO ledger.order_events (order_id, kind, body, upstream_sent_at) \
         SELECT order_id, 'OrderStatus', jsonb_build_object('end_reason', 'UpstreamCancel'), now() \
           FROM ledger.orders WHERE external_id = $1",
    )
    .bind(&carried_out)
    .execute(&pool)
    .await
    .unwrap();

    // Fleet A stops before a tick of its own. What either restore path reads:
    let (snapshot, _) = ledger_restore::load(&ledger, "simulator").await.unwrap();
    assert_eq!(snapshot.withdrawals, [HostWithdrawal::new(&waiting, "")]);

    // Fleet B boots from the ledger and its first ticks carry the one out.
    let mut host_b = QueuedHost::new("order-sim", HostSystem::Simulator);
    let mut rt_b = runtime(1.0);
    rt_b.set_host(Box::new(host_b.clone()));
    ledger_restore::restore_at_boot(&ledger, &mut rt_b, &mut host_b)
        .await
        .unwrap();
    tokio::time::timeout(WAIT, async {
        while !host_b
            .status_of(&waiting)
            .is_some_and(|r| r.state.is_final())
        {
            rt_b.tick().await;
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .expect("the withdrawn order ends");
    let state = |ext: &str| host_b.status_of(ext).map(|r| r.state);
    assert_eq!(state(&waiting), Some(HostOrderState::Cancelled));
    assert_eq!(
        state(&carried_out),
        Some(HostOrderState::Processing),
        "a withdrawal already carried out is not asked again"
    );
    rt_b.shutdown().await;
}

/// A withdrawal a tick carried out by putting its order on hold leaves no status
/// behind where the site does not tell the upstream of the hold. It is carried
/// out all the same: a restart does not ask it again, and the same request sent
/// again after its answer was lost is answered as carried out, so neither ends
/// the hold a person is to settle. A new request is still taken in.
#[tokio::test]
async fn a_withdrawal_carried_out_into_a_silent_hold_is_not_asked_again() {
    use probe_fleet_server::ledger::Withdrawal;

    let _serial = SERIAL.lock().await;
    let Some((_, pool)) = clean_ledger().await else {
        return;
    };
    let ledger = Ledger::from_pool(pool.clone());
    let left = fleet_a_goes_away(&pool, &ledger).await;
    let withdraw = |message: &'static str| {
        let (ledger, order) = (ledger.clone(), left.under_way.clone());
        async move {
            ledger
                .record_withdrawal("simulator", &order, message)
                .await
                .unwrap()
        }
    };
    assert_eq!(withdraw("m-1").await, Withdrawal::Recorded);
    hold_on_a_laden_robot(&pool, left.under_way_id).await;

    let (snapshot, _) = ledger_restore::load(&ledger, "simulator").await.unwrap();
    assert!(
        !asks_again(&snapshot, &left.under_way),
        "carried out into the hold: {:?}",
        snapshot.withdrawals
    );
    assert_eq!(
        withdraw("m-1").await,
        Withdrawal::Repeated { pending: false },
        "the same request again is carried out"
    );
    assert_eq!(withdraw("m-2").await, Withdrawal::Recorded, "a new request");
}

/// The silent hold of [`a_withdrawal_carried_out_into_a_silent_hold_is_not_asked_again`]
/// sent on by a person to another place: the hold moves from the order's holds
/// to its redirects, and the withdrawal it carried out stays carried out, so a
/// restart does not ask it again to stop the person's redirect.
#[tokio::test]
async fn a_withdrawal_carried_out_into_a_hold_since_sent_on_is_not_asked_again() {
    use probe_fleet_server::ledger::Withdrawal;
    use probe_fleet_server::payload_hold::{Hold, Redirect};

    let _serial = SERIAL.lock().await;
    let Some((_, pool)) = clean_ledger().await else {
        return;
    };
    let ledger = Ledger::from_pool(pool.clone());
    let left = fleet_a_goes_away(&pool, &ledger).await;
    assert_eq!(
        ledger
            .record_withdrawal("simulator", &left.under_way, "m-1")
            .await
            .unwrap(),
        Withdrawal::Recorded
    );
    let (mission, _) = hold_on_a_laden_robot(&pool, left.under_way_id).await;
    let hold: Hold = sqlx::query_scalar::<_, serde_json::Value>(
        "SELECT bindings->'holds'->$2 FROM ledger.orders WHERE order_id = $1",
    )
    .bind(left.under_way_id)
    .bind(mission.to_string())
    .fetch_one(&pool)
    .await
    .map(|v| serde_json::from_value(v).unwrap())
    .unwrap();
    let redirect = Redirect {
        hold,
        place: "A".to_owned(),
        original: Some("B".to_owned()),
        by: None,
        put_away: false,
    };
    sqlx::query(
        "UPDATE ledger.orders SET bindings = jsonb_set(jsonb_set(bindings, '{holds}', '{}'), \
                                                      '{redirects}', $2) \
          WHERE order_id = $1",
    )
    .bind(left.under_way_id)
    .bind(serde_json::json!({ mission.to_string(): redirect }))
    .execute(&pool)
    .await
    .unwrap();

    let (snapshot, _) = ledger_restore::load(&ledger, "simulator").await.unwrap();
    assert!(
        !asks_again(&snapshot, &left.under_way),
        "carried out into the hold it was sent on from: {:?}",
        snapshot.withdrawals
    );
    assert_eq!(
        ledger
            .record_withdrawal("simulator", &left.under_way, "m-1")
            .await
            .unwrap(),
        Withdrawal::Repeated { pending: false },
        "the same request again is carried out"
    );
}

/// The redirect of [`a_withdrawal_carried_out_into_a_hold_since_sent_on_is_not_asked_again`]
/// stopped again on the way: the mission is held anew for the failed task, the
/// redirect gone, and the hold still ends as the withdrawal it carried out. The
/// withdrawal stays carried out, so a restart does not ask it again to end the
/// new hold without a person.
#[tokio::test]
async fn a_withdrawal_carried_out_stays_so_once_its_redirect_is_held_again() {
    use probe_fleet_server::ledger::Withdrawal;
    use probe_fleet_server::payload_hold::{EndReason, Hold};

    let _serial = SERIAL.lock().await;
    let Some((_, pool)) = clean_ledger().await else {
        return;
    };
    let ledger = Ledger::from_pool(pool.clone());
    let left = fleet_a_goes_away(&pool, &ledger).await;
    assert_eq!(
        ledger
            .record_withdrawal("simulator", &left.under_way, "m-1")
            .await
            .unwrap(),
        Withdrawal::Recorded
    );
    let (mission, _) = hold_on_a_laden_robot(&pool, left.under_way_id).await;
    let mut hold: Hold = sqlx::query_scalar::<_, serde_json::Value>(
        "SELECT bindings->'holds'->$2 FROM ledger.orders WHERE order_id = $1",
    )
    .bind(left.under_way_id)
    .bind(mission.to_string())
    .fetch_one(&pool)
    .await
    .map(|v| serde_json::from_value(v).unwrap())
    .unwrap();
    hold.cause = EndReason::TaskFailed;
    sqlx::query(
        "UPDATE ledger.orders SET bindings = jsonb_set(jsonb_set(bindings, '{holds}', $2), \
                                                      '{redirects}', '{}') \
          WHERE order_id = $1",
    )
    .bind(left.under_way_id)
    .bind(serde_json::json!({ mission.to_string(): hold }))
    .execute(&pool)
    .await
    .unwrap();

    let (snapshot, _) = ledger_restore::load(&ledger, "simulator").await.unwrap();
    assert!(
        !asks_again(&snapshot, &left.under_way),
        "carried out into the hold its redirect is held again under: {:?}",
        snapshot.withdrawals
    );
    assert_eq!(
        ledger
            .record_withdrawal("simulator", &left.under_way, "m-1")
            .await
            .unwrap(),
        Withdrawal::Repeated { pending: false },
        "the same request again is carried out"
    );
}

/// A withdrawal a restore hands to the tick counts as handed in for the run: the
/// same request sent again after its answer was lost, before the hold the tick
/// puts on reaches the ledger, is not handed in a second time to end that hold.
/// A new request is.
#[tokio::test]
async fn a_restored_withdrawal_is_not_handed_in_again_by_its_resend() {
    use probe_host_interface::HostInterfacePort as _;

    let _serial = SERIAL.lock().await;
    let Some((_, pool)) = clean_ledger().await else {
        return;
    };
    let ledger = Ledger::from_pool(pool.clone());
    let left = fleet_a_goes_away(&pool, &ledger).await;
    ledger
        .record_withdrawal("simulator", &left.under_way, "m-1")
        .await
        .unwrap();
    let mut host = QueuedHost::new("order-sim", HostSystem::Simulator);
    let mut rt = runtime(1.0);
    rt.set_host(Box::new(host.clone()));
    ledger_restore::restore_at_boot(&ledger, &mut rt, &mut host)
        .await
        .unwrap();
    host.cancel_request(&left.under_way, "m-1");
    host.cancel_request(&left.under_way, "m-2");
    assert_eq!(
        host.poll_cancellations().unwrap(),
        [HostWithdrawal::new(&left.under_way, "m-2")],
        "only the new request"
    );
    rt.shutdown().await;
}

/// A person has the one order held go on. Returns the robot that does.
async fn a_person_has_it_go_on(fleet: &probe_fleet_server::serve::FleetServerHandle) -> Uuid {
    use probe_fleet_server::serve::ServerCommand;

    let (reply, held) = tokio::sync::oneshot::channel();
    let ask = ServerCommand::HeldMissions { reply };
    fleet.commands.send(ask).await.unwrap();
    let held = held.await.unwrap();
    let (reply, resumed) = tokio::sync::oneshot::channel();
    let ask = ServerCommand::ResumeHeld {
        mission_id: held[0].mission_id.parse().unwrap(),
        found: None,
        record: None,
        reply,
    };
    fleet.commands.send(ask).await.unwrap();
    resumed.await.unwrap().unwrap().result
}

/// Takes `order` under way with a slow robot and waits until its payload is aboard. Returns
/// its ledger id.
async fn load_a_robot(pool: &PgPool, host: &QueuedHost, grpc: &OrderGrpc, order: &str) -> Uuid {
    let receipt = grpc.submit_order(Request::new(transport(order, "B"))).await;
    assert!(receipt.unwrap().into_inner().success);
    wait_until("the order to be taken in", || {
        host.status_of(order).is_some()
    })
    .await;
    let order_id = host.status_of(order).unwrap().order_id;
    wait_for_row(
        pool,
        "the robot to drive with the payload",
        "SELECT COALESCE((SELECT count(*) = 1 FROM ledger.orders o, \
                                 jsonb_path_query(o.missions, '$[*].dag.tasks[*].state') s \
                           WHERE o.order_id = $1 AND s = '\"InProgress\"' \
                             AND o.missions @? '$[*].dag.tasks[*] ? (@.state == \"Completed\")'), \
                         false)",
        order_id,
    )
    .await;
    order_id
}

/// The withdrawals of an order whose payload is aboard that a fleet refused are over: the one
/// started next judges none of them again, with a message id or without, and tells the
/// upstream of the last refusal beside where the order stands. One no tick had judged stands
/// after the restart, and is refused then.
#[tokio::test]
async fn a_refused_withdrawal_is_not_judged_again_after_a_restart() {
    use probe_fleet_server::ledger::Withdrawal;
    use probe_proto::common::MessageEnvelope;
    use probe_proto::order::{CancelOrderRequest, CancelRefusalReason};

    let _serial = SERIAL.lock().await;
    let Some((_, pool)) = clean_ledger().await else {
        return;
    };
    let ledger = Ledger::from_pool(pool.clone());
    let host_a = QueuedHost::new("order-sim", HostSystem::Simulator);
    let (port_a, outbox_a) = ledger_outbox::spawn(&ledger, host_a.clone());
    let mut caps = Capabilities::new();
    caps.add(capability::NAVIGATION);
    let robot = Uuid::new_v4();
    let mut rt_a = runtime_of(robot, 0.2, caps.clone(), 0.0);
    rt_a.set_host(Box::new(port_a));
    first_reports(&rt_a).await;
    let every = Duration::from_millis(50);
    let handle_a = spawn_fleet_loop(rt_a, every, None, None, None, Some(outbox_a));
    let grpc_a = OrderGrpc::new(host_a.clone(), Intake::Ledger(ledger.clone()));
    let order = external_id(PREFIX);
    let order_id = load_a_robot(&pool, &host_a, &grpc_a, &order).await;

    for message in ["m-1", ""] {
        let envelope = MessageEnvelope {
            message_id: message.to_owned(),
            ..MessageEnvelope::default()
        };
        let request = CancelOrderRequest {
            envelope: Some(envelope),
            external_id: order.clone(),
        };
        let answer = grpc_a.cancel_order(Request::new(request)).await;
        assert!(answer.unwrap().into_inner().accepted);
        wait_until("the refusal", || {
            let refused = host_a.status_of(&order).and_then(|r| r.cancel_refusal);
            refused.is_some_and(|r| r.message_id.unwrap_or_default() == message)
        })
        .await;
    }
    let refusals = "SELECT count(*) FROM ledger.order_events \
                     WHERE order_id = $1 AND kind = 'OrderStatus' AND body ? 'cancel_refusal'";
    let refusals = || async {
        let counted = sqlx::query_scalar::<_, i64>(refusals).bind(order_id);
        counted.fetch_one(&pool).await.unwrap()
    };
    assert_eq!(refusals().await, 2);
    drop(grpc_a);
    drop(handle_a);
    tokio::time::sleep(Duration::from_millis(500)).await;

    let asked_again = || async {
        let (snapshot, _) = ledger_restore::load(&ledger, "simulator").await.unwrap();
        let mut asked = snapshot.withdrawals;
        asked.retain(|request| request.external_id == order);
        asked
    };
    assert_eq!(asked_again().await, []);
    let withdraw = |message| ledger.record_withdrawal("simulator", &order, message);
    let repeated = |pending| Withdrawal::Repeated { pending };
    assert_eq!(withdraw("m-1").await.unwrap(), repeated(false));
    assert_eq!(withdraw("m-2").await.unwrap(), Withdrawal::Recorded);
    assert_eq!(withdraw("m-2").await.unwrap(), repeated(true));
    assert_eq!(asked_again().await, [HostWithdrawal::new(&order, "m-2")]);

    // A status since says nothing of a refusal; the answer to where the order stands does.
    let plain = OrderStatusReport::new(&order, order_id, HostOrderState::Processing, 1);
    sqlx::query(
        "INSERT INTO ledger.order_events (order_id, kind, body, upstream_sent_at) \
         VALUES ($1, 'OrderStatus', $2, now())",
    )
    .bind(order_id)
    .bind(serde_json::to_value(&plain).unwrap())
    .execute(&pool)
    .await
    .unwrap();
    let mut host_b = QueuedHost::new("order-sim", HostSystem::Simulator);
    let grpc_b = OrderGrpc::new(host_b.clone(), Intake::Ledger(ledger.clone()));
    let request = GetOrderStatusRequest {
        envelope: None,
        order_id: order.clone(),
    };
    let told = grpc_b.get_order_status(Request::new(request)).await;
    let refused = told.unwrap().into_inner().cancel_refusal.expect("refused");
    assert_eq!(refused.message_id, "");
    assert_eq!(
        refused.reason(),
        CancelRefusalReason::CancelRefusalPayloadAboard
    );

    let (port_b, outbox_b) = ledger_outbox::spawn(&ledger, host_b.clone());
    let mut rt_b = runtime_of(robot, 0.2, caps, 5.0);
    rt_b.set_host(Box::new(port_b));
    ledger_restore::restore_at_boot(&ledger, &mut rt_b, &mut host_b)
        .await
        .unwrap();
    assert!(host_b.status_of(&order).unwrap().cancel_refusal.is_some());
    let handle_b = spawn_fleet_loop(rt_b, every, None, None, None, Some(outbox_b));
    wait_until("the one not judged to be refused", || {
        let refused = host_b.status_of(&order).and_then(|r| r.cancel_refusal);
        refused.is_some_and(|r| r.message_id.as_deref() == Some("m-2"))
    })
    .await;
    assert_eq!(refusals().await, 3, "and none but that");
    assert_eq!(asked_again().await, []);
    drop(handle_b);
}

/// A changed destination is in the ledger by the time the upstream is told that it is, and the
/// fleet started next goes by it. The request sent again there is answered as before and undoes
/// nothing. Where the order was to go first stays
/// in its history.
#[tokio::test]
async fn a_changed_destination_is_written_before_it_is_answered_and_outlives_the_fleet() {
    use probe_proto::common::MessageEnvelope;
    use probe_proto::order::{ChangeOrderDestinationRequest, DestinationRefusal};

    let _serial = SERIAL.lock().await;
    let Some((_, pool)) = clean_ledger().await else {
        return;
    };
    let ledger = Ledger::from_pool(pool.clone());
    let request = |order: &str, to: &str, message: &str| {
        let envelope = MessageEnvelope {
            message_id: message.to_owned(),
            ..MessageEnvelope::default()
        };
        Request::new(ChangeOrderDestinationRequest {
            envelope: Some(envelope),
            external_id: order.to_owned(),
            destination: to.to_owned(),
        })
    };
    let every = Duration::from_millis(50);
    let mut caps = Capabilities::new();
    caps.add(capability::NAVIGATION);
    let robot = Uuid::new_v4();
    let host_a = QueuedHost::new("order-sim", HostSystem::Simulator);
    let (port_a, outbox_a) = ledger_outbox::spawn(&ledger, host_a.clone());
    let mut rt_a = runtime_of(robot, 0.2, caps.clone(), 0.0);
    rt_a.set_host(Box::new(port_a));
    first_reports(&rt_a).await;
    let handle_a = spawn_fleet_loop(rt_a, every, None, None, None, Some(outbox_a));
    let grpc_a = OrderGrpc::new(host_a.clone(), Intake::Ledger(ledger.clone()))
        .with_commands(handle_a.commands.clone());
    let order = external_id(PREFIX);
    let order_id = load_a_robot(&pool, &host_a, &grpc_a, &order).await;

    for (of, to, why) in [
        (&external_id(PREFIX), "M", DestinationRefusal::UnknownOrder),
        (&order, "nowhere", DestinationRefusal::Unavailable),
    ] {
        let answer = grpc_a.change_order_destination(request(of, to, "m-0"));
        let answer = answer.await.unwrap().into_inner();
        assert!(!answer.accepted);
        assert_eq!(answer.refusal(), why);
    }
    let answer = grpc_a.change_order_destination(request(&order, "M", "m-1"));
    assert!(answer.await.unwrap().into_inner().accepted);
    let written = |sql| {
        let read = sqlx::query_scalar::<_, serde_json::Value>(sql).bind(order_id);
        async { read.fetch_one(&pool).await.unwrap() }
    };
    let event = "SELECT body FROM ledger.order_events \
                  WHERE order_id = $1 AND kind = 'DestinationChanged'";
    let changed = serde_json::json!({"from": "B", "to": "M", "resumed_robot_id": null});
    assert_eq!(written(event).await, changed);
    let row = "SELECT jsonb_build_array(record->'destination_changed_from', \
                                        record->'order'->'spec'->'destination') \
                 FROM ledger.orders WHERE order_id = $1";
    assert_eq!(written(row).await, serde_json::json!(["B", "M"]));
    let received = "SELECT body FROM ledger.order_events \
                     WHERE order_id = $1 AND kind = 'OrderReceived'";
    assert!(written(received).await.to_string().contains("\"B\""));
    drop(grpc_a);
    drop(handle_a);
    tokio::time::sleep(Duration::from_millis(500)).await;

    let mut host_b = QueuedHost::new("order-sim", HostSystem::Simulator);
    let (port_b, outbox_b) = ledger_outbox::spawn(&ledger, host_b.clone());
    let mut rt_b = runtime_of(robot, 8.0, caps.clone(), 5.0);
    rt_b.set_host(Box::new(port_b));
    // The robot of this fleet knows nothing of its work: it is held, the payload aboard.
    rt_b.set_claim_window_ms(1_000);
    ledger_restore::restore_at_boot(&ledger, &mut rt_b, &mut host_b)
        .await
        .unwrap();
    let goes = rt_b.orders()[0].order().spec().destination();
    assert_eq!(goes, Some("M"));
    let handle_b = spawn_fleet_loop(rt_b, every, None, None, None, Some(outbox_b));
    let grpc_b = OrderGrpc::new(host_b.clone(), Intake::Ledger(ledger.clone()))
        .with_commands(handle_b.commands.clone());
    let again = grpc_b.change_order_destination(request(&order, "B", "m-1"));
    assert!(again.await.unwrap().into_inner().accepted);
    assert_eq!(written(event).await, changed, "nothing more was changed");
    wait_for_row(
        &pool,
        "the hold",
        "SELECT bindings->'holds' <> '{}'::jsonb FROM ledger.orders WHERE order_id = $1",
        order_id,
    )
    .await;
    // Held for its robot, it takes the change and stands until a person has it go on.
    let on = grpc_b.change_order_destination(request(&order, "B", "m-2"));
    assert!(on.await.unwrap().into_inner().accepted);
    let last = "SELECT body FROM ledger.order_events WHERE order_id = $1 \
                   AND kind = 'DestinationChanged' ORDER BY seq DESC LIMIT 1";
    let changed = serde_json::json!({"from": "M", "to": "B", "resumed_robot_id": null});
    assert_eq!(written(last).await, changed);
    assert_eq!(a_person_has_it_go_on(&handle_b).await, robot);
    wait_until("the order to end", || {
        let told = host_b.status_of(&order);
        told.is_some_and(|told| told.state == HostOrderState::Completed)
    })
    .await;
    let after = grpc_b.change_order_destination(request(&order, "M", "m-3"));
    let refusal = after.await.unwrap().into_inner().refusal();
    assert_eq!(refusal, DestinationRefusal::Ended);
    drop(handle_b);
}

/// An order whose robot was held to wait, its withdrawal refused, is held for the upstream's
/// cancel, and that answers no request but the one refused: one made since, that no tick
/// judged, stands after a restart.
#[tokio::test]
async fn a_withdrawal_made_after_a_refused_one_held_the_order_stands_after_a_restart() {
    use probe_fleet_server::ledger::Withdrawal;

    let _serial = SERIAL.lock().await;
    let Some((_, pool)) = clean_ledger().await else {
        return;
    };
    let ledger = Ledger::from_pool(pool.clone());
    let left = fleet_a_goes_away(&pool, &ledger).await;
    let withdraw = |message| ledger.record_withdrawal("simulator", &left.under_way, message);
    assert_eq!(withdraw("m-1").await.unwrap(), Withdrawal::Recorded);
    assert_eq!(withdraw("m-2").await.unwrap(), Withdrawal::Recorded);
    let (mission, _) = hold_on_a_laden_robot(&pool, left.under_way_id).await;
    sqlx::query(
        "UPDATE ledger.orders SET bindings = \
                jsonb_set(bindings, ARRAY['holds', $2, 'outcome'], '{\"kind\": \"mission_failed\"}') \
          WHERE order_id = $1",
    )
    .bind(left.under_way_id)
    .bind(mission.to_string())
    .execute(&pool)
    .await
    .unwrap();
    // The answer to the first, and that the order is held, as a site that has the upstream
    // hear of holds tells it.
    for body in [
        serde_json::json!({"state": "Processing", "cancel_refusal": {"message_id": "m-1", "reason": "PayloadAboard"}}),
        serde_json::json!({"state": "Exception", "end_reason": "UpstreamCancel"}),
    ] {
        sqlx::query(
            "INSERT INTO ledger.order_events (order_id, kind, body, upstream_sent_at) \
             VALUES ($1, 'OrderStatus', $2, now())",
        )
        .bind(left.under_way_id)
        .bind(body)
        .execute(&pool)
        .await
        .unwrap();
    }
    let (snapshot, _) = ledger_restore::load(&ledger, "simulator").await.unwrap();
    let mut asked = snapshot.withdrawals;
    asked.retain(|request| request.external_id == left.under_way);
    assert_eq!(asked, [HostWithdrawal::new(&left.under_way, "m-2")]);
    for (message, pending) in [("m-1", false), ("m-2", true)] {
        let again = withdraw(message).await.unwrap();
        assert_eq!(again, Withdrawal::Repeated { pending }, "{message}");
    }
}

/// A late restore whose read of the unfinished orders does not come back, as
/// while another session holds the orders table, stands as the restore alarm
/// once past its grace though no error ever came: intake stays closed all that
/// time. It clears once the read comes back and the restore goes through.
#[tokio::test]
async fn a_late_restore_whose_read_hangs_stands_as_the_restore_alarm() {
    a_late_restore_held_by_a_lock_on("ledger.orders").await;
}

/// [`a_late_restore_whose_read_hangs_stands_as_the_restore_alarm`] with the
/// run's own record held up instead: the restore has not begun its read, and
/// intake is as closed.
#[tokio::test]
async fn a_late_restore_whose_run_record_hangs_stands_as_the_restore_alarm() {
    a_late_restore_held_by_a_lock_on("ledger.fleet_runs").await;
}

/// A late restore while another session holds `table`: it stands as the
/// restore alarm once past its grace, and clears once the lock goes and the
/// restore goes through.
async fn a_late_restore_held_by_a_lock_on(table: &str) {
    use probe_fleet_server::ledger_restore::RESTORE_STALLED_CODE;
    use probe_fleet_server::serve::ServerCommand;

    let _serial = SERIAL.lock().await;
    let Some((_, pool)) = clean_ledger().await else {
        return;
    };
    let ledger = Ledger::from_pool(pool.clone());
    let mut lock = pool.begin().await.unwrap();
    sqlx::query(&format!("LOCK TABLE {table} IN ACCESS EXCLUSIVE MODE"))
        .execute(&mut *lock)
        .await
        .unwrap();
    let (_connected_tx, connected) = tokio::sync::watch::channel(Some(ledger.clone()));
    let (open, opened) = tokio::sync::watch::channel(None);
    let (commands, mut loop_side) = tokio::sync::mpsc::channel(64);
    let host = QueuedHost::new("order-sim", HostSystem::Simulator);
    let restore = tokio::spawn(ledger_restore::restore_then_open(
        connected,
        open,
        commands,
        host,
        Uuid::new_v4(),
    ));
    tokio::time::timeout(Duration::from_secs(45), async {
        loop {
            match loop_side.recv().await {
                Some(ServerCommand::FleetCondition {
                    code,
                    text: Some(_),
                }) if code == RESTORE_STALLED_CODE => break,
                Some(_) => {}
                None => panic!("the restore ended"),
            }
        }
    })
    .await
    .expect("the hung restore stands as the restore alarm");

    lock.rollback().await.unwrap();
    tokio::time::timeout(Duration::from_secs(20), async {
        loop {
            match loop_side.recv().await {
                Some(ServerCommand::Restore { reply, .. }) => {
                    let _ = reply.send(());
                }
                Some(ServerCommand::FleetCondition { code, text: None })
                    if code == RESTORE_STALLED_CODE =>
                {
                    break;
                }
                Some(_) => {}
                None => panic!("the restore ended"),
            }
        }
    })
    .await
    .expect("the alarm clears once the restore goes through");
    assert!(restore.await.unwrap().is_some(), "restored");
    assert!(opened.borrow().is_some(), "intake opens");
}

/// Work given out again is so for the next run of the fleet too, read back from the database:
/// how often and why, and that its only robot waits before it has the work again.
#[tokio::test]
async fn work_given_out_again_is_read_back() {
    let _serial = SERIAL.lock().await;
    let Some((_, pool)) = clean_ledger().await else {
        return;
    };
    let ledger = Ledger::from_pool(pool);
    let robot = Uuid::new_v4();
    let caps = || {
        let mut caps = Capabilities::new();
        caps.add(capability::NAVIGATION);
        caps
    };
    let host = QueuedHost::new("order-sim", HostSystem::Simulator);
    let (port, mut outbox) = ledger_outbox::spawn(&ledger, host.clone());
    let mut rt = runtime_of(robot, 0.05, caps(), 0.0);
    rt.set_host(Box::new(port));
    let name = external_id(PREFIX);
    let given = |rt: &FleetRuntime| {
        let mut orders = rt.orders().iter();
        let order = orders.find(|r| r.external_id() == name)?;
        rt.given_again(order)
    };

    let mut stopped = false;
    for at in 0..100 {
        if at == 5 {
            host.submit(HostOrder::new(&name, "B", "A", "tote"));
        }
        let sent = rt.tick_gated(Some(&mut outbox)).await.dispatched;
        if sent > 0 {
            stopped = rt
                .interrupt_robot(robot, probe_fleet_interface::Interrupt::EmergencyStop)
                .await;
        }
        if given(&rt).is_some() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(stopped, "it was on its way");
    let before = given(&rt).expect("given out again");
    assert_eq!((before.times, before.robot_id), (1, robot));
    assert_eq!(before.reason, "emergency_stop");
    let offer = rt.ledger_offer(|stamps| outbox.wants(stamps));
    outbox.settle_stamped(offer, WAIT).await;
    rt.shutdown().await;
    outbox.closed().await;

    let (snapshot, _) = ledger_restore::load(&ledger, "simulator").await.unwrap();
    let mut rt = runtime_of(robot, 8.0, caps(), 0.0);
    rt.restore(snapshot);
    assert_eq!(given(&rt).as_ref(), Some(&before));
    let mut sent_at = None;
    for at in 0..200 {
        if rt.tick().await.dispatched > 0 {
            sent_at = Some(at);
            break;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    let sent_at = sent_at.expect("the work goes out again");
    // 30 s of the fleet's clock, 200 ms a tick.
    assert!(sent_at >= 140, "it waits first: {sent_at}");
    rt.shutdown().await;
}

/// The tasks of recently finished orders come back at a restore, those that others took the
/// place of among them, so a robot still on one is told to stop rather than taken for a
/// stranger.
#[tokio::test]
async fn the_tasks_of_recently_finished_orders_are_read_back() {
    let _serial = SERIAL.lock().await;
    let Some((_, pool)) = clean_ledger().await else {
        return;
    };
    let [task, replaced, never_replaced] = [(); 3].map(|()| Uuid::new_v4());
    let tasks = serde_json::json!([
        { "id": task, "instead_of": [replaced] },
        { "id": never_replaced },
    ]);
    sqlx::query(
        "INSERT INTO ledger.orders \
             (order_id, host_system, external_id, source, state, record, missions, finished_at) \
         VALUES ($1, 'simulator', $2, 'order_simulator', 'cancelled', '{}', $3, now())",
    )
    .bind(Uuid::new_v4())
    .bind(external_id(PREFIX))
    .bind(serde_json::json!([{ "id": Uuid::new_v4(), "dag": { "tasks": tasks } }]))
    .execute(&pool)
    .await
    .unwrap();
    let ledger = Ledger::from_pool(pool);
    let ended = ledger
        .recently_ended_tasks(Duration::from_hours(1), 4096)
        .await
        .unwrap();
    for id in [task, replaced, never_replaced] {
        assert!(ended.contains(&id), "{id} of {ended:?}");
    }
    let (snapshot, _) = ledger_restore::load(&ledger, "simulator").await.unwrap();
    assert!(
        snapshot.ended_tasks.contains(&task),
        "either restore path brings them back: {:?}",
        snapshot.ended_tasks
    );
}

/// What the fleet decided about a robot that no report brings back is written
/// with the tick that held it, deleted once the fleet no longer holds it, and
/// read back by a restore.
#[tokio::test]
async fn the_fleet_state_is_written_with_its_tick_and_read_back() {
    use probe_fleet_server::fleet_core::LedgerOffer;
    use probe_fleet_server::persist::FleetStateRow;

    let _serial = SERIAL.lock().await;
    let Some((_, pool)) = clean_ledger().await else {
        return;
    };
    let ledger = Ledger::from_pool(pool.clone());
    let host = QueuedHost::new("order-sim", HostSystem::Simulator);
    let (_port, mut outbox) = ledger_outbox::spawn(&ledger, host);
    let robot = Uuid::new_v4();
    let row = |body: serde_json::Value| FleetStateRow {
        robot_id: robot,
        kind: "own_move".to_owned(),
        body,
    };
    let offer = |state: Vec<FleetStateRow>| LedgerOffer {
        fleet_state: Some(state),
        ..LedgerOffer::default()
    };
    let stored = || async {
        sqlx::query_scalar::<_, serde_json::Value>(
            "SELECT body FROM ledger.fleet_state WHERE robot_id = $1",
        )
        .bind(robot)
        .fetch_optional(&pool)
        .await
        .unwrap()
    };

    let first = serde_json::json!({ "wait": { "node": "W1" } });
    outbox
        .settle_stamped(offer(vec![row(first.clone())]), WAIT)
        .await;
    assert_eq!(stored().await, Some(first.clone()));
    let (snapshot, _) = ledger_restore::load(&ledger, "simulator").await.unwrap();
    assert!(
        snapshot
            .fleet_state
            .iter()
            .any(|r| r.robot_id == robot && r.body == first),
        "{:?}",
        snapshot.fleet_state
    );

    let second = serde_json::json!({ "wait": { "node": "W2" } });
    outbox
        .settle_stamped(offer(vec![row(second.clone())]), WAIT)
        .await;
    assert_eq!(stored().await, Some(second));

    outbox.settle_stamped(offer(Vec::new()), WAIT).await;
    assert_eq!(stored().await, None, "deleted once no longer held");
}

/// A NUL in what a robot said is no text to the database: its words are written without it,
/// and neither its own order nor another robot's waits for them.
#[tokio::test]
async fn a_nul_in_a_robots_words_holds_nothing_back() {
    use probe_fleet_server::fleet_core::{LedgerOffer, OrderLedgerRow};
    use probe_fleet_server::order::{OrderSource, OrderState};
    use probe_fleet_server::persist::FleetStateRow;

    let _serial = SERIAL.lock().await;
    let Some((_, pool)) = clean_ledger().await else {
        return;
    };
    let ledger = Ledger::from_pool(pool.clone());
    let host = QueuedHost::new("order-sim", HostSystem::Simulator);
    let (_port, mut outbox) = ledger_outbox::spawn(&ledger, host);
    let row = |missions: serde_json::Value| OrderLedgerRow {
        order_id: Uuid::new_v4(),
        external_id: external_id(PREFIX),
        source: OrderSource::OrderSimulator,
        state: OrderState::Processing,
        cancel_kind: None,
        record: serde_json::json!({}),
        missions,
        bindings: serde_json::json!({}),
        moves: Vec::new(),
    };
    let refused = row(serde_json::json!([{ "refused": { "reason": "no\0 room\0" } }]));
    let robot = Uuid::new_v4();
    let place = FleetStateRow {
        robot_id: robot,
        kind: "last_place".to_owned(),
        body: serde_json::json!({ "x": 1.0, "map": "M\0-1" }),
    };
    outbox.offer(vec![refused.clone()]);
    outbox.offer_stamped(LedgerOffer {
        fleet_state: Some(vec![place]),
        ..LedgerOffer::default()
    });
    let mut slowest = Duration::ZERO;
    for _ in 0..6 {
        let began = std::time::Instant::now();
        let another = row(serde_json::json!([]));
        outbox.settle(vec![refused.clone(), another], WAIT).await;
        slowest = slowest.max(began.elapsed());
    }
    let last = outbox.settle(vec![refused.clone()], WAIT).await;
    assert!(
        last.orders.is_empty() && last.robots.is_empty() && slowest < Duration::from_secs(2),
        "not written: {:?} of robots {:?}; another order waited {slowest:?}",
        last.orders,
        last.robots
    );
    let missions: serde_json::Value =
        sqlx::query_scalar("SELECT missions FROM ledger.orders WHERE order_id = $1")
            .bind(refused.order_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(missions[0]["refused"]["reason"], "no room");
    let body: serde_json::Value =
        sqlx::query_scalar("DELETE FROM ledger.fleet_state WHERE robot_id = $1 RETURNING body")
            .bind(robot)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(body["map"], "M-1");
}

/// Fleet B, given a one-second claim window and room for one order by its host,
/// restores on a ledger that holds more of both saved from the console: the robot
/// of the order under way never comes back, and its order still waits long after
/// that second, and the order no tick had taken in is taken beside it.
async fn a_boot_goes_by_the_saved_claim_window_and_order_guard(late: bool) {
    let _serial = SERIAL.lock().await;
    let Some((_, pool)) = clean_ledger().await else {
        return;
    };
    let ledger = Ledger::from_pool(pool.clone());
    let left = fleet_a_goes_away(&pool, &ledger).await;
    sqlx::query("INSERT INTO ledger.fleet_settings (key, value) VALUES ('comms', $1)")
        .bind(serde_json::json!({
            "offline_after_secs": 10,
            "danger_after_mins": 5,
            "restart_claim_secs": 600,
        }))
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO ledger.fleet_settings (key, value) VALUES ('intake', $1)")
        .bind(serde_json::json!({ "max_live_orders": 50 }))
        .execute(&pool)
        .await
        .unwrap();

    let mut host_b = QueuedHost::new("order-sim", HostSystem::Simulator);
    let (open, gate) = watch::channel(None);
    let (port_b, outbox_b) = if late {
        ledger_outbox::spawn_when_connected(gate, host_b.clone())
    } else {
        ledger_outbox::spawn(&ledger, host_b.clone())
    };
    let mut rt_b = runtime(8.0);
    rt_b.set_host(Box::new(port_b));
    rt_b.set_claim_window_ms(1_000);
    rt_b.set_max_live_orders(1);
    if !late {
        ledger_restore::restore_at_boot(&ledger, &mut rt_b, &mut host_b)
            .await
            .expect("restore");
    }
    let handle_b = spawn_fleet_loop(
        rt_b,
        Duration::from_millis(50),
        None,
        None,
        None,
        Some(outbox_b),
    );
    if late {
        ledger_restore::restore_then_open(
            watch::channel(Some(ledger.clone())).1,
            open,
            handle_b.commands.clone(),
            host_b.clone(),
            Uuid::new_v4(),
        )
        .await
        .expect("restored");
    }

    wait_until("the order no tick took in to complete", || {
        host_b
            .status_of(&left.received)
            .is_some_and(|r| r.state == HostOrderState::Completed)
    })
    .await;
    tokio::time::sleep(Duration::from_secs(3)).await;
    assert_ne!(
        host_b.status_of(&left.under_way).map(|r| r.state),
        Some(HostOrderState::Failed),
        "the saved window has not passed"
    );
    // The wait is alive, not lost: shortened while it runs, it ends.
    handle_b.comms.set_restart_claim_ms(1_000);
    wait_until("the unclaimed order to fail", || {
        host_b
            .status_of(&left.under_way)
            .is_some_and(|r| r.state == HostOrderState::Failed)
    })
    .await;
    drop(handle_b);
    sqlx::query("DELETE FROM ledger.fleet_settings")
        .execute(&pool)
        .await
        .unwrap();
}

#[tokio::test]
async fn a_fleet_booting_with_saved_settings_goes_by_them_from_its_first_tick() {
    a_boot_goes_by_the_saved_claim_window_and_order_guard(false).await;
}

#[tokio::test]
async fn a_fleet_reaching_its_ledger_late_goes_by_the_saved_settings() {
    a_boot_goes_by_the_saved_claim_window_and_order_guard(true).await;
}

/// A hold for the upstream's cancel whose payload is another than the order's is that of a
/// withdrawal refused, and answers none made since: read back after a restart, one no tick
/// had judged is judged then. So it is where the payload was sent on from that hold.
#[tokio::test]
async fn a_withdrawal_since_one_was_refused_for_a_wrong_payload_is_asked_again() {
    use probe_fleet_server::payload_hold::{EndReason, HeldOutcome, Hold};

    let _serial = SERIAL.lock().await;
    let Some((_, pool)) = clean_ledger().await else {
        return;
    };
    let ledger = Ledger::from_pool(pool.clone());
    let left = fleet_a_goes_away(&pool, &ledger).await;
    ledger
        .record_withdrawal("simulator", &left.under_way, "m-1")
        .await
        .unwrap();
    let (mission, _) = hold_on_a_laden_robot(&pool, left.under_way_id).await;
    let bindings: serde_json::Value =
        sqlx::query_scalar("SELECT bindings FROM ledger.orders WHERE order_id = $1")
            .bind(left.under_way_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    let mission = mission.to_string();
    let mut hold: Hold = serde_json::from_value(bindings["holds"][&mission].clone()).unwrap();
    assert_eq!(hold.cause, EndReason::UpstreamCancel);
    hold.outcome = HeldOutcome::PayloadMismatch;
    let as_held = serde_json::json!({ mission.clone(): hold });
    let sent_on = serde_json::json!({
        mission: { "hold": hold, "place": "A", "original": null }
    });
    let none = serde_json::json!({});
    for (kind, holds, redirects, winding_up) in [
        ("held", &as_held, &none, &none),
        ("sent on by a person", &none, &sent_on, &none),
        ("sent on by the upstream", &none, &none, &as_held),
    ] {
        let mut bindings = bindings.clone();
        bindings["holds"] = holds.clone();
        bindings["redirects"] = redirects.clone();
        bindings["winding_up"] = winding_up.clone();
        sqlx::query("UPDATE ledger.orders SET bindings = $2 WHERE order_id = $1")
            .bind(left.under_way_id)
            .bind(bindings)
            .execute(&pool)
            .await
            .unwrap();
        let (snapshot, _) = ledger_restore::load(&ledger, "simulator").await.unwrap();
        assert!(asks_again(&snapshot, &left.under_way), "{kind}");
    }
}

/// Which payload a person found aboard is on record once, with who said it, and the fleet
/// started next goes by it.
#[tokio::test]
async fn an_entered_payload_id_is_on_record_once_and_outlives_a_restart() {
    use probe_fleet_server::payload_hold::{EndReason, HeldOutcome, Hold};
    use probe_fleet_server::serve::{ActRecord, ServerCommand};

    let _serial = SERIAL.lock().await;
    let Some((_, pool)) = clean_ledger().await else {
        return;
    };
    let ledger = Ledger::from_pool(pool.clone());
    let left = fleet_a_goes_away(&pool, &ledger).await;
    let order_id = left.under_way_id;
    let (mission, robot) = hold_on_a_laden_robot(&pool, order_id).await;

    // As a fleet leaves it whose robot could not read what it picked up.
    let (mut missions, mut bindings): (serde_json::Value, serde_json::Value) =
        sqlx::query_as("SELECT missions, bindings FROM ledger.orders WHERE order_id = $1")
            .bind(order_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    let pick = &mut missions[0]["dag"]["tasks"][0];
    pick["task_type"] = "pick".into();
    pick["state"] = "Completed".into();
    let pick = pick["id"].clone();
    missions[0]["scans"] = serde_json::json!([
        { "task_id": pick, "attempt": 1, "tries": 3, "robot_id": robot, "at_ms": 1 }
    ]);
    let row = &mut bindings["holds"][mission.to_string()];
    let mut hold: Hold = serde_json::from_value(row.clone()).unwrap();
    (hold.cause, hold.outcome) = (EndReason::PayloadUnread, HeldOutcome::MissionFailed);
    hold.unread = true;
    *row = serde_json::to_value(&hold).unwrap();
    sqlx::query("UPDATE ledger.orders SET missions = $2, bindings = $3 WHERE order_id = $1")
        .bind(order_id)
        .bind(missions)
        .bind(bindings)
        .execute(&pool)
        .await
        .unwrap();

    for repeated in [false, true] {
        let mut host = QueuedHost::new("order-sim", HostSystem::Simulator);
        let (port, outbox) = ledger_outbox::spawn(&ledger, host.clone());
        let mut caps = Capabilities::new();
        caps.add(capability::NAVIGATION);
        let mut rt = runtime_of(robot, 8.0, caps, 0.0);
        rt.set_host(Box::new(port));
        ledger_restore::restore_at_boot(&ledger, &mut rt, &mut host)
            .await
            .expect("restore");
        let kept = rt.missions()[0].confirmed().map(|c| c.payload_id.clone());
        assert_eq!(kept.as_deref(), repeated.then_some("C-OTHER"));
        let hold = rt.held().values().next().expect("held");
        let wrong = hold.outcome == HeldOutcome::PayloadMismatch;
        assert_eq!((hold.unread, wrong), (!repeated, repeated));

        let every = Duration::from_millis(50);
        let fleet = spawn_fleet_loop(rt, every, None, None, None, Some(outbox));
        let (reply, entered) = tokio::sync::oneshot::channel();
        let (done, recorded) = tokio::sync::oneshot::channel();
        let command = ServerCommand::EnterPayloadId {
            mission_id: mission,
            payload_id: "C-OTHER".to_owned(),
            record: Some(ActRecord {
                actor: Some(probe_fleet_server::ledger::Actor {
                    sub: "person-1".to_owned(),
                    role: "Operator".to_owned(),
                }),
                done,
            }),
            by: "person-1".to_owned(),
            reply,
        };
        fleet.commands.send(command).await.unwrap();
        let entered = entered.await.unwrap().expect("taken").result;
        assert_eq!((entered.repeated, entered.went_on), (repeated, false));
        if !repeated {
            let recorded = tokio::time::timeout(WAIT, recorded).await;
            recorded.expect("in time").expect("recorded");
        }
        drop(fleet);
        tokio::time::sleep(Duration::from_millis(500)).await;
        let acts: Vec<(Option<String>, Option<String>)> = sqlx::query_as(
            "SELECT actor_sub, body->>'payload_id' FROM ledger.order_events \
              WHERE order_id = $1 AND kind = 'PayloadIdEntered'",
        )
        .bind(order_id)
        .fetch_all(&pool)
        .await
        .unwrap();
        let by = Some("person-1".to_owned());
        assert_eq!(acts, [(by, Some("C-OTHER".to_owned()))]);
    }
}

/// A person has the work of a loaded robot held that the site has switched off: who asked is on
/// record before they are answered, and the hold outlives the fleet.
#[tokio::test]
async fn a_hold_a_person_asked_for_is_on_record_and_outlives_a_restart() {
    use probe_fleet_server::overrides::Overrides;
    use probe_fleet_server::payload_hold::EndReason;
    use probe_fleet_server::serve::{ActRecord, ServerCommand};

    let _serial = SERIAL.lock().await;
    let Some((_, pool)) = clean_ledger().await else {
        return;
    };
    let ledger = Ledger::from_pool(pool.clone());
    let host = QueuedHost::new("order-sim", HostSystem::Simulator);
    let (port, outbox) = ledger_outbox::spawn(&ledger, host.clone());
    let mut caps = Capabilities::new();
    caps.add(capability::NAVIGATION);
    let robot = Uuid::new_v4();
    let mut rt = runtime_of(robot, 2.0, caps.clone(), 10.0);
    rt.set_host(Box::new(port));
    first_reports(&rt).await;
    let every = Duration::from_millis(50);
    let fleet = spawn_fleet_loop(rt, every, None, None, None, Some(outbox));
    let grpc = OrderGrpc::new(host.clone(), Intake::Ledger(ledger.clone()));
    let order = external_id(PREFIX);
    let receipt = grpc.submit_order(Request::new(transport(&order, "B")));
    assert!(receipt.await.unwrap().into_inner().success);
    wait_until("the order to be taken in", || {
        host.status_of(&order).is_some()
    })
    .await;
    let order_id = host.status_of(&order).unwrap().order_id;
    let first_leg = "SELECT COALESCE((SELECT missions #>> '{0,dag,tasks,0,state}' = $2 \
                                        FROM ledger.orders WHERE order_id = $1), false)";
    wait_for_row(
        &pool,
        "the robot to drive to the payload",
        &first_leg.replace("$2", "'InProgress'"),
        order_id,
    )
    .await;
    // On its way it goes on, and gets nothing after that.
    let id = robot.to_string();
    let (reply, switched_off) = tokio::sync::oneshot::channel();
    let off = ServerCommand::SetOverrides {
        overrides: Overrides::from_wire([("robot", id.as_str(), false)]),
        generation: 0,
        handover: true,
        reply,
    };
    fleet.commands.send(off).await.unwrap();
    switched_off.await.unwrap();
    wait_for_row(
        &pool,
        "the robot to stand at the payload",
        &first_leg.replace("$2", "'Completed'"),
        order_id,
    )
    .await;

    let mission: String =
        sqlx::query_scalar("SELECT missions #>> '{0,id}' FROM ledger.orders WHERE order_id = $1")
            .bind(order_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    let (reply, answer) = tokio::sync::oneshot::channel();
    let (done, recorded) = tokio::sync::oneshot::channel();
    let ask = ServerCommand::HoldMission {
        mission_id: mission.parse().unwrap(),
        record: Some(ActRecord {
            actor: Some(probe_fleet_server::ledger::Actor {
                sub: "person-1".to_owned(),
                role: "Operator".to_owned(),
            }),
            done,
        }),
        reply,
    };
    fleet.commands.send(ask).await.unwrap();
    assert_eq!(answer.await.unwrap().expect("held").result, robot);
    let recorded = tokio::time::timeout(WAIT, recorded).await;
    recorded.expect("in time").expect("recorded");
    let acts: Vec<(Option<String>, Option<String>)> = sqlx::query_as(
        "SELECT actor_sub, body->>'cause' FROM ledger.order_events \
          WHERE order_id = $1 AND kind = 'PayloadHeld'",
    )
    .bind(order_id)
    .fetch_all(&pool)
    .await
    .unwrap();
    let (by, cause) = ("person-1".to_owned(), "held_by_person".to_owned());
    assert_eq!(acts, [(Some(by), Some(cause))]);
    drop((grpc, fleet));
    tokio::time::sleep(Duration::from_millis(500)).await;

    let mut host = QueuedHost::new("order-sim", HostSystem::Simulator);
    let mut rt = runtime_of(robot, 2.0, caps, 0.0);
    rt.set_host(Box::new(host.clone()));
    ledger_restore::restore_at_boot(&ledger, &mut rt, &mut host)
        .await
        .expect("restore");
    for _ in 0..20 {
        rt.tick().await;
    }
    let hold = rt.held().values().next().expect("held");
    assert_eq!((hold.robot, hold.cause), (robot, EndReason::HeldByPerson));
    rt.shutdown().await;
}

/// What a robot of one slot leaves in the payload ledger, field by field: a robot that
/// names no slots is written as ever, whatever is written of one that does.
#[tokio::test]
async fn a_robot_of_one_slot_leaves_the_payload_rows_it_always_did() {
    let _serial = SERIAL.lock().await;
    let Some((_, pool)) = clean_ledger().await else {
        return;
    };
    let ledger = Ledger::from_pool(pool.clone());
    let robot = Uuid::new_v4();
    let host = QueuedHost::new("order-sim", HostSystem::Simulator);
    let (port, outbox) = ledger_outbox::spawn(&ledger, host.clone());
    let mut caps = Capabilities::new();
    caps.add(capability::NAVIGATION);
    caps.add(capability::LOAD_HANDLING);
    let mut rt = runtime_of(robot, 5.0, caps, 10.0);
    rt.set_host(Box::new(port));
    first_reports(&rt).await;
    let tick = Duration::from_millis(50);
    let fleet = spawn_fleet_loop(rt, tick, None, None, None, Some(outbox));
    let grpc = OrderGrpc::new(host.clone(), Intake::Ledger(ledger));
    let picked = external_id(PREFIX);
    let mut request = transport(&picked, "M");
    request.source_zone_id = "M".to_owned();
    request.steps = vec![probe_proto::order::OrderStep {
        kind: probe_proto::order::StepKind::StepPick as i32,
        target: "M".to_owned(),
    }];
    let taken = grpc.submit_order(Request::new(request)).await.unwrap();
    assert!(taken.into_inner().success);
    wait_until("the pick-only order to complete", || {
        let state = host.status_of(&picked).map(|r| r.state);
        state == Some(HostOrderState::Completed)
    })
    .await;
    let order = host.status_of(&picked).unwrap().order_id;
    let (reply, settled) = tokio::sync::oneshot::channel();
    let (done, recorded) = tokio::sync::oneshot::channel();
    let actor = probe_fleet_server::ledger::Actor {
        sub: "person-1".to_owned(),
        role: "Operator".to_owned(),
    };
    let command = probe_fleet_server::serve::ServerCommand::SettlePayload {
        robot_id: robot,
        slot: None,
        aboard: false,
        record: Some(probe_fleet_server::serve::ActRecord {
            actor: Some(actor),
            done,
        }),
        reply,
    };
    assert!(fleet.commands.try_send(command).is_ok());
    assert!(settled.await.unwrap().is_ok());
    tokio::time::timeout(WAIT, recorded).await.unwrap().unwrap();
    let rows: Vec<serde_json::Value> = sqlx::query_scalar(
        "SELECT to_jsonb(p) - 'id' - 'at' FROM ledger.robot_payload p \
          WHERE robot_id = $1 ORDER BY id",
    )
    .bind(robot)
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(
        rows,
        [
            serde_json::json!({
                "robot_id": robot, "aboard": true, "order_id": order,
                "actor_sub": null, "actor_role": null
            }),
            serde_json::json!({
                "robot_id": robot, "aboard": false, "order_id": null,
                "actor_sub": "person-1", "actor_role": "Operator"
            }),
        ]
    );
    drop(fleet);
}
