//! Restart recovery from a conduit robot's report (ADR-051, ADR-052).
//!
//! A conduit robot reports its **full-fidelity** execution state over the fleet's
//! own MQTT broker, and a restarted fleet reconstructs the binding and the
//! mission progress from that report alone, with no stored binding, while the
//! recovery policy follows from the capability the channel declares.
// Integration-test binary: `clippy.toml`'s allow-*-in-tests reaches `#[test]`
// functions but not the fixture helpers they call, and a panic in setup *is*
// this suite failing.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use probe_fleet_interface::FleetInterfacePort;
use probe_fleet_interface::types::{Capabilities, TaskSpec, capability};
use probe_fleet_interface_conduit::{ConduitHub, MqttConduitRobot};
use probe_fleet_server::fleet_core::FleetCore;
use probe_fleet_server::mission::{Mission, MissionSpec};
use probe_fleet_server::persist::{RecoveryPolicy, recovery_policy_for};
use probe_fleet_server::task::{Task, TaskDag, TaskState};

use probe_router_astar::AstarRouter;
use probe_scheduler_greedy::GreedyScheduler;
use probe_traffic_basic::BasicTrafficManager;
use probe_world::RouteGraph;
use std::time::{Duration, Instant};
use uuid::Uuid;

#[path = "../../robot/tests/support/broker.rs"]
mod broker;

/// Starts a plaintext broker of this test process with the fleet's hub linked
/// to it, the way the fleet links its own.
fn start_broker() -> (u16, ConduitHub) {
    broker::broker_with(|broker| ConduitHub::attach(broker).unwrap())
}

/// Brings `robot` up on the broker at `port`. The runtime drives the robot, so
/// it has to outlive the exchange.
fn robot_up(robot: MqttConduitRobot, port: u16) -> tokio::runtime::Runtime {
    let runtime = tokio::runtime::Runtime::new().unwrap();
    runtime
        .block_on(robot.serve("127.0.0.1".to_owned(), port))
        .expect("the robot connects to the broker");
    runtime
}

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
    // 1. Bring up a conduit robot on the fleet's broker and open its channel.
    let (port, hub) = start_broker();
    let robot_id = Uuid::new_v4();
    let _robot = robot_up(MqttConduitRobot::new(robot_id), port);
    let mut adapter = hub.adapter(robot_id, Capabilities::new()).unwrap();
    let states = adapter.subscribe_state();

    // 2. Dispatch a task of a mission the fleet holds (the DAG a restart
    //    restores); the robot will report it as executing.
    let task = Task::new("navigate");
    let task_id = task.id().as_uuid();
    let mut core = restarted_core();
    core.submit_mission(Mission::new(
        MissionSpec::new("m"),
        TaskDag::new(vec![task]).unwrap(),
    ))
    .unwrap();
    adapter
        .dispatch(&TaskSpec::new(task_id, "navigate"))
        .expect("dispatch reaches the robot over the broker");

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

    // 4. The channel declares full fidelity, so the ledger keeps no binding — the
    //    recovery policy derives from the capability, not an operator toggle.
    assert!(adapter.capabilities().has(capability::FULL_FIDELITY_STATE));
    assert_eq!(
        recovery_policy_for(adapter.capabilities()),
        RecoveryPolicy::UpstreamResubmit,
        "a full-fidelity conduit robot recovers from its own report"
    );

    // 5. A restarted fleet, holding the mission but remembering no dispatch,
    //    re-pins the binding from that report alone.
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

#[test]
fn a_conduit_report_reconstructs_fan_in_mission_progress_over_the_wire() {
    // Beyond the binding: the conduit report also carries the mission and the
    // finished-task frontier, so the fleet recovers *progress*, not just who drives
    // what. A fan-in mission (T3 waits on T1 and T2) needs the explicit list:
    // "executing T3" alone cannot say which parallel legs are done (ADR-051).

    // 1. A fleet holding the mission with a stale frontier (all Pending) — the
    //    post-restart shape once FleetPersist has restored the DAG.
    let mut core = FleetCore::new(
        Box::new(GreedyScheduler::new()),
        Box::new(AstarRouter::new(RouteGraph::default())),
        Box::new(BasicTrafficManager::new()),
    );
    let t1 = Task::new("navigate").with_target("A");
    let t2 = Task::new("navigate").with_target("B");
    let (id1, id2) = (t1.id().as_uuid(), t2.id().as_uuid());
    let t3 = Task::new("navigate")
        .with_target("C")
        .with_dependency(t1.id())
        .with_dependency(t2.id());
    let id3 = t3.id().as_uuid();
    let mission = Mission::new(
        MissionSpec::new("fan-in"),
        TaskDag::new(vec![t1, t2, t3]).unwrap(),
    );
    let mission_uuid = mission.id().as_uuid();
    core.submit_mission(mission).unwrap();

    // 2. Bring up a conduit robot that reports it finished both legs and is on T3,
    //    then open its channel. Its state is retained, so a channel opened after
    //    the robot reported still hears it.
    let (port, hub) = start_broker();
    let robot_id = Uuid::new_v4();
    let _robot = robot_up(
        MqttConduitRobot::new(robot_id).executing(id3, mission_uuid, vec![id1, id2]),
        port,
    );
    let adapter = hub.adapter(robot_id, Capabilities::new()).unwrap();
    let states = adapter.subscribe_state();

    // 3. The full recovery frontier arrives over the wire.
    let deadline = Instant::now() + Duration::from_secs(5);
    let report = loop {
        assert!(
            Instant::now() <= deadline,
            "the robot never reported its mission progress"
        );
        if let Ok(state) = states.recv_timeout(Duration::from_millis(200))
            && state.executing_mission.is_some()
        {
            break state;
        }
    };
    assert_eq!(
        report.executing_task,
        Some(id3),
        "the wire carried the executing task"
    );
    assert_eq!(
        report.executing_mission,
        Some(mission_uuid),
        "and the mission"
    );
    assert_eq!(
        report.completed_tasks,
        vec![id1, id2],
        "and the finished-task frontier a flat VDA5050 State cannot carry"
    );

    // 4. The fleet reconstructs mission progress from that report alone: the two
    //    legs are marked done, T3 is pinned in progress and will not be re-run.
    core.reconcile_mission_progress(
        robot_id,
        report.executing_task,
        report.executing_mission,
        &report.completed_tasks,
    );
    let m = &core.missions()[0];
    assert_eq!(
        m.dag()
            .task(probe_fleet_server::ids::TaskId::from_uuid(id1))
            .unwrap()
            .state(),
        TaskState::Completed
    );
    assert_eq!(
        m.dag()
            .task(probe_fleet_server::ids::TaskId::from_uuid(id2))
            .unwrap()
            .state(),
        TaskState::Completed
    );
    assert_eq!(
        m.dag()
            .task(probe_fleet_server::ids::TaskId::from_uuid(id3))
            .unwrap()
            .state(),
        TaskState::InProgress,
        "the leg the robot is on is pinned, not left for the fleet to re-dispatch"
    );
    assert_eq!(core.robot_of_task(id3), Some(robot_id));
}
