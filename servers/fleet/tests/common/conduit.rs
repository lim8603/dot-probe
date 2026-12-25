//! What the suites that put conduit robots on the fleet's own broker share.

use std::time::{Duration, Instant};

use probe_fleet_interface::types::capability;
use probe_fleet_interface_conduit::ConduitHub;
use probe_fleet_server::runtime::DEFAULT_POLL_DT_MS;
use probe_fleet_server::snapshot::RobotSnapshot;
use probe_fleet_server::{FleetRuntime, Mission, MissionSpec, Task, TaskDag};
use probe_router_astar::AstarRouter;
use probe_scheduler_greedy::GreedyScheduler;
use probe_traffic_basic::BasicTrafficManager;
use probe_world::RouteGraph;
use uuid::Uuid;

use super::world::{link, node, node_at, zone};

#[path = "../../../robot/tests/support/broker.rs"]
mod broker;

/// Starts a plaintext broker of this test process on a free loopback port with
/// the fleet's hub linked to it, the way the fleet links its own
/// ([`broker::broker_with`]: a port another test process's broker took is not
/// taken for this one).
pub fn start_broker() -> (u16, ConduitHub) {
    start_broker_with(|broker| ConduitHub::attach(broker).unwrap())
}

/// [`start_broker`] with what `attach` links to it instead.
pub fn start_broker_with<T>(attach: impl FnMut(&rumqttd::Broker) -> T) -> (u16, T) {
    broker::broker_with(attach)
}

/// A line A(0)—M(10)—B(20), one zone per node: every route from A to B asks for
/// ZM first.
pub fn line_runtime() -> FleetRuntime {
    let graph = RouteGraph::from_nodes_and_links(
        vec![node("A", 0.0), node("M", 10.0), node("B", 20.0)],
        &[link("AM", "A", "M"), link("MB", "M", "B")].concat(),
    );
    let zones = vec![
        zone("ZA", -5.0, 5.0),
        zone("ZM", 5.0, 15.0),
        zone("ZB", 15.0, 25.0),
    ];
    FleetRuntime::new(
        Box::new(GreedyScheduler::new()),
        Box::new(AstarRouter::new(graph.clone())),
        Box::new(BasicTrafficManager::new()),
    )
    .with_world(graph, zones)
}

/// [`line_runtime`]'s line with a branch node `P(10, 10)` off `M`, for a robot
/// that stands by off the way from A to B.
///
/// A robot standing idle at a node of the line holds the whole corridor A–M–B
/// both ways. A robot whose release along the line is extended only after that
/// robot's first report waits for it, and once the wait outlasts the
/// drive-stall timeout its drive is taken back and offered to the robot in the
/// way (ADR-104). At `P` the standing robot holds only the branch, and the line
/// stays the dispatched robot's alone.
pub fn branch_runtime() -> FleetRuntime {
    let graph = RouteGraph::from_nodes_and_links(
        vec![
            node("A", 0.0),
            node("M", 10.0),
            node("B", 20.0),
            node_at("P", 10.0, 10.0),
        ],
        &[
            link("AM", "A", "M"),
            link("MB", "M", "B"),
            link("MP", "M", "P"),
        ]
        .concat(),
    );
    let zones = vec![
        zone("ZA", -5.0, 5.0),
        zone("ZM", 5.0, 15.0),
        zone("ZB", 15.0, 25.0),
    ];
    FleetRuntime::new(
        Box::new(GreedyScheduler::new()),
        Box::new(AstarRouter::new(graph.clone())),
        Box::new(BasicTrafficManager::new()),
    )
    .with_world(graph, zones)
}

/// A mission to drive to B, and the id of its one task.
pub fn to_b() -> (Mission, Uuid) {
    let task = Task::new("navigate")
        .with_capability(capability::NAVIGATION)
        .with_target("B");
    let task_id = task.id().as_uuid();
    let dag = TaskDag::new(vec![task]).unwrap();
    (Mission::new(MissionSpec::new("to-b"), dag), task_id)
}

pub fn snapshot(rt: &FleetRuntime, id: Uuid) -> RobotSnapshot {
    rt.robot_snapshots()
        .into_iter()
        .find(|s| s.robot_id == id)
        .unwrap()
}

/// Ticks the runtime a poll period apart until `done` holds or `budget` runs
/// out. Returns whether `done` was met.
pub async fn drive_until(
    rt: &mut FleetRuntime,
    budget: Duration,
    done: impl Fn(&FleetRuntime) -> bool,
) -> bool {
    let deadline = Instant::now() + budget;
    while Instant::now() < deadline {
        tokio::time::sleep(Duration::from_millis(DEFAULT_POLL_DT_MS + 15)).await;
        rt.tick().await;
        if done(rt) {
            return true;
        }
    }
    false
}
