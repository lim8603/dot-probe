use super::*;
use crate::order::order_id;

/// A state with only the fields the standard requires.
fn least() -> State {
    serde_json::from_str(include_str!("../../tests/least_state.json")).unwrap()
}

fn read(state: &State) -> RobotStateUpdated {
    robot_state(state, Uuid::nil(), Progress::default())
}

fn with_errors(errors: &[(&str, &str)]) -> State {
    let mut state = least();
    state.errors = errors
        .iter()
        .map(|(kind, level)| {
            serde_json::from_value(serde_json::json!({
                "errorType": kind, "errorLevel": level
            }))
            .unwrap()
        })
        .collect();
    state
}

/// A robot that says no more than it must reads as knowing no more: no pose, no
/// load either way, no map.
#[test]
fn what_a_robot_leaves_out_is_not_known() {
    let robot = read(&least());
    assert!(!robot.localized);
    assert_eq!(robot.load, None);
    assert_eq!(robot.map_id, None);
    assert_eq!(robot.executing_task, None);
    assert_eq!(robot.battery, Some(0.8));
}

/// A charge the robot leaves out, or that is no percentage, is not known: read as
/// a level, it would send the robot to charge or keep it from it.
#[test]
fn a_charge_that_is_no_percentage_is_not_known() {
    let mut state = least();
    state.power_supply = None;
    assert_eq!(read(&state).battery, None);
    for percent in [-1.0, 100.5, f64::NAN] {
        state.power_supply = Some(crate::messages::PowerSupply {
            state_of_charge: Some(percent),
            charging: false,
        });
        assert_eq!(read(&state).battery, None, "{percent}");
    }
}

/// A robot paused in manual mode keeps both: either alone keeps work from it.
#[test]
fn a_pause_does_not_erase_the_mode() {
    let mut state = least();
    state.operating_mode = OperatingMode::Manual;
    state.paused = Some(true);
    let robot = read(&state);
    assert_eq!(robot.mode, RobotModeState::Manual);
    assert!(robot.paused);
}

#[test]
fn only_a_mode_the_fleet_controls_reads_as_automatic() {
    use OperatingMode as M;
    for (said, reads) in [
        (M::Automatic, RobotModeState::Automatic),
        (M::SemiAutomatic, RobotModeState::SemiAutomatic),
        (M::Intervened, RobotModeState::Manual),
        (M::Manual, RobotModeState::Manual),
        (M::Service, RobotModeState::Maintenance),
        (M::TeachIn, RobotModeState::Maintenance),
        (M::Startup, RobotModeState::Unknown),
        (M::Unknown, RobotModeState::Unknown),
    ] {
        assert_eq!(mode(said), reads);
    }
}

/// An emergency stop comes with no error beside it: read from the errors alone,
/// the robot would seem well.
#[test]
fn an_emergency_stop_is_read_from_the_safety_state_and_outranks_an_error() {
    let mut state = with_errors(&[("DRIVE", "FATAL")]);
    assert_eq!(read(&state).fault, RobotFaultState::Fault);
    state.safety_state.active_emergency_stop = ActiveEmergencyStop::Remote;
    let robot = read(&state);
    assert_eq!(robot.fault, RobotFaultState::EmergencyStop);
    assert_eq!(robot.estop_release, Some(EmergencyStopRelease::Remote));
    // A word this version does not know holds this robot, and no other.
    state.safety_state.active_emergency_stop = ActiveEmergencyStop::Unknown;
    assert_eq!(read(&state).fault, RobotFaultState::Fault);
}

/// Only a fatal error, or one of a level not known, keeps new orders from the
/// robot. A critical one may stand until the next order is accepted.
#[test]
fn an_error_keeps_work_from_the_robot_as_its_level_says() {
    let state = with_errors(&[
        ("A", "WARNING"),
        ("B", "URGENT"),
        ("C", "CRITICAL"),
        ("D", "FATAL"),
        ("E", "SEVERE"),
    ]);
    let alarms = read(&state).alarms;
    let refusing: Vec<&str> = alarms
        .iter()
        .filter(|a| a.refuses_work())
        .map(|a| a.code.as_str())
        .collect();
    assert_eq!(refusing, ["D", "E"]);
}

#[test]
fn errors_of_one_type_make_one_alarm_of_the_worst() {
    let state = with_errors(&[("A", "WARNING"), ("A", "CRITICAL"), ("A", "URGENT")]);
    let alarms = read(&state).alarms;
    assert_eq!(alarms.len(), 1);
    assert_eq!(alarms[0].grade, AlarmGrade::Danger);
}

/// A robot keeps the id of an order it is done with.
#[test]
fn a_robot_done_with_its_order_carries_out_no_task() {
    let task = Uuid::from_u128(5);
    let mut state = least();
    state.order_id = order_id(task, 1, 2, "C");
    assert_eq!(read(&state).executing_task, None);
    state.node_states = vec![crate::messages::NodeState {
        node_id: "n1".into(),
        sequence_id: 2,
        released: true,
    }];
    assert_eq!(read(&state).executing_task, Some(task));
}

/// Work the fleet did not give, and a cancel the robot is not through with, whoever sent it,
/// have the robot drive on by itself, though it carries out no task of the fleet's.
#[test]
fn work_that_is_no_task_of_the_fleets_is_told_of() {
    let node = crate::messages::NodeState {
        node_id: "n1".into(),
        sequence_id: 2,
        released: true,
    };
    assert!(!read(&least()).work_left);
    for order in [
        "",
        "another-master-7",
        &order_id(Uuid::from_u128(5), 1, 2, "C"),
    ] {
        let mut state = least();
        state.order_id = order.into();
        assert!(!read(&state).work_left, "done with {order:?}");
        state.node_states = vec![node.clone()];
        assert!(read(&state).work_left, "at {order:?}");
    }
    for (status, left) in [("WAITING", true), ("RUNNING", true), ("FINISHED", false)] {
        let mut state = least();
        let cancel = serde_json::json!({
            "actionId": "theirs", "actionType": "cancelOrder", "actionStatus": status
        });
        state.instant_action_states = vec![serde_json::from_value(cancel).unwrap()];
        assert_eq!(read(&state).work_left, left, "{status}");
    }
}

#[test]
fn a_robot_has_a_map_it_switched_on_or_stands_on() {
    let mut state = least();
    assert_eq!(has_map(&state, "floor-1"), None);
    state.mobile_robot_position = Some(crate::messages::MobileRobotPosition {
        x: 1.0,
        y: 2.0,
        theta: 0.0,
        map_id: "floor-1".into(),
        localized: true,
    });
    assert_eq!(has_map(&state, "floor-1"), Some(true));
    assert_eq!(has_map(&state, "floor-2"), Some(false));
    // Its list of maps outranks where it stands.
    state.maps = Some(vec![crate::messages::RobotMap {
        map_id: "floor-1".into(),
        map_version: "3".into(),
        map_status: MapStatus::Disabled,
    }]);
    assert_eq!(has_map(&state, "floor-1"), Some(false));
}

/// What a robot says while it starts up is not valid yet.
#[test]
fn a_robot_starting_up_is_nowhere() {
    let mut state = least();
    state.mobile_robot_position = Some(crate::messages::MobileRobotPosition {
        x: 1.0,
        y: 2.0,
        theta: 0.0,
        map_id: "floor-1".into(),
        localized: true,
    });
    assert!(read(&state).localized);
    state.operating_mode = OperatingMode::Startup;
    assert!(!read(&state).localized);
}

#[test]
fn progress_reads_as_the_node_the_robot_drives_to_next() {
    let progress = Progress {
        next: Some(3),
        released: Some(4),
        revision: 3,
    };
    let robot = robot_state(&least(), Uuid::nil(), progress);
    assert_eq!(robot.route_next, Some(3));
    let release = robot.release.unwrap();
    assert_eq!((release.revision, release.until), (3, 4));
}
