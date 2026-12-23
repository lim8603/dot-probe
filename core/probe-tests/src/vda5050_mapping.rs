//! Integration: VDA5050 mapping E2E — Probe types ↔ VDA5050 JSON roundtrip.

use probe_fleet_interface::state::{
    EmergencyStopRelease, RobotFaultState, RobotModeState, RobotRunState,
};
use probe_fleet_interface::types::{HOST_EXTRA_KEY, Interrupt, TaskBinding, TaskSpec};
use probe_fleet_interface_vda5050::{
    ActionState, ActionStatus, ActiveEmergencyStop, AgvPosition, BatteryState, OperatingMode,
    SafetyState, Vda5050Header, Vda5050Order, Vda5050State, Velocity, action_state_to_task_event,
    estop_release_from_vda5050, interrupt_to_instant_actions, operating_mode_from_vda5050,
    operating_mode_to_vda5050, run_state_from_vda5050, run_state_to_vda5050_driving,
    safety_state_to_vda5050, state_to_robot_state_updated, task_spec_to_order,
};
use uuid::Uuid;

fn header() -> Vda5050Header {
    Vda5050Header::new(1, "2026-04-04T12:00:00Z", "ProbeTest", "SR-001")
}

/// `TaskSpec` → `Vda5050Order` → JSON → deserialize → verify lossless.
// RATIONALE: bit-exact sentinel — f64 literals (10.0, 20.0) attached to
// `TaskSpec` params flow through `task_spec_to_order` / serde roundtrip /
// deserialize back into `NodePosition` without any arithmetic. Strict
// equality is the lossless-roundtrip invariant.
#[allow(clippy::float_cmp)]
#[test]
fn task_spec_to_order_json_roundtrip() {
    let task = TaskSpec::new(Uuid::new_v4(), "navigate")
        .with_target(TaskBinding::node("NODE-A"))
        .with_param("target_x", serde_json::json!(10.0))
        .with_param("target_y", serde_json::json!(20.0));

    let order = task_spec_to_order(&task, header()).expect("an order");
    let json = serde_json::to_string(&order).unwrap();
    let parsed: Vda5050Order = serde_json::from_str(&json).unwrap();

    assert_eq!(parsed.order_id, task.task_id.to_string());
    assert_eq!(parsed.nodes.len(), 2);
    assert_eq!(parsed.edges.len(), 1);
    assert_eq!(parsed.nodes[1].node_id, "NODE-A");
    let pos = parsed.nodes[1].node_position.as_ref().unwrap();
    assert_eq!(pos.x, 10.0);
    assert_eq!(pos.y, 20.0);
}

#[test]
fn host_extra_becomes_action_parameters() {
    let task = TaskSpec::new(Uuid::new_v4(), "pick")
        .with_target(TaskBinding::node("NODE-A"))
        .with_param(
            HOST_EXTRA_KEY,
            serde_json::json!({"height_mm": 350, "recipe": "R-77"}),
        );

    let order = task_spec_to_order(&task, header()).expect("an order");
    let json = serde_json::to_string(&order).unwrap();
    let parsed: Vda5050Order = serde_json::from_str(&json).unwrap();

    let params = &parsed.nodes[1].actions[0].action_parameters;
    // Sorted: unordered emission reads as a behaviour change to the
    // determinism gate.
    let keys: Vec<&str> = params.iter().map(|p| p.key.as_str()).collect();
    assert_eq!(keys, ["height_mm", "recipe"]);
    assert_eq!(params[0].value, serde_json::json!(350));
    assert_eq!(params[1].value, serde_json::json!("R-77"));
    assert!(!keys.contains(&HOST_EXTRA_KEY));
}

/// Pins a known limit: extras on a navigate-only order (publishing mode A)
/// reach no real AGV (ADR-036).
#[test]
fn a_navigate_task_has_nowhere_to_carry_extras() {
    let task = TaskSpec::new(Uuid::new_v4(), "navigate")
        .with_target(TaskBinding::node("NODE-A"))
        .with_param(HOST_EXTRA_KEY, serde_json::json!({"height_mm": 350}));

    let order = task_spec_to_order(&task, header()).expect("an order");
    assert!(
        order.nodes.iter().all(|n| n.actions.is_empty()),
        "a navigate order gained an action — the carrier arrived, update ADR-036",
    );
}

/// All 4 Interrupt types → `InstantActions` → JSON roundtrip.
#[test]
fn all_interrupts_to_instant_actions_roundtrip() {
    let interrupts = vec![
        (
            "cancelOrder",
            Interrupt::CancelTask {
                task_id: Uuid::new_v4(),
            },
        ),
        ("startPause", Interrupt::Pause),
        ("stopPause", Interrupt::Resume),
        ("emergencyStop", Interrupt::EmergencyStop),
    ];

    for (expected_type, interrupt) in interrupts {
        let ia = interrupt_to_instant_actions(&interrupt, header()).unwrap();
        let json = serde_json::to_string(&ia).unwrap();
        assert!(
            json.contains(expected_type),
            "JSON should contain {expected_type}"
        );

        // Deserialize back
        let parsed: probe_fleet_interface_vda5050::Vda5050InstantActions =
            serde_json::from_str(&json).unwrap();
        assert_eq!(parsed.instant_actions[0].action_type, expected_type);
    }
}

/// `Vda5050State` → `RobotStateUpdated`: position, velocity, battery, mode.
// RATIONALE: bit-exact sentinel — position fields (x = 5.5, y = 10.2,
// theta = 1.57) are copied verbatim from `AgvPosition` into
// `RobotStateUpdated` with no arithmetic. The subsequent derived fields
// (velocity from sqrt, battery from /100) already use `.abs() < 1e-10`
// tolerance form. Strict equality checks only the pass-through invariant.
#[allow(clippy::float_cmp)]
#[test]
fn state_to_probe_full_conversion() {
    let state = Vda5050State {
        header: header(),
        order_id: "ORD-001".into(),
        order_update_id: 0,
        last_node_id: Some("N1".into()),
        last_node_sequence_id: Some(2),
        driving: true,
        paused: false,
        operating_mode: OperatingMode::Automatic,
        agv_position: Some(AgvPosition {
            x: 5.5,
            y: 10.2,
            theta: 1.57,
            map_id: Some("floor-1".into()),
            localized: true,
        }),
        velocity: Some(Velocity {
            vx: 0.8,
            vy: 0.6,
            omega: 0.0,
        }),
        battery_state: BatteryState {
            state_of_charge: 42.0,
            charging: false,
        },
        safety_state: Some(SafetyState {
            active_emergency_stop: ActiveEmergencyStop::None,
            field_violation: false,
        }),
        action_states: vec![],
        errors: vec![],
    };

    let rid = Uuid::new_v4();
    let updated = state_to_robot_state_updated(&state, rid);

    assert_eq!(updated.robot_id, rid);
    assert_eq!(updated.x, 5.5);
    assert_eq!(updated.y, 10.2);
    assert_eq!(updated.theta, 1.57);
    // velocity = sqrt(0.8^2 + 0.6^2) = 1.0
    assert!((updated.velocity - 1.0).abs() < 1e-10);
    // battery: 42% → 0.42
    assert!(
        updated
            .battery
            .is_some_and(|soc| (soc - 0.42).abs() < 1e-10)
    );
    assert_eq!(updated.mode, RobotModeState::Automatic);
    assert_eq!(updated.run_state, RobotRunState::Navigating);
}

/// Operating mode bidirectional consistency: Probe → VDA → Probe.
///
/// `Maintenance` and `Unknown` are excluded because both map onto `Service` —
/// VDA5050 has no value for "we were not told", so the round trip cannot be
/// lossless there. That is a property of the protocol, not a defect: the loss
/// lands on the safe side, since `Service` comes back as `Maintenance` and
/// neither reads as automatic.
#[test]
fn operating_mode_roundtrip_consistency() {
    for probe_mode in [
        RobotModeState::Automatic,
        RobotModeState::SemiAutomatic,
        RobotModeState::Manual,
        RobotModeState::Maintenance,
    ] {
        let vda_mode = operating_mode_to_vda5050(probe_mode);
        let back = operating_mode_from_vda5050(vda_mode);
        assert_eq!(
            back, probe_mode,
            "roundtrip failed: {probe_mode:?} → {vda_mode:?} → {back:?}",
        );
    }
    // `Unknown` degrades to `Maintenance`, never to `Automatic`.
    let back = operating_mode_from_vda5050(operating_mode_to_vda5050(RobotModeState::Unknown));
    assert!(!back.is_automatic());
}

/// Run-state bidirectional consistency through the `driving` flag.
///
/// Only two values survive a round trip, and that is a property of the protocol
/// rather than a defect in the axis: `driving` is one bit, so `Initializing` and
/// `Working` both come back as `Idle`. The Fleet reads its own task ledger for what
/// the vehicle cannot say — which is the reason this axis is richer than the wire.
#[test]
fn run_state_roundtrip_consistency() {
    for run_state in [RobotRunState::Idle, RobotRunState::Navigating] {
        let driving = run_state_to_vda5050_driving(run_state);
        let back = run_state_from_vda5050(driving);
        assert_eq!(
            back, run_state,
            "roundtrip failed: {run_state:?} → (driving={driving}) → {back:?}",
        );
    }
    // What the wire flattens: both read back as Idle, and nothing pretends otherwise.
    for lossy in [RobotRunState::Initializing, RobotRunState::Working] {
        let back = run_state_from_vda5050(run_state_to_vda5050_driving(lossy));
        assert_eq!(back, RobotRunState::Idle);
    }
}

/// Emergency-stop consistency through **actual JSON**, the hop where a
/// field can exist in the protocol but not in our type, so no Rust-only
/// test would fail. A vendor frame carrying `safetyState` and no error at
/// all must arrive as an emergency stop with its release authority intact.
#[test]
fn emergency_stop_survives_the_json_hop() {
    let json = r#"{
        "headerId":1,"timestamp":"2026-04-04T12:00:00Z","version":"3.0.0",
        "manufacturer":"ProbeTest","serialNumber":"SR-001",
        "orderId":"ORD-001","orderUpdateId":0,
        "driving":false,"paused":false,"operatingMode":"AUTOMATIC",
        "batteryState":{"stateOfCharge":80.0,"charging":false},
        "safetyState":{"activeEmergencyStop":"REMOTE","fieldViolation":false},
        "errors":[]
    }"#;
    let state: Vda5050State = serde_json::from_str(json).unwrap();
    let updated = state_to_robot_state_updated(&state, Uuid::new_v4());
    assert_eq!(updated.fault, RobotFaultState::EmergencyStop);
    assert_eq!(updated.estop_release, Some(EmergencyStopRelease::Remote));

    // And back out by the same door.
    let out = safety_state_to_vda5050(updated.fault, updated.estop_release, false);
    assert_eq!(out.active_emergency_stop, ActiveEmergencyStop::Remote);
    assert_eq!(
        estop_release_from_vda5050(Some(out)),
        Some(EmergencyStopRelease::Remote)
    );
    let reserialized = serde_json::to_string(&out).unwrap();
    assert!(
        reserialized.contains("\"activeEmergencyStop\":\"REMOTE\""),
        "the spelling on the wire is the protocol's: {reserialized}"
    );
}

/// `ActionState` mapping: all terminal states produce events.
#[test]
fn action_state_mapping_coverage() {
    let rid = Uuid::new_v4();
    let tid = Uuid::new_v4();

    let running = ActionState {
        action_id: "A-1".into(),
        action_type: "nav".into(),
        action_status: ActionStatus::Running,
        result_description: None,
    };
    assert!(action_state_to_task_event(&running, rid, tid).is_some());

    let finished = ActionState {
        action_id: "A-2".into(),
        action_type: "dock".into(),
        action_status: ActionStatus::Finished,
        result_description: None,
    };
    assert!(action_state_to_task_event(&finished, rid, tid).is_some());

    let failed = ActionState {
        action_id: "A-3".into(),
        action_type: "pick".into(),
        action_status: ActionStatus::Failed,
        result_description: Some("timeout".into()),
    };
    let event = action_state_to_task_event(&failed, rid, tid);
    assert!(matches!(
        event,
        Some(probe_fleet_interface::state::RobotTaskEvent::TaskFailed { error, .. }) if error == "timeout"
    ));

    // Non-terminal states return None
    for status in [
        ActionStatus::Waiting,
        ActionStatus::Initializing,
        ActionStatus::Paused,
    ] {
        let as_ = ActionState {
            action_id: "A-x".into(),
            action_type: "test".into(),
            action_status: status,
            result_description: None,
        };
        assert!(action_state_to_task_event(&as_, rid, tid).is_none());
    }
}

/// Task with actions (non-navigate) produces node actions in order.
#[test]
fn non_navigate_task_has_node_action() {
    let task = TaskSpec::new(Uuid::new_v4(), "dock").with_target(TaskBinding::node("DOCK-01"));
    let order = task_spec_to_order(&task, header()).expect("an order");
    assert_eq!(order.nodes[1].actions.len(), 1);
    assert_eq!(order.nodes[1].actions[0].action_type, "dock");
    // Origin node should have no actions
    assert!(order.nodes[0].actions.is_empty());
}
