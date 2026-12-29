//! Upstream-system port: [`HostInterfacePort`] (ADR-006 §1.7).
//!
//! The Fleet talks to whatever sits above it (an MES, an MCS, a WMS, or the
//! Order Simulation server we ship) through one trait. Whichever it is, the
//! contract is the same: **orders come down, status goes up**.
//!
//! # Why polling, not a subscription
//!
//! [`FleetInterfacePort`] hands the host an `mpsc::Receiver` because robot state
//! arrives continuously and the runtime drains it per tick. Orders are different:
//! the Fleet decides *when* an order enters its world, and that instant is what
//! every later duration is measured against. So the adapter buffers internally
//! and the Fleet [`poll_orders`](HostInterfacePort::poll_orders) once per tick:
//! the arrival timestamp is then the Fleet's own clock reading, not the upstream
//! system's, because the time our own system measured is the authority. A real
//! REST/MQTT adapter still receives asynchronously; it just answers the poll
//! from its buffer.
//!
//! The trait is synchronous and I/O-free at the call site for the same reason
//! [`ChargerPort`] is: the Fleet decision core must stay sans-IO (ADR-015 §1).
//!
//! [`FleetInterfacePort`]: https://docs.rs/probe-fleet-interface
//! [`ChargerPort`]: https://docs.rs/probe-charger

use serde::{Deserialize, Serialize};
use thiserror::Error;
use uuid::Uuid;

/// How urgent an order is beside the others, the least urgent first.
///
/// The ledger and the live frames keep it as its number, `0` to `3`; a higher one
/// read back from a ledger is the most urgent level. See ADR-114.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
#[serde(from = "u32", into = "u32")]
pub enum OrderPriority {
    /// `0`.
    Low,
    /// `1`: an order that names none.
    #[default]
    Normal,
    /// `2`.
    High,
    /// `3`.
    Urgent,
}

impl From<u32> for OrderPriority {
    fn from(level: u32) -> Self {
        match level {
            0 => Self::Low,
            1 => Self::Normal,
            2 => Self::High,
            _ => Self::Urgent,
        }
    }
}

impl From<OrderPriority> for u32 {
    fn from(priority: OrderPriority) -> Self {
        match priority {
            OrderPriority::Low => 0,
            OrderPriority::Normal => 1,
            OrderPriority::High => 2,
            OrderPriority::Urgent => 3,
        }
    }
}

/// One unit of work in an order's sequence (ADR-037).
///
/// VDA5050 action names: `task_type` goes to the adapter unchanged, so our own
/// words would mean translating and shipping actions no vendor knows.
///
/// Exhaustive on purpose: a build that reads steps must say what it does with
/// each kind, so a new one never runs as a drive to its target.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[allow(
    clippy::exhaustive_enums,
    reason = "a kind the reader does not know must fail its build"
)]
pub enum HostStepKind {
    Move,
    Pick,
    Drop,
    /// Execute a work instruction at the target. VDA5050 has no standard
    /// action for this, so the task type is ours. Judged by capability
    /// (`work_instruction_execution`).
    WorkInstruction,
}

/// One step of an order's job sequence: what, and where (ADR-037).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct HostOrderStep {
    pub kind: HostStepKind,
    /// A route node id or a port id; under the site's `auto` naming also a
    /// port label, which admission rewrites to the port's id.
    pub target: String,
}

impl HostOrderStep {
    /// A step of `kind` at `target`.
    #[must_use]
    pub fn new(kind: HostStepKind, target: impl Into<String>) -> Self {
        Self {
            kind,
            target: target.into(),
        }
    }
}

/// **What the upstream wants.** How to achieve it is not here; that is
/// the mission's job.
///
/// An order states what the customer wants; how it gets done, and by whom, is
/// ours to solve. So each kind carries **only its own parameters**. Requiring
/// `origin`, `destination` and `payload_type` on every order would bake in one
/// kind of solution (transport). Sites also issue a **move only**, e.g. an MES
/// that knows equipment A releases a load in 20 seconds and wants a robot
/// waiting there; such an order has no payload and must still be expressible.
///
/// Serialization is tagged by `kind`, with **no default** here. Wire
/// compatibility is the upper layer's job (`SubmitOrderRequest`), which reads a
/// missing `kind` as a transport.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind")]
#[non_exhaustive]
pub enum OrderIntent {
    /// **Transport**: "this payload should be at the destination."
    Transport {
        /// Where to pick up.
        origin: String,
        /// Where to drop off.
        destination: String,
        /// What is carried.
        payload_type: String,
    },
    /// **Move**: "a robot should be there." No payload.
    ///
    /// A real order on site: the upstream system knows when equipment will
    /// release a load and **stations a robot there in advance**.
    Move {
        /// Where to be.
        destination: String,
        /// The robot the order pinned, if any. **Empty is the normal case**: we
        /// usually decide who goes.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        robot: Option<String>,
    },
    /// **Job template**: "run this course", like ordering a set course.
    ///
    /// The steps come from the **template**, not the order. Templates arrive
    /// through `InitFleet` **in the same place** as the world and robot master
    /// data, so expanding one needs no new direction of data flow.
    JobTemplate {
        /// Which template.
        template_id: String,
        /// Values filling the placeholders the template left open. The same
        /// course can change, e.g. "from STK-01 today". Empty when the template
        /// leaves no placeholders.
        #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
        bindings: std::collections::BTreeMap<String, String>,
    },
    /// **Software update**: "these robots should run this release"
    /// (ADR-048 §2, channel 1).
    ///
    /// Where to park each robot is **how, not what**, so it is not here; the
    /// Fleet picks a service point.
    SoftwareUpdate {
        /// The release to install.
        release_id: String,
        /// Target robots. Empty is meant to let **the Fleet select them by
        /// condition** (that condition is ours too); the selection is not
        /// implemented yet, so an empty list starts no update.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        robots: Vec<String>,
    },
}

impl OrderIntent {
    /// The three transport values; `None` for any other kind.
    ///
    /// **Do not use it to classify.** To ask "is this a transport", use
    /// `matches!` so the answer stays correct as kinds are added.
    #[must_use]
    pub fn transport_parts(&self) -> Option<(&str, &str, &str)> {
        match self {
            Self::Transport {
                origin,
                destination,
                payload_type,
            } => Some((origin, destination, payload_type)),
            _ => None,
        }
    }

    /// The payload type the order itself names: a transport's, unless it is empty.
    #[must_use]
    pub fn payload_type(&self) -> Option<&str> {
        match self {
            Self::Transport { payload_type, .. } => {
                Some(payload_type.as_str()).filter(|name| !name.is_empty())
            }
            _ => None,
        }
    }

    /// The robot this order pinned, if it names one.
    #[must_use]
    pub fn pinned_robot(&self) -> Option<&str> {
        match self {
            Self::Move { robot, .. } => robot.as_deref(),
            _ => None,
        }
    }
}

/// One order handed down by an upstream system.
///
/// Deliberately **thin** (ADR-021: `Order` is a trigger, not a plan). It says
/// *what the upstream wants*, never which robot or route does it: that is the
/// Fleet's decision, and an upstream that could name a robot would be doing
/// the Fleet's job. The one exception is an explicit pin
/// ([`HostOrder::pinned_robot`]), which the Fleet honours or refuses. An order
/// whose first pick or drop is a drop must carry one: its payload is already on
/// a robot, and only the upstream knows which (ADR-035 Amendment 2).
///
/// `#[non_exhaustive]`: fields can be added without breaking implementors.
///
/// No `Eq`: `serde_json::Value` is only `PartialEq`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct HostOrder {
    /// The upstream system's own identifier for this order.
    ///
    /// Kept verbatim and echoed back in every [`OrderStatusReport`]: the
    /// upstream cannot look up a Probe-issued id, and status that it cannot
    /// join to its own record is status it cannot act on.
    pub external_id: String,
    /// **What the upstream wants**; each kind has its own parameters
    /// ([`OrderIntent`]).
    #[serde(flatten)]
    pub intent: OrderIntent,
    /// How urgent the order is beside the others.
    pub priority: OrderPriority,
    /// The upstream's own data, a JSON object carried verbatim (ADR-036).
    /// The Fleet reads none of its keys — not to admit, not to route.
    pub extra_json: Option<serde_json::Value>,
    /// Job sequence, if the upstream dictates one (ADR-037). Empty = the Fleet
    /// derives the default sequence from the intent (a transport becomes
    /// `[Move(origin), Move(destination)]`).
    ///
    /// Typed where `extra_json` is opaque: we execute this, we never read that.
    pub steps: Vec<HostOrderStep>,
    /// The Probe order id the intake minted when it wrote the order to the
    /// fleet's ledger (ADR-077). `None` = the fleet mints one when it takes the
    /// order in. Never the upstream's to set: the gRPC surface has no field for it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub order_id: Option<Uuid>,
    /// The robot the order is pinned to, by serial, for a kind whose intent has
    /// no place for one. A move keeps its pin in [`OrderIntent::Move`]; set
    /// either through [`pinned_to`](Self::pinned_to) and read both through
    /// [`pinned_robot`](Self::pinned_robot).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub robot: Option<String>,
    /// The identifier of the one payload the order moves, as its label or tag
    /// reads; `None` when the upstream names none. Held to [`check_payload_id`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub payload_id: Option<String>,
    /// The payload type a job template's order carries, as its template says. Never the
    /// upstream's to set: the Fleet fills it where it fills the steps. A transport keeps
    /// its type in [`OrderIntent::Transport`]; read both through
    /// [`payload_type`](Self::payload_type).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub template_payload_type: Option<String>,
}

/// The most characters a payload identifier may have: what the Solution keeps of a
/// payload instance's serial number.
pub const MAX_PAYLOAD_ID_CHARS: usize = 100;

/// Refuses a payload identifier the fleet does not carry: one over
/// [`MAX_PAYLOAD_ID_CHARS`] characters or holding a control character. An empty one
/// names no payload and is the caller's to leave out.
///
/// # Errors
/// Why it is refused.
pub fn check_payload_id(id: &str) -> Result<(), &'static str> {
    if id.chars().count() > MAX_PAYLOAD_ID_CHARS {
        return Err("payload_id is longer than 100 characters");
    }
    if id.chars().any(char::is_control) {
        return Err("payload_id holds a control character");
    }
    Ok(())
}

impl HostOrder {
    /// An order of normal priority with no extra data.
    #[must_use]
    pub fn from_intent(external_id: impl Into<String>, intent: OrderIntent) -> Self {
        Self {
            external_id: external_id.into(),
            intent,
            priority: OrderPriority::Normal,
            extra_json: None,
            steps: Vec::new(),
            order_id: None,
            robot: None,
            payload_id: None,
            template_payload_type: None,
        }
    }

    /// A transport order, the most common shape, so it gets a shortcut.
    #[must_use]
    pub fn new(
        external_id: impl Into<String>,
        origin: impl Into<String>,
        destination: impl Into<String>,
        payload_type: impl Into<String>,
    ) -> Self {
        Self::from_intent(
            external_id,
            OrderIntent::Transport {
                origin: origin.into(),
                destination: destination.into(),
                payload_type: payload_type.into(),
            },
        )
    }

    /// A move order: "go and be there." No payload.
    #[must_use]
    pub fn moving(external_id: impl Into<String>, destination: impl Into<String>) -> Self {
        Self::from_intent(
            external_id,
            OrderIntent::Move {
                destination: destination.into(),
                robot: None,
            },
        )
    }

    /// Set the priority.
    #[must_use]
    pub fn with_priority(mut self, priority: OrderPriority) -> Self {
        self.priority = priority;
        self
    }

    /// Attach the upstream's opaque extra data.
    #[must_use]
    pub fn with_extra_json(mut self, extra: serde_json::Value) -> Self {
        self.extra_json = Some(extra);
        self
    }

    /// Pin the order to the robot with serial `robot`; `None` leaves the choice
    /// to the Fleet. A move keeps the pin in its intent, as a move pinned at the
    /// console always has, so one move reads the same whichever door it came
    /// through; any other kind keeps it on the order.
    #[must_use]
    pub fn pinned_to(mut self, robot: Option<String>) -> Self {
        match &mut self.intent {
            OrderIntent::Move { robot: pin, .. } => *pin = robot,
            _ => self.robot = robot,
        }
        self
    }

    /// The robot this order is pinned to, if it names one.
    #[must_use]
    pub fn pinned_robot(&self) -> Option<&str> {
        self.intent.pinned_robot().or(self.robot.as_deref())
    }

    /// Dictate the job sequence rather than leaving it to the Fleet's default.
    #[must_use]
    pub fn with_steps(mut self, steps: Vec<HostOrderStep>) -> Self {
        self.steps = steps;
        self
    }

    /// Name the payload the order moves; `None` or an empty one names none.
    #[must_use]
    pub fn with_payload_id(mut self, payload_id: Option<String>) -> Self {
        self.payload_id = payload_id.filter(|id| !id.is_empty());
        self
    }

    /// The payload type the order carries, if it or its job template names one.
    #[must_use]
    pub fn payload_type(&self) -> Option<&str> {
        self.intent
            .payload_type()
            .or(self.template_payload_type.as_deref())
    }

    /// Carry the Probe order id the intake already minted (ADR-077).
    #[must_use]
    pub fn with_order_id(mut self, order_id: Uuid) -> Self {
        self.order_id = Some(order_id);
        self
    }
}

/// Lifecycle state of an order as the upstream system sees it.
///
/// Mirrors the Fleet's own `OrderState` at the boundary, the same way `TaskSpec`
/// mirrors `Task` — the port must not depend on the server crate.
///
/// `#[non_exhaustive]`: further states may still be added.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[non_exhaustive]
pub enum HostOrderState {
    /// Accepted into the Fleet, not yet converted to missions.
    Received,
    /// Converted to one or more missions that are executing.
    Processing,
    /// Every linked mission completed.
    Completed,
    /// Some linked missions completed, others did not.
    PartiallyCompleted,
    /// The order failed after it started.
    Failed,
    /// The Fleet refused it at intake — **nothing started** (ADR-034). The
    /// upstream's next move differs from a failure's: the payload never left,
    /// so re-issuing is valid where a failure needs someone to go and look.
    Rejected,
    /// The upstream withdrew it and the Fleet acted on that.
    Cancelled,
    /// The payload outstayed its maximum exposure time before the order
    /// finished. Distinct from [`Failed`](Self::Failed): no mission failed; the
    /// deadline the payload's master data set did. The upstream counts it apart
    /// because the next move differs (the payload is somewhere past its limit).
    DeadlineExceeded,
    /// Stopped while its robot may carry the payload, waiting for the work to
    /// resume or a person to settle it (TASK-169). Not final: `Processing` or a
    /// final state follows. Sent only where the site asks for it; elsewhere the
    /// upstream keeps seeing `Processing`.
    Exception,
}

impl HostOrderState {
    /// Whether no later report follows this state: the order has ended.
    #[must_use]
    pub const fn is_final(self) -> bool {
        !matches!(self, Self::Received | Self::Processing | Self::Exception)
    }
}

/// Why the Fleet refused an order (ADR-034).
///
/// Mirrors the Fleet's own `RejectionReason` at the boundary. A **closed
/// vocabulary** rather than a message: the upstream counts these per reason,
/// and a count keyed on free text is a count that silently splits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[non_exhaustive]
pub enum HostRejectionReason {
    /// The fleet cannot take orders now: no world or no robots, a stop or a
    /// handover under way, or an order ledger that is not taking writes.
    FleetNotReady,
    /// The `external_id` already names an order the fleet took, with different
    /// content.
    ExternalIdConflict,
    /// Too many live orders already.
    QueueOverflow,
    /// The order names a place the world does not have.
    DestinationUnavailable,
    /// Both endpoints exist, but no route links them.
    NoRoute,
    /// No robot declares the capabilities the transport needs.
    NoCapableRobot,
    /// Robots exist, but not one of them knows where it is.
    PositionUnknown,
    /// The order named a job template the fleet does not hold.
    /// The upstream's fix differs from a bad binding's: register the template,
    /// not supply a value, so it counts as its own reason.
    UnknownJobTemplate,
    /// A job template placeholder had no value in the order's bindings. The
    /// template exists; the order under-specified it.
    UnboundTemplateBinding,
    /// The order pinned a robot the fleet does not have. An order that names
    /// a robot ([`HostOrder::pinned_robot`]) is refused, not diverted to
    /// whoever is free: the upstream's fix is to name a robot that is connected,
    /// not to re-issue and hope.
    UnknownRobot,
    /// A software-update order ([`OrderIntent::SoftwareUpdate`]) named target
    /// robots, but there is no service point in the world to park them at, or a
    /// target cannot reach one. The fleet will not start an update with nowhere
    /// safe to stand the robot.
    NoServicePoint,
    /// A pick or drop names a port whose protocol moves payloads only the other
    /// way. The upstream's fix is the step's kind or the port, not a resend.
    PortDirectionMismatch,
    /// The order's first pick or drop is a drop, but it names no robot. Its
    /// payload is already aboard some robot and only the upstream knows which;
    /// the Fleet will not guess and unload the wrong one (ADR-035 Amendment 2).
    DropWithoutRobot,
    /// A move names a dock, by its port or its contact node. A robot goes into a
    /// dock only through a pick or drop at its port, with the handshake; to stand
    /// by a dock, move to its entry node. See ADR-094.
    MoveIntoDock,
    /// The order's payload type is not one the solution declares. The upstream's
    /// fix is the payload type or the declaration, not a resend. See ADR-086.
    UnknownPayloadType,
}

/// How far an order had got when the upstream withdrew it (ADR-034).
///
/// Reported, never requested: the upstream cannot know whether a mission went
/// out in the tick between its cancel and our poll, so the Fleet decides this
/// and tells it which happened.
///
/// ⚠ Today the line is **dispatch**, not possession of the payload — a robot
/// on its way to the pickup already reads as `InFlight` (ADR-035).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[non_exhaustive]
pub enum HostCancelKind {
    /// Withdrawn before any robot was dispatched.
    BeforeStart,
    /// Withdrawn with work already dispatched; it was cancelled too.
    InFlight,
}

/// One request of the upstream to withdraw an order.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[non_exhaustive]
pub struct HostWithdrawal {
    /// The upstream's identifier of the order.
    pub external_id: String,
    /// The upstream's identifier of the request, which it keeps as it sends the request
    /// again; `None` when it gave none.
    pub message_id: Option<String>,
}

impl HostWithdrawal {
    /// The request `message_id` to withdraw `external_id`. An empty id is none.
    #[must_use]
    pub fn new(external_id: impl Into<String>, message_id: impl Into<String>) -> Self {
        Self {
            external_id: external_id.into(),
            message_id: Some(message_id.into()).filter(|id| !id.is_empty()),
        }
    }
}

/// Why the fleet refused to withdraw an order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[non_exhaustive]
pub enum HostCancelRefusalReason {
    /// A robot carries the payload.
    PayloadAboard,
    /// The payload is being handed over, or nothing tells where it is.
    PayloadMayBeAboard,
}

/// The fleet's refusal of one request to withdraw an order. The order goes on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct HostCancelRefusal {
    /// The request it answers, as [`HostWithdrawal::message_id`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message_id: Option<String>,
    /// Why.
    pub reason: HostCancelRefusalReason,
}

impl HostCancelRefusal {
    /// The refusal of the request `message_id` for `reason`.
    #[must_use]
    pub const fn new(message_id: Option<String>, reason: HostCancelRefusalReason) -> Self {
        Self { message_id, reason }
    }
}

/// Why a finished order ended (TASK-169 design §3-b): one closed code the
/// upstream counts by, beside the free-text `detail`. Absent on a plain
/// completion and on a refusal, whose reason is [`HostRejectionReason`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[non_exhaustive]
pub enum HostEndReason {
    /// The upstream withdrew the order.
    UpstreamCancel,
    /// The payload outstayed its exposure limit.
    DeadlineExceeded,
    /// An operator cancelled the work.
    OperatorCancel,
    /// A robot failed a task.
    TaskFailed,
    /// A robot failed a task while emergency-stopped.
    EmergencyStop,
    /// A robot's circuit breaker tripped.
    CircuitBreaker,
    /// No robot reclaimed the work after a fleet restart.
    RestoredUnclaimed,
    /// The solution the fleet served stopped.
    SolutionStop,
    /// The new world has no place the work needed.
    WorldSwap,
    /// Held after the fleet runs before kept dying while it was under way.
    RestartSuspect,
    /// A person settled it after it was held: the payload was taken to its
    /// destination by hand.
    SettledByPerson,
    /// The fleet could not read its record after a restart (another fleet
    /// version wrote it), so nobody drove it, and a person settled it by hand.
    UnreadableRecord,
    /// The payload the robot took on is not the one the order names. See ADR-115.
    PayloadMismatch,
}

/// Where a finished order's payload is (TASK-169 design §3-b).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub enum HostPayloadLocation {
    /// Never left the pickup.
    Origin {
        /// The pickup's node or port, when the order names one.
        target: Option<String>,
    },
    /// Aboard a robot.
    OnRobot {
        /// The robot.
        robot_id: Uuid,
    },
    /// At the destination.
    Destination {
        /// The destination's node or port, when the order names one.
        target: Option<String>,
    },
    /// Where a person said it is.
    Named {
        /// A port, an equipment or free text.
        place: String,
    },
    /// Not known: someone has to go and look.
    Unknown,
}

/// What says where a payload is. See ADR-035.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum HostPayloadEvidence {
    /// The load sensor that reads the payload on the robot.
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

/// What a report says of a payload's place beside the place itself.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HostPayloadGrounds {
    /// The route node nearest where the robot stands as the report is made, for a
    /// payload aboard; `None` while that is not known.
    pub node_id: Option<String>,
    /// What says where the payload is; `None` where the report does not say.
    pub evidence: Option<HostPayloadEvidence>,
    /// Wall clock, Unix ms, the fleet learned it.
    pub known_at_ms: Option<u64>,
}

/// Where an equipment handshake stood when it failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[non_exhaustive]
pub enum HostTransferPhase {
    /// No payload had moved.
    Before,
    /// The payload was moving.
    During,
    /// The payload had arrived.
    After,
}

/// Why an equipment handshake failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[non_exhaustive]
pub enum HostHandshakeCause {
    /// A step timed out with nothing heard from the equipment.
    NoSignal,
    /// A step timed out while the equipment answered otherwise than awaited.
    EquipmentDelay,
    /// The robot docked outside its tolerance.
    PoseTolerance,
    /// The equipment raised its error signal.
    Interlock,
    /// The robot's own drive or transfer device failed.
    RobotAction,
    /// The equipment asked to move the payload the other way than the order.
    DirectionMismatch,
    /// The robot's lift stood short of the height to work the port at.
    LiftHeight,
    /// The robot found no payload to pick at the port.
    PayloadAbsent,
    /// The robot found the place to drop on already taken.
    PlaceOccupied,
    /// After the transfer, the robot's payload sensor says otherwise than the
    /// order; where the payload is is not known.
    LoadMismatch,
}

/// The equipment handshake an order ended on: which port, where the handshake
/// stood and why it failed, so the upstream can tell an equipment fault from a
/// robot's. See ADR-085.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct HostEquipmentFailure {
    /// The port the handshake ran at, as the order or its world names it.
    pub port: Option<String>,
    /// Where the handshake stood.
    pub phase: HostTransferPhase,
    /// Why it failed; `None` when the robot named a cause the fleet does not know.
    pub cause: Option<HostHandshakeCause>,
}

impl HostEquipmentFailure {
    /// A failed handshake at `port`.
    #[must_use]
    pub const fn new(
        port: Option<String>,
        phase: HostTransferPhase,
        cause: Option<HostHandshakeCause>,
    ) -> Self {
        Self { port, phase, cause }
    }
}

/// What a robot's reading says of an order's payload beside the one the order
/// names. See ADR-115.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum HostIdentityState {
    /// No robot has reported reading the payload's identifier.
    NotScanned,
    /// The identifier read is the one the order names.
    Match,
    /// The identifier read is another one.
    Mismatch,
    /// The robot tried and could not read it.
    Unreadable,
    /// A person said which payload it is.
    PersonConfirmed,
}

/// Which payload an order was to move and which one a robot read.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HostPayloadIdentity {
    /// The identifier the order names; `None` when it names none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected: Option<String>,
    /// The identifier a robot read; `None` when none was read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scanned: Option<String>,
    /// How the two compare; `None` when there is nothing to compare the reading
    /// with.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub state: Option<HostIdentityState>,
}

/// One status update the Fleet reports back upstream.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct OrderStatusReport {
    /// The upstream system's identifier, echoed from [`HostOrder::external_id`].
    pub external_id: String,
    /// The Probe-issued order id.
    pub order_id: Uuid,
    /// Where the order stands now.
    pub state: HostOrderState,
    /// Fleet sim-time (ms) the state was reached — the Fleet's own clock, which
    /// is the authority for every duration derived from it.
    pub sim_time_ms: u64,
    /// Free-form detail (a failure's cause); `None` on the happy path.
    pub detail: Option<String>,
    /// Why the order was refused — set exactly when `state` is
    /// [`HostOrderState::Rejected`] (ADR-034).
    pub reason: Option<HostRejectionReason>,
    /// How far it had got when withdrawn — set exactly when `state` is
    /// [`HostOrderState::Cancelled`].
    pub cancel_kind: Option<HostCancelKind>,
    /// The missions this order became, once it has been split into any.
    ///
    /// Empty until the Fleet converts the order, and empty forever for one it
    /// refused: a rejected order never became work. This is how an upstream
    /// asks *"which legs are left"* after a `PartiallyCompleted`: without it,
    /// the partial state names a problem the caller has no way to look into.
    pub mission_ids: Vec<Uuid>,
    /// Why it ended, once it has; see [`HostEndReason`].
    pub end_reason: Option<HostEndReason>,
    /// Why it ended by the fleet's own code, for the fleet's ledger: it tells apart what the
    /// upstream hears as one, and says what the upstream is not told. No adapter sends it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fleet_reason: Option<String>,
    /// Where its payload is, once it has ended or a request to withdraw it is refused.
    pub payload_location: Option<HostPayloadLocation>,
    /// How [`payload_location`](Self::payload_location) is known, and where the robot
    /// that carries it stands.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub payload_grounds: Option<HostPayloadGrounds>,
    /// The equipment handshake it ended on, when a failed one ended it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub equipment_failure: Option<HostEquipmentFailure>,
    /// The refusal this report answers a request to withdraw the order with.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cancel_refusal: Option<HostCancelRefusal>,
    /// Which payload the order names and which one was read; `None` for an order
    /// that names none and of which none was read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub payload_identity: Option<HostPayloadIdentity>,
}

impl OrderStatusReport {
    /// A report with no detail.
    #[must_use]
    pub fn new(
        external_id: impl Into<String>,
        order_id: Uuid,
        state: HostOrderState,
        sim_time_ms: u64,
    ) -> Self {
        Self {
            external_id: external_id.into(),
            order_id,
            state,
            sim_time_ms,
            detail: None,
            reason: None,
            cancel_kind: None,
            mission_ids: Vec::new(),
            end_reason: None,
            fleet_reason: None,
            payload_location: None,
            payload_grounds: None,
            equipment_failure: None,
            cancel_refusal: None,
            payload_identity: None,
        }
    }

    /// A refusal report — the state and its reason are set together, so no
    /// caller can send a `Rejected` that does not say why (ADR-034).
    #[must_use]
    pub fn rejected(
        external_id: impl Into<String>,
        order_id: Uuid,
        reason: HostRejectionReason,
        sim_time_ms: u64,
    ) -> Self {
        Self {
            reason: Some(reason),
            ..Self::new(external_id, order_id, HostOrderState::Rejected, sim_time_ms)
        }
    }

    /// A withdrawal report, naming how far the order had got.
    #[must_use]
    pub fn cancelled(
        external_id: impl Into<String>,
        order_id: Uuid,
        kind: HostCancelKind,
        sim_time_ms: u64,
    ) -> Self {
        Self {
            cancel_kind: Some(kind),
            ..Self::new(
                external_id,
                order_id,
                HostOrderState::Cancelled,
                sim_time_ms,
            )
        }
    }

    /// Name the missions the order became.
    #[must_use]
    pub fn with_missions(mut self, mission_ids: Vec<Uuid>) -> Self {
        self.mission_ids = mission_ids;
        self
    }

    /// Say why the order ended and where its payload is.
    #[must_use]
    pub fn with_ending(
        mut self,
        reason: Option<HostEndReason>,
        location: Option<HostPayloadLocation>,
    ) -> Self {
        self.end_reason = reason;
        self.payload_location = location;
        self
    }

    /// Say why the order ended by the fleet's own code.
    #[must_use]
    pub fn with_fleet_reason(mut self, code: Option<String>) -> Self {
        self.fleet_reason = code;
        self
    }

    /// Say how the payload's place is known.
    #[must_use]
    pub fn with_payload_grounds(mut self, grounds: Option<HostPayloadGrounds>) -> Self {
        self.payload_grounds = grounds;
        self
    }

    /// Answer a request to withdraw the order with `refusal`.
    #[must_use]
    pub fn with_cancel_refusal(mut self, refusal: HostCancelRefusal) -> Self {
        self.cancel_refusal = Some(refusal);
        self
    }

    /// Name the failed equipment handshake the order ended on.
    #[must_use]
    pub fn with_equipment_failure(mut self, failure: Option<HostEquipmentFailure>) -> Self {
        self.equipment_failure = failure;
        self
    }
}

/// Errors produced by an upstream-system adapter.
#[derive(Debug, Error)]
#[non_exhaustive]
pub enum HostInterfaceError {
    /// The upstream link is down.
    #[error("host not connected: {0}")]
    NotConnected(String),

    /// Reading pending orders failed.
    #[error("order poll failed: {0}")]
    PollFailed(String),

    /// Reporting status upstream failed.
    #[error("status report failed: {0}")]
    ReportFailed(String),

    /// Anything the variants above do not name.
    #[error("host interface error: {0}")]
    Other(String),
}

/// Which kind of upstream an adapter speaks for.
///
/// **Declared by the adapter, not read off each message.** A per-message
/// field would let a simulator claim it is an MES, and the whole point of
/// recording provenance is answering *"you people entered those orders,
/// didn't you?"*: a claim the claimant controls proves nothing. The adapter
/// declares once, at the boundary it was installed at.
///
/// `#[non_exhaustive]`: more upstream kinds will arrive (WCS, ERP).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[non_exhaustive]
pub enum HostSystem {
    /// Manufacturing Execution System.
    Mes,
    /// Warehouse Management System.
    Wms,
    /// The Order Simulation server standing in for a real upstream
    /// (`servers/order-sim`).
    Simulator,
}

/// Port trait for the system above the Fleet (ADR-006 §1.7).
///
/// One implementation per upstream protocol: the shipped Order Simulation
/// server speaks gRPC (`proto/order.proto`), a customer MES might speak REST or
/// OPC-UA. The Fleet programs against this trait and never learns which.
pub trait HostInterfacePort: Send + Sync {
    /// Label for logs and the console (e.g. `"order-sim"`).
    fn host_id(&self) -> &str;

    /// Which upstream this adapter speaks for, stamped on every order it hands in.
    ///
    /// **No default on purpose.** A default would be a value some future
    /// adapter forgets to override, and the ledger would then record orders as
    /// coming from whatever that default happened to be. Adding an adapter must
    /// not compile until it has said who it speaks for.
    fn system(&self) -> HostSystem;

    /// Take every order the upstream has issued since the last poll.
    ///
    /// Drains — an order handed over once is never handed over again. Returning
    /// an empty vec is the normal case (most ticks bring nothing).
    ///
    /// # Errors
    /// Returns [`HostInterfaceError`] if the upstream link cannot be read. The
    /// Fleet logs and retries next tick: a dead upstream must not stop the tick.
    fn poll_orders(&mut self) -> Result<Vec<HostOrder>, HostInterfaceError>;

    /// Take every cancellation the upstream has issued since the last poll.
    ///
    /// Same drain discipline as [`poll_orders`](Self::poll_orders), and for the
    /// same reason: the instant a withdrawal enters our world is a reading of
    /// **our** clock, so the order of "cancel arrived" against "mission
    /// dispatched" is defined rather than racing the caller's thread.
    ///
    /// Returns the requests to withdraw an order. A cancellation naming an
    /// order that is unknown or already finished is **not an error** — the
    /// upstream's view lags ours by design.
    ///
    /// The default returns nothing, so an adapter for an upstream protocol
    /// without cancellation stays a two-method implementation.
    ///
    /// # Errors
    /// Returns [`HostInterfaceError`] if the upstream link cannot be read.
    fn poll_cancellations(&mut self) -> Result<Vec<HostWithdrawal>, HostInterfaceError> {
        Ok(Vec::new())
    }

    /// Report an order's progress upstream.
    ///
    /// # Errors
    /// Returns [`HostInterfaceError`] if the report could not be delivered.
    fn report_status(&mut self, report: &OrderStatusReport) -> Result<(), HostInterfaceError>;

    /// Advance any adapter-internal model by `dt_ms`.
    ///
    /// Same optional hook as `FleetInterfacePort::advance`: in-process
    /// generators need stepping on the Fleet's clock, real I/O-driven adapters
    /// leave it a no-op because the upstream advances itself.
    fn advance(&mut self, _dt_ms: u64) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn order_builder_defaults_to_lowest_priority() {
        let order = HostOrder::new("MES-1", "DOCK-1", "RACK-9", "pallet");
        assert_eq!(order.priority, OrderPriority::Normal);

        // The number the ledger keeps, and a row from before the four levels.
        let urgent = order.with_priority(OrderPriority::Urgent);
        assert_eq!(serde_json::to_value(&urgent).unwrap()["priority"], 3);
        assert_eq!(OrderPriority::from(7), OrderPriority::Urgent);
        assert!(OrderPriority::Low < OrderPriority::Normal);
    }

    #[test]
    fn extra_data_is_absent_unless_the_upstream_sent_some() {
        let order = HostOrder::new("MES-1", "DOCK-1", "RACK-9", "pallet");
        assert!(order.extra_json.is_none());
        assert_eq!(
            order
                .with_extra_json(serde_json::json!({"lift": {"height_mm": 350}}))
                .extra_json,
            Some(serde_json::json!({"lift": {"height_mm": 350}})),
        );
    }

    /// 2^53+1 is the value a `double` carrier would silently round (ADR-036).
    #[test]
    fn extra_data_survives_a_round_trip_undistorted() {
        let extra = serde_json::json!({
            "lot_id": 9_007_199_254_740_993_i64,
            "recipe": "R-77",
            "lift": {"height_mm": 350, "slow": true},
        });
        let order = HostOrder::new("MES-1", "A", "B", "wafer").with_extra_json(extra.clone());
        let json = serde_json::to_string(&order).expect("serialize");
        let parsed: HostOrder = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(parsed.extra_json, Some(extra));
    }

    /// The upstream joins status to its own record by `external_id`, so it has
    /// to survive the round trip verbatim.
    #[test]
    fn report_echoes_the_upstream_identifier() {
        let report =
            OrderStatusReport::new("MES-1", Uuid::new_v4(), HostOrderState::Completed, 12_000);
        assert_eq!(report.external_id, "MES-1");
        assert!(report.detail.is_none());
    }

    /// A refusal that does not say why is a refusal the upstream cannot act on,
    /// so the constructor sets both or neither (ADR-034).
    #[test]
    fn a_refusal_report_carries_its_reason() {
        let report = OrderStatusReport::rejected(
            "MES-1",
            Uuid::new_v4(),
            HostRejectionReason::NoRoute,
            5_000,
        );
        assert_eq!(report.state, HostOrderState::Rejected);
        assert_eq!(report.reason, Some(HostRejectionReason::NoRoute));
        assert_eq!(report.cancel_kind, None);
    }

    #[test]
    fn a_withdrawal_report_names_how_far_it_got() {
        let report =
            OrderStatusReport::cancelled("MES-1", Uuid::new_v4(), HostCancelKind::InFlight, 5_000);
        assert_eq!(report.state, HostOrderState::Cancelled);
        assert_eq!(report.cancel_kind, Some(HostCancelKind::InFlight));
        assert_eq!(report.reason, None);
    }

    /// The happy path carries neither — an adapter that keys on `reason`
    /// being present must not see one on a `Completed` report.
    #[test]
    fn an_ordinary_report_carries_neither() {
        let report = OrderStatusReport::new("MES-1", Uuid::new_v4(), HostOrderState::Completed, 1);
        assert!(report.reason.is_none() && report.cancel_kind.is_none());
    }

    /// What an order ended on and where its payload is survive the round trip.
    #[test]
    fn a_report_with_an_ending_round_trips() {
        let report = OrderStatusReport::new("MES-1", Uuid::new_v4(), HostOrderState::Failed, 1)
            .with_ending(
                Some(HostEndReason::EmergencyStop),
                Some(HostPayloadLocation::OnRobot {
                    robot_id: Uuid::nil(),
                }),
            );
        let json = serde_json::to_value(&report).expect("serialize");
        let parsed: OrderStatusReport = serde_json::from_value(json).expect("deserialize");
        assert_eq!(parsed, report);
    }

    /// A refusal survives the round trip, and a report written before refusals were kept
    /// reads as one that answers no request.
    #[test]
    fn a_report_with_a_refusal_round_trips() {
        let plain = OrderStatusReport::new("MES-1", Uuid::new_v4(), HostOrderState::Processing, 1);
        let json = serde_json::to_value(&plain).expect("serialize");
        assert!(json.get("cancel_refusal").is_none());
        assert_eq!(
            serde_json::from_value::<OrderStatusReport>(json).expect("deserialize"),
            plain
        );
        for request in [
            HostWithdrawal::new("MES-1", "m-1"),
            HostWithdrawal::new("MES-1", ""),
        ] {
            let refusal =
                HostCancelRefusal::new(request.message_id, HostCancelRefusalReason::PayloadAboard);
            let report = plain.clone().with_cancel_refusal(refusal);
            let json = serde_json::to_value(&report).expect("serialize");
            let parsed: OrderStatusReport = serde_json::from_value(json).expect("deserialize");
            assert_eq!(parsed, report);
        }
    }

    #[test]
    fn order_serde_roundtrip() {
        let order = HostOrder::new("O-1", "A", "B", "tote").with_priority(OrderPriority::Urgent);
        let json = serde_json::to_string(&order).expect("serialize");
        let parsed: HostOrder = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(parsed, order);
    }

    #[test]
    fn error_display_all_variants() {
        let cases: Vec<(HostInterfaceError, &str)> = vec![
            (
                HostInterfaceError::NotConnected("order-sim".into()),
                "host not connected: order-sim",
            ),
            (
                HostInterfaceError::PollFailed("timeout".into()),
                "order poll failed: timeout",
            ),
            (
                HostInterfaceError::ReportFailed("closed".into()),
                "status report failed: closed",
            ),
            (
                HostInterfaceError::Other("unknown".into()),
                "host interface error: unknown",
            ),
        ];
        for (err, expected) in cases {
            assert_eq!(err.to_string(), expected);
        }
    }

    /// A minimal in-test adapter proves the trait is object-safe and
    /// implementable without the server crate in reach.
    #[test]
    fn port_is_object_safe_and_implementable() {
        struct Queue(Vec<HostOrder>, String);
        impl HostInterfacePort for Queue {
            fn host_id(&self) -> &str {
                &self.1
            }
            // Required, not defaulted: an adapter cannot exist without saying who
            // it speaks for.
            fn system(&self) -> HostSystem {
                HostSystem::Mes
            }
            fn poll_orders(&mut self) -> Result<Vec<HostOrder>, HostInterfaceError> {
                Ok(std::mem::take(&mut self.0))
            }
            fn report_status(
                &mut self,
                _report: &OrderStatusReport,
            ) -> Result<(), HostInterfaceError> {
                Ok(())
            }
        }

        let mut port: Box<dyn HostInterfacePort> = Box::new(Queue(
            vec![HostOrder::new("O-1", "A", "B", "tote")],
            "test".to_string(),
        ));
        assert_eq!(port.host_id(), "test");
        assert_eq!(port.poll_orders().expect("poll").len(), 1);
        // Drained: a second poll must not re-deliver the same order.
        assert!(port.poll_orders().expect("poll").is_empty());
        // An upstream protocol without cancellation implements two methods.
        assert!(port.poll_cancellations().expect("poll").is_empty());
    }
}
