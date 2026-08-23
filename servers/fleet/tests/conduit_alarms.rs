//! B20 robot fault axis — end-to-end alarm tracer (ADR-054).
//!
//! The proof the alarm contract carries what the console needs: a conduit robot
//! reports a graded alarm **with its recovery kind** over a real gRPC hop, the
//! fleet folds it into the `AlarmManager` (the first time that crate is wired to
//! anything but tests), and the standing active set + roster grade fall out —
//! then the robot clears it and the fleet emits the system's first-ever
//! `AlarmCleared`.

use probe_alarm::AlarmGrade;
use probe_fleet_interface::FleetInterfacePort;
use probe_fleet_interface::state::AlarmRecovery;
use probe_fleet_interface::types::Capabilities;
use probe_fleet_interface_conduit::pb;
use probe_fleet_interface_conduit::{ConduitAdapter, ConduitRobotServer};
use probe_fleet_server::fleet_core::{FleetCore, RobotInput};

use probe_event::ProbeEvent;
use probe_router_astar::AstarRouter;
use probe_scheduler_greedy::GreedyScheduler;
use probe_traffic_basic::BasicTrafficManager;
use probe_world::RouteGraph;
use std::time::{Duration, Instant};
use uuid::Uuid;

fn core() -> FleetCore {
    FleetCore::new(
        Box::new(GreedyScheduler::new()),
        Box::new(AstarRouter::new(RouteGraph::default())),
        Box::new(BasicTrafficManager::new()),
    )
}

/// A minimal `RobotInput` carrying only what the alarm reconcile reads.
fn input_with_alarms(
    robot_id: Uuid,
    alarms: Vec<probe_fleet_interface::ReportedAlarm>,
) -> RobotInput {
    // Pair the fault axis with the alarms so the report is self-consistent
    // (ADR-055 invariant: alarms non-empty ⟺ fault ≠ None) — this test exercises
    // robot alarms, not the mismatch detector.
    let reported_fault = if alarms.is_empty() {
        probe_fleet_interface::state::RobotFaultState::None
    } else {
        probe_fleet_interface::state::RobotFaultState::Fault
    };
    RobotInput {
        robot_id,
        serial_number: None,
        capabilities: Capabilities::new(),
        available: true,
        tripped: false,
        battery: 1.0,
        position: (0.0, 0.0),
        localized: true,
        task_events: Vec::new(),
        reported_task: None,
        reported_mission: None,
        reported_completed: Vec::new(),
        reported_alarms: alarms,
        reported_fault,
    }
}

fn recv_matching(
    states: &std::sync::mpsc::Receiver<probe_fleet_interface::RobotStateUpdated>,
    what: &str,
    mut pred: impl FnMut(&probe_fleet_interface::RobotStateUpdated) -> bool,
) -> probe_fleet_interface::RobotStateUpdated {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        assert!(
            Instant::now() <= deadline,
            "the robot never reported {what}"
        );
        if let Ok(state) = states.recv_timeout(Duration::from_millis(200))
            && pred(&state)
        {
            return state;
        }
    }
}

#[test]
fn a_conduit_robot_alarm_raises_then_clears_through_the_fleet() {
    // 1. A conduit robot that reports one latched E-stop (Emergency, needs a
    //    physical reset), reported before serving so the watch replays it first.
    let boot = tokio::runtime::Runtime::new().unwrap();
    let robot_id = Uuid::new_v4();
    let addr = boot.block_on(async {
        let server = ConduitRobotServer::new(robot_id);
        server.report_alarms(vec![pb::Alarm {
            code: "estop_activated".into(),
            grade: "Emergency".into(),
            message: "emergency stop pressed on the vehicle".into(),
            recovery: "Manual".into(),
        }]);
        server.serve("127.0.0.1:0".parse().unwrap()).await.unwrap()
    });
    let adapter = ConduitAdapter::connect(format!("http://{addr}"), robot_id, Capabilities::new())
        .expect("adapter connects to the loopback conduit robot");
    let states = adapter.subscribe_state();

    // 2. The wire carries the graded alarm WITH its recovery kind — the fidelity
    //    a flat VDA5050 State cannot (two error levels, no recovery hint).
    let report = recv_matching(&states, "the alarm", |s| !s.alarms.is_empty());
    assert_eq!(report.alarms.len(), 1);
    let a = &report.alarms[0];
    assert_eq!(a.code, "estop_activated");
    assert_eq!(a.grade, probe_fleet_interface::AlarmGrade::Emergency);
    assert_eq!(
        a.recovery,
        AlarmRecovery::Manual,
        "the recovery kind survives the hop — the panel can say 'go press reset'"
    );

    // 3. The fleet folds the report into its AlarmManager: an AlarmRaised event,
    //    a standing active alarm, and the robot's roster grade.
    let mut fleet = core();
    fleet.begin_tick(&[input_with_alarms(robot_id, report.alarms.clone())]);
    assert!(
        fleet.event_log().events().iter().any(|e| matches!(
            e,
            ProbeEvent::AlarmRaised { alarm_code, grade, source, .. }
                if alarm_code == "estop_activated" && grade == "Emergency" && *source == robot_id.to_string()
        )),
        "the fleet published AlarmRaised for the robot's alarm"
    );
    assert_eq!(fleet.active_alarms().count(), 1, "one standing alarm");
    assert_eq!(
        fleet.robot_alarm_grade(robot_id),
        Some(AlarmGrade::Emergency),
        "the roster grade is the robot's highest active alarm"
    );

    // 4. The robot clears it — a later report names an empty set (the robot owns
    //    the set; "nothing active now" is a real report). The fleet emits the
    //    system's first-ever AlarmCleared and the standing set empties —
    //    condition-driven, not the 60s time fold the KPI strip used because no
    //    clearer existed.
    drop(adapter); // the wire hop is proven; the clear exercises the reconcile
    fleet.begin_tick(&[input_with_alarms(robot_id, Vec::new())]);
    assert!(
        fleet.event_log().events().iter().any(|e| matches!(
            e,
            ProbeEvent::AlarmCleared { alarm_code, source, .. }
                if alarm_code == "estop_activated" && *source == robot_id.to_string()
        )),
        "an empty report clears the alarm — the first AlarmCleared producer"
    );
    assert_eq!(fleet.active_alarms().count(), 0, "the standing set emptied");
    assert_eq!(fleet.robot_alarm_grade(robot_id), None);
}
