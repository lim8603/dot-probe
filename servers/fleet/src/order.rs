//! Order aggregate — an external command from an upstream system or the Order
//! Simulation server. Conversion to missions lives in
//! [`order_manager`](crate::order_manager).

use probe_fleet_interface::capability;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error::FleetDomainError;
use crate::ids::OrderId;

/// Origin of an [`Order`].
///
/// Set from what the inbound adapter **declared** (`HostInterfacePort::system`),
/// never from a field on the message — see that method for why.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum OrderSource {
    /// Manufacturing Execution System.
    Mes,
    /// Warehouse Management System.
    Wms,
    /// The Order Simulation server standing in for a real upstream system
    /// (`servers/order-sim`).
    OrderSimulator,
    /// An operator entered this order by hand at the fleet console. Not an
    /// upstream adapter — it arrives through the console's own command path, so it
    /// never becomes `OrderSource::from(HostSystem)` (that fallback would launder it
    /// into `OrderSimulator`). The ledger has to be able to answer *"a person here
    /// entered this,"* which no upstream-system value says.
    Console,
}

impl From<probe_host_interface::HostSystem> for OrderSource {
    fn from(system: probe_host_interface::HostSystem) -> Self {
        match system {
            probe_host_interface::HostSystem::Mes => Self::Mes,
            probe_host_interface::HostSystem::Wms => Self::Wms,
            // `HostSystem` is `#[non_exhaustive]`; an upstream kind we do not
            // know yet must not silently become `Mes`. Treating it as the
            // simulator is the honest fallback — the conservative claim about
            // provenance is "not a real upstream system".
            _ => Self::OrderSimulator,
        }
    }
}

impl OrderSource {
    /// The wire vocabulary — **uppercase**, matching the values
    /// `proto/order.proto` documents for `SubmitOrderRequest.order_source`.
    ///
    /// Explicit rather than `format!("{:?}")`: the Debug spelling is a Rust
    /// identifier that happens to be readable, and consumers were reading it as
    /// a contract (`Mes` / `OrderSimulator`) while the proto comment promised
    /// `MES` / `ORDER_SIM`. One of the two had to become real; this is it.
    #[must_use]
    pub fn as_wire(self) -> &'static str {
        match self {
            Self::Mes => "MES",
            Self::Wms => "WMS",
            Self::OrderSimulator => "ORDER_SIM",
            Self::Console => "CONSOLE",
        }
    }
}

/// Lifecycle state of an [`Order`].
///
/// ```text
/// Received -> Processing -> Completed
///                        -> PartiallyCompleted
///                        -> Failed
///                        -> Cancelled         (withdrawn while running)
///                        -> DeadlineExceeded  (exposure clock ran out while running)
///          -> Cancelled                       (withdrawn after intake)
///          -> DeadlineExceeded                (exposure clock ran out before planning)
///          -> Rejected                        (refused at intake)
/// ```
///
/// `Rejected` comes **only** from `Received` (ADR-034): once work has started,
/// what goes wrong is a failure, not a refusal — the payload has moved and the
/// upstream's next move differs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum OrderState {
    /// Accepted from the upstream system, not yet converted to missions.
    Received,
    /// Converted to one or more missions that are executing.
    Processing,
    /// All linked missions completed.
    Completed,
    /// Some linked missions completed, others did not.
    PartiallyCompleted,
    /// The order failed.
    Failed,
    /// The fleet refused the order at intake; nothing was started.
    Rejected,
    /// The upstream withdrew the order.
    Cancelled,
    /// The payload outstayed its maximum exposure time before the order
    /// finished. A terminal state distinct from `Failed`: no mission failed, the
    /// deadline the payload's master data set did. Reachable from `Received`
    /// (never planned in time) or `Processing` (still running when the clock ran
    /// out).
    DeadlineExceeded,
}

/// Why the fleet refused an order at intake (ADR-034).
///
/// A **fixed vocabulary**, not free text: the reason is issued here, carried
/// over gRPC, and counted upstream, and a string would let those three drift
/// apart one typo at a time.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum RejectionReason {
    /// The fleet cannot take orders now: no world or no robots, a stop or a
    /// handover under way, or an order ledger that is not taking writes.
    FleetNotReady,
    /// The upstream identifier already names an order the fleet took, with
    /// different content.
    ExternalIdConflict,
    /// Too many live orders already.
    QueueOverflow,
    /// The order names a place the world does not have (either endpoint).
    DestinationUnavailable,
    /// Both endpoints exist, but no route links them.
    NoRoute,
    /// No robot declares the capabilities the transport needs.
    NoCapableRobot,
    /// Robots exist, but not one of them knows where it is.
    PositionUnknown,
    /// The order named a job template the fleet does not hold.
    UnknownJobTemplate,
    /// A job template placeholder had no value in the order's bindings.
    UnboundTemplateBinding,
    /// The order pinned a robot the fleet does not have — no connected robot
    /// carries that serial. Refused rather than diverted to another robot: naming
    /// a robot and silently sending a different one would make the ledger lie
    /// about what ran.
    UnknownRobot,
    /// A software-update order named target robots, but there is no service point
    /// to park them at — the world declares none, or a target cannot reach one.
    /// "Where to stand the robot" is our decision, and with no answer the update
    /// does not start rather than parking it in a traffic lane.
    NoServicePoint,
    /// A pick or drop at a port whose protocol moves payloads only the other
    /// way: a drop at a port that only hands payloads out, or a pick at one that
    /// only takes them in. Sent, it would wait out the handshake's stages and
    /// fail.
    PortDirectionMismatch,
    /// The order's first pick or drop is a drop, but it names no robot. Its
    /// payload is aboard some robot already, and with two laden robots a guess
    /// would unload the wrong payload (ADR-035 Amendment 2).
    DropWithoutRobot,
    /// A move names a dock, by its port or its contact node: the robot would be
    /// in the dock with no handshake. See ADR-094.
    MoveIntoDock,
    /// The order's payload type is not one the solution declares: no robot's
    /// slot could be judged to take it. See ADR-086.
    UnknownPayloadType,
}

impl RejectionReason {
    /// Discriminant name — what rides the wire and the event lane.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::FleetNotReady => "FleetNotReady",
            Self::ExternalIdConflict => "ExternalIdConflict",
            Self::QueueOverflow => "QueueOverflow",
            Self::DestinationUnavailable => "DestinationUnavailable",
            Self::NoRoute => "NoRoute",
            Self::NoCapableRobot => "NoCapableRobot",
            Self::PositionUnknown => "PositionUnknown",
            Self::UnknownJobTemplate => "UnknownJobTemplate",
            Self::UnboundTemplateBinding => "UnboundTemplateBinding",
            Self::UnknownRobot => "UnknownRobot",
            Self::NoServicePoint => "NoServicePoint",
            Self::PortDirectionMismatch => "PortDirectionMismatch",
            Self::DropWithoutRobot => "DropWithoutRobot",
            Self::MoveIntoDock => "MoveIntoDock",
            Self::UnknownPayloadType => "UnknownPayloadType",
        }
    }
}

/// How far an order had got when the upstream withdrew it (ADR-034).
///
/// The line is **whether a robot had taken the work**, not which lifecycle
/// state the order was in. `Received` lasts microseconds — intake plans and
/// links in one call — so a state-derived kind would report `InFlight` for
/// everything and tell the operator nothing.
///
/// It means "dispatched", not "carrying" (ADR-035): a cancellation that arrives while the
/// robot drives *towards* the pickup is `InFlight` with the payload still at the origin.
/// Where the payload is, the report's payload location says.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CancelKind {
    /// Nothing of the order's work had gone to a robot, also where the order names one.
    BeforeStart,
    /// A robot was already dispatched; its task was interrupted.
    InFlight,
}

impl CancelKind {
    /// Discriminant name — what rides the wire and the event lane.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::BeforeStart => "BeforeStart",
            Self::InFlight => "InFlight",
        }
    }
}

/// The port mirrors this vocabulary; the mapping is exhaustive so a new reason
/// cannot reach the boundary unnamed.
impl From<RejectionReason> for probe_host_interface::HostRejectionReason {
    fn from(reason: RejectionReason) -> Self {
        match reason {
            RejectionReason::FleetNotReady => Self::FleetNotReady,
            RejectionReason::ExternalIdConflict => Self::ExternalIdConflict,
            RejectionReason::QueueOverflow => Self::QueueOverflow,
            RejectionReason::DestinationUnavailable => Self::DestinationUnavailable,
            RejectionReason::NoRoute => Self::NoRoute,
            RejectionReason::NoCapableRobot => Self::NoCapableRobot,
            RejectionReason::PositionUnknown => Self::PositionUnknown,
            RejectionReason::UnknownJobTemplate => Self::UnknownJobTemplate,
            RejectionReason::UnboundTemplateBinding => Self::UnboundTemplateBinding,
            RejectionReason::UnknownRobot => Self::UnknownRobot,
            RejectionReason::NoServicePoint => Self::NoServicePoint,
            RejectionReason::PortDirectionMismatch => Self::PortDirectionMismatch,
            RejectionReason::DropWithoutRobot => Self::DropWithoutRobot,
            RejectionReason::MoveIntoDock => Self::MoveIntoDock,
            RejectionReason::UnknownPayloadType => Self::UnknownPayloadType,
        }
    }
}

impl From<CancelKind> for probe_host_interface::HostCancelKind {
    fn from(kind: CancelKind) -> Self {
        match kind {
            CancelKind::BeforeStart => Self::BeforeStart,
            CancelKind::InFlight => Self::InFlight,
        }
    }
}

impl OrderState {
    /// Whether no further transition is possible from this state.
    #[must_use]
    pub fn is_terminal(self) -> bool {
        matches!(
            self,
            Self::Completed
                | Self::PartiallyCompleted
                | Self::Failed
                | Self::Rejected
                | Self::Cancelled
                | Self::DeadlineExceeded
        )
    }

    /// Discriminant name — what the fanout row and the upstream report carry.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Received => "Received",
            Self::Processing => "Processing",
            Self::Completed => "Completed",
            Self::PartiallyCompleted => "PartiallyCompleted",
            Self::Failed => "Failed",
            Self::Rejected => "Rejected",
            Self::Cancelled => "Cancelled",
            Self::DeadlineExceeded => "DeadlineExceeded",
        }
    }

    /// Whether `to` is a legal next state from `self`.
    #[must_use]
    pub fn can_transition_to(self, to: Self) -> bool {
        matches!(
            (self, to),
            (Self::Received, Self::Processing | Self::Rejected)
                | (
                    Self::Processing,
                    Self::Completed | Self::PartiallyCompleted | Self::Failed
                )
                // A withdrawal, or an exposure deadline, can end an order whether
                // it is still `Received` or already `Processing`. The deadline
                // clock runs from intake, so like a cancel it can land before the
                // order is ever planned or while it runs.
                | (
                    Self::Received | Self::Processing,
                    Self::Cancelled | Self::DeadlineExceeded
                )
        )
    }
}

/// What happens at one node of an order's job sequence (ADR-037).
///
/// VDA5050 action names: `task_type` goes to the adapter unchanged.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[non_exhaustive]
pub enum StepKind {
    Move,
    Pick,
    Drop,
    /// Execute a work instruction at the target. VDA5050 has no standard
    /// action for this, so the task type is ours. See ADR-037.
    WorkInstruction,
}

impl StepKind {
    /// Task type for the action part, or `None` when arriving is the step.
    #[must_use]
    pub fn action_task_type(self) -> Option<&'static str> {
        match self {
            Self::Move => None,
            Self::Pick => Some("pick"),
            Self::Drop => Some("drop"),
            Self::WorkInstruction => Some("work_instruction"),
        }
    }

    /// Capability the action part demands, or `None` when arriving is the step.
    ///
    /// Single source for both sides of the same fact: `plan_missions` attaches
    /// it to the task, and admission asks whether the fleet can field it. Kept
    /// apart, admission accepts sequences allocation can never run — and the
    /// order is then neither refused nor executed.
    #[must_use]
    pub fn action_capability(self) -> Option<&'static str> {
        match self {
            Self::Move => None,
            Self::Pick | Self::Drop => Some(capability::LOAD_HANDLING),
            Self::WorkInstruction => Some(capability::WORK_INSTRUCTION_EXECUTION),
        }
    }
}

/// One step of an order's job sequence: what, and where (ADR-037).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OrderStep {
    pub kind: StepKind,
    /// A route node id or a port id. A port label the upstream used has been
    /// rewritten to its port's id by admission.
    pub target: String,
}

impl OrderStep {
    /// A step of `kind` at `target`.
    #[must_use]
    pub fn new(kind: StepKind, target: impl Into<String>) -> Self {
        Self {
            kind,
            target: target.into(),
        }
    }
}

/// The vocabulary of what is wanted belongs to the **port**: the upstream system
/// and the Fleet planner must use the same words, so an adapter cannot lose the
/// meaning in translation.
pub use probe_host_interface::{OrderIntent, OrderPriority};

/// Who set the urgency an order has now.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[derive(utoipa::ToSchema)]
pub enum PrioritySetBy {
    /// The order came in with it.
    #[default]
    Order,
    /// The upstream changed it since.
    Upstream,
    /// A person changed it at the console.
    Person,
    /// Waiting for a robot raised it, as the site's policy has it.
    Waiting,
}

/// Why the fleet refused the upstream's withdrawal of an order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[derive(utoipa::ToSchema)]
pub enum CancelRefusalReason {
    /// A robot carries the payload.
    PayloadAboard,
    /// The payload was being handed over, or nothing told where it was.
    PayloadMayBeAboard,
}

impl From<probe_host_interface::HostCancelRefusalReason> for CancelRefusalReason {
    fn from(reason: probe_host_interface::HostCancelRefusalReason) -> Self {
        match reason {
            probe_host_interface::HostCancelRefusalReason::PayloadAboard => Self::PayloadAboard,
            // A reason this build does not know still left the payload in doubt.
            _ => Self::PayloadMayBeAboard,
        }
    }
}

/// The last withdrawal of an order by the upstream that the fleet refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct CancelRefused {
    /// Why.
    pub reason: CancelRefusalReason,
    /// When (wall clock, Unix ms).
    pub at_ms: u64,
}

/// What the upstream system asked for: the intent, priority, and whatever else
/// it needs the robot to know (ADR-036).
///
/// No `Eq`: [`extra_json`](Self::extra_json) is arbitrary JSON and
/// `serde_json::Value` is only `PartialEq`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OrderSpec {
    /// What is wanted. Each kind carries its own parameters.
    #[serde(flatten)]
    pub intent: OrderIntent,
    /// How urgent the order is beside the others.
    pub priority: OrderPriority,
    /// The upstream's opaque extra data (ADR-036). On the spec, not the
    /// aggregate: `rejection`/`cancellation` are what *we* decided, this is
    /// what we were given. Carried to every task; no key is ever read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub extra_json: Option<Value>,
    /// Job sequence the upstream dictated (ADR-037). Empty = the Fleet derives
    /// the steps from the intent.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub steps: Vec<OrderStep>,
    /// The identifier of the one payload the order moves, when the upstream names
    /// it. On the order rather than a step: an order moves one payload, whatever
    /// steps it takes it through. See ADR-115.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::persist::read_payload_id_if_any"
    )]
    pub payload_id: Option<String>,
    /// The payload type a job template's order carries, as its template said when the
    /// order was taken in: a template changed since changes nothing of it. A transport
    /// keeps its own in the intent; read both through
    /// [`payload_type`](Self::payload_type).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub template_payload_type: Option<String>,
}

impl OrderSpec {
    /// Builds a spec from `intent` with the normal priority and no extra data.
    #[must_use]
    pub fn from_intent(intent: OrderIntent) -> Self {
        Self {
            intent,
            priority: OrderPriority::Normal,
            extra_json: None,
            steps: Vec::new(),
            payload_id: None,
            template_payload_type: None,
        }
    }

    /// A transport order — the most common shape, so it gets a shortcut.
    #[must_use]
    pub fn new(
        origin: impl Into<String>,
        destination: impl Into<String>,
        payload_type: impl Into<String>,
    ) -> Self {
        Self::from_intent(OrderIntent::Transport {
            origin: origin.into(),
            destination: destination.into(),
            payload_type: payload_type.into(),
        })
    }

    /// A move order — *"be there."*
    #[must_use]
    pub fn moving(destination: impl Into<String>) -> Self {
        Self::from_intent(OrderIntent::Move {
            destination: destination.into(),
            robot: None,
        })
    }

    /// Set the priority (higher = more urgent).
    #[must_use]
    pub fn with_priority(mut self, priority: OrderPriority) -> Self {
        self.priority = priority;
        self
    }

    /// Attach the upstream's opaque extra data.
    #[must_use]
    pub fn with_extra_json(mut self, extra: Option<Value>) -> Self {
        self.extra_json = extra;
        self
    }

    /// Name the payload the order moves.
    #[must_use]
    pub fn with_payload_id(mut self, payload_id: Option<String>) -> Self {
        self.payload_id = payload_id;
        self
    }

    /// Say which payload type the order's job template has it carry.
    #[must_use]
    pub fn with_template_payload_type(mut self, payload_type: Option<String>) -> Self {
        self.template_payload_type = payload_type;
        self
    }

    /// The payload type the order carries, if it or its job template names one.
    #[must_use]
    pub fn payload_type(&self) -> Option<&str> {
        self.intent
            .payload_type()
            .or(self.template_payload_type.as_deref())
    }

    /// Where the order takes its payload: where its steps put that down, or where a transport
    /// goes when it names no steps. `None` for an order that puts none down, and for one whose
    /// steps leave open which payload is meant ([`Self::last_drop`]).
    #[must_use]
    pub fn destination(&self) -> Option<&str> {
        match &self.intent {
            OrderIntent::Transport { destination, .. } if self.steps.is_empty() => {
                Some(destination)
            }
            _ => self.last_drop().map(|at| self.steps[at].target.as_str()),
        }
    }

    /// Which of the steps puts the order's payload down in the end.
    ///
    /// A transport moves one payload, whatever steps it takes it through: that is its last
    /// drop. The steps of a job template, or of a move, may hand several over, and then no
    /// drop is told to be of the payload that is meant: there it is the only drop, with no
    /// more than the one pick before it.
    fn last_drop(&self) -> Option<usize> {
        let steps = self.steps.iter().enumerate();
        let kinds = steps.map(|(at, step)| (at, step.kind));
        if matches!(self.intent, OrderIntent::Transport { .. }) {
            let mut drops = kinds.filter(|(_, kind)| *kind == StepKind::Drop);
            return drops.next_back().map(|(at, _)| at);
        }
        let handovers = kinds.filter(|(_, kind)| matches!(kind, StepKind::Pick | StepKind::Drop));
        match handovers.collect::<Vec<_>>()[..] {
            [(at, StepKind::Drop)] | [(_, StepKind::Pick), (at, StepKind::Drop)] => Some(at),
            _ => None,
        }
    }

    /// Dictate the job sequence instead of letting the Fleet derive it from the intent.
    #[must_use]
    pub fn with_steps(mut self, steps: Vec<OrderStep>) -> Self {
        self.steps = steps;
        self
    }

    /// The steps to plan — the ones the upstream dictated, or **the default the
    /// Fleet derives from the intent**.
    ///
    /// A default rather than a branch, so an order without dictated steps never
    /// leaves the general path — it **is** the general path. See ADR-037.
    ///
    /// ⚠ **The default differs per kind.** `[Move(origin), Move(destination)]` is
    /// the transport default, not an order default.
    ///
    /// | Kind | Default |
    /// | --- | --- |
    /// | Transport | pickup → drop-off (two legs) |
    /// | **Move** | **one leg** — the single destination |
    /// | Job template | ⛔ **empty** — the template holds them; [`crate::order_manager`] expands it |
    /// | Software update | ⛔ **empty** — the Fleet chooses where to park the robot |
    ///
    /// The last two are empty not because they are unfinished but because **the
    /// steps come from elsewhere**: their source lies outside the order, so the
    /// order alone cannot answer.
    #[must_use]
    pub fn effective_steps(&self) -> Vec<OrderStep> {
        if !self.steps.is_empty() {
            return self.steps.clone();
        }
        match &self.intent {
            OrderIntent::Transport {
                origin,
                destination,
                ..
            } => vec![
                OrderStep::new(StepKind::Move, origin),
                OrderStep::new(StepKind::Move, destination),
            ],
            OrderIntent::Move { destination, .. } => {
                vec![OrderStep::new(StepKind::Move, destination)]
            }
            // Job templates and software updates take their steps from outside the
            // order, so the order alone cannot answer. An unknown kind (the enum is the
            // port's and `#[non_exhaustive]`, so this arm is required) lands here too —
            // with no steps no plan forms, so **nothing runs silently**.
            _ => Vec::new(),
        }
    }
}

/// Aggregate root for an upstream command. Conversion to missions belongs to
/// [`order_manager`](crate::order_manager), not here — the order says *what*
/// the upstream wants, never *how*. See ADR-021.
///
/// No `Eq`: its [`OrderSpec`] may carry arbitrary JSON (ADR-036).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Order {
    id: OrderId,
    source: OrderSource,
    spec: OrderSpec,
    state: OrderState,
    /// Why it was refused. Set **only** by [`Order::reject`], together with the
    /// state — no path sets one without the other (ADR-034).
    rejection: Option<RejectionReason>,
    /// How far it had got when withdrawn. Set only by [`Order::cancel`].
    cancellation: Option<CancelKind>,
}

impl Order {
    /// Create a `Received` order with a fresh [`OrderId`].
    #[must_use]
    pub fn new(source: OrderSource, spec: OrderSpec) -> Self {
        Self {
            id: OrderId::new(),
            source,
            spec,
            state: OrderState::Received,
            rejection: None,
            cancellation: None,
        }
    }

    /// Override the generated id (e.g. when rehydrating from storage).
    #[must_use]
    pub fn with_id(mut self, id: OrderId) -> Self {
        self.id = id;
        self
    }

    /// This order's id.
    #[must_use]
    pub fn id(&self) -> OrderId {
        self.id
    }

    /// Where the order came from.
    #[must_use]
    pub fn source(&self) -> OrderSource {
        self.source
    }

    /// The order spec.
    #[must_use]
    pub fn spec(&self) -> &OrderSpec {
        &self.spec
    }

    /// Changes how urgent the order is; what was submitted stays in the ledger's
    /// `OrderReceived` event.
    pub(crate) fn set_priority(&mut self, priority: OrderPriority) {
        self.spec.priority = priority;
    }

    /// Has the order take its payload to `to` ([`OrderSpec::destination`]); what was
    /// submitted stays in the ledger's `OrderReceived` event. What a job template was asked
    /// for with stays in the intent too: only the steps it came to change.
    pub(crate) fn set_destination(&mut self, to: &str) {
        let last_drop = self.spec.last_drop();
        let steps = &mut self.spec.steps;
        let drop = last_drop.map(|at| &mut steps[at].target);
        match &mut self.spec.intent {
            OrderIntent::Transport { destination, .. } => to.clone_into(destination),
            // The place a move names may be another than its drop's.
            OrderIntent::Move { destination, .. } if drop.as_deref() == Some(destination) => {
                to.clone_into(destination);
            }
            _ => {}
        }
        if let Some(drop) = drop {
            to.clone_into(drop);
        }
    }

    /// Current lifecycle state.
    #[must_use]
    pub fn state(&self) -> OrderState {
        self.state
    }

    /// Begin processing a `Received` order.
    ///
    /// # Errors
    /// Returns [`FleetDomainError::InvalidOrderTransition`] unless the order is
    /// `Received`.
    pub fn process(&mut self) -> Result<(), FleetDomainError> {
        self.transition(OrderState::Processing)
    }

    /// Mark a `Processing` order fully completed.
    ///
    /// # Errors
    /// Returns [`FleetDomainError::InvalidOrderTransition`] unless the order is
    /// `Processing`.
    pub fn complete(&mut self) -> Result<(), FleetDomainError> {
        self.transition(OrderState::Completed)
    }

    /// Mark a `Processing` order partially completed.
    ///
    /// # Errors
    /// Returns [`FleetDomainError::InvalidOrderTransition`] unless the order is
    /// `Processing`.
    pub fn partially_complete(&mut self) -> Result<(), FleetDomainError> {
        self.transition(OrderState::PartiallyCompleted)
    }

    /// Fail a `Processing` order.
    ///
    /// # Errors
    /// Returns [`FleetDomainError::InvalidOrderTransition`] unless the order is
    /// `Processing`.
    pub fn fail(&mut self) -> Result<(), FleetDomainError> {
        self.transition(OrderState::Failed)
    }

    /// Refuse a `Received` order, recording why.
    ///
    /// State and reason move together — there is no way to reach `Rejected`
    /// without naming a reason (ADR-034).
    ///
    /// # Errors
    /// Returns [`FleetDomainError::InvalidOrderTransition`] unless the order is
    /// `Received`: work that has started can fail, not be refused.
    pub fn reject(&mut self, reason: RejectionReason) -> Result<(), FleetDomainError> {
        self.transition(OrderState::Rejected)?;
        self.rejection = Some(reason);
        Ok(())
    }

    /// Withdraw an order at the upstream's request.
    ///
    /// `kind` comes from the fleet, which is the only party that knows whether a
    /// robot had taken the work — the aggregate's own state cannot tell
    /// (see [`CancelKind`]).
    ///
    /// # Errors
    /// Returns [`FleetDomainError::InvalidOrderTransition`] if the order is
    /// already terminal.
    pub fn cancel(&mut self, kind: CancelKind) -> Result<(), FleetDomainError> {
        self.transition(OrderState::Cancelled)?;
        self.cancellation = Some(kind);
        Ok(())
    }

    /// End an order whose payload outstayed its maximum exposure time. The fleet
    /// is the party that knows this — it holds the arrival clock the deadline is
    /// measured from — so the aggregate only records the verdict.
    ///
    /// # Errors
    /// Returns [`FleetDomainError::InvalidOrderTransition`] if the order is
    /// already terminal: a completed or failed order's clock no longer runs.
    pub fn expire(&mut self) -> Result<(), FleetDomainError> {
        self.transition(OrderState::DeadlineExceeded)
    }

    /// Why the order was refused, if it was.
    #[must_use]
    pub fn rejection(&self) -> Option<RejectionReason> {
        self.rejection
    }

    /// How far the order had got when withdrawn, if it was.
    #[must_use]
    pub fn cancellation(&self) -> Option<CancelKind> {
        self.cancellation
    }

    fn transition(&mut self, to: OrderState) -> Result<(), FleetDomainError> {
        if self.state.can_transition_to(to) {
            self.state = to;
            Ok(())
        } else {
            Err(FleetDomainError::InvalidOrderTransition {
                from: self.state,
                to,
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_spec() -> OrderSpec {
        OrderSpec::new("DOCK-1", "RACK-9", "pallet").with_priority(OrderPriority::High)
    }

    #[test]
    fn order_happy_path() {
        let mut order = Order::new(OrderSource::Mes, sample_spec());
        assert_eq!(order.state(), OrderState::Received);
        assert_eq!(order.source(), OrderSource::Mes);
        assert_eq!(order.spec().priority, OrderPriority::High);
        order.process().unwrap();
        order.complete().unwrap();
        assert_eq!(order.state(), OrderState::Completed);
        assert!(order.state().is_terminal());
    }

    #[test]
    fn order_can_partially_complete() {
        let mut order = Order::new(OrderSource::Wms, sample_spec());
        order.process().unwrap();
        order.partially_complete().unwrap();
        assert_eq!(order.state(), OrderState::PartiallyCompleted);
    }

    #[test]
    fn order_rejects_completion_before_processing() {
        let mut order = Order::new(OrderSource::OrderSimulator, sample_spec());
        assert_eq!(
            order.complete().unwrap_err(),
            FleetDomainError::InvalidOrderTransition {
                from: OrderState::Received,
                to: OrderState::Completed,
            }
        );
    }

    #[test]
    fn order_serde_roundtrip() {
        let order = Order::new(OrderSource::Mes, sample_spec());
        let json = serde_json::to_string(&order).unwrap();
        let parsed: Order = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed, order);
    }

    // ── Rejection and cancellation (ADR-034) ─────────────────────────────

    /// There must be no way to reach `Rejected` without a reason — state and
    /// reason move in one call only.
    #[test]
    fn rejecting_records_the_reason_with_the_state() {
        let mut order = Order::new(OrderSource::OrderSimulator, sample_spec());
        order.reject(RejectionReason::NoRoute).unwrap();
        assert_eq!(order.state(), OrderState::Rejected);
        assert_eq!(order.rejection(), Some(RejectionReason::NoRoute));
        assert!(order.state().is_terminal());
    }

    /// What fails after work has started is a **failure**. Rejection is the
    /// intake verdict, and that distinction decides the upstream's next move
    /// (re-issue vs a person stepping in).
    #[test]
    fn a_started_order_cannot_be_rejected() {
        let mut order = Order::new(OrderSource::Mes, sample_spec());
        order.process().unwrap();
        assert_eq!(
            order.reject(RejectionReason::NoRoute).unwrap_err(),
            FleetDomainError::InvalidOrderTransition {
                from: OrderState::Processing,
                to: OrderState::Rejected,
            }
        );
        assert_eq!(
            order.rejection(),
            None,
            "a failed transition leaves no reason behind"
        );
    }

    /// The upstream does not decide the cancel kind — a robot may set off between
    /// the moment it sends and the tick that takes it. The verdict is the fleet's;
    /// the aggregate records it.
    #[test]
    fn cancelling_records_the_kind_the_fleet_judged() {
        let mut order = Order::new(OrderSource::Mes, sample_spec());
        order.process().unwrap();
        order.cancel(CancelKind::BeforeStart).unwrap();
        assert_eq!(order.state(), OrderState::Cancelled);
        assert_eq!(order.cancellation(), Some(CancelKind::BeforeStart));
    }

    /// A late cancellation is a normal fact, not an error, but it does not reopen
    /// a terminal order.
    #[test]
    fn a_terminal_order_cannot_be_cancelled() {
        let mut order = Order::new(OrderSource::Mes, sample_spec());
        order.process().unwrap();
        order.complete().unwrap();
        assert!(order.cancel(CancelKind::InFlight).is_err());
        assert_eq!(order.state(), OrderState::Completed);
    }

    // ── Deadline exceeded ───────────────────────────────────────────────

    /// The exposure clock runs from intake — it can run out before the order is
    /// planned (`Received`).
    #[test]
    fn a_received_order_can_exceed_its_deadline() {
        let mut order = Order::new(OrderSource::OrderSimulator, sample_spec());
        order.expire().unwrap();
        assert_eq!(order.state(), OrderState::DeadlineExceeded);
        assert!(order.state().is_terminal());
    }

    /// It can also run out while the order runs (`Processing`) — the clock goes
    /// before the mission finishes.
    #[test]
    fn a_processing_order_can_exceed_its_deadline() {
        let mut order = Order::new(OrderSource::Mes, sample_spec());
        order.process().unwrap();
        order.expire().unwrap();
        assert_eq!(order.state(), OrderState::DeadlineExceeded);
    }

    /// A terminal order's clock no longer runs — a finished order is never
    /// turned into a deadline miss.
    #[test]
    fn a_terminal_order_cannot_expire() {
        let mut order = Order::new(OrderSource::Mes, sample_spec());
        order.process().unwrap();
        order.complete().unwrap();
        assert_eq!(
            order.expire().unwrap_err(),
            FleetDomainError::InvalidOrderTransition {
                from: OrderState::Completed,
                to: OrderState::DeadlineExceeded,
            }
        );
    }

    // ── An order carries what is wanted ─────────────────────────────────

    /// An MES issues *"a part comes out of equipment A in 20 seconds, be there
    /// in advance"*. The order has no payload, so a move intent must be
    /// expressible without `payload_type`.
    #[test]
    fn a_move_order_needs_no_payload() {
        let spec = OrderSpec::moving("N-MCH-02");
        assert_eq!(
            spec.intent,
            OrderIntent::Move {
                destination: "N-MCH-02".to_owned(),
                robot: None,
            }
        );
    }

    /// **A move has one leg.** Planning the transport default
    /// (`[Move(origin), Move(destination)]`) for it would first send the robot to
    /// an origin the order never named.
    #[test]
    fn a_move_order_plans_one_leg_a_transport_plans_two() {
        assert_eq!(
            OrderSpec::moving("N-MCH-02").effective_steps(),
            vec![OrderStep::new(StepKind::Move, "N-MCH-02")]
        );
        assert_eq!(
            OrderSpec::new("N-STK", "N-MCH", "pallet").effective_steps(),
            vec![
                OrderStep::new(StepKind::Move, "N-STK"),
                OrderStep::new(StepKind::Move, "N-MCH"),
            ]
        );
    }

    /// Steps the upstream dictates win regardless of the kind.
    #[test]
    fn dictated_steps_win_over_every_kind() {
        let dictated = vec![OrderStep::new(StepKind::Pick, "N-A")];
        for spec in [
            OrderSpec::new("N-STK", "N-MCH", "pallet"),
            OrderSpec::moving("N-MCH-02"),
        ] {
            assert_eq!(
                spec.with_steps(dictated.clone()).effective_steps(),
                dictated
            );
        }
    }

    /// Kinds whose steps **live outside the order** plan an empty vector — not
    /// unfinished, but *"the order alone cannot answer"*; the planner fills it in.
    #[test]
    fn kinds_whose_steps_live_elsewhere_plan_nothing_alone() {
        let course = OrderSpec::from_intent(OrderIntent::JobTemplate {
            template_id: "JT-01".to_owned(),
            bindings: std::collections::BTreeMap::new(),
        });
        assert!(course.effective_steps().is_empty());

        let update = OrderSpec::from_intent(OrderIntent::SoftwareUpdate {
            release_id: "REL-9".to_owned(),
            robots: vec!["R-014".to_owned()],
        });
        assert!(update.effective_steps().is_empty());
    }

    /// The one drop of a template or a move is where its payload goes, and is what a change of
    /// that changes. With more handed over nobody can tell, but for a transport: that moves
    /// one payload all along.
    #[test]
    fn the_destination_is_where_the_one_payload_is_put_down() {
        use StepKind::{Drop, Move, Pick, WorkInstruction};
        type Shape<'a> = (&'a [(StepKind, &'a str)], Option<&'a str>);
        let template = OrderIntent::JobTemplate {
            template_id: "JT-01".to_owned(),
            bindings: std::collections::BTreeMap::new(),
        };
        let shapes: [Shape<'_>; 9] = [
            (&[(Pick, "A"), (Drop, "B")], Some("B")),
            (&[(Drop, "B")], Some("B")),
            (&[(Pick, "A"), (Drop, "B"), (Move, "C")], Some("B")),
            (
                &[(Pick, "A"), (WorkInstruction, "C"), (Drop, "B")],
                Some("B"),
            ),
            (&[(Pick, "A")], None),
            (&[(Move, "C")], None),
            (&[(Pick, "A"), (Drop, "B"), (Pick, "A")], None),
            (&[(Pick, "A"), (Pick, "A"), (Drop, "B")], None),
            (&[(Pick, "A"), (Drop, "C"), (Pick, "A"), (Drop, "B")], None),
        ];
        for (steps, goes) in shapes {
            let steps = steps.iter().map(|(kind, at)| OrderStep::new(*kind, *at));
            let steps: Vec<_> = steps.collect();
            for intent in [template.clone(), OrderSpec::moving("N").intent] {
                let spec = OrderSpec::from_intent(intent.clone()).with_steps(steps.clone());
                assert_eq!(spec.destination(), goes, "{intent:?} {steps:?}");
                let mut order = Order::new(OrderSource::Mes, spec);
                order.set_destination("X");
                assert_eq!(order.spec().destination(), goes.map(|_| "X"));
                assert_eq!(order.spec().intent, intent, "what was asked for stays");
            }
            let transport = OrderSpec::new("A", "B", "pallet").with_steps(steps.clone());
            let drops = steps.iter().any(|step| step.kind == Drop);
            assert_eq!(transport.destination(), drops.then_some("B"), "{steps:?}");
        }
        assert_eq!(OrderSpec::from_intent(template).destination(), None);
        assert_eq!(OrderSpec::moving("N").destination(), None);

        let to_its_drop = OrderSpec::moving("B").with_steps(vec![OrderStep::new(Drop, "B")]);
        let mut order = Order::new(OrderSource::Mes, to_its_drop);
        order.set_destination("X");
        assert_eq!(order.spec().intent, OrderSpec::moving("X").intent);
    }

    /// A transport intent names its `kind` on the wire and round-trips. Reading a
    /// missing `kind` as transport is the upper layer's job (`SubmitOrderRequest`),
    /// not this type's.
    #[test]
    fn a_transport_intent_round_trips_and_names_itself() {
        let spec = OrderSpec::new("N-STK", "N-MCH", "pallet");
        let json = serde_json::to_value(&spec).unwrap();
        assert_eq!(json["kind"], "Transport");
        assert_eq!(json["origin"], "N-STK");

        let back: OrderSpec = serde_json::from_value(json).unwrap();
        assert_eq!(back.intent, spec.intent);
    }

    /// The names are the contract — the wire, the proto and the upstream counters
    /// join on these strings.
    #[test]
    fn discriminant_names_are_stable() {
        assert_eq!(OrderState::PartiallyCompleted.name(), "PartiallyCompleted");
        assert_eq!(OrderState::DeadlineExceeded.name(), "DeadlineExceeded");
        assert_eq!(OrderState::Rejected.name(), "Rejected");
        assert_eq!(RejectionReason::PositionUnknown.name(), "PositionUnknown");
        assert_eq!(CancelKind::InFlight.name(), "InFlight");
    }
}
