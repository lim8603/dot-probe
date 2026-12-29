//! A robot's VDA 5050 state, as the fleet reads a robot.
//!
//! Each axis of the fleet's comes from one place in the state. The mode, the
//! pause, the fault and the emergency stop are kept apart: a robot paused in
//! manual mode is both, and either alone keeps work from it.

use std::collections::BTreeMap;

use probe_fleet_interface::RobotStateUpdated;
use probe_fleet_interface::state::{
    AlarmGrade, AlarmRecovery, EmergencyStopRelease, ReleaseHeld, ReportedAlarm, RobotFaultState,
    RobotModeState, RobotRunState,
};
use uuid::Uuid;

use crate::messages::{ActiveEmergencyStop, ErrorLevel, MapStatus, OperatingMode, State};
use crate::order::{open_cancel_in, task_of};

/// How far the robot is with the order the adapter sent it. The state itself
/// counts nodes of the order, which only the sender can place on the route.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Progress {
    /// The route index of the node it drives to next.
    pub next: Option<u32>,
    /// The route index of the last node the robot says it may drive to.
    pub released: Option<u32>,
    /// The fleet's number for that release.
    pub revision: u32,
}

/// The fleet's reading of `state`.
#[must_use]
pub fn robot_state(state: &State, robot_id: Uuid, progress: Progress) -> RobotStateUpdated {
    // What a robot says while it starts up is not valid yet, the standard says.
    let position = state
        .mobile_robot_position
        .as_ref()
        .filter(|_| state.operating_mode != OperatingMode::Startup);
    let (x, y, theta, localized) =
        position.map_or((0.0, 0.0, 0.0, false), |p| (p.x, p.y, p.theta, p.localized));
    let moving = state.driving;
    RobotStateUpdated {
        robot_id,
        x,
        y,
        theta,
        velocity: state.velocity.map_or(0.0, |v| v.vx.hypot(v.vy)),
        velocity_unsaid: state.velocity.is_none(),
        battery: state
            .power_supply
            .and_then(|p| p.state_of_charge)
            .filter(|percent| (0.0..=100.0).contains(percent))
            .map(|percent| percent / 100.0),
        localized,
        mode: mode(state.operating_mode),
        run_state: if moving {
            RobotRunState::Navigating
        } else {
            RobotRunState::Idle
        },
        paused: state.is_paused(),
        fault: fault(state),
        estop_release: estop_release(state),
        // Something in the protective field, not a broken robot.
        field_violation: state.safety_state.field_violation,
        active_capabilities: Vec::new(),
        executing_task: task_under_way(state),
        executing_mission: None,
        completed_tasks: Vec::new(),
        route_next: progress.next,
        release: progress.released.map(|until| ReleaseHeld {
            revision: progress.revision,
            until,
            beyond_mm: 0,
        }),
        route_offset_mm: None,
        held_route: None,
        map_id: map(state),
        z: None,
        speed_cap: None,
        awaits_route: false,
        work_left: has_work_left(state) || open_cancel_in(state).is_some(),
        alarms: alarms(state),
        doors_left_open: Vec::new(),
        system_reset_refusals: Vec::new(),
        ending_for_system_reset: false,
        load: state.loads.as_ref().map(|loads| !loads.is_empty()),
        last_scan: None,
        slot_loads: Vec::new(),
        self_check: None,
        drive_limits: None,
        field_stand_reach_m: None,
        link: None,
        extra: None,
        handover: probe_fleet_interface::HandoverReport::default(),
    }
}

/// The task whose order the robot still carries out. It keeps the id of an order
/// it is done with, so the id alone does not say it is at work.
fn task_under_way(state: &State) -> Option<Uuid> {
    let (task, _) = task_of(&state.order_id)?;
    has_work_left(state).then_some(task)
}

/// Whether the robot has nodes, links or actions of an order left, whoever gave it.
pub(crate) fn has_work_left(state: &State) -> bool {
    let ended = |a: &crate::messages::ActionState| {
        matches!(
            a.action_status,
            crate::messages::ActionStatus::Finished | crate::messages::ActionStatus::Failed
        )
    };
    let over = state.node_states.is_empty()
        && state.edge_states.is_empty()
        && state.action_states.iter().all(ended);
    !over
}

/// The map the robot is on, or the one it has switched on when it does not say
/// where it is.
fn map(state: &State) -> Option<String> {
    if state.mobile_robot_position.is_some() {
        return stands_on(state).map(str::to_owned);
    }
    let mut enabled = state
        .maps
        .iter()
        .flatten()
        .filter(|m| m.map_status == MapStatus::Enabled);
    match (enabled.next(), enabled.next()) {
        (Some(only), None) => Some(only.map_id.clone()),
        _ => None,
    }
}

/// The map the robot says it stands on.
#[must_use]
pub fn stands_on(state: &State) -> Option<&str> {
    let position = state.mobile_robot_position.as_ref();
    let map = position.map(|position| position.map_id.as_str());
    map.filter(|map| !map.is_empty())
}

/// Whether the robot can drive an order on `map_id`: it stands on that map, and has it
/// switched on as far as it says anything of its maps. It may have several switched on at
/// once. `None` when it says neither.
#[must_use]
pub fn has_map(state: &State, map_id: &str) -> Option<bool> {
    let here = stands_on(state).map(|map| map == map_id);
    let Some(maps) = &state.maps else {
        return here;
    };
    let mut maps = maps.iter();
    let on = maps.any(|m| m.map_id == map_id && m.map_status == MapStatus::Enabled);
    Some(on && here != Some(false))
}

const fn mode(mode: OperatingMode) -> RobotModeState {
    match mode {
        OperatingMode::Automatic => RobotModeState::Automatic,
        OperatingMode::SemiAutomatic => RobotModeState::SemiAutomatic,
        // The fleet does not control the robot in either.
        OperatingMode::Manual | OperatingMode::Intervened => RobotModeState::Manual,
        // A person works on it: not a fault to send someone to.
        OperatingMode::Service | OperatingMode::TeachIn => RobotModeState::Maintenance,
        OperatingMode::Startup | OperatingMode::Unknown => RobotModeState::Unknown,
    }
}

/// The emergency stop outranks a fatal error: a person has to go and release it.
/// A stop this version does not know is a fault, so it holds the robot without
/// stopping the others as an emergency stop does.
fn fault(state: &State) -> RobotFaultState {
    let fatal = state
        .errors
        .iter()
        .any(|e| e.error_level == ErrorLevel::Fatal);
    match state.safety_state.active_emergency_stop {
        ActiveEmergencyStop::Manual | ActiveEmergencyStop::Remote => RobotFaultState::EmergencyStop,
        ActiveEmergencyStop::Unknown => RobotFaultState::Fault,
        ActiveEmergencyStop::None if fatal => RobotFaultState::Fault,
        ActiveEmergencyStop::None => RobotFaultState::None,
    }
}

const fn estop_release(state: &State) -> Option<EmergencyStopRelease> {
    match state.safety_state.active_emergency_stop {
        ActiveEmergencyStop::Manual => Some(EmergencyStopRelease::Manual),
        ActiveEmergencyStop::Remote => Some(EmergencyStopRelease::Remote),
        ActiveEmergencyStop::None | ActiveEmergencyStop::Unknown => None,
    }
}

/// The robot's errors as alarms, one to an error type and the worst of each.
///
/// The standard says for every level whether the robot takes new orders, and that
/// is passed on: some errors stand until the next order is accepted, so holding
/// orders back for them would hold the robot for good.
fn alarms(state: &State) -> Vec<ReportedAlarm> {
    let mut by_type: BTreeMap<&str, ReportedAlarm> = BTreeMap::new();
    for error in &state.errors {
        let (grade, blocks_work, recovery) = match error.error_level {
            ErrorLevel::Warning => (AlarmGrade::Caution, false, AlarmRecovery::Auto),
            ErrorLevel::Urgent => (AlarmGrade::Warning, false, AlarmRecovery::Auto),
            ErrorLevel::Critical => (AlarmGrade::Danger, false, AlarmRecovery::Auto),
            ErrorLevel::Fatal => (AlarmGrade::Critical, true, AlarmRecovery::Manual),
            ErrorLevel::Unknown => (AlarmGrade::Danger, true, AlarmRecovery::Auto),
        };
        let known = by_type.get(error.error_type.as_str());
        if known.is_some_and(|k| k.grade >= grade) {
            continue;
        }
        let message = [&error.error_description, &error.error_hint]
            .into_iter()
            .flatten()
            .filter(|text| !text.is_empty())
            .cloned()
            .collect::<Vec<_>>()
            .join(" - ");
        by_type.insert(
            &error.error_type,
            ReportedAlarm {
                code: error.error_type.clone(),
                grade,
                message: if message.is_empty() {
                    error.error_type.clone()
                } else {
                    message
                },
                recovery,
                blocks_work: Some(blocks_work),
                category: None,
                params: error
                    .error_references
                    .iter()
                    .map(|r| (r.reference_key.clone(), r.reference_value.clone()))
                    .collect(),
            },
        );
    }
    by_type.into_values().collect()
}

#[cfg(test)]
mod tests;
