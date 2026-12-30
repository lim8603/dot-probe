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

use crate::ids::MissionId;
use crate::mission::Mission;
use crate::order::CancelKind;
use crate::order_manager::NAVIGATE;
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
    /// A person had the work held whose payload is, or may be, aboard a robot. Before it had
    /// a reason of its own such a hold said [`OperatorCancel`](Self::OperatorCancel).
    HeldByPerson,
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
    /// The payload the robot took on is not the one the order names.
    PayloadMismatch,
    /// The identifier of the payload the robot took on could not be read.
    PayloadUnread,
}

impl EndReason {
    /// The code it is stored and sent under.
    #[must_use]
    pub fn code(self) -> String {
        let code = serde_json::to_value(self).unwrap_or_default();
        code.as_str().unwrap_or_default().to_owned()
    }

    /// The reason as the upstream hears it. It hears none for an identifier not
    /// read: the report's payload identity says that. Work a person had held it
    /// hears as cancelled by an operator.
    #[must_use]
    pub const fn told(self) -> Option<probe_host_interface::HostEndReason> {
        use probe_host_interface::HostEndReason as Told;
        Some(match self {
            Self::UpstreamCancel => Told::UpstreamCancel,
            Self::DeadlineExceeded => Told::DeadlineExceeded,
            Self::OperatorCancel | Self::HeldByPerson => Told::OperatorCancel,
            Self::TaskFailed => Told::TaskFailed,
            Self::EmergencyStop => Told::EmergencyStop,
            Self::CircuitBreaker => Told::CircuitBreaker,
            Self::RestoredUnclaimed => Told::RestoredUnclaimed,
            Self::SolutionStop => Told::SolutionStop,
            Self::WorldSwap => Told::WorldSwap,
            Self::SettledByPerson => Told::SettledByPerson,
            Self::RestartSuspect => Told::RestartSuspect,
            Self::PayloadMismatch => Told::PayloadMismatch,
            Self::PayloadUnread => return None,
        })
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

/// What says where a payload is. See ADR-035.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PayloadEvidence {
    /// The load sensor that reads the payload on the robot. What a sensor that looks at the
    /// port finds there is none of it.
    RobotSensor,
    /// The equipment's material signal.
    EquipmentSensor,
    /// A pick or drop the equipment traded signals over ended well.
    Handshake,
    /// A person said so.
    Person,
    /// Inferred from how far the work got.
    Progress,
    /// The port has a payload sensor of its own, which the fleet does not read: the
    /// upstream knows what it says.
    PortSensor,
}

impl From<PayloadEvidence> for probe_host_interface::HostPayloadEvidence {
    fn from(evidence: PayloadEvidence) -> Self {
        match evidence {
            PayloadEvidence::RobotSensor => Self::RobotSensor,
            PayloadEvidence::EquipmentSensor => Self::EquipmentSensor,
            PayloadEvidence::Handshake => Self::Handshake,
            PayloadEvidence::Person => Self::Person,
            PayloadEvidence::Progress => Self::Progress,
            PayloadEvidence::PortSensor => Self::PortSensor,
        }
    }
}

/// How a place is known: what says it, and since when.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Grounds {
    /// What says it.
    pub evidence: PayloadEvidence,
    /// Wall clock, Unix ms, the fleet learned it. `None` only between judging and
    /// taking the judgement up.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub known_at_ms: Option<u64>,
}

impl Grounds {
    /// `evidence` for what is judged now.
    #[must_use]
    pub const fn now(evidence: PayloadEvidence) -> Self {
        Self {
            evidence,
            known_at_ms: None,
        }
    }

    /// What the finished pick or drop `step` says, since it ended. The first of these that
    /// holds: a person found it done; the equipment traded signals over it; the robot's load
    /// sensor bore it out; the port has a payload sensor of its own; the robot's progress
    /// through the work.
    pub(crate) fn of_handover(step: &Task) -> Self {
        let evidence = if step.is_said_done() {
            PayloadEvidence::Person
        } else if step.is_signalled() {
            PayloadEvidence::Handshake
        } else if step.load_agreed() {
            PayloadEvidence::RobotSensor
        } else if step.port_senses() {
            PayloadEvidence::PortSensor
        } else {
            PayloadEvidence::Progress
        };
        Self {
            evidence,
            known_at_ms: step.done_at_ms(),
        }
    }
}

/// Where a payload is together with how that is known, so that neither is said without
/// the other being decided.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Located {
    /// Where it is.
    pub place: PayloadPlace,
    /// How it is known; `None` where the place is not.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub grounds: Option<Grounds>,
}

impl Located {
    /// A place known by `grounds`.
    #[must_use]
    pub const fn by(place: PayloadPlace, grounds: Grounds) -> Self {
        Self {
            place,
            grounds: Some(grounds),
        }
    }

    /// Nobody knows where.
    #[must_use]
    pub const fn unknown() -> Self {
        Self {
            place: PayloadPlace::Unknown,
            grounds: None,
        }
    }

    /// Dated `now_ms` where nothing dates it yet.
    #[must_use]
    pub fn since(mut self, now_ms: u64) -> Self {
        if let Some(grounds) = &mut self.grounds {
            grounds.known_at_ms.get_or_insert(now_ms);
        }
        self
    }
}

/// Whether the payload is on the robot, and where it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Judged {
    /// Whether it is aboard.
    pub judgement: PayloadJudgement,
    /// Where it is.
    pub at: Located,
}

impl Judged {
    /// Aboard `robot`, known by `grounds`.
    #[must_use]
    pub const fn aboard(robot: Uuid, grounds: Grounds) -> Self {
        Self {
            judgement: PayloadJudgement::Present,
            at: Located::by(PayloadPlace::OnRobot { robot }, grounds),
        }
    }

    /// Off the robot, at `place`.
    #[must_use]
    pub const fn off(place: PayloadPlace, grounds: Grounds) -> Self {
        Self {
            judgement: PayloadJudgement::Absent,
            at: Located::by(place, grounds),
        }
    }

    /// It may be either side.
    #[must_use]
    pub const fn unknown() -> Self {
        Self {
            judgement: PayloadJudgement::Unknown,
            at: Located::unknown(),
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
    /// The payload aboard is not the one the order names: the order fails once
    /// it is put down, wherever that is. See ADR-115.
    PayloadMismatch,
}

/// Whether a payload that is not its order's goes to the site's put-away port, where the
/// site or the payload's type has it put away. See ADR-115.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PutAway {
    /// Found wrong since the last tick: the next one judges it.
    Due,
    /// Not judged as it was found wrong, as the solution was stopping or the robot not to be
    /// sent anywhere: not heard, off automatic, at fault or tripped.
    /// The robot has stood with it since, and people may have taken it off: judged at last,
    /// it goes only where it is known to be aboard still.
    PutOff,
    /// It does not, and the robot waits with it as where the site has it wait. Judged once:
    /// a robot people may have come for by then does not set off by itself.
    Not {
        /// Why.
        why: NotPutAway,
        /// The port the site named as that was judged, if it did.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        port: Option<String>,
    },
}

/// Why a payload does not go to the site's put-away port.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NotPutAway {
    /// The site names no port.
    NoPort,
    /// The site has no port of that id.
    UnknownPort,
    /// The port is switched off, or no robot may stand at it.
    PortUnusable,
    /// The port takes no payloads, or not from this robot.
    CannotPutDown,
    /// No way leads the robot there.
    NoWay,
    /// More is left of the work than to put this payload down.
    NotOneDrop,
    /// The payload is not known to be aboard, or to be aboard still, or is being put down.
    NotAboard,
    /// The robot stands for something else than a word of where the payload goes: a fault, an
    /// emergency stop, a person, or its order being over.
    HeldOtherwise,
    /// It was on its way there, and stopped.
    StoppedOnTheWay,
}

impl NotPutAway {
    /// The word an alarm and the console name it by.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::NoPort => "no_port",
            Self::UnknownPort => "unknown_port",
            Self::PortUnusable => "port_unusable",
            Self::CannotPutDown => "cannot_put_down",
            Self::NoWay => "no_way",
            Self::NotOneDrop => "not_one_drop",
            Self::NotAboard => "not_aboard",
            Self::HeldOtherwise => "held_otherwise",
            Self::StoppedOnTheWay => "stopped_on_the_way",
        }
    }
}

/// Work held because its robot kept refusing it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RefusedWork {
    /// The robot's reason, as it last gave it.
    pub reason: String,
    /// The robot refused to drive out of the dock its last pick or drop ended in, and that
    /// step may not be done after all. Otherwise nothing tells the fleet what would have the
    /// robot take the work, which goes on for a person only.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub in_dock: bool,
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
    /// How [`place`](Self::place) is known; `None` where it is not, or on a row kept
    /// before this was.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub grounds: Option<Grounds>,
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
    /// The identifier of the payload aboard could not be read: the work goes on
    /// for nothing, until a person says which payload it is, sends it elsewhere or
    /// settles it. Where it goes, once said, stands for when that is known. See
    /// ADR-115.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub unread: bool,
    /// The payload aboard is known to be another than the order names. Kept beside
    /// [`outcome`](Self::outcome), as an order that was to end otherwise already still
    /// does. Asked through [`is_wrong`](Self::is_wrong).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub mismatched: bool,
    /// Whether that payload is put away. `None` where neither the site nor its type has it put
    /// away, and where a person sent it on since.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub put_away: Option<PutAway>,
    /// What the robot kept refusing, where that is what held the work.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refused: Option<RefusedWork>,
    /// The code of the alarm that said why the work did not go out to its robot, where one
    /// stood for that as it was held.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub blocked_by: Option<String>,
    /// The pick or drop it stopped in may have left its payload between its robot and the port, by
    /// how that ended. A sensor that reads the payload aboard does not say that it is not: one
    /// that hangs is over it too. The robot's own later word does, or a person's.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hangs: bool,
    /// The held work of the same robot this was held with, with nothing against its own payload:
    /// it goes on once that no longer keeps the robot where it is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub held_with: Option<MissionId>,
    /// The held work that keeps the robot where it is, as of the latest tick: until it is seen
    /// to, this one does not go on. What it was held with may keep the robot no longer.
    #[serde(skip)]
    pub kept_by: Option<MissionId>,
    /// The robot was on the work, or not heard, as of the latest tick. How its step
    /// ended may come a tick behind the state that shows it off the work.
    #[serde(skip)]
    pub word_to_come: bool,
}

impl Hold {
    /// Where the payload is and how that is known.
    #[must_use]
    pub fn located(&self) -> Located {
        Located {
            place: self.place.clone(),
            grounds: self.grounds,
        }
    }

    /// Whether the cause can clear by itself. A withdrawn or overdue order is
    /// not wanted any more, and a tripped breaker is cleared by a person.
    #[must_use]
    pub fn clears_by_itself(&self) -> bool {
        matches!(self.outcome, HeldOutcome::MissionFailed)
            && !self.of_identity()
            && matches!(
                self.cause,
                EndReason::TaskFailed
                    | EndReason::EmergencyStop
                    | EndReason::RestoredUnclaimed
                    | EndReason::SolutionStop
            )
    }

    /// Whether what holds the work is its next step, which the robot refused or was never
    /// sent, and not one that stopped on its way.
    #[must_use]
    pub(crate) const fn is_of_next_step(&self) -> bool {
        self.refused.is_some() || self.blocked_by.is_some()
    }

    /// Whether the robot waits, its order still under way for the upstream, for a word of
    /// where the payload is to go: the upstream withdrew the order and was refused.
    #[must_use]
    pub fn waits_for_place(&self) -> bool {
        self.cause == EndReason::UpstreamCancel
            && matches!(
                self.outcome,
                HeldOutcome::MissionFailed | HeldOutcome::PayloadMismatch
            )
    }

    /// Whether the robot, its payload aboard, stands for a word of where that is
    /// to go, or of which payload it is.
    #[must_use]
    pub fn waits_for_word(&self) -> bool {
        self.waits_for_place() || self.waits_for_identity()
    }

    /// Whether the robot waits for such a word at a wait node: only where that is what
    /// stopped it. One stopped by a fault or an emergency stop moves for nobody but the
    /// person who has the work go on.
    #[must_use]
    pub fn waits_at_a_wait_node(&self) -> bool {
        self.waits_for_place() || self.is_for_a_word() && self.waits_for_identity()
    }

    /// Whether such a word is what stopped it, wherever the payload is by now.
    #[must_use]
    pub fn is_for_a_word(&self) -> bool {
        let of_reading = matches!(
            self.cause,
            EndReason::PayloadMismatch | EndReason::PayloadUnread
        );
        of_reading || self.waits_for_place()
    }

    /// Whether its order is over but for the payload: the upstream withdrew it and was not
    /// refused, a place its work went to is gone, or the payload outstayed its limit. A person
    /// says where that goes, whatever the site does with one that is not its order's.
    #[must_use]
    pub(crate) const fn is_of_an_order_over(&self) -> bool {
        self.withdrawn
            || matches!(
                self.outcome,
                HeldOutcome::Cancelled { .. } | HeldOutcome::DeadlineExceeded
            )
    }

    /// Why its payload was not put away, and the port the site named for that. `None` too
    /// once the upstream has said where it goes.
    #[must_use]
    pub fn not_put_away(&self) -> Option<(NotPutAway, Option<&str>)> {
        match &self.put_away {
            Some(PutAway::Not { why, port }) if !self.place_given => Some((*why, port.as_deref())),
            _ => None,
        }
    }

    /// Whether the payload aboard is known to be another than the order names.
    #[must_use]
    pub fn is_wrong(&self) -> bool {
        self.mismatched || self.outcome == HeldOutcome::PayloadMismatch
    }

    /// Whether what was read of its payload is part of what holds it.
    #[must_use]
    pub fn of_identity(&self) -> bool {
        self.unread || self.is_wrong()
    }

    /// Whether it waits for such a word because of what was read of its payload.
    #[must_use]
    pub fn waits_for_identity(&self) -> bool {
        self.judgement == PayloadJudgement::Present
            && self.of_identity()
            && (self.unread || !self.place_given)
    }

    /// Whether it stands for the upstream alone: that withdrew the order, or the payload
    /// outstayed the limit the upstream set. A word of where the payload is to go has the
    /// robot go on. Held for anything else the work waits for a person, or for its cause to
    /// clear, whatever the upstream says. See ADR-035.
    #[must_use]
    pub const fn waits_for_the_upstream(&self) -> bool {
        !self.unread
            && matches!(
                self.cause,
                EndReason::UpstreamCancel
                    | EndReason::DeadlineExceeded
                    | EndReason::PayloadMismatch
            )
    }

    /// Whether a person may have the work go on: it only stopped, or it is known where the
    /// payload of an order not wanted any more goes.
    #[must_use]
    pub fn may_go_on(&self) -> bool {
        let only_stopped = self.outcome == HeldOutcome::MissionFailed && !self.is_wrong();
        !self.unread && (only_stopped || self.place_given)
    }

    /// [`Self::may_go_on`] but for its payload's identifier being unread: once that is known, or
    /// the payload is to be picked again and tells it anew, only one known to be another than
    /// the order's still stops it.
    #[must_use]
    pub(crate) fn may_go_on_but_for_its_id(&self) -> bool {
        let read = Self {
            unread: false,
            ..self.clone()
        };
        read.may_go_on()
    }

    /// Whether the work goes on by itself once it is known which payload is aboard, by what is
    /// known of that so far: nothing but that held it, or it waited for the upstream's word of
    /// where the payload goes too and has that.
    #[must_use]
    pub(crate) fn goes_on_once_identified(&self) -> bool {
        self.judgement == PayloadJudgement::Present
            && self.may_go_on_but_for_its_id()
            && match self.cause {
                EndReason::PayloadUnread => true,
                EndReason::UpstreamCancel | EndReason::DeadlineExceeded => self.place_given,
                _ => false,
            }
    }

    /// What the order ends as with its payload anywhere but delivered. One whose
    /// withdrawal was refused ends withdrawn, which is what the upstream asked for, and
    /// not as failed.
    #[must_use]
    pub(crate) fn ends_as(&self) -> HeldOutcome {
        if self.waits_for_place() && self.outcome == HeldOutcome::MissionFailed {
            HeldOutcome::Cancelled {
                stage: CancelKind::InFlight,
            }
        } else {
            self.outcome
        }
    }

    /// Why the order ended, once it does by what held it.
    #[must_use]
    pub const fn end_reason(&self) -> EndReason {
        if self.withdrawn {
            EndReason::UpstreamCancel
        } else if matches!(self.outcome, HeldOutcome::DeadlineExceeded) {
            EndReason::DeadlineExceeded
        } else if matches!(self.outcome, HeldOutcome::PayloadMismatch) {
            EndReason::PayloadMismatch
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

impl PayloadFound {
    /// Where the payload is once a pick is done, or else a drop.
    pub(crate) const fn where_done(pick: bool) -> Self {
        if pick {
            Self::OnRobot
        } else {
            Self::AtEquipment
        }
    }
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
    /// A plain resume would take a payload that is not the order's to the
    /// order's destination.
    #[error(
        "the payload aboard is not the one the order names; send it where it is to go, or settle it"
    )]
    PayloadMismatched,
    /// A plain resume would carry a payload nobody has identified.
    #[error(
        "the identifier of the payload aboard has not been read; enter it, send the payload elsewhere or settle it"
    )]
    PayloadUnread,
    /// No identifier is awaited for this mission, or another one was entered
    /// already.
    #[error("no payload identifier is awaited")]
    NoIdAwaited,
    /// The work left carries on a payload a person found off the robot.
    #[error("the payload is not aboard for the work that is left; settle it instead")]
    PayloadNotAboard,
    /// A person found the payload put down, and the robot reads it aboard. In the dock the fork
    /// may stand under a payload that is down all the same: driven out, the robot reads empty.
    /// Taken by the person's word, one that is on the robot would have its order completed.
    #[error(
        "the robot's load sensor reads a payload aboard; if it is at the equipment, drive the robot out of the dock so that it reads empty, or settle the order"
    )]
    PayloadReadAboard,
    /// A person found the payload stuck between the robot and the equipment, and the robot
    /// or the port's protocol does not finish a transfer from there.
    #[error(
        "the robot and the equipment cannot finish this transfer from midway; clear the payload up first"
    )]
    NotMidway,
    /// More is left than one drive, or than one drive and its drop for a payload held
    /// for what was read of it: there is no single place to send elsewhere.
    #[error("the work left is not a single drive; settle it instead")]
    NotRedirectable,
    /// The place is not in the world the fleet runs on, or a robot may not stand
    /// there: a node it only passes, or one kept for charging.
    #[error("the place is not one to stand on in the running world")]
    UnknownPlace,
    /// Nobody knows the payload to be aboard, or it is being put down.
    #[error(
        "the payload is not known to be aboard, or is being put down; find where it is, then settle it"
    )]
    NotConfirmedAboard,
    /// The payload cannot be put down there by the robot that has it, or no way
    /// leads there, or that robot has not been heard to say.
    #[error("the robot cannot put the payload down there, or has no way there")]
    CannotPutDownThere,
    /// Other held work of the robot keeps it where it is: that is seen to first.
    #[error("other held work of the robot keeps it where it is; see to that first")]
    RobotStandsForAnother,
}

/// Why the work of an order is not held as a person asks. Nothing is changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum HoldRefusal {
    /// No unfinished work of an order has that id.
    #[error("no unfinished mission of an order has that id")]
    Unknown,
    /// It is held already.
    #[error("the mission is held already; resume or settle it")]
    AlreadyHeld,
    /// It was taken away, and ends once its robot says what became of it.
    #[error("the mission is being cancelled; it ends once its robot has let go of it")]
    BeingCancelled,
    /// No robot has its payload, or may have: whoever ordered it may withdraw it.
    #[error("no payload of it is aboard a robot; withdraw the order instead")]
    NothingAboard,
    /// Its robot is heard and has the work, or may have. A robot at work is stopped by an
    /// emergency stop, not by this.
    #[error("the robot is at the work; stop the robot first if it is not to go on")]
    AtWork,
}

/// A held mission sent on to another place, by a person or by the site's policy
/// ([`put_away`](Self::put_away)). Its robot runs it again,
/// and on arrival the order ends as a settlement there would end it: delivered
/// at the order's own destination, otherwise as it would have ended when it was
/// held, with the payload at that place.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Redirect {
    /// The hold it left.
    pub hold: Hold,
    /// Where it goes, as the person or the site's policy named it: a port or a node.
    pub place: String,
    /// The node its last leg drove to before: the order's own destination.
    pub original: Option<String>,
    /// Who sent it on: the access token's subject. `None` where the sender is
    /// not known, as for one sent on before this was kept, and where no person did.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub by: Option<String>,
    /// The site's policy has the payload put away there, and no person sent it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub put_away: bool,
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

/// Where `mission` picks its payload: at the pick it came to last, else at its first. `None`
/// where it starts with the payload aboard, as an earlier order picked that. With no pick or
/// drop people load at its first place.
///
/// A drive says nothing of it: an order may send the robot elsewhere before the pick, and the
/// drive to the pick goes to the node of its port.
pub(crate) fn picked_at(mission: &Mission) -> Option<&str> {
    let ordered = in_order(mission);
    if first_handover(&ordered).is_none() {
        return ordered.first()?.target();
    }
    let picks = || ordered.iter().filter(|t| t.task_type() == "pick");
    let came_to = |t: &&&Task| t.state() != TaskState::Pending || t.went_out_before();
    let pick = picks().rfind(came_to).or_else(|| picks().next());
    pick.filter(|_| !starts_laden(mission))?.target()
}

/// Where `mission` leaves its payload once it has run its course: at its last drop, wherever
/// the robot drives after that. With no drop it is the last place it goes to.
pub(crate) fn put_down_at(mission: &Mission) -> Option<&str> {
    let ordered = in_order(mission);
    let drop = ordered.iter().rfind(|t| t.task_type() == "drop");
    drop.or(ordered.last())?.target()
}

/// Judge from `mission`'s progress whether `robot` carries its payload, where
/// the payload is and how that is known. `never_started` names the failed tasks the robot
/// failed before reporting it had started them.
///
/// Until the robot comes to the first pick nothing was handed over, however many drives
/// that takes, unless the mission's first pick or drop is a drop: then it starts with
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
) -> Judged {
    let inferred = Grounds::now(PayloadEvidence::Progress);
    let aboard = Judged::aboard(robot, inferred);
    let ordered = in_order(mission);
    let Some(first) = ordered.first() else {
        return Judged {
            judgement: PayloadJudgement::Absent,
            at: Located::unknown(),
        };
    };
    let starts_laden = first_handover(&ordered) == Some("drop");
    if starts_laden && first.state() != TaskState::Completed {
        return aboard;
    }
    let untouched = if first_handover(&ordered) == Some("pick") {
        let mut before = ordered.iter().take_while(|t| t.task_type() != "pick");
        before.any(|t| t.state() != TaskState::Completed)
    } else {
        first.state() != TaskState::Completed
    };
    if untouched {
        let target = picked_at(mission).map(str::to_owned);
        return Judged::off(PayloadPlace::Origin { target }, inferred);
    }
    let Some(current) = current_step(&ordered) else {
        let mut finished = ordered.iter().rev();
        let last = finished.find(|t| HANDOVER_STEPS.contains(&t.task_type()));
        return last.map_or(aboard, |step| handed_over(step, robot));
    };
    if HANDOVER_STEPS.contains(&current.task_type()) {
        return Judged::unknown();
    }
    let handed = ordered
        .iter()
        .take_while(|t| t.id() != current.id())
        .filter(|t| t.state() == TaskState::Completed && HANDOVER_STEPS.contains(&t.task_type()))
        .last();
    if let Some(step) = handed {
        return handed_over(step, robot);
    }
    if starts_laden {
        return aboard;
    }
    let moved = match current.state() {
        TaskState::Pending | TaskState::Assigned | TaskState::Dispatched => false,
        TaskState::Failed => !never_started.contains(&current.id().as_uuid()),
        _ => true,
    };
    if moved { aboard } else { Judged::unknown() }
}

/// Where the finished pick or drop `step` of `robot` leaves the payload.
fn handed_over(step: &Task, robot: Uuid) -> Judged {
    let grounds = Grounds::of_handover(step);
    if step.task_type() == "pick" {
        return Judged::aboard(robot, grounds);
    }
    let target = step.target().map(str::to_owned);
    Judged::off(PayloadPlace::Destination { target }, grounds)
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
/// out already or is what holds the work though it did not (`of_it`).
pub(crate) fn stopped_handover(mission: &Mission, of_it: bool) -> Option<&Task> {
    let ordered = in_order(mission);
    let next = ordered
        .into_iter()
        .find(|t| t.state() != TaskState::Completed)?;
    let went_out = next.state() != TaskState::Pending || next.went_out_before();
    ((went_out || of_it) && HANDOVER_STEPS.contains(&next.task_type())).then_some(next)
}

/// Whether a pick that never went out is what `mission` is to do next: what its robot reads
/// aboard is then not known to be of its order.
pub(crate) fn has_yet_to_pick(mission: &Mission) -> bool {
    let ordered = in_order(mission);
    let next = ordered.iter().find(|t| t.state() != TaskState::Completed);
    next.is_some_and(|step| {
        step.task_type() == "pick" && step.state() == TaskState::Pending && !step.went_out_before()
    })
}

/// The drop `mission` did last, where it is not to pick or drop anything next: its payload is
/// aboard only if that drop was not done after all.
pub(crate) fn put_down_last(mission: &Mission) -> Option<&Task> {
    let ordered = in_order(mission);
    let next = ordered
        .iter()
        .position(|t| t.state() != TaskState::Completed)
        .unwrap_or(ordered.len());
    let hands_over = |t: &&Task| HANDOVER_STEPS.contains(&t.task_type());
    if ordered.get(next).is_some_and(hands_over) {
        return None;
    }
    let last = ordered[..next].iter().rev().copied().find(hands_over)?;
    (last.task_type() == "drop").then_some(last)
}

/// The pick or drop done last, where the drive right after it is what `mission` is to do next.
pub(crate) fn done_before_a_drive(mission: &Mission) -> Option<&Task> {
    let ordered = in_order(mission);
    let next = ordered
        .iter()
        .position(|t| t.state() != TaskState::Completed)?;
    let step = *ordered[..next].last()?;
    let drives = ordered[next].task_type() == NAVIGATE;
    (drives && HANDOVER_STEPS.contains(&step.task_type())).then_some(step)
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
    own_load: Option<bool>,
) -> Judged {
    let Some((step, report)) = reported_handshake(mission, reports) else {
        return judge(mission, robot, never_started);
    };
    judge_handshake(step, report, robot, own_load)
}

/// Where the payload is after the failed handshake `report` of `step`, a pick
/// or a drop of `robot`'s: the robot's load sensor and the equipment's
/// material signal say it. See ADR-085.
///
/// Where the equipment trades no signals, the robot's own finding stands in for
/// the material signal: no payload to pick leaves nothing aboard, a drop place
/// found taken leaves the payload aboard, and a sensor that disagrees after the
/// transfer leaves it not known. What is known rests on the sensor that told it.
/// A robot finds the port empty or taken with a sensor that looks at the port, not
/// the one that reads the payload on it: that nothing has moved is then inferred.
///
/// Once the payload has landed the report says where the transfer took it also where no
/// sensor read it. `own_load`, what the robot's load sensor reads now, and the signals the
/// equipment trades tell whether one did.
#[must_use]
pub fn judge_handshake(
    step: &Task,
    report: &HandshakeFailure,
    robot: Uuid,
    own_load: Option<bool>,
) -> Judged {
    let by_robot = Grounds::now(PayloadEvidence::RobotSensor);
    let by_equipment = Grounds::now(PayloadEvidence::EquipmentSensor);
    let inferred = Grounds::now(PayloadEvidence::Progress);
    let target = step.target().map(str::to_owned);
    let pick = step.task_type() == "pick";
    match (report.phase, report.cause, report.payload) {
        (TransferPhase::During, ..) | (_, Some(HandshakeCause::LoadMismatch), _) => {
            Judged::unknown()
        }
        (TransferPhase::After, _, PayloadHolder::Robot) if own_load != Some(true) => {
            Judged::aboard(robot, inferred)
        }
        (_, _, PayloadHolder::Robot) => Judged::aboard(robot, by_robot),
        (_, Some(HandshakeCause::PlaceOccupied), _) if !pick => Judged::aboard(robot, inferred),
        (_, Some(HandshakeCause::PayloadAbsent), holder) if pick => {
            let grounds = if holder == PayloadHolder::Equipment {
                by_equipment
            } else {
                inferred
            };
            Judged::off(PayloadPlace::Origin { target }, grounds)
        }
        (_, _, PayloadHolder::Equipment) if pick => {
            Judged::off(PayloadPlace::Origin { target }, by_equipment)
        }
        (_, _, PayloadHolder::Unknown) => Judged::unknown(),
        (_, cause, PayloadHolder::Equipment) => {
            let grounds = if step.is_signalled() && cause != Some(HandshakeCause::NoSignal) {
                by_equipment
            } else if own_load == Some(false) {
                by_robot
            } else {
                inferred
            };
            Judged::off(PayloadPlace::Destination { target }, grounds)
        }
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

    /// The judgement and the place, the grounds aside.
    fn judge(
        mission: &Mission,
        robot: Uuid,
        never_started: &HashSet<Uuid>,
    ) -> (PayloadJudgement, PayloadPlace) {
        let judged = super::judge(mission, robot, never_started);
        (judged.judgement, judged.at.place)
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

    /// The ends of a mission's payload are its pick and its drop, not the drives around them.
    /// What it did not pick itself was picked at a place it does not know.
    #[test]
    fn a_payload_is_picked_and_put_down_at_the_ports_of_the_handovers() {
        let mission = handover_transport();
        assert_eq!(picked_at(&mission), Some("P-1"));
        assert_eq!(put_down_at(&mission), Some("P-4"));

        let go = Task::new("navigate").with_target("N-4");
        let drop = Task::new("drop")
            .with_target("P-4")
            .with_dependency(go.id());
        let dag = TaskDag::new(vec![go, drop]).unwrap();
        let mission = Mission::new(MissionSpec::new("m"), dag);
        assert_eq!(picked_at(&mission), None);
        assert_eq!(put_down_at(&mission), Some("P-4"));

        let mission = transport();
        assert_eq!(picked_at(&mission), Some("P-1"));
        assert_eq!(put_down_at(&mission), Some("P-4"));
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
