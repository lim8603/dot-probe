//! A fleet whose robots all stand still holds a steady heap.
//!
//! Every robot takes its order and then never moves, so each one stands past
//! the drive-stall limit with its alarm raised, and the live orders stay the
//! same from tick to tick. Nothing the fleet keeps should grow then: the bytes
//! still allocated after a long run of such ticks must match those after a
//! short one, within a small allowance for buffers that settle late. The
//! embedded MQTT broker is held to the same: the reports such a robot keeps
//! sending must not pile up in it once the fleet has read them.
//!
//! The count is process-wide, so each test runs its fleet alone: `cargo test`
//! runs the tests of one file on several threads, and a second fleet ticking
//! beside the first would read as its growth. A mutex keeps them apart.

#![allow(clippy::expect_used, clippy::unwrap_used)]
#![cfg(feature = "serve")]

use std::alloc::System;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::time::Duration;

use probe_event_stream::{EventStream, EventStreamError, StreamEvent};
use probe_fleet_interface::capability;
use probe_fleet_interface::types::Capabilities;
use probe_fleet_interface_stub::{StubAdapter, StubAdapterConfig};
use probe_fleet_server::fleet_core::DRIVE_STALLED_CODE;
use probe_fleet_server::host_queue::QueuedHost;
use probe_fleet_server::runtime::FleetRuntime;
use probe_fleet_server::session::RobotSession;
use probe_host_interface::{HostOrder, HostSystem};
use probe_router_astar::AstarRouter;
use probe_scheduler_greedy::GreedyScheduler;
use probe_traffic_basic::BasicTrafficManager;
use probe_world::{Pose, RouteGraph, RouteLink, RouteNode};
use stats_alloc::{INSTRUMENTED_SYSTEM, StatsAlloc};
use tokio::sync::broadcast::error::RecvError;
use uuid::Uuid;

#[global_allocator]
static GLOBAL: &StatsAlloc<System> = &INSTRUMENTED_SYSTEM;

/// One fleet at a time under the process-wide count.
static ALONE: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

const ROBOTS: usize = 10;

/// How far over its lowest the heap still counts as back at it: a buffer or map that
/// reaches its working size a little late, never a per-tick climb. A climb of a few
/// hundred bytes a tick crosses it within [`APART`].
const ALLOWANCE_BYTES: i128 = 64 * 1024;

/// How many samples apart the heap must be found at its lowest.
const APART: usize = 20;

/// How many samples a slow host is given for that.
const MOST_SAMPLES: usize = 120;

/// Bytes allocated and not yet freed, process-wide. A reallocation already
/// moves the allocated or deallocated total by its difference.
fn live_bytes() -> i128 {
    let stats = INSTRUMENTED_SYSTEM.stats();
    i128::try_from(stats.bytes_allocated).unwrap_or(i128::MAX)
        - i128::try_from(stats.bytes_deallocated).unwrap_or(i128::MAX)
}

fn node(id: &str, x: f64) -> RouteNode {
    RouteNode {
        id: id.to_owned(),
        label: None,
        enabled: true,
        position: Pose::new(x, 0.0, 0.0),
        constraints: vec![],
        service_point: false,
        wait_models: Vec::new(),
        arrival_radius: None,
    }
}

fn link(from: &str, to: &str) -> RouteLink {
    RouteLink {
        trajectory: None,
        enabled: true,
        id: format!("{from}-{to}"),
        from: from.to_owned(),
        to: to.to_owned(),
        speed_limit: None,
        cost: None,
        drive: None,
    }
}

/// One line of nodes, two per robot, each robot on its own first node with an
/// order to the second. The robots take their orders and never move.
fn standing_fleet() -> FleetRuntime {
    let names: Vec<String> = (0..ROBOTS * 2).map(|i| format!("N{i}")).collect();
    let nodes: Vec<RouteNode> = names
        .iter()
        .zip((0_u32..).map(|i| f64::from(i) * 10.0))
        .map(|(name, x)| node(name, x))
        .collect();
    let links: Vec<RouteLink> = names
        .windows(2)
        .flat_map(|pair| [link(&pair[0], &pair[1]), link(&pair[1], &pair[0])])
        .collect();
    let graph = RouteGraph::from_nodes_and_links(nodes, &links);
    let mut rt = FleetRuntime::new(
        Box::new(GreedyScheduler::new()),
        Box::new(AstarRouter::new(graph.clone())),
        Box::new(BasicTrafficManager::new()),
    )
    .with_world(graph, Vec::new());
    rt.drive_stall_config()
        .apply_s(
            probe_fleet_server::drive_stall_config::MIN_TIMEOUT_S,
            probe_fleet_server::drive_stall_config::DEFAULT_DANGER_AFTER_S,
        )
        .expect("in range");
    let host = QueuedHost::new("order-sim", HostSystem::Simulator);
    for (r, x) in (0..ROBOTS).zip((0_u32..).map(|i| f64::from(i) * 20.0)) {
        let mut caps = Capabilities::new();
        caps.add(capability::NAVIGATION);
        caps.add(capability::LOAD_HANDLING);
        let robot = StubAdapterConfig::new(Uuid::new_v4(), caps, 7)
            .with_position(x, 0.0, 0.0)
            .with_max_velocity(0.0);
        rt.register_robot(
            RobotSession::new(Box::new(StubAdapter::new(robot)))
                .with_serial_number(format!("SIM-{r:02}")),
        );
        host.submit(HostOrder::new(
            format!("MES-{r}"),
            names[r * 2].clone(),
            names[r * 2 + 1].clone(),
            "tote",
        ));
    }
    rt.set_host(Box::new(host));
    rt
}

/// Waits until every robot has said where it is: the first tick takes the orders, and
/// refuses them where no robot has.
async fn all_heard(rt: &FleetRuntime) {
    let heard = || rt.robot_snapshots().iter().filter(|r| r.localized).count();
    for _ in 0..1_000 {
        if heard() == ROBOTS {
            return;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("{} of {ROBOTS} robots were heard", heard());
}

/// Fails when the lowest of the last third of `samples` stands more than `allowance`
/// bytes above the lowest of the first third.
fn assert_flat(samples: &[i128], allowance: i128) {
    let third = samples.len() / 3;
    let lowest = |part: &[i128]| part.iter().copied().min().expect("samples");
    let grown = lowest(&samples[samples.len() - third..]) - lowest(&samples[..third]);
    assert!(
        grown <= allowance,
        "the heap grew by {grown} bytes while nothing changed: {samples:?}"
    );
}

/// Whether the heap was at its lowest twice, [`APART`] samples or more from each other.
///
/// What the sinks have yet to take stands in their queues, all of them bounded, and counts
/// until it is taken: megabytes, on a host whose sinks fall behind. The heap comes back down
/// from that and not from a climb.
fn comes_back(samples: &[i128]) -> bool {
    let Some(lowest) = samples.iter().min() else {
        return false;
    };
    let low = |bytes: &i128| *bytes <= lowest + ALLOWANCE_BYTES;
    let first = samples.iter().position(low);
    let last = samples.iter().rposition(low);
    first
        .zip(last)
        .is_some_and(|(first, last)| last - first >= APART)
}

/// Samples the heap after each `pass` until it [`comes_back`].
async fn assert_steady(mut pass: impl AsyncFnMut()) {
    let mut samples = Vec::new();
    while !comes_back(&samples) {
        assert!(
            samples.len() < MOST_SAMPLES,
            "the heap does not come back down while nothing changes: {samples:?}"
        );
        pass().await;
        samples.push(live_bytes());
    }
}

/// Queues that fill and drain are no growth; a climb is one, under such queues too.
#[test]
fn a_climb_is_told_from_queues_that_fill_and_drain() {
    const BASE: i128 = 1_360_000;
    let samples = |heap: fn(i128) -> i128| (0..120).map(heap).collect::<Vec<i128>>();
    let queued = |at: i128| (at % 8) * 400_000;

    assert!(comes_back(&samples(|_| BASE)));
    let fills: Vec<i128> = (0..120).map(|at| BASE + queued(at)).collect();
    assert!(comes_back(&fills));
    // Full from the start, and drained late.
    assert!(comes_back(&samples(|at| {
        BASE + if at < 60 { 2_500_000 } else { 0 }
    })));

    // 200 bytes a tick, 25 ticks a sample.
    assert!(!comes_back(&samples(|at| BASE + at * 5_000)));
    let climbs: Vec<i128> = (0..120).map(|at| BASE + at * 5_000 + queued(at)).collect();
    assert!(!comes_back(&climbs));
}

/// A Redis stream stand-in that keeps nothing.
struct Discard;

#[async_trait::async_trait]
impl EventStream for Discard {
    async fn publish(&self, _: &[StreamEvent]) -> Result<(), EventStreamError> {
        Ok(())
    }

    async fn clock_ms(&self) -> Result<u64, EventStreamError> {
        Ok(0)
    }

    async fn read_range(
        &self,
        _: u64,
        _: u64,
        _: u64,
        _: usize,
    ) -> Result<Vec<StreamEvent>, EventStreamError> {
        Ok(Vec::new())
    }
}

/// One pass of the serve loop without a ledger: a tick, and what the sinks
/// would take taken and dropped.
async fn pass(rt: &mut FleetRuntime) {
    rt.tick().await;
    drop(rt.take_payload_marks());
    drop(rt.take_events());
    tokio::time::sleep(Duration::from_millis(1)).await;
}

/// The runtime ticked as the serve loop ticks it without a ledger.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn standing_robots_hold_the_runtime_heap_steady() {
    let _alone = ALONE.lock().await;
    let mut rt = standing_fleet();
    all_heard(&rt).await;
    for _ in 0..200 {
        pass(&mut rt).await;
    }
    let stalled = rt
        .active_alarms()
        .filter(|a| a.code.as_str() == DRIVE_STALLED_CODE)
        .count();
    assert_eq!(stalled, ROBOTS, "every robot stands past the stall limit");
    assert_eq!(rt.orders().len(), ROBOTS, "the orders stay live");
    assert_steady(async || {
        for _ in 0..35 {
            pass(&mut rt).await;
        }
    })
    .await;
    rt.shutdown().await;
}

/// The serve loop with every sink it feeds outside the ledger: the event
/// stream, the rewind recorder, the ops-history index, and a console reading
/// the frames and updates.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn standing_robots_hold_the_serve_loop_heap_steady() {
    let _alone = ALONE.lock().await;
    let dir = std::env::temp_dir().join(format!("steady-heap-{}", Uuid::new_v4()));
    std::fs::create_dir_all(&dir).expect("temp dir");
    let recorder =
        probe_fleet_server::recorder::spawn(probe_fleet_server::recorder::RecorderConfig {
            dir: dir.join("rewind"),
            segment_ms: 300_000,
            retention_ms: Arc::new(AtomicU64::new(3_600_000)),
        })
        .expect("recorder");
    let index = probe_fleet_server::timeline_index::spawn(
        dir.join("ops.sqlite"),
        Arc::new(AtomicU64::new(3_600_000)),
    )
    .expect("index");

    let rt = standing_fleet();
    all_heard(&rt).await;
    let handle = probe_fleet_server::serve::spawn_fleet_loop(
        rt,
        Duration::from_millis(20),
        Some(Arc::new(Discard)),
        Some(recorder),
        Some(index),
        None,
    );
    let mut frames = handle.frames.subscribe();
    let mut updates = handle.updates.subscribe();
    let stalled = Arc::new(AtomicUsize::new(0));
    let seen = Arc::clone(&stalled);
    let console = tokio::spawn(async move {
        loop {
            tokio::select! {
                frame = frames.recv() => if matches!(frame, Err(RecvError::Closed)) { break },
                update = updates.recv() => match update {
                    Ok(update) => seen.store(
                        update.alarms.iter().filter(|a| a.code == DRIVE_STALLED_CODE).count(),
                        Ordering::Relaxed,
                    ),
                    Err(RecvError::Closed) => break,
                    Err(RecvError::Lagged(_)) => {}
                },
            }
        }
    });

    // Past the stall limit, and past the fill of every bounded queue.
    tokio::time::sleep(Duration::from_secs(8)).await;
    assert_eq!(
        stalled.load(Ordering::Relaxed),
        ROBOTS,
        "every robot stands past the stall limit"
    );
    assert_steady(async || tokio::time::sleep(Duration::from_millis(500)).await).await;
    handle.close().await;
    drop(handle);
    let _ = console.await;
    let _ = std::fs::remove_dir_all(&dir);
}

/// The fleet's embedded broker, as `fleet-serve` sets it up, holds a bounded
/// log of a robot's state reports once the fleet has read them: a robot
/// standing still keeps reporting, and those reports must not pile up in the
/// fleet's memory.
#[test]
fn the_embedded_broker_holds_a_bounded_log_of_what_it_delivered() {
    const TOPIC: &str = "/tenants/0/conduit/state";
    /// About the size of one state report.
    const REPORT_BYTES: usize = 1_000;
    let _alone = ALONE.blocking_lock();
    let broker = rumqttd::Broker::new(rumqttd::Config {
        id: 0,
        router: probe_fleet_server::conduit_broker::router_config(),
        ..Default::default()
    });
    let (mut fleet_tx, mut fleet_rx) = broker.link("fleet").expect("fleet link");
    let (mut robot_tx, _robot_rx) = broker.link("robot").expect("robot link");
    fleet_tx.subscribe(TOPIC).expect("subscribe");

    // Each report is read by the fleet before the next goes out.
    let mut report = |count: usize| {
        for _ in 0..count {
            robot_tx
                .publish(TOPIC, vec![0_u8; REPORT_BYTES])
                .expect("publish");
            loop {
                match fleet_rx.recv().expect("the broker runs") {
                    Some(rumqttd::Notification::Forward(_)) => break,
                    Some(rumqttd::Notification::Unschedule) => {
                        fleet_rx.ready().expect("the broker runs");
                    }
                    _ => {}
                }
            }
        }
    };
    report(2_000);
    let mut samples = Vec::new();
    for _ in 0..5 {
        report(4_000);
        samples.push(live_bytes());
    }
    // The log rises and falls as its segments roll over, so the samples swing
    // by up to a segment. A megabyte a robot is what a fleet of a few hundred
    // robots can afford to keep of their reports; the samples span 16 MB of
    // reports, so a log that keeps them all crosses it at the first sample.
    assert_flat(&samples, 1024 * 1024);
}
