//! What the fleet asks of a robot, as VDA 5050 actions.

use probe_fleet_interface::AdapterError;
use probe_fleet_interface::types::{HOST_EXTRA_KEY, Interrupt, TaskSpec};

use crate::messages::{Action, ActionParameter, BlockingType};

/// The action that ends the order the robot has.
pub const CANCEL_ORDER: &str = "cancelOrder";
/// The parameter by which it says which order that is.
pub const ORDER_ID: &str = "orderId";
/// The action that has a robot charge. It is done once charging has begun.
pub const START_CHARGING: &str = "startCharging";
/// The action that ends it.
pub const STOP_CHARGING: &str = "stopCharging";
/// The action, and the fleet's task, of taking a load on.
pub const PICK: &str = "pick";
/// The parameter by which a `pick` or a `drop` names the type of its load.
pub const LOAD_TYPE: &str = "loadType";
/// The parameter by which a `pick` or a `drop` names the port it is at.
pub const STATION: &str = "stationName";
/// The fleet's task of charging, which lasts until the fleet calls it off.
pub const CHARGE: &str = "charge";

/// The actions a robot does on the last node of `task`'s route: none for a task
/// that only drives. The order gives them their ids.
///
/// `takes` says whether the robot lists a parameter with the task's action, and
/// `names_load` whether it is to be told the payload type of the work. What the upstream
/// itself gives as the station or the load type stands.
///
/// The standard names the common ones (`pick`, `drop`, `startCharging`), and has
/// the robot itself talk to the station while they run. A task of another type
/// goes out under its own name, for a robot whose factsheet lists it.
///
/// # Errors
///
/// [`AdapterError::UnsupportedCapability`] for what an order has no place for: a
/// payload slot by its name, a transfer to finish from midway or to start docked, a door the robot would have
/// to signal, equipment that is to let the robot in first (ADR-094 D5), and one port of
/// several at its node for a robot that takes no station.
pub fn task_actions(
    task: &TaskSpec,
    takes: impl Fn(&str) -> bool,
    names_load: impl Fn(&str) -> bool,
) -> Result<Vec<Action>, AdapterError> {
    if let Some(slot) = task.equipment.as_ref().and_then(|e| e.slot.as_ref()) {
        return Err(AdapterError::UnsupportedCapability(format!(
            "a VDA5050 order cannot name payload slot `{slot}`"
        )));
    }
    if let Some(step) = task.equipment.as_ref().filter(|step| step.midway) {
        return Err(AdapterError::UnsupportedCapability(format!(
            "a VDA5050 order cannot have the robot finish a transfer from midway at `{}`",
            step.equipment_id
        )));
    }
    if let Some(step) = task.equipment.as_ref().filter(|step| step.already_docked) {
        return Err(AdapterError::UnsupportedCapability(format!(
            "a VDA5050 order cannot have the robot start a transfer at `{}` docked since the \
             one before",
            step.equipment_id
        )));
    }
    if let Some(step) = task.equipment.as_ref().filter(|step| step.trades_signals()) {
        return Err(AdapterError::UnsupportedCapability(format!(
            "a VDA5050 order cannot have the robot wait for equipment `{}` to let it in",
            step.equipment_id
        )));
    }
    if !task.doors.is_empty() {
        return Err(AdapterError::UnsupportedCapability(
            "a VDA5050 robot does not signal the doors on its route".to_owned(),
        ));
    }
    if task.task_type == "navigate" {
        return Ok(Vec::new());
    }
    if task.task_type == CHARGE {
        // The standard gives it no parameter: the robot charges where it stands.
        return Ok(vec![hard(instant(START_CHARGING, String::new()))]);
    }
    let extra = host_extra(task);
    let mut parameters = Vec::new();
    if let Some(step) = &task.equipment {
        if takes(STATION) {
            if !extra.iter().any(|p| p.key == STATION) {
                parameters.push(ActionParameter {
                    key: STATION.to_owned(),
                    value: step.port.clone().into(),
                });
            }
        } else if step.level.is_some() {
            // Left out, the robot would work whichever port of the node it took for it.
            return Err(AdapterError::UnsupportedCapability(format!(
                "port `{}` is one of several at node `{}`, and the robot's factsheet lists no \
                 `{STATION}` with `{}` to tell it which",
                step.port, step.contact_node, task.task_type
            )));
        }
    }
    parameters.extend(extra);
    if let Some(kind) = task.payload.as_deref().filter(|kind| names_load(kind))
        && !parameters.iter().any(|p| p.key == LOAD_TYPE)
    {
        parameters.push(ActionParameter {
            key: LOAD_TYPE.to_owned(),
            value: kind.into(),
        });
    }
    Ok(vec![Action {
        action_type: task.task_type.clone(),
        action_id: String::new(),
        blocking_type: BlockingType::Hard,
        action_parameters: parameters,
    }])
}

/// `action`, with nothing else done beside it.
const fn hard(mut action: Action) -> Action {
    action.blocking_type = BlockingType::Hard;
    action
}

/// The upstream's own data on the task, one parameter to an entry: the names
/// belong to the upstream and the robot's maker. Sorted, so the same task makes
/// the same message. See ADR-036.
fn host_extra(task: &TaskSpec) -> Vec<ActionParameter> {
    let Some(extra) = task.parameters.get(HOST_EXTRA_KEY) else {
        return Vec::new();
    };
    let Some(entries) = extra.as_object() else {
        return vec![ActionParameter {
            key: HOST_EXTRA_KEY.to_owned(),
            value: extra.clone(),
        }];
    };
    let mut parameters: Vec<ActionParameter> = entries
        .iter()
        .map(|(key, value)| ActionParameter {
            key: key.clone(),
            value: value.clone(),
        })
        .collect();
    parameters.sort_by(|a, b| a.key.cmp(&b.key));
    parameters
}

/// The instant action that pauses the robot or lets it go on; `None` for an
/// interrupt that is not one.
///
/// The standard has no emergency stop for the fleet to ask for. A pause is the
/// nearest it has: the robot stops driving, and its own safety functions stay
/// what they are. A cancel is the order's to make
/// ([`OrderBook::cancel`](crate::order::OrderBook::cancel)), a release and a
/// speed cap go out with the order's next update.
#[must_use]
pub fn pause_action(interrupt: &Interrupt, action_id: String) -> Option<Action> {
    let action_type = match interrupt {
        Interrupt::Pause | Interrupt::EmergencyStop => "startPause",
        Interrupt::Resume => "stopPause",
        _ => return None,
    };
    Some(instant(action_type, action_id))
}

/// An instant action without parameters.
#[must_use]
pub fn instant(action_type: &str, action_id: String) -> Action {
    Action {
        action_type: action_type.to_owned(),
        action_id,
        blocking_type: BlockingType::None,
        action_parameters: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use probe_fleet_interface::equipment::EquipmentStep;
    use uuid::Uuid;

    fn step(slot: Option<&str>) -> EquipmentStep {
        EquipmentStep {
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
            midway: false,
            already_docked: false,
        }
    }

    #[test]
    fn a_task_that_only_drives_has_no_action() {
        let task = TaskSpec::new(Uuid::new_v4(), "navigate");
        let actions = task_actions(&task, |_| true, |_| false);
        assert_eq!(actions.unwrap(), Vec::new());
    }

    #[test]
    fn a_pick_names_its_station_and_carries_the_upstreams_data_in_order() {
        let task = TaskSpec::new(Uuid::new_v4(), "pick")
            .with_equipment(step(None))
            .with_param(
                HOST_EXTRA_KEY,
                serde_json::json!({"recipe": "R-77", "height_mm": 350}),
            );
        let actions = task_actions(&task, |_| true, |_| false).unwrap();
        assert_eq!(actions.len(), 1);
        assert_eq!(actions[0].action_type, "pick");
        assert_eq!(actions[0].blocking_type, BlockingType::Hard);
        let keys: Vec<&str> = actions[0]
            .action_parameters
            .iter()
            .map(|p| p.key.as_str())
            .collect();
        assert_eq!(keys, ["stationName", "height_mm", "recipe"]);
    }

    /// An order has no place for a payload slot: a task that names one is refused,
    /// not sent without it.
    #[test]
    fn a_task_that_names_a_slot_is_refused() {
        let task = TaskSpec::new(Uuid::new_v4(), "pick").with_equipment(step(Some("A2")));
        assert!(matches!(
            task_actions(&task, |_| true, |_| false),
            Err(AdapterError::UnsupportedCapability(why)) if why.contains("A2")
        ));
    }

    /// Nor for finishing a transfer from midway: sent without it, the robot would start the
    /// transfer over.
    #[test]
    fn a_transfer_to_finish_from_midway_is_refused() {
        let mut step = step(None);
        step.midway = true;
        let task = TaskSpec::new(Uuid::new_v4(), "pick").with_equipment(step);
        assert!(matches!(
            task_actions(&task, |_| true, |_| false),
            Err(AdapterError::UnsupportedCapability(why)) if why.contains("midway")
        ));
    }

    /// Nor for starting docked where the task before ended: sent without it, the robot
    /// would do with the dock what it chooses.
    #[test]
    fn a_transfer_that_starts_docked_is_refused() {
        let mut step = step(None);
        step.already_docked = true;
        let task = TaskSpec::new(Uuid::new_v4(), "pick").with_equipment(step);
        assert!(matches!(
            task_actions(&task, |_| true, |_| false),
            Err(AdapterError::UnsupportedCapability(why)) if why.contains("docked")
        ));
    }

    #[test]
    fn an_emergency_stop_goes_out_as_a_pause_and_a_cancel_not_at_all() {
        let of = |i: &Interrupt| pause_action(i, "a".into()).map(|a| a.action_type);
        assert_eq!(of(&Interrupt::EmergencyStop).as_deref(), Some("startPause"));
        assert_eq!(of(&Interrupt::Resume).as_deref(), Some("stopPause"));
        let task_id = Uuid::new_v4();
        assert_eq!(of(&Interrupt::CancelTask { task_id }), None);
    }
}
