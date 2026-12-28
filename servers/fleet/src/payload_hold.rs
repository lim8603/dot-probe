//! A mission that ends while its robot may be carrying the payload is held
//! instead of closed (TASK-169, PROP-007): its order stays open, the robot takes
//! no other work, and the cause clearing or a person decides what happens next.
//!
//! Whether the payload is aboard is inferred from how far the mission got
//! (ADR-035 L3), unless the robot reported the pick or drop handshake it failed
//! in: then its load sensor and the equipment's material signal say.

use std::collections::{HashMap, HashSet};
use std::hash::BuildHasher;

use probe_fleet_interface::equipment::{
    HandshakeCause, HandshakeFailure, PayloadHolder, TransferPhase,
};
use probe_host_interface::{HostEquipmentFailure, HostHandshakeCause, HostTransferPhase};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::mission::Mission;
use crate::order::CancelKind;
use crate::task::{Task, TaskState};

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
    /// No robot reclaimed the work: after a fleet restart (ADR-051 Am.1), or its
    /// robot came back without it (ADR-088).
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
    /// Not on the robot: it never reached the pickup, or the equipment of a
    /// failed pick or drop reports the payload.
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
    /// The order was withdrawn, or a world swap took a place its work went to.
    Cancelled {
        /// How far it had got.
        stage: CancelKind,
    },
    /// The order outstayed its payload's exposure limit.
    DeadlineExceeded,
}

/// A held mission.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "each is a fact of its own, kept by its name in the ledger"
)]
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
    /// The upstream has withdrawn the order since. It ends by itself once the robot is
    /// off the work with nothing aboard: until then the robot may finish the step it was
    /// told to stop, and with it move the payload. With the payload aboard, a person
    /// settles it.
    #[serde(default)]
    pub withdrawn: bool,
    /// The upstream has said where the payload of an order not wanted any more goes, and the
    /// order stands for a person all the same: once one has it go on, it goes there and ends
    /// by [`outcome`](Self::outcome).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub place_given: bool,
    /// The robot was on the work, or not heard, as of the latest tick. How its step
    /// ended may come a tick behind the state that shows it off the work.
    #[serde(skip)]
    pub word_to_come: bool,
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

    /// Whether the robot waits, its order still under way for the upstream, for a word of
    /// where the payload is to go: the upstream withdrew the order and was refused.
    #[must_use]
    pub fn waits_for_place(&self) -> bool {
        self.cause == EndReason::UpstreamCancel && self.outcome == HeldOutcome::MissionFailed
    }

    /// Whether it stands for the upstream alone: that withdrew the order, or the payload
    /// outstayed the limit the upstream set. A word of where the payload is to go has the
    /// robot go on. Held for anything else the work waits for a person, or for its cause to
    /// clear, whatever the upstream says. See ADR-035.
    #[must_use]
    pub const fn waits_for_the_upstream(&self) -> bool {
        matches!(
            self.cause,
            EndReason::UpstreamCancel | EndReason::DeadlineExceeded
        )
    }

    /// Whether a person may have the work go on: it only stopped, or it is known where the
    /// payload of an order not wanted any more goes.
    #[must_use]
    pub fn may_go_on(&self) -> bool {
        self.outcome == HeldOutcome::MissionFailed || self.place_given
    }

    /// Why the order ended, once it does by what held it.
    #[must_use]
    pub const fn end_reason(&self) -> EndReason {
        if self.withdrawn {
            EndReason::UpstreamCancel
        } else if matches!(self.outcome, HeldOutcome::DeadlineExceeded) {
            EndReason::DeadlineExceeded
        } else {
            self.cause
        }
    }
}

pub use probe_fleet_interface::policy::EvidenceGrade;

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

/// Where a person found the payload of work that stopped, as they have it go on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum PayloadFound {
    /// Aboard the robot.
    OnRobot,
    /// At the equipment of the pick or drop that stopped.
    AtEquipment,
    /// Stuck between the two, where people cannot move it: the robot finishes the transfer.
    Between,
}

/// Why a held order could not be resumed or settled.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum HoldError {
    /// The order has no held mission.
    #[error("the order is not held")]
    NotHeld,
    /// The order was withdrawn or outstayed its deadline, or a world swap took
    /// a place its work went to: the work is not wanted any more, and nobody has
    /// said since where its payload goes, so it is settled, not resumed.
    #[error("the order is not wanted any more; settle it instead")]
    NotResumable,
    /// The work left carries on a payload a person found off the robot.
    #[error("the payload is not aboard for the work that is left; settle it instead")]
    PayloadNotAboard,
    /// A person found the payload stuck between the robot and the equipment, and the robot
    /// or the port's protocol does not finish a transfer from there.
    #[error(
        "the robot and the equipment cannot finish this transfer from midway; clear the payload up first"
    )]
    NotMidway,
    /// More than one drive is left (a pick or a drop), so there is no single
    /// leg to send elsewhere; settle it instead.
    #[error("the work left is not a single drive; settle it instead")]
    NotRedirectable,
    /// The place is not in the world the fleet runs on, or a robot may not stand
    /// there: a node it only passes, or one kept for charging.
    #[error("the place is not one to stand on in the running world")]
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
    /// Who sent it on: the access token's subject. `None` where the sender is
    /// not known, as for one sent on before this was kept.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub by: Option<String>,
}

/// The pick and drop step kinds, during which the payload is changing hands.
pub(crate) const HANDOVER_STEPS: [&str; 2] = ["pick", "drop"];

/// Whether `mission` starts with its payload aboard: its first pick or drop is a
/// drop.
pub(crate) fn starts_laden(mission: &Mission) -> bool {
    first_handover(&in_order(mission)) == Some("drop")
}

/// Whether `mission` picks or drops anything.
pub(crate) fn hands_over(mission: &Mission) -> bool {
    first_handover(&in_order(mission)).is_some()
}

/// Whether `mission` ends with a payload aboard: its last pick or drop is a pick.
pub(crate) fn ends_laden(mission: &Mission) -> bool {
    let ordered = in_order(mission);
    let mut kinds = ordered.iter().rev().map(|t| t.task_type());
    kinds.find(|kind| HANDOVER_STEPS.contains(kind)) == Some("pick")
}

fn first_handover<'a>(ordered: &[&'a Task]) -> Option<&'a str> {
    let mut kinds = ordered.iter().map(|t| t.task_type());
    kinds.find(|kind| HANDOVER_STEPS.contains(kind))
}

/// Judge from `mission`'s progress whether `robot` carries its payload, and
/// where the payload is. `never_started` names the failed tasks the robot
/// failed before reporting it had started them.
///
/// The first leg goes to the pickup, so before it is done nothing was handed
/// over, unless the mission's first pick or drop is a drop: then it starts with
/// its payload aboard, left there by an earlier order. Inside a pick or drop
/// step it may be either side. Past one, the last
/// pick or drop the robot finished says where the payload is: aboard after a
/// pick, at the drop's place after a drop. A mission with no such step leaves
/// the payload to people at the pickup: standing there before the next leg
/// moves it may be either side, and driving any later leg it is aboard.
#[must_use]
pub fn judge<S: BuildHasher>(
    mission: &Mission,
    robot: Uuid,
    never_started: &HashSet<Uuid, S>,
) -> (PayloadJudgement, PayloadPlace) {
    let ordered = in_order(mission);
    let Some(first) = ordered.first() else {
        return (PayloadJudgement::Absent, PayloadPlace::Unknown);
    };
    let starts_laden = first_handover(&ordered) == Some("drop");
    if starts_laden && first.state() != TaskState::Completed {
        return (PayloadJudgement::Present, PayloadPlace::OnRobot { robot });
    }
    if first.state() != TaskState::Completed {
        let target = first.target().map(str::to_owned);
        return (PayloadJudgement::Absent, PayloadPlace::Origin { target });
    }
    let Some(current) = current_step(&ordered) else {
        return (PayloadJudgement::Present, PayloadPlace::OnRobot { robot });
    };
    if HANDOVER_STEPS.contains(&current.task_type()) {
        return (PayloadJudgement::Unknown, PayloadPlace::Unknown);
    }
    let handed = ordered
        .iter()
        .take_while(|t| t.id() != current.id())
        .filter(|t| t.state() == TaskState::Completed && HANDOVER_STEPS.contains(&t.task_type()))
        .last();
    if let Some(step) = handed {
        return if step.task_type() == "pick" {
            (PayloadJudgement::Present, PayloadPlace::OnRobot { robot })
        } else {
            (
                PayloadJudgement::Absent,
                PayloadPlace::Destination {
                    target: step.target().map(str::to_owned),
                },
            )
        };
    }
    if starts_laden {
        return (PayloadJudgement::Present, PayloadPlace::OnRobot { robot });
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

/// The mission's tasks in the order they run.
fn in_order(mission: &Mission) -> Vec<&Task> {
    let dag = mission.dag();
    dag.topological_order().map_or_else(
        |_| dag.tasks().iter().collect(),
        |ids| ids.into_iter().filter_map(|id| dag.task(id)).collect(),
    )
}

/// The step the mission stopped in: the first not done, a cancelled one only
/// when nothing else is left.
fn current_step<'a>(ordered: &[&'a Task]) -> Option<&'a Task> {
    ordered
        .iter()
        .find(|t| !matches!(t.state(), TaskState::Completed | TaskState::Cancelled))
        .or_else(|| ordered.iter().find(|t| t.state() != TaskState::Completed))
        .copied()
}

/// Whether a held `mission` may be run again with nobody looking, as far as its next step
/// goes: a drive, or a drop that never went out. A pick or drop that went out would be done
/// over as it was, by a robot that may carry the payload already or stand docked. See
/// ADR-085.
pub(crate) fn goes_on_alone(mission: &Mission) -> bool {
    let ordered = in_order(mission);
    let next = ordered.iter().find(|t| t.state() != TaskState::Completed);
    next.is_some_and(|step| match step.task_type() {
        "pick" => false,
        "drop" => step.state() == TaskState::Pending && !step.went_out_before(),
        _ => true,
    })
}

/// The pick or drop a held `mission` stopped in: the next one it would do, where that went
/// out already.
pub(crate) fn stopped_handover(mission: &Mission) -> Option<&Task> {
    let ordered = in_order(mission);
    let next = ordered
        .into_iter()
        .find(|t| t.state() != TaskState::Completed)?;
    let went_out = next.state() != TaskState::Pending || next.went_out_before();
    (went_out && HANDOVER_STEPS.contains(&next.task_type())).then_some(next)
}

/// The failed handshake `mission` stopped in, if its robot reported one: the
/// step, a pick or a drop, and the report.
pub fn reported_handshake<'a, R: BuildHasher>(
    mission: &'a Mission,
    reports: &'a HashMap<Uuid, HandshakeFailure, R>,
) -> Option<(&'a Task, &'a HandshakeFailure)> {
    let ordered = in_order(mission);
    let step = current_step(&ordered)?;
    if !HANDOVER_STEPS.contains(&step.task_type()) {
        return None;
    }
    reports
        .get(&step.id().as_uuid())
        .map(|report| (step, report))
}

/// The failed handshake at `step` as the upstream hears it: the port, where the
/// handshake stood and why it failed.
#[must_use]
pub fn host_equipment_failure(step: &Task, report: &HandshakeFailure) -> HostEquipmentFailure {
    let phase = match report.phase {
        TransferPhase::Before => HostTransferPhase::Before,
        TransferPhase::During => HostTransferPhase::During,
        TransferPhase::After => HostTransferPhase::After,
    };
    let cause = report.cause.map(|cause| match cause {
        HandshakeCause::NoSignal => HostHandshakeCause::NoSignal,
        HandshakeCause::EquipmentDelay => HostHandshakeCause::EquipmentDelay,
        // A moved-off robot ends only a charge, and no charge is the upstream's;
        // robots before that cause reported it as a missed tolerance.
        HandshakeCause::PoseTolerance | HandshakeCause::MovedOff => {
            HostHandshakeCause::PoseTolerance
        }
        HandshakeCause::Interlock => HostHandshakeCause::Interlock,
        HandshakeCause::RobotAction => HostHandshakeCause::RobotAction,
        HandshakeCause::DirectionMismatch => HostHandshakeCause::DirectionMismatch,
        HandshakeCause::LiftHeight => HostHandshakeCause::LiftHeight,
        HandshakeCause::PayloadAbsent => HostHandshakeCause::PayloadAbsent,
        HandshakeCause::PlaceOccupied => HostHandshakeCause::PlaceOccupied,
        HandshakeCause::LoadMismatch => HostHandshakeCause::LoadMismatch,
    });
    HostEquipmentFailure::new(step.target().map(str::to_owned), phase, cause)
}

/// Judge as [`judge`] does, unless the mission stopped in a pick or drop whose
/// failed handshake the robot reported: then the robot's load sensor and the
/// equipment's material signal say where the payload is, not the progress.
///
/// A failure while the payload moved, or sensors that do not say, leave it not
/// known. Read loaded by the robot, it is aboard. Held by the equipment with
/// the robot empty, it is not aboard: still at the pickup after a pick, at the
/// destination after a drop. See ADR-085.
#[must_use]
pub fn judge_reported<S: BuildHasher, R: BuildHasher>(
    mission: &Mission,
    robot: Uuid,
    never_started: &HashSet<Uuid, S>,
    reports: &HashMap<Uuid, HandshakeFailure, R>,
) -> (PayloadJudgement, PayloadPlace) {
    let Some((step, report)) = reported_handshake(mission, reports) else {
        return judge(mission, robot, never_started);
    };
    judge_handshake(step, report, robot)
}

/// Where the payload is after the failed handshake `report` of `step`, a pick
/// or a drop of `robot`'s: the robot's load sensor and the equipment's
/// material signal say it. See ADR-085.
///
/// Where the equipment trades no signals, the robot's own finding stands in for
/// the material signal: no payload to pick leaves nothing aboard, a drop place
/// found taken leaves the payload aboard, and a sensor that disagrees after the
/// transfer leaves it not known.
#[must_use]
pub fn judge_handshake(
    step: &Task,
    report: &HandshakeFailure,
    robot: Uuid,
) -> (PayloadJudgement, PayloadPlace) {
    let target = step.target().map(str::to_owned);
    let pick = step.task_type() == "pick";
    match (report.phase, report.cause, report.payload) {
        (TransferPhase::During, ..) | (_, Some(HandshakeCause::LoadMismatch), _) => {
            (PayloadJudgement::Unknown, PayloadPlace::Unknown)
        }
        (_, _, PayloadHolder::Robot) => {
            (PayloadJudgement::Present, PayloadPlace::OnRobot { robot })
        }
        (_, Some(HandshakeCause::PlaceOccupied), _) if !pick => {
            (PayloadJudgement::Present, PayloadPlace::OnRobot { robot })
        }
        (_, Some(HandshakeCause::PayloadAbsent), _) | (_, _, PayloadHolder::Equipment) if pick => {
            (PayloadJudgement::Absent, PayloadPlace::Origin { target })
        }
        (_, _, PayloadHolder::Unknown) => (PayloadJudgement::Unknown, PayloadPlace::Unknown),
        (_, _, PayloadHolder::Equipment) => (
            PayloadJudgement::Absent,
            PayloadPlace::Destination { target },
        ),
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

    /// To the pickup, pick there, to the destination, drop there, then away.
    fn handover_transport() -> Mission {
        let go = Task::new("navigate").with_target("N-1");
        let pick = Task::new("pick")
            .with_target("P-1")
            .with_dependency(go.id());
        let carry = Task::new("navigate")
            .with_target("N-4")
            .with_dependency(pick.id());
        let drop = Task::new("drop")
            .with_target("P-4")
            .with_dependency(carry.id());
        let away = Task::new("navigate")
            .with_target("N-9")
            .with_dependency(drop.id());
        let mut mission = Mission::new(
            MissionSpec::new("m"),
            TaskDag::new(vec![go, pick, carry, drop, away]).unwrap(),
        );
        mission.start().unwrap();
        mission
    }

    /// A pick the robot reported done put the payload aboard, whether or not
    /// the next leg has started to move.
    #[test]
    fn after_a_finished_pick_it_is_aboard() {
        let robot = Uuid::new_v4();
        for next_leg in [&[Task::assign, Task::dispatch][..], &[][..]] {
            let mut mission = handover_transport();
            drive(&mut mission, 0, &TO_DONE);
            drive(&mut mission, 1, &TO_DONE);
            drive(&mut mission, 2, next_leg);
            assert_eq!(
                judge(&mission, robot, &HashSet::new()),
                (PayloadJudgement::Present, PayloadPlace::OnRobot { robot })
            );
        }
    }

    /// A drop the robot reported done left the payload at the drop's place,
    /// however far the robot has driven on.
    #[test]
    fn after_a_finished_drop_it_is_at_the_drops_place() {
        let mut mission = handover_transport();
        for leg in 0..4 {
            drive(&mut mission, leg, &TO_DONE);
        }
        drive(
            &mut mission,
            4,
            &[Task::assign, Task::dispatch, Task::start],
        );
        assert_eq!(
            judge(&mission, Uuid::new_v4(), &HashSet::new()),
            (
                PayloadJudgement::Absent,
                PayloadPlace::Destination {
                    target: Some("P-4".into())
                }
            )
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
