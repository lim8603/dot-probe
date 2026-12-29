//! The fleet's emergency stops in the core: whom nothing may set going, and what was done to
//! the stops, for the operations history. See ADR-088.

use std::collections::HashSet;

use super::{FleetCore, ProbeEvent, RobotInput, Uuid};
use crate::estop_latch::{LatchAct, Stop};

/// How a pause a robot stands in ends, that of an emergency stop aside.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PauseEnds {
    /// Traffic, an update being installed or work being called off holds it.
    ByItself,
    /// The fleet does not end it: the robot moved with no order, or is on work the fleet does not
    /// hold for it. A person sees to it.
    ByPerson,
}

/// Whom the fleet's emergency stops keep standing.
#[derive(Debug, Default)]
pub(super) struct KeptStopped {
    /// The robots nothing may set going.
    robots: HashSet<Uuid>,
    /// Those of them that a stop is known to be in force on, or released and not resumed.
    stopped: HashSet<Uuid>,
    /// The stored stops are not read yet.
    pub(super) unread: bool,
}

impl KeptStopped {
    /// Whether nothing may set `robot` going.
    pub(super) fn keeps(&self, robot: Uuid) -> bool {
        self.robots.contains(&robot)
    }
}

impl FleetCore {
    /// Lets nothing set the robots of `kept` going until this is called again, nor any of
    /// `stopped` drive past what it was let drive; `unread` while the fleet has not read its
    /// stored stops, and so does not know whom to name in a handover. It keeps nobody from
    /// driving on for that: every robot under way would stand each time a fleet starts.
    pub fn keep_stopped(&mut self, kept: HashSet<Uuid>, stopped: HashSet<Uuid>, unread: bool) {
        self.kept_stopped = KeptStopped {
            robots: kept,
            stopped,
            unread,
        };
    }

    /// Whether `robot` is let no further: the fleet stopped it, whatever it does about it.
    pub(super) fn is_stopped(&self, robot: Uuid) -> bool {
        self.kept_stopped.stopped.contains(&robot)
    }

    /// Whether nothing is to lift a pause `input`'s robot holds now: the fleet's emergency
    /// stop keeps it standing, or its work does ([`Self::work_keeps_paused`]).
    pub(super) fn pause_stands(&self, input: &RobotInput) -> bool {
        self.kept_stopped.robots.contains(&input.robot_id) || self.work_keeps_paused(input)
    }

    /// What besides an emergency stop has `input`'s robot stand paused; `None` where the next
    /// word to it is to go on.
    #[must_use]
    pub fn held_by(&self, input: &RobotInput) -> Option<PauseEnds> {
        let robot = input.robot_id;
        let not_its_own = input.reported_executing.is_some_and(|task| {
            let what = self.reported_task_variant(robot, task);
            matches!(what, Some("unknown" | "taken"))
        });
        if self.is_stray(robot) || not_its_own {
            return Some(PauseEnds::ByPerson);
        }
        let held = self.paused.contains(&robot)
            || self.shadow_paused.contains_key(&robot)
            || self.work_keeps_paused(input);
        held.then_some(PauseEnds::ByItself)
    }

    /// Tells the operations history what was done to an emergency stop.
    pub fn note_stop_act(&mut self, act: LatchAct) {
        let envelope = self.envelope();
        let of = |stop: &Stop| {
            let robot = stop.scope.robot().map(|robot| robot.to_string());
            (stop.id.to_string(), stop.scope.name().to_owned(), robot)
        };
        let event = match act {
            LatchAct::Stopped(stop) => {
                let (stop_id, scope, robot_id) = of(&stop);
                ProbeEvent::EstopEngaged {
                    envelope,
                    stop_id,
                    scope,
                    robot_id,
                    cause: stop.cause.code().to_owned(),
                    actor: stop.by.kind.name().to_owned(),
                    by: stop.by.sub,
                    role: stop.by.role,
                }
            }
            LatchAct::Released(stop) => {
                let (stop_id, scope, robot_id) = of(&stop);
                let by = stop.released.map(|deed| deed.by);
                ProbeEvent::EstopReleased {
                    envelope,
                    stop_id,
                    scope,
                    robot_id,
                    by: by.as_ref().map(|by| by.sub.clone()).unwrap_or_default(),
                    role: by.map(|by| by.role).unwrap_or_default(),
                }
            }
            LatchAct::Resumed(by) => ProbeEvent::EstopResumed {
                envelope,
                by: by.sub,
                role: by.role,
            },
        };
        self.append(event);
    }
}

#[cfg(test)]
mod tests;
