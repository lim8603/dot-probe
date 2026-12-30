//! Held work that keeps its whole robot where it is. A payload that hangs between the robot and a
//! port, or a stop of the robot itself, is no matter of that payload alone: the others aboard
//! wait with it, each held for a person to see, until what keeps the robot is settled. Work held
//! for its own payload only, as one withdrawn, leaves the others to go on. See ADR-115.

use std::collections::HashSet;

use super::{EndReason, FleetCore, Hold, Interrupt, InterruptIntent, Mission, MissionId};
use super::{PayloadJudgement, RobotFaultState, RobotInput, Uuid};
use crate::payload_hold::{HeldOutcome, HoldError, stopped_handover};

/// Why held work keeps its robot where it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stands {
    /// Its payload may be between the robot and a port: driven off, the robot would drag it.
    Hangs,
    /// The robot was stopped, or its runs died with the work: what is aboard is to be seen to
    /// before it goes on.
    Stopped,
}

impl FleetCore {
    /// Whether `mission`, held by `hold`, keeps its robot where it is. A robot of one slot has no
    /// other work to keep, and work held for that of another keeps none itself.
    fn stands(&self, mission: MissionId, hold: &Hold, inputs: &[RobotInput]) -> Option<Stands> {
        self.slots_of(hold.robot)?;
        if hold.held_with.is_some() || hold.judgement == PayloadJudgement::Absent {
            return None;
        }
        let midway = || {
            let live = self.missions.of_id(mission);
            hold.judgement == PayloadJudgement::Unknown
                && live.is_some_and(|live| stopped_handover(live, false).is_some())
        };
        let in_dock = hold.refused.as_ref().is_some_and(|refused| refused.in_dock);
        if in_dock || self.step_in_doubt(mission, hold.robot).is_some() || midway() {
            return Some(Stands::Hangs);
        }
        let at_fault = || {
            let mut its = inputs.iter().filter(|i| i.robot_id == hold.robot);
            its.any(|i| i.reported_fault != RobotFaultState::None)
        };
        let stopped = match hold.cause {
            EndReason::EmergencyStop | EndReason::CircuitBreaker | EndReason::RestartSuspect => {
                true
            }
            EndReason::TaskFailed => at_fault(),
            _ => false,
        };
        stopped.then_some(Stands::Stopped)
    }

    /// The held work that keeps `robot` where it is, `mission` with it. Work whose own payload
    /// hangs, or whose own stop it was, is seen to first and kept by none of its like: two of
    /// them would keep each other for good.
    pub(super) fn kept_by(
        &self,
        mission: MissionId,
        robot: Uuid,
        inputs: &[RobotInput],
    ) -> Option<MissionId> {
        let hold = self.held.get(&mission);
        let own = hold.and_then(|hold| self.stands(mission, hold, inputs));
        let mut others = self
            .held
            .iter()
            .filter(|(other, hold)| **other != mission && hold.robot == robot)
            .filter_map(|(other, hold)| Some((*other, self.stands(*other, hold, inputs)?)));
        let keeps = |(_, stands): &(MissionId, Stands)| match stands {
            Stands::Hangs => own != Some(Stands::Hangs),
            Stands::Stopped => own.is_none(),
        };
        others.find(keeps).map(|(other, _)| other)
    }

    /// The hold of `mission`, where no other work keeps its robot where it is.
    ///
    /// # Errors
    /// [`HoldError::NotHeld`] and [`HoldError::RobotStandsForAnother`].
    pub(super) fn hold_let_go(
        &self,
        mission: MissionId,
        inputs: &[RobotInput],
    ) -> Result<&Hold, HoldError> {
        let hold = self.held.get(&mission).ok_or(HoldError::NotHeld)?;
        match self.kept_by(mission, hold.robot, inputs) {
            Some(_) => Err(HoldError::RobotStandsForAnother),
            None => Ok(hold),
        }
    }

    /// The robots held work keeps where they are: nothing of theirs goes out.
    pub(super) fn kept_robots(&self, inputs: &[RobotInput]) -> HashSet<Uuid> {
        let holds = self.held.iter();
        let kept = holds.filter(|(mission, hold)| self.stands(**mission, hold, inputs).is_some());
        kept.map(|(_, hold)| hold.robot).collect()
    }

    /// Whether `robot`, which works by slots, has the payload of work that is not held: it is to
    /// be carried before the robot goes to wait with what is.
    pub(super) fn has_another_to_carry(&self, robot: Uuid) -> bool {
        self.slots_of(robot).is_some()
            && self.missions.iter().any(|live| {
                self.is_for(live, robot)
                    && Self::under_way(live)
                    && !self.held.contains_key(&live.id())
                    && !self.is_yet_to_pick(live)
                    && self.may_carry(live.id()).is_some()
            })
    }

    /// Holds the other work whose payload is, or may be, aboard a robot that held work keeps
    /// where it is, for the same cause. Work that has yet to pick only waits
    /// ([`Self::kept_robots`]). Returns the interrupts to deliver.
    pub(super) fn hold_what_is_kept(&mut self, inputs: &[RobotInput]) -> Vec<InterruptIntent> {
        let robots = self.kept_robots(inputs);
        if robots.is_empty() {
            return Vec::new();
        }
        let carries = |live: &&Mission| {
            Self::under_way(live)
                && !self.held.contains_key(&live.id())
                && !self.is_yet_to_pick(live)
                && self.may_carry(live.id()).is_some()
        };
        let kept: Vec<(MissionId, MissionId)> = self
            .missions
            .iter()
            .filter(carries)
            .filter_map(|live| {
                let robot = *self.mission_robot.get(&live.id())?;
                let robot = robots.get(&robot)?;
                Some((live.id(), self.kept_by(live.id(), *robot, inputs)?))
            })
            .collect();
        let mut interrupts = Vec::new();
        for (mission, keeper) in kept {
            let cause = self.held[&keeper].cause;
            let Some(stops) = self.try_hold(mission, cause, HeldOutcome::MissionFailed) else {
                continue;
            };
            if let Some(hold) = self.held.get_mut(&mission) {
                hold.held_with = Some(keeper);
            }
            let cancel = |(robot_id, task_id)| InterruptIntent {
                robot_id,
                interrupt: Interrupt::CancelTask { task_id },
            };
            interrupts.extend(stops.into_iter().map(cancel));
        }
        interrupts
    }
}
