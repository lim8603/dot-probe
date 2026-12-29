//! Robot alarm tracer from a conduit robot into the fleet (ADR-054).
//!
//! A conduit robot reports a graded alarm **with its recovery kind** over the
//! fleet's own MQTT broker to its hub adapter. Folded into a `FleetCore`, that
//! report raises a standing active alarm and the robot's roster grade; a later
//! empty report clears it, and the fleet emits `AlarmCleared`. A system reset the
//! robot refused rides the same hop to the fleet's timeline, as a note and no
//! alarm.
// Integration-test binary: `clippy.toml`'s allow-*-in-tests reaches `#[test]`
// functions but not the fixture helpers they call, and a panic in setup *is*
// this suite failing.
#![allow(clippy::expect_used, clippy::unwrap_used)]

mod common;

use probe_alarm::AlarmGrade;
use probe_fleet_interface::state::AlarmRecovery;
use probe_fleet_interface::types::Capabilities;
use probe_fleet_interface::{
    FleetInterfacePort, RobotRunState, SystemResetRefusal, SystemResetRefusalReason,
};
use probe_fleet_interface_conduit::MqttConduitRobot;
use probe_fleet_interface_conduit::pb;
use probe_fleet_server::fleet_core::{FleetCore, RobotInput, SYSTEM_RESET_REFUSED_CODE};
use probe_fleet_server::snapshot::{BootRefusal, RobotSnapshot};
use probe_fleet_server::wire::FleetEvent;

use probe_event::ProbeEvent;
use probe_router_astar::AstarRouter;
use probe_scheduler_greedy::GreedyScheduler;
use probe_traffic_basic::BasicTrafficManager;
use probe_world::RouteGraph;
use std::time::{Duration, Instant};
use uuid::Uuid;

use common::conduit::start_broker;

/// Brings `robot` up on the broker at `port`. The runtime drives the robot, so
/// it has to outlive the exchange.
fn robot_up(robot: MqttConduitRobot, port: u16) -> tokio::runtime::Runtime {
    let runtime = tokio::runtime::Runtime::new().unwrap();
    runtime
        .block_on(robot.serve("127.0.0.1".to_owned(), port))
        .expect("the robot connects to the broker");
    runtime
}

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
    // (ADR-055 invariant: alarms non-empty ⟺ fault ≠ None); this test exercises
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
        silent: false,
        settling: false,
        carried_off: false,
        link: probe_fleet_server::session::LinkMarks::default(),
        signal: None,
        tripped: false,
        battery: 1.0,
        battery_said: true,
        position: (0.0, 0.0),
        localized: true,
        last_place: None,
        placing: probe_fleet_server::place_check::Placing::default(),
        paused: false,
        task_events: Vec::new(),
        reported_task: None,
        reported_executing: None,
        answered: None,
        route_next: None,
        drive: probe_fleet_server::drive_shadow::DriveNow::default(),
        release: None,
        held_route: None,
        route_answers: Vec::new(),
        speed_cap: None,
        theta: 0.0,
        run_state: RobotRunState::Idle,
        reported_mission: None,
        reported_completed: Vec::new(),
        reported_alarms: alarms.clone(),
        frame_alarms: alarms,
        reported_fault,
        reported_load: None,
        reported_slot_loads: Vec::new(),
        last_scan: None,
        doors_left_open: Vec::new(),
        system_reset_refusals: Vec::new(),
        heard: true,
        ending_for_system_reset: false,
        awaits_route: false,
        work_left: false,
        field_violation: false,
        automatic: true,
        mode_unsaid: false,
        longer_side_m: None,
        model_id: None,
        handover: probe_fleet_server::robot_handover::HandoverInput::default(),
        footprint: None,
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
    //    physical reset), standing in every report it sends.
    let (port, hub) = start_broker();
    let robot_id = Uuid::new_v4();
    let _robot = robot_up(
        MqttConduitRobot::new(robot_id).with_alarms(vec![pb::Alarm {
            code: "INTERLOCK_ESTOP_INPUT".into(),
            grade: "Emergency".into(),
            message: "emergency stop pressed on the vehicle".into(),
            recovery: "Manual".into(),
            blocks_work: None,
            category: pb::AlarmCategory::Unspecified.into(),
            params: std::collections::HashMap::new(),
        }]),
        port,
    );
    let adapter = hub.adapter(robot_id, Capabilities::new()).unwrap();
    let states = adapter.subscribe_state();

    // 2. The wire carries the graded alarm WITH its recovery kind, which a flat
    //    VDA5050 State cannot (two error levels, no recovery hint).
    let report = recv_matching(&states, "the alarm", |s| !s.alarms.is_empty());
    assert_eq!(report.alarms.len(), 1);
    let a = &report.alarms[0];
    assert_eq!(a.code, "INTERLOCK_ESTOP_INPUT");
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
                if alarm_code == "INTERLOCK_ESTOP_INPUT" && grade == "Emergency" && *source == robot_id.to_string()
        )),
        "the fleet published AlarmRaised for the robot's alarm"
    );
    assert_eq!(fleet.active_alarms().count(), 1, "one standing alarm");
    assert_eq!(
        fleet.robot_alarm_grade(robot_id),
        Some(AlarmGrade::Emergency),
        "the roster grade is the robot's highest active alarm"
    );

    // 4. The robot clears it: a later report names an empty set (the robot owns
    //    the set; "nothing active now" is a real report). The fleet emits
    //    AlarmCleared and the standing set empties, driven by the condition rather
    //    than by a timeout.
    drop(adapter); // the wire hop is proven; the clear exercises the reconcile
    fleet.begin_tick(&[input_with_alarms(robot_id, Vec::new())]);
    assert!(
        fleet.event_log().events().iter().any(|e| matches!(
            e,
            ProbeEvent::AlarmCleared { alarm_code, source, .. }
                if alarm_code == "INTERLOCK_ESTOP_INPUT" && *source == robot_id.to_string()
        )),
        "an empty report clears the alarm"
    );
    let told = |kind: &str| {
        let events = fleet.event_log().events().iter();
        let mut frames = events.map(FleetEvent::from_event);
        let frame = frames.find(|f| f.kind == kind).expect(kind);
        (frame.code, frame.params, frame.detail, frame.severity)
    };
    assert_eq!(
        told("AlarmCleared"),
        told("AlarmRaised"),
        "a cleared alarm says what it was, as it did when it was raised"
    );
    assert_eq!(fleet.active_alarms().count(), 0, "the standing set emptied");
    assert_eq!(fleet.robot_alarm_grade(robot_id), None);
}

#[test]
fn a_refused_system_reset_reaches_the_timeline_over_the_conduit() {
    // 1. A conduit robot that refused a system reset for want of an agent: one
    //    frame carries it, over the fleet's broker. The channel is open before
    //    the robot connects, so the frame that carries it is heard.
    let (port, hub) = start_broker();
    let robot_id = Uuid::new_v4();
    let adapter = hub.adapter(robot_id, Capabilities::new()).unwrap();
    let states = adapter.subscribe_state();
    let robot =
        MqttConduitRobot::new(robot_id).with_system_reset_refusals(vec![pb::SystemResetRefusal {
            seq: 1,
            reason: pb::SystemResetRefusalReason::NoAgent.into(),
        }]);
    let boot_id = robot.boot_id().to_owned();
    let _robot = robot_up(robot, port);
    let report = recv_matching(&states, "the refusal", |s| {
        !s.system_reset_refusals.is_empty()
    });

    // 2. The snapshot holds it, with the boot of its frame, past a later frame
    //    that does not carry it. The robot's next frame is a heartbeat away, as
    //    long as the hold, so the later frame is this one without the refusal.
    let mut snapshot = RobotSnapshot::initial(robot_id);
    snapshot.apply_state(&report);
    let mut later = report.clone();
    later.system_reset_refusals.clear();
    snapshot.apply_state(&later);
    assert_eq!(
        snapshot.system_reset_refusals,
        vec![BootRefusal {
            boot_id: Some(boot_id),
            refusal: SystemResetRefusal {
                seq: 1,
                reason: SystemResetRefusalReason::NoAgent,
            },
        }]
    );
    drop(adapter);

    // 3. The fleet notes it on the timeline once, however many ticks read the
    //    held report, and no alarm stands.
    let mut fleet = core();
    for _ in 0..2 {
        let mut input = input_with_alarms(robot_id, Vec::new());
        input
            .system_reset_refusals
            .clone_from(&snapshot.system_reset_refusals);
        fleet.begin_tick(&[input]);
        fleet.finish_tick();
    }
    let noted: Vec<_> = fleet
        .event_log()
        .events()
        .iter()
        .filter_map(|e| match e {
            ProbeEvent::AlarmRaised {
                alarm_code,
                source,
                params,
                standing,
                ..
            } if alarm_code == SYSTEM_RESET_REFUSED_CODE && *source == robot_id.to_string() => {
                Some((params.get("variant").cloned(), *standing))
            }
            _ => None,
        })
        .collect();
    assert_eq!(noted, vec![(Some("no_agent".to_owned()), false)]);
    assert_eq!(fleet.active_alarms().count(), 0, "no alarm stands");
}
