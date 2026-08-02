use probe_fleet_interface::state::{RobotOperatingMode, RobotStateUpdated, RobotTaskEvent};
use probe_fleet_interface::types::{HOST_EXTRA_KEY, Interrupt, TaskSpec};
use uuid::Uuid;

use crate::types::{
    ActionParameter, ActionState, ActionStatus, BlockingType, NodePosition, OperatingMode,
    Vda5050Action, Vda5050Edge, Vda5050Header, Vda5050InstantActions, Vda5050Node, Vda5050Order,
    Vda5050State,
};

// ── Probe → VDA5050 ─────────────────────────────────────────────────────

/// Convert a [`TaskSpec`] into a [`Vda5050Order`].
///
/// The order contains a single destination node extracted from `TaskSpec.parameters`
/// (`target_x`, `target_y`) or `TaskSpec.target`. Edges are generated for
/// the path between origin and destination.
#[must_use]
pub fn task_spec_to_order(task: &TaskSpec, header: Vda5050Header) -> Vda5050Order {
    let target_node_id = task
        .target
        .clone()
        .unwrap_or_else(|| format!("TARGET-{}", &task.task_id.to_string()[..8]));

    let target_x = task
        .parameters
        .get("target_x")
        .and_then(serde_json::Value::as_f64)
        .unwrap_or(0.0);
    let target_y = task
        .parameters
        .get("target_y")
        .and_then(serde_json::Value::as_f64)
        .unwrap_or(0.0);

    let mut actions = Vec::new();
    if task.task_type != "navigate" {
        actions.push(Vda5050Action {
            action_type: task.task_type.clone(),
            action_id: format!("ACT-{}", &task.task_id.to_string()[..8]),
            blocking_type: BlockingType::Hard,
            action_parameters: host_extra_parameters(task),
        });
    }

    let destination = Vda5050Node {
        node_id: target_node_id.clone(),
        sequence_id: 2,
        released: true,
        node_position: Some(NodePosition {
            x: target_x,
            y: target_y,
            theta: 0.0,
            map_id: None,
        }),
        actions,
    };

    let origin = Vda5050Node {
        node_id: "ORIGIN".into(),
        sequence_id: 0,
        released: true,
        node_position: None,
        actions: vec![],
    };

    let edge = Vda5050Edge {
        edge_id: format!("ORIGIN-{target_node_id}"),
        sequence_id: 1,
        start_node_id: "ORIGIN".into(),
        end_node_id: target_node_id,
        released: true,
        max_speed: None,
        actions: vec![],
    };

    Vda5050Order {
        header,
        order_id: task.task_id.to_string(),
        order_update_id: 0,
        nodes: vec![origin, destination],
        edges: vec![edge],
    }
}

/// Turn the upstream's opaque extra data into VDA5050 action parameters
/// (ADR-036).
///
/// The keys are flattened rather than nested under `host_extra`, because a
/// vehicle's `actionParameters` are named by the action type's own contract —
/// that vocabulary belongs to the upstream and the AGV vendor, not to us. We
/// author none of our own here, so nothing of ours can be shadowed.
///
/// Sorted, because `TaskSpec.parameters` is a `HashMap`: unordered emission
/// would make the same order serialize differently between runs, which the
/// determinism gate reads as a behaviour change (ADR-026).
///
/// ⚠ **A pure transport carries none of this.** `navigate` tasks get no action
/// at all, and a VDA5050 order with no action has nowhere to hang parameters —
/// so a real AGV does not receive 발행 모드 A extras. That is a property of the
/// mode, not a defect here; the carrier appears with the pickup/drop-off
/// actions of 발행 모드 B/C. The stub adapter reads `TaskSpec.parameters`
/// directly and is unaffected.
fn host_extra_parameters(task: &TaskSpec) -> Vec<ActionParameter> {
    let Some(extra) = task.parameters.get(HOST_EXTRA_KEY) else {
        return Vec::new();
    };
    let Some(map) = extra.as_object() else {
        // Not an object (the Fleet boundary rejects those, but this mapper is
        // reachable from any `TaskSpec` source). Carry it whole rather than
        // drop it — dropping is the failure this slot exists to prevent.
        return vec![ActionParameter {
            key: HOST_EXTRA_KEY.into(),
            value: extra.clone(),
        }];
    };
    let mut params: Vec<ActionParameter> = map
        .iter()
        .map(|(key, value)| ActionParameter {
            key: key.clone(),
            value: value.clone(),
        })
        .collect();
    params.sort_by(|a, b| a.key.cmp(&b.key));
    params
}

/// Convert a Probe [`Interrupt`] into [`Vda5050InstantActions`].
#[must_use]
pub fn interrupt_to_instant_actions(
    interrupt: &Interrupt,
    header: Vda5050Header,
) -> Vda5050InstantActions {
    // VDA5050 keys `actionStates` by `actionId`, so a repeated interrupt with
    // a reused id (two Pauses in one connection) can be silently deduplicated
    // by the vehicle — every emission mints a fresh id.
    let nonce = Uuid::new_v4().simple().to_string();
    let nonce = &nonce[..8];
    let (action_type, action_id) = match interrupt {
        Interrupt::CancelTask { task_id } => (
            "cancelOrder",
            format!("IA-cancel-{}-{nonce}", &task_id.to_string()[..8]),
        ),
        Interrupt::Pause => ("startPause", format!("IA-pause-{nonce}")),
        Interrupt::Resume => ("stopPause", format!("IA-resume-{nonce}")),
        Interrupt::EmergencyStop => ("emergencyStop", format!("IA-estop-{nonce}")),
        // `Interrupt` is `#[non_exhaustive]` (ADR-019 semver): an interrupt
        // this mapper does not know cannot be expressed as a specific VDA5050
        // action — pause the vehicle (fail-safe) rather than drop it.
        _ => ("startPause", format!("IA-unknown-interrupt-{nonce}")),
    };

    Vda5050InstantActions {
        header,
        instant_actions: vec![Vda5050Action {
            action_type: action_type.into(),
            action_id,
            blocking_type: BlockingType::Hard,
            action_parameters: vec![],
        }],
    }
}

/// Convert Probe [`RobotOperatingMode`] to VDA5050 [`OperatingMode`] + `driving` flag.
#[must_use]
pub fn operating_mode_to_vda5050(mode: RobotOperatingMode) -> (OperatingMode, bool) {
    match mode {
        RobotOperatingMode::Navigating | RobotOperatingMode::Avoiding => {
            (OperatingMode::Automatic, true)
        }
        RobotOperatingMode::Idle
        | RobotOperatingMode::Working
        | RobotOperatingMode::EmergencyStop => (OperatingMode::Automatic, false),
        RobotOperatingMode::ManualControl => (OperatingMode::Manual, false),
        RobotOperatingMode::Fault | RobotOperatingMode::Initializing => {
            (OperatingMode::Service, false)
        }
        // `RobotOperatingMode` is `#[non_exhaustive]` (ADR-019 semver): an
        // unknown mode maps conservatively — not driving, Service.
        _ => (OperatingMode::Service, false),
    }
}

// ── VDA5050 → Probe ─────────────────────────────────────────────────────

/// Convert a [`Vda5050State`] into a [`RobotStateUpdated`].
#[must_use]
pub fn state_to_robot_state_updated(state: &Vda5050State, robot_id: Uuid) -> RobotStateUpdated {
    // A missing `agvPosition` and a present-but-`localized: false` one mean the
    // same thing downstream: the coordinates carry no map meaning yet (이월
    // A4-a). Both must stay distinguishable from a genuine pose at the origin —
    // an un-localized robot reports (0, 0), and the origin is a real place.
    let (x, y, theta, localized) = state
        .agv_position
        .as_ref()
        .map_or((0.0, 0.0, 0.0, false), |p| (p.x, p.y, p.theta, p.localized));

    let velocity = state
        .velocity
        .as_ref()
        .map_or(0.0, |v| (v.vx * v.vx + v.vy * v.vy).sqrt());

    let mode = operating_mode_from_vda5050(state.operating_mode, state.driving, state.paused);

    RobotStateUpdated {
        robot_id,
        x,
        y,
        theta,
        velocity,
        battery: state.battery_state.state_of_charge / 100.0,
        localized,
        mode,
        active_capabilities: vec![],
        extra: None,
    }
}

/// Convert VDA5050 operating mode + flags to Probe [`RobotOperatingMode`].
#[must_use]
pub fn operating_mode_from_vda5050(
    mode: OperatingMode,
    driving: bool,
    paused: bool,
) -> RobotOperatingMode {
    if paused {
        return RobotOperatingMode::Idle;
    }
    match mode {
        OperatingMode::Automatic | OperatingMode::SemiAutomatic => {
            if driving {
                RobotOperatingMode::Navigating
            } else {
                RobotOperatingMode::Idle
            }
        }
        OperatingMode::Manual => RobotOperatingMode::ManualControl,
        OperatingMode::Service | OperatingMode::TeachIn => RobotOperatingMode::Fault,
    }
}

/// Convert VDA5050 [`ActionState`] to Probe [`RobotTaskEvent`], if applicable.
#[must_use]
pub fn action_state_to_task_event(
    action_state: &ActionState,
    robot_id: Uuid,
    task_id: Uuid,
) -> Option<RobotTaskEvent> {
    match action_state.action_status {
        ActionStatus::Running => Some(RobotTaskEvent::TaskStarted { robot_id, task_id }),
        ActionStatus::Finished => Some(RobotTaskEvent::TaskCompleted { robot_id, task_id }),
        ActionStatus::Failed => Some(RobotTaskEvent::TaskFailed {
            robot_id,
            task_id,
            error: action_state
                .result_description
                .clone()
                .unwrap_or_else(|| "action failed".into()),
        }),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{AgvPosition, BatteryState, Velocity};

    fn sample_header() -> Vda5050Header {
        Vda5050Header::new(1, "2026-04-04T12:00:00.000Z", "Test", "SR-001")
    }

    // ── Probe → VDA5050 ─────────────────────────────────────────────

    // RATIONALE: bit-exact sentinel — f64 literals (10.0, 20.0) flow from
    // `TaskSpec` params through `task_spec_to_order` into `NodePosition.x/y`
    // without any arithmetic. Strict equality is the pass-through invariant.
    #[allow(clippy::float_cmp)]
    #[test]
    fn task_spec_to_order_navigate() {
        let task = TaskSpec::new(Uuid::new_v4(), "navigate")
            .with_target("NODE-A")
            .with_param("target_x", serde_json::json!(10.0))
            .with_param("target_y", serde_json::json!(20.0));
        let order = task_spec_to_order(&task, sample_header());
        assert_eq!(order.order_id, task.task_id.to_string());
        assert_eq!(order.nodes.len(), 2);
        assert_eq!(order.nodes[1].node_id, "NODE-A");
        let pos = order.nodes[1].node_position.as_ref().unwrap();
        assert_eq!(pos.x, 10.0);
        assert_eq!(pos.y, 20.0);
        // Navigate tasks have no node actions
        assert!(order.nodes[1].actions.is_empty());
    }

    #[test]
    fn task_spec_to_order_dock() {
        let task = TaskSpec::new(Uuid::new_v4(), "dock").with_target("DOCK-01");
        let order = task_spec_to_order(&task, sample_header());
        assert_eq!(order.nodes[1].actions.len(), 1);
        assert_eq!(order.nodes[1].actions[0].action_type, "dock");
    }

    #[test]
    fn task_spec_to_order_no_target() {
        let task = TaskSpec::new(Uuid::new_v4(), "navigate");
        let order = task_spec_to_order(&task, sample_header());
        // Should auto-generate target node ID
        assert!(order.nodes[1].node_id.starts_with("TARGET-"));
    }

    #[test]
    fn interrupt_cancel_to_instant_action() {
        let tid = Uuid::new_v4();
        let ia =
            interrupt_to_instant_actions(&Interrupt::CancelTask { task_id: tid }, sample_header());
        assert_eq!(ia.instant_actions.len(), 1);
        assert_eq!(ia.instant_actions[0].action_type, "cancelOrder");
    }

    #[test]
    fn interrupt_pause_resume_estop() {
        for (interrupt, expected_type) in [
            (Interrupt::Pause, "startPause"),
            (Interrupt::Resume, "stopPause"),
            (Interrupt::EmergencyStop, "emergencyStop"),
        ] {
            let ia = interrupt_to_instant_actions(&interrupt, sample_header());
            assert_eq!(ia.instant_actions[0].action_type, expected_type);
        }
    }

    #[test]
    fn instant_action_ids_unique_per_emission() {
        // A vehicle keys actionStates by actionId — a second Pause reusing the
        // first one's id can be swallowed as a duplicate.
        let a = interrupt_to_instant_actions(&Interrupt::Pause, sample_header());
        let b = interrupt_to_instant_actions(&Interrupt::Pause, sample_header());
        assert_ne!(
            a.instant_actions[0].action_id,
            b.instant_actions[0].action_id
        );
    }

    // ── Operating Mode Conversion ───────────────────────────────────

    #[test]
    fn operating_mode_probe_to_vda5050() {
        let cases = [
            (RobotOperatingMode::Idle, OperatingMode::Automatic, false),
            (
                RobotOperatingMode::Navigating,
                OperatingMode::Automatic,
                true,
            ),
            (RobotOperatingMode::Working, OperatingMode::Automatic, false),
            (
                RobotOperatingMode::ManualControl,
                OperatingMode::Manual,
                false,
            ),
            (RobotOperatingMode::Fault, OperatingMode::Service, false),
        ];
        for (probe_mode, expected_vda, expected_driving) in cases {
            let (vda_mode, driving) = operating_mode_to_vda5050(probe_mode);
            assert_eq!(vda_mode, expected_vda, "mode mismatch for {probe_mode:?}");
            assert_eq!(
                driving, expected_driving,
                "driving mismatch for {probe_mode:?}"
            );
        }
    }

    #[test]
    fn operating_mode_vda5050_to_probe() {
        assert_eq!(
            operating_mode_from_vda5050(OperatingMode::Automatic, true, false),
            RobotOperatingMode::Navigating,
        );
        assert_eq!(
            operating_mode_from_vda5050(OperatingMode::Automatic, false, false),
            RobotOperatingMode::Idle,
        );
        assert_eq!(
            operating_mode_from_vda5050(OperatingMode::Manual, false, false),
            RobotOperatingMode::ManualControl,
        );
        assert_eq!(
            operating_mode_from_vda5050(OperatingMode::Service, false, false),
            RobotOperatingMode::Fault,
        );
        // Paused overrides everything
        assert_eq!(
            operating_mode_from_vda5050(OperatingMode::Automatic, true, true),
            RobotOperatingMode::Idle,
        );
    }

    // ── VDA5050 → Probe ─────────────────────────────────────────────

    // RATIONALE: bit-exact sentinel — `AgvPosition` literals (5.0, 10.0, 1.0)
    // are copied verbatim into `RobotStateUpdated.x/y/theta` with no
    // arithmetic. Derived fields already use `.abs() < 1e-10` tolerance form;
    // the strict checks here cover only the pass-through invariant.
    #[allow(clippy::float_cmp)]
    #[test]
    fn state_to_robot_state() {
        let state = Vda5050State {
            header: sample_header(),
            order_id: "ORD-001".into(),
            order_update_id: 0,
            last_node_id: None,
            last_node_sequence_id: None,
            driving: true,
            paused: false,
            operating_mode: OperatingMode::Automatic,
            agv_position: Some(AgvPosition {
                x: 5.0,
                y: 10.0,
                theta: 1.0,
                map_id: None,
                localized: true,
            }),
            velocity: Some(Velocity {
                vx: 1.0,
                vy: 0.0,
                omega: 0.0,
            }),
            battery_state: BatteryState {
                state_of_charge: 75.0,
                charging: false,
            },
            action_states: vec![],
            errors: vec![],
        };
        let rid = Uuid::new_v4();
        let updated = state_to_robot_state_updated(&state, rid);
        assert_eq!(updated.robot_id, rid);
        assert_eq!(updated.x, 5.0);
        assert_eq!(updated.y, 10.0);
        assert_eq!(updated.theta, 1.0);
        assert!((updated.velocity - 1.0).abs() < 1e-10);
        assert!((updated.battery - 0.75).abs() < 1e-10);
        assert_eq!(updated.mode, RobotOperatingMode::Navigating);
        assert!(updated.localized);
    }

    /// 이월 A4-a — an AGV that reports a position it has not localized must not
    /// arrive downstream looking like a robot parked at those coordinates.
    /// VDA5050 keeps sending x/y/theta in that state; only the flag separates
    /// "here" from "I don't know yet".
    #[test]
    fn unlocalized_position_is_not_a_pose() {
        let state = Vda5050State {
            header: sample_header(),
            order_id: String::new(),
            order_update_id: 0,
            last_node_id: None,
            last_node_sequence_id: None,
            driving: false,
            paused: false,
            operating_mode: OperatingMode::Automatic,
            agv_position: Some(AgvPosition {
                x: 0.0,
                y: 0.0,
                theta: 0.0,
                map_id: None,
                localized: false,
            }),
            velocity: None,
            battery_state: BatteryState {
                state_of_charge: 100.0,
                charging: false,
            },
            action_states: vec![],
            errors: vec![],
        };
        let updated = state_to_robot_state_updated(&state, Uuid::new_v4());
        assert!(!updated.localized);
    }

    // RATIONALE: bit-exact sentinel — `agv_position = None` / `velocity = None`
    // causes `state_to_robot_state_updated` to write `0.0` default constants.
    // Strict equality verifies the None-branch constant semantics.
    #[allow(clippy::float_cmp)]
    #[test]
    fn state_without_position() {
        let state = Vda5050State {
            header: sample_header(),
            order_id: String::new(),
            order_update_id: 0,
            last_node_id: None,
            last_node_sequence_id: None,
            driving: false,
            paused: false,
            operating_mode: OperatingMode::Automatic,
            agv_position: None,
            velocity: None,
            battery_state: BatteryState {
                state_of_charge: 100.0,
                charging: false,
            },
            action_states: vec![],
            errors: vec![],
        };
        let updated = state_to_robot_state_updated(&state, Uuid::new_v4());
        assert_eq!(updated.x, 0.0);
        assert_eq!(updated.velocity, 0.0);
        // No `agvPosition` at all is the same downstream verdict as one that
        // says `localized: false` — the zeros are filler, not a pose.
        assert!(!updated.localized);
    }

    // ── Action State → Task Event ───────────────────────────────────

    #[test]
    fn action_state_running_to_started() {
        let as_ = ActionState {
            action_id: "A-001".into(),
            action_type: "navigate".into(),
            action_status: ActionStatus::Running,
            result_description: None,
        };
        let event = action_state_to_task_event(&as_, Uuid::new_v4(), Uuid::new_v4());
        assert!(matches!(event, Some(RobotTaskEvent::TaskStarted { .. })));
    }

    #[test]
    fn action_state_finished_to_completed() {
        let as_ = ActionState {
            action_id: "A-001".into(),
            action_type: "dock".into(),
            action_status: ActionStatus::Finished,
            result_description: None,
        };
        let event = action_state_to_task_event(&as_, Uuid::new_v4(), Uuid::new_v4());
        assert!(matches!(event, Some(RobotTaskEvent::TaskCompleted { .. })));
    }

    #[test]
    fn action_state_failed_to_task_failed() {
        let as_ = ActionState {
            action_id: "A-001".into(),
            action_type: "pick".into(),
            action_status: ActionStatus::Failed,
            result_description: Some("gripper fault".into()),
        };
        let event = action_state_to_task_event(&as_, Uuid::new_v4(), Uuid::new_v4());
        match event {
            Some(RobotTaskEvent::TaskFailed { error, .. }) => {
                assert_eq!(error, "gripper fault");
            }
            _ => panic!("expected TaskFailed"),
        }
    }

    #[test]
    fn action_state_waiting_returns_none() {
        let as_ = ActionState {
            action_id: "A-001".into(),
            action_type: "pick".into(),
            action_status: ActionStatus::Waiting,
            result_description: None,
        };
        assert!(action_state_to_task_event(&as_, Uuid::new_v4(), Uuid::new_v4()).is_none());
    }
}
