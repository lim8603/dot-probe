use probe_fleet_interface::error::AdapterError;
use probe_fleet_interface::state::{
    EmergencyStopRelease, RobotFaultState, RobotModeState, RobotRunState, RobotStateUpdated,
    RobotTaskEvent,
};
use probe_fleet_interface::types::{HOST_EXTRA_KEY, Interrupt, TaskSpec};
use uuid::Uuid;

use crate::types::{
    ActionParameter, ActionState, ActionStatus, ActiveEmergencyStop, BlockingType, ErrorLevel,
    NodePosition, OperatingMode, SafetyState, Vda5050Action, Vda5050Edge, Vda5050Error,
    Vda5050Header, Vda5050InstantActions, Vda5050Node, Vda5050Order, Vda5050State,
};

// ── Probe → VDA5050 ─────────────────────────────────────────────────────

/// Convert a [`TaskSpec`] into a [`Vda5050Order`].
///
/// The order has two nodes joined by one edge: a placeholder `ORIGIN` node with no
/// position, and the destination. The destination's node id is the id of the
/// place `TaskSpec.target` binds (or `TARGET-<first 8 chars of the task id>`), its position `target_x` /
/// `target_y` from `TaskSpec.parameters` (0 when absent). A task other than
/// `navigate` becomes one hard-blocking action on the destination node. The order
/// id is the task id.
///
/// # Errors
/// [`AdapterError::UnsupportedCapability`] for a task that names a slot of the
/// robot's payload deck: the order has no place for it, and sent without it the
/// robot would move the payload through whichever slot it chose. See ADR-114.
pub fn task_spec_to_order(
    task: &TaskSpec,
    header: Vda5050Header,
) -> Result<Vda5050Order, AdapterError> {
    if let Some(slot) = task.equipment.as_ref().and_then(|e| e.slot.as_ref()) {
        return Err(AdapterError::UnsupportedCapability(format!(
            "a VDA5050 order cannot name payload slot `{slot}`"
        )));
    }
    let target_node_id = task.target.as_ref().map_or_else(
        || format!("TARGET-{}", &task.task_id.to_string()[..8]),
        |target| target.place().to_owned(),
    );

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
        maximum_speed: None,
        actions: vec![],
    };

    Ok(Vda5050Order {
        header,
        order_id: task.task_id.to_string(),
        order_update_id: 0,
        nodes: vec![origin, destination],
        edges: vec![edge],
    })
}

/// The upstream's extra data as VDA5050 action parameters (ADR-036).
///
/// Flattened, not nested: `actionParameters` names belong to the upstream and
/// the vendor, and we author none of our own here. Sorted because
/// `TaskSpec.parameters` is a `HashMap`, and the parameter order must be deterministic.
///
/// A `navigate` task has no action, so the extras of a plain transfer order reach
/// no real AGV — they travel only on tasks that carry an action.
fn host_extra_parameters(task: &TaskSpec) -> Vec<ActionParameter> {
    let Some(extra) = task.parameters.get(HOST_EXTRA_KEY) else {
        return Vec::new();
    };
    let Some(map) = extra.as_object() else {
        // Carry it whole rather than drop it — dropping is what this prevents.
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
///
/// Returns `None` for a speed cap, a release and a question about the route,
/// which the caller refuses rather than sends. VDA5050 caps a vehicle by the
/// `maximumSpeed` of the edges an order update releases, and releases the nodes
/// and edges of its order itself, not by instant actions; paused in their place,
/// the vehicle would stand while the fleet takes it to be driving. See ADR-103
/// and ADR-113.
#[must_use]
pub fn interrupt_to_instant_actions(
    interrupt: &Interrupt,
    header: Vda5050Header,
) -> Option<Vda5050InstantActions> {
    // VDA5050 keys `actionStates` by `actionId`, so a repeated interrupt with
    // a reused id (two Pauses in one connection) can be silently deduplicated
    // by the vehicle — every emission mints a fresh id.
    let nonce = Uuid::new_v4().simple().to_string();
    let nonce = &nonce[..8];
    let (action_type, action_id) = match interrupt {
        Interrupt::SpeedCap { .. } | Interrupt::Release { .. } | Interrupt::SayRoute => {
            return None;
        }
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

    Some(Vda5050InstantActions {
        header,
        instant_actions: vec![Vda5050Action {
            action_type: action_type.into(),
            action_id,
            blocking_type: BlockingType::Hard,
            action_parameters: vec![],
        }],
    })
}

/// Convert Probe [`RobotModeState`] to the VDA5050 [`OperatingMode`] field.
///
/// One axis to one field: the fault axis is not an input, so an emergency-stopped
/// robot cannot go out on the wire as "automatic and fine". Faults travel in
/// `errors` and `safetyState`, where the protocol puts them.
#[must_use]
#[allow(
    clippy::match_same_arms,
    reason = "the Maintenance arm is a deliberate mapping and the wildcard is the \
              conservative fallback for Unknown and future variants; merging them \
              would erase which is which"
)]
pub const fn operating_mode_to_vda5050(mode: RobotModeState) -> OperatingMode {
    match mode {
        RobotModeState::Automatic => OperatingMode::Automatic,
        RobotModeState::SemiAutomatic => OperatingMode::SemiAutomatic,
        RobotModeState::Manual => OperatingMode::Manual,
        // `Service` is the closest VDA5050 value for a maintenance key. `TeachIn`
        // is the other member of that pair; we do not distinguish them inbound
        // either, so round-tripping settles on `Service`.
        RobotModeState::Maintenance => OperatingMode::Service,
        // `Unknown`, and any variant added to this `#[non_exhaustive]` enum
        // (ADR-019 semver), map conservatively — never to `Automatic`.
        _ => OperatingMode::Service,
    }
}

/// Convert Probe [`RobotRunState`] to the VDA5050 `driving` flag.
///
/// One flag, because the other one is not derived from this axis: `paused` is its
/// own field on both sides. VDA5050 has no way to say "idle vs working" — only
/// whether the vehicle is moving.
#[must_use]
pub const fn run_state_to_vda5050_driving(run_state: RobotRunState) -> bool {
    matches!(run_state, RobotRunState::Navigating)
}

/// Build the VDA5050 [`SafetyState`] a Probe fault axis implies.
///
/// The counterpart of [`fault_from_vda5050`], so an emergency stop leaves by the
/// same door it arrives through. `Fault` produces **no** emergency stop here — a
/// fault travels in `errors`, and claiming a stop the vehicle never signalled
/// would send someone looking for a button nobody pressed.
#[must_use]
pub const fn safety_state_to_vda5050(
    fault: RobotFaultState,
    release: Option<EmergencyStopRelease>,
    field_violation: bool,
) -> SafetyState {
    let active_emergency_stop = match fault {
        RobotFaultState::EmergencyStop => match release {
            Some(EmergencyStopRelease::Remote) => ActiveEmergencyStop::Remote,
            // An emergency stop with no recorded release authority goes out as
            // `MANUAL`: someone has to walk to the vehicle. Guessing `REMOTE`
            // would tell an operator to clear it from a desk.
            _ => ActiveEmergencyStop::Manual,
        },
        _ => ActiveEmergencyStop::None,
    };
    SafetyState {
        active_emergency_stop,
        field_violation,
    }
}

// ── VDA5050 → Probe ─────────────────────────────────────────────────────

/// Convert a [`Vda5050State`] into a [`RobotStateUpdated`].
#[must_use]
pub fn state_to_robot_state_updated(state: &Vda5050State, robot_id: Uuid) -> RobotStateUpdated {
    // A missing `agvPosition` and a present-but-`localized: false` one mean the
    // same thing downstream: the coordinates carry no map meaning yet. Both must
    // stay distinguishable from a genuine pose at the origin — an un-localized
    // robot reports (0, 0), and the origin is a real place.
    let (x, y, theta, localized) = state
        .agv_position
        .as_ref()
        .map_or((0.0, 0.0, 0.0, false), |p| (p.x, p.y, p.theta, p.localized));

    let velocity = state
        .velocity
        .as_ref()
        .map_or(0.0, |v| (v.vx * v.vx + v.vy * v.vy).sqrt());

    RobotStateUpdated {
        doors_left_open: Vec::new(),
        slot_loads: Vec::new(),
        system_reset_refusals: Vec::new(),
        ending_for_system_reset: false,
        robot_id,
        x,
        y,
        theta,
        velocity,
        battery: Some(state.battery_state.state_of_charge / 100.0),
        localized,
        mode: operating_mode_from_vda5050(state.operating_mode),
        run_state: run_state_from_vda5050(state.driving),
        // Carried straight through: the vehicle's own flag, not something we derive.
        // Keeping it beside the run state is what preserves *what the robot was doing
        // when it was held*.
        paused: state.paused,
        fault: fault_from_vda5050(&state.errors, state.safety_state),
        estop_release: estop_release_from_vda5050(state.safety_state),
        // Observed, never judged: a violated protective field means a person is
        // in front of the vehicle, not that the vehicle is broken.
        field_violation: state.safety_state.is_some_and(|s| s.field_violation),
        active_capabilities: vec![],
        // The AGV echoes the `orderId` we sent, which is the task's UUID (this
        // mapper's dispatch side sets `order_id: task.task_id.to_string()`). Parsing
        // it back tells the fleet which task the robot is on, so the binding can be
        // reconstructed after a fleet restart (ADR-051 D2). Empty (no active order)
        // or a foreign master's non-UUID id parses to `None`.
        executing_task: Uuid::parse_str(&state.order_id).ok(),
        // VDA5050 cannot carry these (ADR-051 D2): it has no mission concept (an
        // order is a flat node/edge graph, `orderId` = the task id), and its
        // `nodeStates` drop off as nodes are traversed rather than naming finished
        // Probe tasks. So a VDA5050 robot reports no mission and no completed frontier
        // — this is exactly the expressiveness gap that makes `FleetPersist` (not
        // robot-reported progress) the recovery path for a lossy channel (the fleet's
        // `recovery_policy_for` returns `FleetPersist` for it).
        executing_mission: None,
        completed_tasks: vec![],
        // The order this mapper sends names the destination only, not the fleet's
        // route, so `lastNodeSequenceId` counts nothing the fleet's route does:
        // the fleet reads such a robot's way from its position.
        route_next: None,
        release: None,
        // VDA5050 states none of these: the order the mapper sends names no route
        // of the fleet's, `distanceSinceLastNode` counts from a node of its own
        // order, and `agvPosition` has no height.
        route_offset_mm: None,
        held_route: None,
        map_id: state
            .agv_position
            .as_ref()
            .and_then(|p| p.map_id.clone())
            .filter(|map| !map.is_empty()),
        z: None,
        speed_cap: None,
        // No graded alarm list from VDA5050 (ADR-054 D4): the protocol carries only
        // two error levels (WARNING/FATAL) and no recovery kind, so it cannot express
        // the grade + `AlarmRecovery` the alarm axis needs. The one bit it does carry
        // rides `fault` above; conduit is the authority for the graded detail. Nothing
        // synthesizes an approximate grade from `errors`.
        alarms: vec![],
        extra: None,
        load: None,
        // VDA5050 has no self-check progress; a robot that does not say is shown
        // as not saying.
        self_check: None,
        // VDA5050 states no limit a robot drives by, nor where it came from.
        drive_limits: None,
        field_stand_reach_m: None,
        // TODO: read the `probe.link` information entry once this adapter has I/O.
        link: None,
        handover: probe_fleet_interface::HandoverReport::default(),
    }
}

/// Convert the VDA5050 `operatingMode` field to Probe [`RobotModeState`].
///
/// One field to one axis. The `driving` / `paused` flags are **not** read here:
/// folding `paused: true` into the mode would lose the mode itself — a robot held
/// with the key turned to manual would land in the ledger as idle, and idle
/// robots get work assigned to them.
#[must_use]
pub const fn operating_mode_from_vda5050(mode: OperatingMode) -> RobotModeState {
    match mode {
        OperatingMode::Automatic => RobotModeState::Automatic,
        OperatingMode::SemiAutomatic => RobotModeState::SemiAutomatic,
        OperatingMode::Manual => RobotModeState::Manual,
        // A maintenance key is **not a fault** — ISO 3691-4 defines
        // `maintenance mode` as manual operation of functions for maintenance
        // reasons. Reporting it as a fault sends someone to repair a machine that
        // is already being serviced.
        OperatingMode::Service | OperatingMode::TeachIn => RobotModeState::Maintenance,
    }
}

/// Convert the VDA5050 `driving` flag to Probe [`RobotRunState`].
///
/// `paused` is **not** read here — it travels as its own flag, so a vehicle held
/// mid-drive keeps `Navigating` and says `paused: true` beside it. Folding the two
/// would throw away what the robot was doing.
///
/// The flag cannot distinguish idle from working either, so a stationary robot reads
/// as [`Idle`](RobotRunState::Idle) — the Fleet knows better from its own task
/// ledger and does not need the vehicle's opinion.
#[must_use]
pub const fn run_state_from_vda5050(driving: bool) -> RobotRunState {
    if driving {
        RobotRunState::Navigating
    } else {
        RobotRunState::Idle
    }
}

/// Derive Probe [`RobotFaultState`] from the VDA5050 `errors` list **and the
/// safety state**.
///
/// VDA5050 carries abnormalities as a **list**, not a state value — which is the
/// protocol's own reason for keeping this axis separate from the mode. A fatal
/// entry is a fault; warnings are not.
///
/// ⚠ **An emergency stop is not in that list.** The protocol says it in
/// `safetyState.activeEmergencyStop` (§7.8). A reader of `errors` alone would see
/// a real AGV standing on its emergency stop with no accompanying error as
/// healthy, and the fleet would assign it work.
///
/// The emergency stop **outranks** a fatal error when both arrive: they are
/// cleared by different procedures, and the one that needs a person to walk over
/// and turn a button is the one the operator must be told about first.
#[must_use]
pub fn fault_from_vda5050(errors: &[Vda5050Error], safety: Option<SafetyState>) -> RobotFaultState {
    if estop_release_from_vda5050(safety).is_some() {
        RobotFaultState::EmergencyStop
    } else if errors.iter().any(|e| e.error_level == ErrorLevel::Fatal) {
        RobotFaultState::Fault
    } else {
        RobotFaultState::None
    }
}

/// Who has to release the active emergency stop, if one is active.
///
/// `None` covers three different situations that all mean *"do not report an
/// emergency stop"*: the vehicle said `NONE`, the vehicle did not send a safety
/// state at all, or a future protocol value we do not know. The last one is why
/// the match is written as a positive list.
#[must_use]
pub fn estop_release_from_vda5050(safety: Option<SafetyState>) -> Option<EmergencyStopRelease> {
    match safety?.active_emergency_stop {
        ActiveEmergencyStop::Manual => Some(EmergencyStopRelease::Manual),
        ActiveEmergencyStop::Remote => Some(EmergencyStopRelease::Remote),
        ActiveEmergencyStop::None => None,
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
            door: None,
            robot_id,
            task_id,
            error: action_state
                .result_description
                .clone()
                .unwrap_or_else(|| "action failed".into()),
            handshake: None,
            attempt: 0,
        }),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{AgvPosition, BatteryState, Velocity};
    use probe_fleet_interface::types::TaskBinding;

    fn sample_header() -> Vda5050Header {
        Vda5050Header::new(1, "2026-04-04T12:00:00.000Z", "Test", "SR-001")
    }

    /// A stationary, localized, automatic AGV with nothing wrong — the baseline
    /// each mode / run-state / fault test perturbs in exactly one place.
    fn sample_state() -> Vda5050State {
        Vda5050State {
            header: sample_header(),
            order_id: "ORD-001".into(),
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
                localized: true,
            }),
            velocity: None,
            battery_state: BatteryState {
                state_of_charge: 100.0,
                charging: false,
            },
            safety_state: Some(SafetyState {
                active_emergency_stop: ActiveEmergencyStop::None,
                field_violation: false,
            }),
            action_states: vec![],
            errors: vec![],
        }
    }

    // ── Probe → VDA5050 ─────────────────────────────────────────────

    /// An order has no place for a payload slot: a task that names one is refused,
    /// not sent without it.
    #[test]
    fn a_task_that_names_a_slot_makes_no_order() {
        let step = |slot: Option<&str>| probe_fleet_interface::equipment::EquipmentStep {
            equipment_id: "EQ-1".into(),
            port: "P-1".into(),
            contact_node: "N-1".into(),
            level: None,
            contact_offset: None,
            dock_tolerance: None,
            direction: None,
            protocol: None,
            comm_id: None,
            retries: 0,
            slot: slot.map(str::to_owned),
        };
        let task = |slot| TaskSpec::new(Uuid::new_v4(), "pick").with_equipment(step(slot));
        assert!(task_spec_to_order(&task(None), sample_header()).is_ok());
        assert!(matches!(
            task_spec_to_order(&task(Some("A2")), sample_header()),
            Err(AdapterError::UnsupportedCapability(why)) if why.contains("A2")
        ));
    }

    // RATIONALE: bit-exact sentinel — f64 literals (10.0, 20.0) flow from
    // `TaskSpec` params through `task_spec_to_order` into `NodePosition.x/y`
    // without any arithmetic. Strict equality is the pass-through invariant.
    #[allow(clippy::float_cmp)]
    #[test]
    fn task_spec_to_order_navigate() {
        let task = TaskSpec::new(Uuid::new_v4(), "navigate")
            .with_target(TaskBinding::node("NODE-A"))
            .with_param("target_x", serde_json::json!(10.0))
            .with_param("target_y", serde_json::json!(20.0));
        let order = task_spec_to_order(&task, sample_header()).expect("an order");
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
        let task = TaskSpec::new(Uuid::new_v4(), "dock").with_target(TaskBinding::node("DOCK-01"));
        let order = task_spec_to_order(&task, sample_header()).expect("an order");
        assert_eq!(order.nodes[1].actions.len(), 1);
        assert_eq!(order.nodes[1].actions[0].action_type, "dock");
    }

    #[test]
    fn task_spec_to_order_no_target() {
        let task = TaskSpec::new(Uuid::new_v4(), "navigate");
        let order = task_spec_to_order(&task, sample_header()).expect("an order");
        // Should auto-generate target node ID
        assert!(order.nodes[1].node_id.starts_with("TARGET-"));
    }

    #[test]
    fn interrupt_cancel_to_instant_action() {
        let tid = Uuid::new_v4();
        let ia =
            interrupt_to_instant_actions(&Interrupt::CancelTask { task_id: tid }, sample_header())
                .unwrap();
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
            let ia = interrupt_to_instant_actions(&interrupt, sample_header()).unwrap();
            assert_eq!(ia.instant_actions[0].action_type, expected_type);
        }
    }

    /// A speed cap, a lifted one or one of 0 alike, makes no instant action:
    /// above all no `startPause`, which would stand the vehicle while the fleet
    /// takes it to be driving.
    #[test]
    fn a_speed_cap_is_refused_rather_than_paused() {
        for speed_cap_mmps in [Some(600), Some(0), None] {
            let cap = Interrupt::SpeedCap {
                task_id: Uuid::new_v4(),
                attempt: 1,
                revision: 1,
                speed_cap_mmps,
            };
            assert!(interrupt_to_instant_actions(&cap, sample_header()).is_none());
        }
    }

    /// A release or a question about the route is not an instant action either:
    /// the wildcard that pauses a vehicle for an interrupt this mapper does not
    /// know must not take them.
    #[test]
    fn a_release_and_a_question_about_the_route_are_refused_rather_than_paused() {
        let release = Interrupt::Release {
            task_id: Uuid::new_v4(),
            attempt: 1,
            revision: 1,
            released_until: 2,
            released_beyond_mm: 0,
            route_hash: "4277c6d141ae8379".to_owned(),
        };
        assert!(interrupt_to_instant_actions(&release, sample_header()).is_none());
        assert!(interrupt_to_instant_actions(&Interrupt::SayRoute, sample_header()).is_none());
    }

    /// The map the vehicle names in its position is the map of the state; none,
    /// or an empty name, is no map said.
    #[test]
    fn the_map_of_the_position_reaches_the_state() {
        let mut state = sample_state();
        state.agv_position = Some(AgvPosition {
            x: 1.0,
            y: 2.0,
            theta: 0.0,
            map_id: Some("floor-1".into()),
            localized: true,
        });
        let said = state_to_robot_state_updated(&state, Uuid::new_v4());
        assert_eq!(said.map_id.as_deref(), Some("floor-1"));
        assert_eq!(said.z, None);
        if let Some(position) = state.agv_position.as_mut() {
            position.map_id = Some(String::new());
        }
        assert_eq!(
            state_to_robot_state_updated(&state, Uuid::new_v4()).map_id,
            None
        );
        state.agv_position = None;
        assert_eq!(
            state_to_robot_state_updated(&state, Uuid::new_v4()).map_id,
            None
        );
    }

    #[test]
    fn instant_action_ids_unique_per_emission() {
        // A vehicle keys actionStates by actionId — a second Pause reusing the
        // first one's id can be swallowed as a duplicate.
        let a = interrupt_to_instant_actions(&Interrupt::Pause, sample_header()).unwrap();
        let b = interrupt_to_instant_actions(&Interrupt::Pause, sample_header()).unwrap();
        assert_ne!(
            a.instant_actions[0].action_id,
            b.instant_actions[0].action_id
        );
    }

    // ── Operating Mode Conversion ───────────────────────────────────

    #[test]
    fn operating_mode_probe_to_vda5050() {
        let cases = [
            (RobotModeState::Automatic, OperatingMode::Automatic),
            (RobotModeState::SemiAutomatic, OperatingMode::SemiAutomatic),
            (RobotModeState::Manual, OperatingMode::Manual),
            (RobotModeState::Maintenance, OperatingMode::Service),
            (RobotModeState::Unknown, OperatingMode::Service),
        ];
        for (probe_mode, expected_vda) in cases {
            assert_eq!(
                operating_mode_to_vda5050(probe_mode),
                expected_vda,
                "mode mismatch for {probe_mode:?}"
            );
        }
    }

    #[test]
    fn only_navigating_is_driving() {
        assert!(run_state_to_vda5050_driving(RobotRunState::Navigating));
        for run_state in [
            RobotRunState::Initializing,
            RobotRunState::Idle,
            RobotRunState::Working,
        ] {
            assert!(
                !run_state_to_vda5050_driving(run_state),
                "{run_state:?} is stationary"
            );
        }
    }

    /// An emergency-stopped robot must not go out as `(Automatic, false)`:
    /// **"automatic and fine"**. The mode axis cannot carry a fault, so the only way to
    /// state one is `errors`, and `Automatic` means only what it says.
    #[test]
    fn a_fault_cannot_be_reported_as_automatic() {
        // The fault axis is not an input to the mode mapping at all — there is no
        // signature through which an emergency stop could become `Automatic`.
        assert_eq!(
            operating_mode_to_vda5050(RobotModeState::Manual),
            OperatingMode::Manual
        );
        // And nothing outside `Automatic`/`SemiAutomatic` maps to an automatic
        // wire value.
        for mode in [
            RobotModeState::Unknown,
            RobotModeState::Manual,
            RobotModeState::Maintenance,
        ] {
            assert_ne!(
                operating_mode_to_vda5050(mode),
                OperatingMode::Automatic,
                "{mode:?} must not go out as automatic"
            );
        }
    }

    #[test]
    fn operating_mode_vda5050_to_probe() {
        assert_eq!(
            operating_mode_from_vda5050(OperatingMode::Automatic),
            RobotModeState::Automatic,
        );
        assert_eq!(
            operating_mode_from_vda5050(OperatingMode::SemiAutomatic),
            RobotModeState::SemiAutomatic,
        );
        assert_eq!(
            operating_mode_from_vda5050(OperatingMode::Manual),
            RobotModeState::Manual,
        );
    }

    /// ISO 3691-4 defines `maintenance mode` as manual operation for maintenance
    /// reasons. It is not a fault, and reporting it as one sends a person to repair a
    /// machine already being serviced.
    #[test]
    fn service_key_is_maintenance_not_a_fault() {
        for mode in [OperatingMode::Service, OperatingMode::TeachIn] {
            assert_eq!(
                operating_mode_from_vda5050(mode),
                RobotModeState::Maintenance,
                "{mode:?} is a maintenance key"
            );
        }
    }

    /// `paused: true` must not erase the mode: a robot held with the key turned to
    /// manual must not reach the ledger as an idle robot. Idle robots get work
    /// assigned to them.
    #[test]
    fn paused_does_not_erase_the_mode() {
        let mut state = sample_state();
        state.operating_mode = OperatingMode::Manual;
        state.paused = true;
        state.driving = false;

        let updated = state_to_robot_state_updated(&state, Uuid::nil());

        assert_eq!(updated.mode, RobotModeState::Manual);
        assert!(updated.paused);
        assert!(
            !updated.mode.is_automatic(),
            "a paused manual robot must not read as automatic"
        );
    }

    /// The hold and what it interrupted are separate facts, so a robot held
    /// mid-drive keeps `Navigating`. Folding them would throw away what the robot was
    /// doing.
    #[test]
    fn a_held_robot_keeps_what_it_was_doing() {
        let mut state = sample_state();
        state.driving = true;
        state.paused = true;

        let updated = state_to_robot_state_updated(&state, Uuid::nil());

        assert_eq!(updated.run_state, RobotRunState::Navigating);
        assert!(updated.paused);
    }

    #[test]
    fn run_state_vda5050_to_probe() {
        assert_eq!(run_state_from_vda5050(true), RobotRunState::Navigating);
        assert_eq!(run_state_from_vda5050(false), RobotRunState::Idle);
    }

    /// A safety state that says nothing is wrong — the baseline the emergency-stop
    /// tests perturb in one place.
    const fn safe() -> SafetyState {
        SafetyState {
            active_emergency_stop: ActiveEmergencyStop::None,
            field_violation: false,
        }
    }

    fn fatal(error_type: &str) -> Vda5050Error {
        Vda5050Error {
            error_type: error_type.into(),
            error_description: None,
            error_level: ErrorLevel::Fatal,
        }
    }

    #[test]
    fn fatal_error_is_a_fault_and_a_warning_is_not() {
        assert_eq!(fault_from_vda5050(&[], Some(safe())), RobotFaultState::None);
        assert_eq!(
            fault_from_vda5050(
                &[Vda5050Error {
                    error_type: "lowBattery".into(),
                    error_description: None,
                    error_level: ErrorLevel::Warning,
                }],
                Some(safe())
            ),
            RobotFaultState::None
        );
        assert_eq!(
            fault_from_vda5050(&[fatal("motorOverheat")], Some(safe())),
            RobotFaultState::Fault
        );
    }

    // ── Emergency stop via safetyState ─────────────────────────────

    /// A real AGV standing on its emergency stop sends `safetyState`, not an error.
    /// Without reading it the ledger reads `None`, the robot looks available, and the
    /// fleet drives work at a stopped vehicle. Both release authorities must produce
    /// the fault.
    #[test]
    fn a_real_emergency_stop_reaches_the_ledger() {
        for (wire, expected) in [
            (ActiveEmergencyStop::Manual, EmergencyStopRelease::Manual),
            (ActiveEmergencyStop::Remote, EmergencyStopRelease::Remote),
        ] {
            let mut state = sample_state();
            state.safety_state = Some(SafetyState {
                active_emergency_stop: wire,
                field_violation: false,
            });
            let updated = state_to_robot_state_updated(&state, Uuid::nil());
            assert_eq!(
                updated.fault,
                RobotFaultState::EmergencyStop,
                "{wire:?} with an empty errors list must still be an emergency stop"
            );
            assert_eq!(updated.estop_release, Some(expected));
        }
    }

    /// Negative contrast: without it the test above could pass by calling
    /// everything an emergency stop.
    #[test]
    fn no_emergency_stop_is_no_fault() {
        let updated = state_to_robot_state_updated(&sample_state(), Uuid::nil());
        assert!(updated.fault.is_clear());
        assert_eq!(updated.estop_release, None);
    }

    /// A vehicle that never sends `safetyState` must not be reported as
    /// emergency-stopped — silence is not a claim.
    #[test]
    fn a_silent_vehicle_reports_no_emergency_stop() {
        let mut state = sample_state();
        state.safety_state = None;
        state.errors = vec![fatal("motorOverheat")];
        let updated = state_to_robot_state_updated(&state, Uuid::nil());
        assert_eq!(
            updated.fault,
            RobotFaultState::Fault,
            "the fatal error still lands; only the emergency stop is unknowable"
        );
        assert_eq!(updated.estop_release, None);
    }

    /// The two clear by different procedures, and the one that needs a person to
    /// walk over and turn a button is the one to report.
    #[test]
    fn an_emergency_stop_outranks_a_fatal_error() {
        let mut state = sample_state();
        state.safety_state = Some(SafetyState {
            active_emergency_stop: ActiveEmergencyStop::Remote,
            field_violation: false,
        });
        state.errors = vec![fatal("motorOverheat")];
        assert_eq!(
            state_to_robot_state_updated(&state, Uuid::nil()).fault,
            RobotFaultState::EmergencyStop
        );
    }

    /// A violated protective field means a person is in front of the vehicle. It
    /// is carried, and it is **not** a fault — grading it as one would file every
    /// pedestrian as a broken robot and pull it out of assignment for the length
    /// of a walk past it.
    #[test]
    fn a_field_violation_is_carried_but_is_not_a_fault() {
        let mut state = sample_state();
        state.safety_state = Some(SafetyState {
            active_emergency_stop: ActiveEmergencyStop::None,
            field_violation: true,
        });
        let updated = state_to_robot_state_updated(&state, Uuid::nil());
        assert!(updated.field_violation);
        assert!(updated.fault.is_clear());
    }

    /// The axis leaves by the door it arrived through, and a plain fault does not
    /// invent a stop nobody pressed.
    #[test]
    fn safety_state_round_trips() {
        for (fault, release, expected) in [
            (
                RobotFaultState::EmergencyStop,
                Some(EmergencyStopRelease::Manual),
                ActiveEmergencyStop::Manual,
            ),
            (
                RobotFaultState::EmergencyStop,
                Some(EmergencyStopRelease::Remote),
                ActiveEmergencyStop::Remote,
            ),
            (RobotFaultState::Fault, None, ActiveEmergencyStop::None),
            (RobotFaultState::None, None, ActiveEmergencyStop::None),
        ] {
            let out = safety_state_to_vda5050(fault, release, false);
            assert_eq!(out.active_emergency_stop, expected, "{fault:?}");
            assert_eq!(estop_release_from_vda5050(Some(out)), release);
        }
    }

    /// An emergency stop whose release authority we lost goes out as `MANUAL`:
    /// someone has to walk to the vehicle. Guessing `REMOTE` would tell an
    /// operator to clear it from a desk.
    #[test]
    fn an_emergency_stop_without_a_release_authority_asks_for_a_person() {
        let out = safety_state_to_vda5050(RobotFaultState::EmergencyStop, None, false);
        assert_eq!(out.active_emergency_stop, ActiveEmergencyStop::Manual);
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
            // Absent on purpose: a vendor frame that omits the safety state must
            // still yield a pose and a battery reading.
            safety_state: None,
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
        assert!(
            updated
                .battery
                .is_some_and(|soc| (soc - 0.75).abs() < 1e-10)
        );
        assert_eq!(updated.mode, RobotModeState::Automatic);
        assert_eq!(updated.run_state, RobotRunState::Navigating);
        assert!(updated.fault.is_clear());
        assert!(updated.localized);
        // "ORD-001" is not a UUID, so it names no fleet task.
        assert_eq!(updated.executing_task, None);
    }

    /// ADR-051 D2 — the AGV echoes the `orderId` we dispatched, which is the
    /// task's UUID (dispatch sets `order_id: task.task_id.to_string()`), so the
    /// fleet can recover which task a robot is on after a restart. A UUID
    /// `orderId` round-trips; an empty one (no order) or a foreign master's
    /// non-UUID id is `None` — never a wrong task.
    #[test]
    fn the_reported_order_id_round_trips_to_the_executing_task() {
        let task = Uuid::new_v4();

        let mut state = sample_state();
        state.order_id = task.to_string();
        assert_eq!(
            state_to_robot_state_updated(&state, Uuid::nil()).executing_task,
            Some(task),
            "a UUID orderId is the task the robot drives"
        );

        let mut none = sample_state();
        none.order_id = String::new();
        assert_eq!(
            state_to_robot_state_updated(&none, Uuid::nil()).executing_task,
            None,
            "no order → no executing task"
        );

        let mut foreign = sample_state();
        foreign.order_id = "ORD-001".into();
        assert_eq!(
            state_to_robot_state_updated(&foreign, Uuid::nil()).executing_task,
            None,
            "a non-UUID id never becomes a task"
        );
    }

    /// An AGV that reports a position it has not localized must not arrive
    /// downstream looking like a robot parked at those coordinates. VDA5050 keeps
    /// sending x/y/theta in that state; only the flag separates "here" from "I don't
    /// know yet".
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
            safety_state: None,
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
            safety_state: None,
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
