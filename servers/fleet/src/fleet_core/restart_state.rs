//! What the fleet decided about its robots that no robot report brings back
//! after a restart, shaped for `ledger.fleet_state` and taken back from it.
//!
//! A robot can say which task it drives, but not that the task is one of the
//! fleet's own moves rather than a stranger's, nor what the fleet meant to do
//! once it ends. Those are the fleet's decisions, so the fleet keeps them. Sim
//! instants are not kept: the clock of the process that wrote them is gone, so
//! the watches they timed start over. See ADR-051.

use std::collections::{BTreeSet, HashMap};

use probe_charger::{ChargeCommand, ChargerId};
use probe_fleet_interface::EquipmentStep;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::{ChargeAssignment, ChargeStage, FleetCore, ParkMove, TripWatch};
use crate::persist::FleetStateRow;

/// The kind of row holding a robot's [`OwnMoves`].
pub(super) const OWN_MOVE: &str = "own_move";

/// The fleet's own moves of one robot: its charge cycle, its move before a
/// swap, to a wait node or back onto the network, what it lets go of to give
/// way or is called back for, and the route the fleet holds for the move.
#[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
struct OwnMoves {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    charge: Option<KeptCharge>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    park: Option<ParkMove>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    wait: Option<ParkMove>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    rejoin: Option<ParkMove>,
    /// The task it let go of to give way, offered again once the move ends.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    giving_way: Option<Uuid>,
    /// The wait move it is being called back from for work.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    calling_back: Option<Uuid>,
    /// The route held for one of these moves, with the move's task.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    route: Option<(Uuid, Vec<String>)>,
}

/// A charge cycle without its sim instants: the rate, rise and jump readings
/// and the trip watch start over on the clock of the process that reads it.
#[derive(Debug, PartialEq, Serialize, Deserialize)]
struct KeptCharge {
    charger: String,
    stage: ChargeStage,
    nav_task: Uuid,
    charge_task: Uuid,
    target_soc: f64,
    dock_node: Option<String>,
    dock_xy: (f64, f64),
    step: Option<EquipmentStep>,
    for_work: bool,
}

impl KeptCharge {
    fn of(a: &ChargeAssignment) -> Self {
        Self {
            charger: a.charger.as_str().to_owned(),
            stage: a.stage,
            nav_task: a.nav_task,
            charge_task: a.charge_task,
            target_soc: a.target_soc,
            dock_node: a.dock_node.clone(),
            dock_xy: a.dock_xy,
            step: a.step.clone(),
            for_work: a.for_work,
        }
    }

    fn into_assignment(self) -> ChargeAssignment {
        ChargeAssignment {
            charger: ChargerId(self.charger),
            stage: self.stage,
            nav_task: self.nav_task,
            charge_task: self.charge_task,
            target_soc: self.target_soc,
            dock_node: self.dock_node,
            dock_xy: self.dock_xy,
            step: self.step,
            releasing_since_ms: None,
            charging_from: None,
            for_work: self.for_work,
            rise_from: None,
            jump_from: None,
            trip: TripWatch::default(),
        }
    }
}

impl FleetCore {
    /// What the fleet decided about each robot that no report of the robot
    /// brings back, one row per robot and kind, in robot then kind order.
    #[must_use]
    pub fn fleet_state_rows(&self) -> Vec<FleetStateRow> {
        let mut rows: Vec<FleetStateRow> = self
            .own_moves()
            .into_iter()
            .filter_map(|(robot_id, moves)| {
                Some(FleetStateRow {
                    robot_id,
                    kind: OWN_MOVE.to_owned(),
                    body: serde_json::to_value(moves).ok()?,
                })
            })
            .collect();
        rows.sort_unstable_by(|a, b| (a.robot_id, &a.kind).cmp(&(b.robot_id, &b.kind)));
        rows
    }

    fn own_moves(&self) -> HashMap<Uuid, OwnMoves> {
        let robots: BTreeSet<Uuid> = self
            .charge_assignments
            .keys()
            .chain(self.park_moves.keys())
            .chain(self.wait_moves.keys())
            .chain(self.rejoin_moves.keys())
            .chain(self.giving_way.keys())
            .chain(self.calling_back.keys())
            .copied()
            .collect();
        robots
            .into_iter()
            .map(|robot| {
                let route = self
                    .route_heads
                    .get(&robot)
                    .filter(|head| self.is_own_task(robot, head.task))
                    .and_then(|head| Some((head.task, self.routes.get(&robot)?.clone())));
                let moves = OwnMoves {
                    charge: self.charge_assignments.get(&robot).map(KeptCharge::of),
                    park: self.park_moves.get(&robot).cloned(),
                    wait: self.wait_moves.get(&robot).cloned(),
                    rejoin: self.rejoin_moves.get(&robot).cloned(),
                    giving_way: self.giving_way.get(&robot).copied(),
                    calling_back: self.calling_back.get(&robot).copied(),
                    route,
                };
                (robot, moves)
            })
            .collect()
    }

    /// Take back what a restart read from `ledger.fleet_state`. A row of a
    /// kind this fleet does not know, or one it cannot read, is passed over
    /// with a warning: the robot it is about is then judged as before. What
    /// the core already holds for a robot is kept: a ledger reached late
    /// restores into a running fleet.
    pub(super) fn restore_fleet_state(&mut self, rows: Vec<FleetStateRow>) {
        for row in rows {
            let robot = row.robot_id;
            match row.kind.as_str() {
                OWN_MOVE => match serde_json::from_value::<OwnMoves>(row.body) {
                    Ok(moves) => self.restore_own_moves(robot, moves),
                    Err(e) => tracing::warn!(%robot, "fleet state: own moves unreadable: {e}"),
                },
                kind => tracing::warn!(%robot, kind, "fleet state: unknown kind passed over"),
            }
        }
        self.assert_charge_commands();
    }

    fn restore_own_moves(&mut self, robot: Uuid, moves: OwnMoves) {
        if let Some(charge) = moves.charge {
            self.charge_assignments
                .entry(robot)
                .or_insert_with(|| charge.into_assignment());
        }
        for (held, kept) in [
            (&mut self.park_moves, moves.park),
            (&mut self.wait_moves, moves.wait),
            (&mut self.rejoin_moves, moves.rejoin),
        ] {
            if let Some(kept) = kept {
                held.entry(robot).or_insert(kept);
            }
        }
        if let Some(task) = moves.giving_way {
            self.giving_way.entry(robot).or_insert(task);
        }
        if let Some(task) = moves.calling_back {
            self.calling_back.entry(robot).or_insert(task);
        }
        if let Some(route) = moves.route
            && !self.routes.contains_key(&robot)
        {
            self.restored_own_routes.insert(robot, route);
        }
    }

    /// Tell each charger what its charge cycle wants of it now: held for a
    /// robot on its way, power for one docked at a charger the fleet commands,
    /// idle once the fleet has let the robot go. A restart and a new set of
    /// chargers both find chargers that know nothing of the cycles under way.
    pub(super) fn assert_charge_commands(&self) {
        for assignment in self.charge_assignments.values() {
            // A robot that works the charger over its own PIO asks it for
            // power itself, so the fleet only holds that charger.
            let docked = matches!(
                assignment.stage,
                ChargeStage::Docking | ChargeStage::Charging
            );
            let command = match assignment.stage {
                ChargeStage::Releasing => ChargeCommand::Idle,
                _ if docked && assignment.step.is_none() => ChargeCommand::Charge,
                _ => ChargeCommand::Reserve,
            };
            let _ = self.command_charger(&assignment.charger, command);
        }
    }

    /// The task of the fleet's own move `robot` drives and the node it drives
    /// to, while the move is a drive: a charge cycle on its way to the
    /// charger, or a move before a swap, to a wait node or back onto the
    /// network.
    fn own_drive(&self, robot: Uuid, task: Uuid) -> Option<String> {
        if let Some(a) = self.charge_assignments.get(&robot)
            && a.nav_task == task
            && matches!(a.stage, ChargeStage::Dispatching | ChargeStage::EnRoute)
        {
            return a.dock_node.clone();
        }
        [&self.park_moves, &self.wait_moves, &self.rejoin_moves]
            .iter()
            .find_map(|moves| moves.get(&robot).filter(|m| m.task == task))
            .map(|m| m.node.clone())
    }

    /// The target and kept route of the fleet's own move `task` that `robot`
    /// drives, for [`Self::restore_routes`] to take back: the route the ledger
    /// kept for that very task, or none, to be planned from where the robot
    /// stands.
    pub(super) fn own_drive_to_take_back(
        &mut self,
        robot: Uuid,
        task: Uuid,
    ) -> Option<(String, Vec<String>)> {
        let target = self.own_drive(robot, task)?;
        let kept = self
            .restored_own_routes
            .remove(&robot)
            .filter(|(kept_task, _)| *kept_task == task)
            .map(|(_, nodes)| nodes)
            .unwrap_or_default();
        Some((target, kept))
    }

    /// Let go of kept routes whose move is over: the robot never reported it
    /// again, or it ended.
    pub(super) fn drop_stale_own_routes(&mut self) {
        let stale: Vec<Uuid> = self
            .restored_own_routes
            .iter()
            .filter(|(robot, (task, _))| self.own_drive(**robot, *task).is_none())
            .map(|(robot, _)| *robot)
            .collect();
        for robot in stale {
            self.restored_own_routes.remove(&robot);
        }
    }
}
