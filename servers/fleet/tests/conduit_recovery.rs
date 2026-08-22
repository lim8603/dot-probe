//! Phase 1 end-to-end tracer (TASK-171 / ADR-052 · ADR-051 D2).
//!
//! The proof the conduit protocol exists to give: a conduit robot reports its
//! **full-fidelity** execution state over a real gRPC hop, and after a restart
//! the fleet reconstructs the binding from that report alone — no store — while
//! the recovery policy falls out of the capability the channel declares.
//!
//! The crate-local tracer proves the wire carries `executing_task`; this proves
//! the fleet consumes it. Together they dissolve the triangle (ADR-052 §6.1).

use probe_fleet_interface::FleetInterfacePort;
use probe_fleet_interface::types::{Capabilities, TaskSpec, capability};
use probe_fleet_interface_conduit::{ConduitAdapter, ConduitRobotServer};
use probe_fleet_server::fleet_core::FleetCore;
use probe_fleet_server::persist::{RecoveryPolicy, recovery_policy_for};

use probe_router_astar::AstarRouter;
use probe_scheduler_greedy::GreedyScheduler;
use probe_traffic_basic::BasicTrafficManager;
use probe_world::RouteGraph;
use std::time::{Duration, Instant};
use uuid::Uuid;

/// A bare decision core — the post-restart shape, with every binding lost.
fn restarted_core() -> FleetCore {
    FleetCore::new(
        Box::new(GreedyScheduler::new()),
        Box::new(AstarRouter::new(RouteGraph::default())),
        Box::new(BasicTrafficManager::new()),
    )
}

#[test]
fn a_conduit_robot_report_reconstructs_the_binding_after_a_restart() {
    // 1. Bring up a conduit robot on a loopback port and attach the adapter.
    let boot = tokio::runtime::Runtime::new().unwrap();
    let robot_id = Uuid::new_v4();
    let addr = boot.block_on(async {
        ConduitRobotServer::new(robot_id)
            .serve("127.0.0.1:0".parse().unwrap())
            .await
            .unwrap()
    });
    let mut adapter =
        ConduitAdapter::connect(format!("http://{addr}"), robot_id, Capabilities::new())
            .expect("adapter connects to the loopback conduit robot");
    let states = adapter.subscribe_state();

    // 2. Dispatch a task; the robot will report it as executing.
    let task_id = Uuid::new_v4();
    adapter
        .dispatch(&TaskSpec::new(task_id, "navigate"))
        .expect("dispatch reaches the robot over gRPC");

    // 3. The executing task arrives from the robot over the wire.
    let deadline = Instant::now() + Duration::from_secs(5);
    let reported = loop {
        assert!(
            Instant::now() <= deadline,
            "the robot never reported the executing task"
        );
        if let Ok(state) = states.recv_timeout(Duration::from_millis(200))
            && let Some(task) = state.executing_task
        {
            break task;
        }
    };
    assert_eq!(reported, task_id, "the wire carried the executing task");

    // 4. The channel declares full fidelity, so the fleet needs no store — the
    //    recovery policy derives from the capability, not an operator toggle.
    assert!(adapter.capabilities().has(capability::FULL_FIDELITY_STATE));
    assert_eq!(
        recovery_policy_for(adapter.capabilities()),
        RecoveryPolicy::UpstreamResubmit,
        "a full-fidelity conduit robot recovers from its own report"
    );

    // 5. A restarted fleet, remembering no dispatch, re-pins the binding from
    //    that report alone.
    let mut core = restarted_core();
    assert_eq!(
        core.robot_of_task(reported),
        None,
        "restart lost the binding"
    );
    assert!(
        core.reconcile_binding(reported, robot_id),
        "the robot's report reconstructs the binding"
    );
    assert_eq!(
        core.robot_of_task(reported),
        Some(robot_id),
        "the binding is back, from the conduit report and nothing persisted"
    );
}
