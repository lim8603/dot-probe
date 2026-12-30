//! Held work that keeps its whole robot where it is. A payload that hangs between the robot and a
//! port, or a stop of the robot itself, is no matter of that payload alone: the others aboard
//! wait with it, each held for a person to see, until what keeps the robot is settled. Work held
//! for its own payload only, as one withdrawn, leaves the others to go on. See ADR-115.

use std::collections::HashSet;

use super::{EndReason, FleetCore, Hold, Interrupt, InterruptIntent, Mission, MissionId};
use super::{PayloadJudgement, RobotFaultState, RobotInput, TaskState, Uuid};
use crate::payload_hold::{HeldOutcome, HoldError, reported_handshake, stopped_handover};

/// Why held work keeps its robot where it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stands {
    /// Its payload may be between the robot and a port: driven off, the robot would drag it.
    Hangs,
    /// The robot was stopped, or its runs died with the work: what is aboard is to be seen to
    /// before it goes on.
    Stopped,
}

/// Whether `robot` reports a fault in `inputs`.
fn at_fault(robot: Uuid, inputs: &[RobotInput]) -> bool {
    let mut its = inputs.iter().filter(|i| i.robot_id == robot);
    its.any(|i| i.reported_fault != RobotFaultState::None)
}

/// The cause of work held with other work that `cause` stopped. That other work was withdrawn or
/// overdue, or tripped its robot, is nothing of this one's, which goes on by its own evidence.
const fn cause_beside(cause: EndReason) -> EndReason {
    match cause {
        EndReason::EmergencyStop => cause,
        _ => EndReason::TaskFailed,
    }
}

impl FleetCore {
    /// Whether `robot` works by slots, as it says, or as what the fleet has of it says of one
    /// that has yet to announce itself.
    pub(super) fn works_by_slots(&self, robot: Uuid) -> bool {
        self.is_kept_by_slot(robot)
            || self
                .held
                .values()
                .any(|hold| hold.robot == robot && (hold.hangs || hold.held_with.is_some()))
    }

    /// Whether the payload of `mission`, stopped for `cause` at a pick or a drop, may be left
    /// between `robot` and the port, where nobody knows on which side it is. Work withdrawn on its
    /// way there is off that step by the robot's own word; work that failed at it is not.
    pub(super) fn may_hang(&self, mission: MissionId, robot: Uuid, cause: EndReason) -> bool {
        self.works_by_slots(robot)
            && self.missions.of_id(mission).is_some_and(|live| {
                let failed = cause == EndReason::TaskFailed
                    || reported_handshake(live, &self.handshake_failures).is_some();
                failed && stopped_handover(live, false).is_some()
            })
    }

    /// Whether `mission`, held by `hold`, keeps its robot where it is. A robot of one slot has no
    /// other work to keep, and work held for that of another was not stopped itself.
    fn stands(&self, mission: MissionId, hold: &Hold, inputs: &[RobotInput]) -> Option<Stands> {
        if !self.works_by_slots(hold.robot) || hold.judgement == PayloadJudgement::Absent {
            return None;
        }
        let midway = || {
            let live = self.missions.of_id(mission);
            (hold.hangs || hold.judgement == PayloadJudgement::Unknown)
                && live.is_some_and(|live| stopped_handover(live, false).is_some())
        };
        let in_dock = hold.refused.as_ref().is_some_and(|refused| refused.in_dock);
        if in_dock || self.step_in_doubt(mission, hold.robot).is_some() || midway() {
            return Some(Stands::Hangs);
        }
        let stopped = match hold.cause {
            EndReason::EmergencyStop | EndReason::CircuitBreaker | EndReason::RestartSuspect => {
                true
            }
            EndReason::TaskFailed => at_fault(hold.robot, inputs),
            _ => false,
        };
        (stopped && hold.held_with.is_none()).then_some(Stands::Stopped)
    }

    /// Whether work of `robot` failed in this tick, which ends with that held or given up: until
    /// then nobody knows whether what else is aboard may be driven off. Never of a robot of one
    /// slot, which has nothing else.
    pub(super) fn has_work_broken_off(&self, robot: Uuid) -> bool {
        let broken = |live: &Mission| {
            let mut tasks = live.dag().tasks().iter();
            self.is_for(live, robot)
                && Self::under_way(live)
                && !self.held.contains_key(&live.id())
                && tasks.any(|t| t.state() == TaskState::Failed)
        };
        self.works_by_slots(robot) && self.missions.iter().any(broken)
    }

    /// The work of `robot`, not held, that is to make a pick or a drop again it was at before. The
    /// robot stands at the port with it, so that goes out ahead of all else it has. Empty for a
    /// robot of one slot, which has no other.
    pub(super) fn to_make_again(&self, robot: Uuid) -> Vec<MissionId> {
        if !self.works_by_slots(robot) {
            return Vec::new();
        }
        let again = |live: &&Mission| {
            self.is_for(live, robot)
                && Self::under_way(live)
                && !self.held.contains_key(&live.id())
                && stopped_handover(live, false).is_some_and(|t| t.state() == TaskState::Pending)
        };
        self.missions
            .iter()
            .filter(again)
            .map(Mission::id)
            .collect()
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

    /// Notes that `mission` broke off for `cause` with nothing of its own aboard: what else is
    /// aboard its robot is held for that stop ([`Self::hold_what_is_kept`]), as no hold of this
    /// one says it.
    pub(super) fn note_broke_off(&mut self, mission: MissionId, cause: EndReason) {
        if let Some(robot) = self.mission_robot.get(&mission) {
            self.broke_off.push((*robot, cause));
        }
    }

    /// Holds what is, or may be, aboard a robot beside the work that stopped it: for the stop
    /// itself where that work had nothing aboard and is held nowhere, and with the held work that
    /// keeps the robot where it is otherwise. Work that has yet to pick only waits
    /// ([`Self::kept_robots`]), and so does all beside a pick or drop the robot may still be at:
    /// how that ends says whether it hangs. Returns the interrupts to deliver.
    pub(super) fn hold_what_is_kept(&mut self, inputs: &[RobotInput]) -> Vec<InterruptIntent> {
        let broke_off = std::mem::take(&mut self.broke_off);
        let robots = self.kept_robots(inputs);
        if robots.is_empty() && broke_off.is_empty() {
            return Vec::new();
        }
        let stopped = |robot: Uuid| {
            let mut its = broke_off.iter().filter(|(of, _)| *of == robot);
            its.find_map(|(_, cause)| match cause {
                EndReason::EmergencyStop | EndReason::CircuitBreaker => Some(*cause),
                EndReason::TaskFailed if at_fault(robot, inputs) => Some(*cause),
                _ => None,
            })
        };
        let carries = |live: &&Mission| {
            Self::under_way(live)
                && !self.held.contains_key(&live.id())
                && !self.is_yet_to_pick(live)
                && self.may_carry(live.id()).is_some()
        };
        let kept: Vec<(MissionId, EndReason, Option<MissionId>)> = self
            .missions
            .iter()
            .filter(carries)
            .filter_map(|live| {
                let (mission, robot) = (live.id(), *self.mission_robot.get(&live.id())?);
                if let Some(cause) = stopped(robot).filter(|_| self.works_by_slots(robot)) {
                    return Some((mission, cause, None));
                }
                robots.get(&robot)?;
                let keeper = self.kept_by(mission, robot, inputs)?;
                let hold = &self.held[&keeper];
                let at_it =
                    hold.word_to_come && self.stands(keeper, hold, inputs) == Some(Stands::Hangs);
                (!at_it).then_some((mission, cause_beside(hold.cause), Some(keeper)))
            })
            .collect();
        let mut interrupts = Vec::new();
        for (mission, cause, keeper) in kept {
            let Some(stops) = self.try_hold(mission, cause, HeldOutcome::MissionFailed) else {
                continue;
            };
            if let Some(hold) = self.held.get_mut(&mission) {
                hold.held_with = keeper;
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
