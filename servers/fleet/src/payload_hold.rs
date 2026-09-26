//! A mission that ends while its robot may be carrying the payload is held
//! instead of closed (TASK-169, PROP-007): its order stays open, the robot takes
//! no other work, and the cause clearing or a person decides what happens next.
//!
//! Whether the payload is aboard is inferred from how far the mission got
//! (ADR-035 L3) — nothing reports it yet.

use std::collections::HashSet;
use std::hash::BuildHasher;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::mission::Mission;
use crate::order::CancelKind;
use crate::task::TaskState;

/// Why an order or its mission ended, or was held (TASK-169 design §3-b).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum EndReason {
    /// The upstream withdrew the order.
    UpstreamCancel,
    /// The payload outstayed its exposure limit.
    DeadlineExceeded,
    /// An operator cancelled the work.
    OperatorCancel,
    /// The robot failed a task.
    TaskFailed,
    /// The robot failed a task while emergency-stopped.
    EmergencyStop,
    /// The robot's circuit breaker tripped.
    CircuitBreaker,
    /// No robot reclaimed the work after a fleet restart (ADR-051 Am.1).
    RestoredUnclaimed,
    /// The solution stopped at once (IMMEDIATE), or stopped with work not yet
    /// started.
    SolutionStop,
    /// The new world has no place the work needed.
    WorldSwap,
    /// A person settled a held order by taking the payload to its destination.
    SettledByPerson,
    /// The fleet runs before this one kept dying while the order was under way.
    RestartSuspect,
}

impl From<EndReason> for probe_host_interface::HostEndReason {
    fn from(reason: EndReason) -> Self {
        match reason {
            EndReason::UpstreamCancel => Self::UpstreamCancel,
            EndReason::DeadlineExceeded => Self::DeadlineExceeded,
            EndReason::OperatorCancel => Self::OperatorCancel,
            EndReason::TaskFailed => Self::TaskFailed,
            EndReason::EmergencyStop => Self::EmergencyStop,
            EndReason::CircuitBreaker => Self::CircuitBreaker,
            EndReason::RestoredUnclaimed => Self::RestoredUnclaimed,
            EndReason::SolutionStop => Self::SolutionStop,
            EndReason::WorldSwap => Self::WorldSwap,
            EndReason::SettledByPerson => Self::SettledByPerson,
            EndReason::RestartSuspect => Self::RestartSuspect,
        }
    }
}

/// Whether the payload is on the robot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PayloadJudgement {
    /// The robot never reached the pickup: nothing could have been handed over.
    Absent,
    /// At the pickup, or in a pick or drop step: it may be either side.
    Unknown,
    /// On its way to the destination: aboard.
    Present,
}

/// Where the payload is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PayloadPlace {
    /// Still at the pickup.
    Origin {
        /// The pickup's node or port, when the mission names one.
        target: Option<String>,
    },
    /// Aboard the robot.
    OnRobot {
        /// The robot.
        robot: Uuid,
    },
    /// Delivered at the destination.
    Destination {
        /// The destination's node or port, when the mission names one.
        target: Option<String>,
    },
    /// Somewhere a person named.
    Named {
        /// The place as the person gave it: a port, an equipment or free text.
        place: String,
    },
    /// Not known.
    Unknown,
}

impl From<PayloadPlace> for probe_host_interface::HostPayloadLocation {
    fn from(place: PayloadPlace) -> Self {
        match place {
            PayloadPlace::Origin { target } => Self::Origin { target },
            PayloadPlace::OnRobot { robot } => Self::OnRobot { robot_id: robot },
            PayloadPlace::Destination { target } => Self::Destination { target },
            PayloadPlace::Named { place } => Self::Named { place },
            PayloadPlace::Unknown => Self::Unknown,
        }
    }
}

/// What the order would have ended as, had the payload not held it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum HeldOutcome {
    /// The mission failed; the order resolves from its missions.
    MissionFailed,
    /// The order was withdrawn.
    Cancelled {
        /// How far it had got.
        stage: CancelKind,
    },
    /// The order outstayed its payload's exposure limit.
    DeadlineExceeded,
}

/// A held mission.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Hold {
    /// The robot that may carry the payload; it takes no other work.
    pub robot: Uuid,
    /// What stopped the mission.
    pub cause: EndReason,
    /// Whether the payload is aboard.
    pub judgement: PayloadJudgement,
    /// Where the payload is.
    pub place: PayloadPlace,
    /// What the order ends as unless the work resumes or a person says otherwise.
    pub outcome: HeldOutcome,
    /// Fleet sim time (ms) the mission was held.
    pub since_ms: u64,
    /// The cause has cleared: the robot is back, healthy and in automatic.
    /// Whether that resumes the work by itself is the minimum evidence grade's
    /// call ([`EvidenceGrade`]).
    #[serde(default)]
    pub resumable: bool,
}

impl Hold {
    /// Whether the cause can clear by itself. A withdrawn or overdue order is
    /// not wanted any more, and a tripped breaker is cleared by a person.
    #[must_use]
    pub fn clears_by_itself(&self) -> bool {
        matches!(self.outcome, HeldOutcome::MissionFailed)
            && matches!(
                self.cause,
                EndReason::TaskFailed
                    | EndReason::EmergencyStop
                    | EndReason::RestoredUnclaimed
                    | EndReason::SolutionStop
            )
    }
}

/// The lowest evidence the site accepts as fact that the payload is still
/// aboard (ADR-035). Inference from the mission's progress is L3; with the
/// default L2 a cleared cause waits for a person to confirm the resume.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum EvidenceGrade {
    /// The robot's own load sensor.
    L1,
    /// A handover the equipment confirmed.
    #[default]
    L2,
    /// Inferred from the mission's progress.
    L3,
}

/// How a person settled a held order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "outcome", rename_all = "snake_case")]
pub enum Settlement {
    /// Someone took the payload to its destination: the order completed.
    Delivered,
    /// The payload went back to the pickup.
    ReturnedToOrigin,
    /// The payload is somewhere a person names.
    Elsewhere {
        /// Where: a port, an equipment or free text.
        place: String,
    },
    /// Where the payload went is not known.
    Unknown,
}

/// Why a held order could not be resumed or settled.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum HoldError {
    /// The order has no held mission.
    #[error("the order is not held")]
    NotHeld,
    /// The order was withdrawn or outstayed its deadline: the work is not
    /// wanted any more, so it is settled, not resumed.
    #[error("the order is not wanted any more; settle it instead")]
    NotResumable,
    /// More than one drive is left (a pick or a drop), so there is no single
    /// leg to send elsewhere; settle it instead.
    #[error("the work left is not a single drive; settle it instead")]
    NotRedirectable,
    /// The place is not in the world the fleet runs on.
    #[error("the place is not in the running world")]
    UnknownPlace,
}

/// A held mission a person sent on to another place. Its robot runs it again,
/// and on arrival the order ends as a settlement there would end it: delivered
/// at the order's own destination, otherwise as it would have ended when it was
/// held, with the payload at that place.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Redirect {
    /// The hold it left.
    pub hold: Hold,
    /// Where it goes, as the person named it: a port or a node.
    pub place: String,
    /// The node its last leg drove to before: the order's own destination.
    pub original: Option<String>,
}

/// The pick and drop step kinds, during which the payload is changing hands.
const HANDOVER_STEPS: [&str; 2] = ["pick", "drop"];

/// Judge from `mission`'s progress whether `robot` carries its payload, and
/// where the payload is. `never_started` names the failed tasks the robot
/// failed before reporting it had started them.
///
/// The first leg goes to the pickup, so before it is done nothing was handed
/// over. Standing at the pickup before the next leg moves, or inside a pick or
/// drop step, it may be either side. Driving any later leg, it is aboard.
#[must_use]
pub fn judge<S: BuildHasher>(
    mission: &Mission,
    robot: Uuid,
    never_started: &HashSet<Uuid, S>,
) -> (PayloadJudgement, PayloadPlace) {
    let dag = mission.dag();
    let ordered: Vec<_> = dag.topological_order().map_or_else(
        |_| dag.tasks().iter().collect(),
        |ids| ids.into_iter().filter_map(|id| dag.task(id)).collect(),
    );
    let Some(first) = ordered.first() else {
        return (PayloadJudgement::Absent, PayloadPlace::Unknown);
    };
    if first.state() != TaskState::Completed {
        let target = first.target().map(str::to_owned);
        return (PayloadJudgement::Absent, PayloadPlace::Origin { target });
    }
    let current = ordered
        .iter()
        .find(|t| !matches!(t.state(), TaskState::Completed | TaskState::Cancelled))
        .or_else(|| ordered.iter().find(|t| t.state() != TaskState::Completed));
    let Some(current) = current else {
        return (PayloadJudgement::Present, PayloadPlace::OnRobot { robot });
    };
    if HANDOVER_STEPS.contains(&current.task_type()) {
        return (PayloadJudgement::Unknown, PayloadPlace::Unknown);
    }
    let moved = match current.state() {
        TaskState::Pending | TaskState::Assigned | TaskState::Dispatched => false,
        TaskState::Failed => !never_started.contains(&current.id().as_uuid()),
        _ => true,
    };
    if moved {
        (PayloadJudgement::Present, PayloadPlace::OnRobot { robot })
    } else {
        (PayloadJudgement::Unknown, PayloadPlace::Unknown)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mission::MissionSpec;
    use crate::task::{Task, TaskDag};

    /// One transition of a task.
    type Step = fn(&mut Task) -> Result<(), crate::FleetDomainError>;

    /// A transport: to the pickup, then to the destination.
    fn transport() -> Mission {
        let pickup = Task::new("navigate").with_target("P-1");
        let pickup_id = pickup.id();
        let deliver = Task::new("navigate")
            .with_target("P-4")
            .with_dependency(pickup_id);
        let mut mission = Mission::new(
            MissionSpec::new("m"),
            TaskDag::new(vec![pickup, deliver]).unwrap(),
        );
        mission.start().unwrap();
        mission
    }

    fn drive(mission: &mut Mission, leg: usize, states: &[Step]) {
        let order = mission.dag().topological_order().unwrap();
        let task = mission.dag_mut().task_mut(order[leg]).unwrap();
        for step in states {
            step(task).unwrap();
        }
    }

    const TO_DONE: [Step; 4] = [Task::assign, Task::dispatch, Task::start, Task::complete];

    #[test]
    fn before_the_pickup_nothing_was_handed_over() {
        let mission = transport();
        let (judgement, place) = judge(&mission, Uuid::new_v4(), &HashSet::new());
        assert_eq!(judgement, PayloadJudgement::Absent);
        assert_eq!(
            place,
            PayloadPlace::Origin {
                target: Some("P-1".into())
            }
        );
    }

    #[test]
    fn at_the_pickup_before_moving_on_it_may_be_either_side() {
        let mut mission = transport();
        drive(&mut mission, 0, &TO_DONE);
        drive(&mut mission, 1, &[Task::assign, Task::dispatch]);
        assert_eq!(
            judge(&mission, Uuid::new_v4(), &HashSet::new()),
            (PayloadJudgement::Unknown, PayloadPlace::Unknown)
        );
    }

    #[test]
    fn driving_to_the_destination_it_is_aboard() {
        let mut mission = transport();
        let robot = Uuid::new_v4();
        drive(&mut mission, 0, &TO_DONE);
        drive(
            &mut mission,
            1,
            &[Task::assign, Task::dispatch, Task::start, Task::fail],
        );
        assert_eq!(
            judge(&mission, robot, &HashSet::new()),
            (PayloadJudgement::Present, PayloadPlace::OnRobot { robot })
        );
    }

    /// A delivery leg failed before it started: still at the pickup.
    #[test]
    fn a_leg_failed_before_it_started_did_not_move() {
        let mut mission = transport();
        drive(&mut mission, 0, &TO_DONE);
        drive(&mut mission, 1, &[Task::assign, Task::dispatch, Task::fail]);
        let order = mission.dag().topological_order().unwrap();
        let never_started = HashSet::from([order[1].as_uuid()]);
        assert_eq!(
            judge(&mission, Uuid::new_v4(), &never_started).0,
            PayloadJudgement::Unknown
        );
    }

    #[test]
    fn inside_a_pick_step_it_may_be_either_side() {
        let go = Task::new("navigate").with_target("EQ-A");
        let go_id = go.id();
        let pick = Task::new("pick").with_dependency(go_id);
        let mut mission =
            Mission::new(MissionSpec::new("m"), TaskDag::new(vec![go, pick]).unwrap());
        mission.start().unwrap();
        drive(&mut mission, 0, &TO_DONE);
        drive(
            &mut mission,
            1,
            &[Task::assign, Task::dispatch, Task::start],
        );
        assert_eq!(
            judge(&mission, Uuid::new_v4(), &HashSet::new()).0,
            PayloadJudgement::Unknown
        );
    }
}
