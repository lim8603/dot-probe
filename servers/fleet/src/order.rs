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
    /// (`servers/order-sim`, TASK-066).
    OrderSimulator,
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
    /// The wire vocabulary — **uppercase** (#140 Master decision), matching what
    /// `proto/order.proto` `OrderStatus` already documented.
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
        }
    }
}

/// Lifecycle state of an [`Order`] (`domain_model` Aggregate: Order).
///
/// ```text
/// Received -> Processing -> Completed
///                        -> PartiallyCompleted
///                        -> Failed
///                        -> Cancelled     (진행 중 취소)
///          -> Cancelled                   (접수 후 취소)
///          -> Rejected                    (수용 시점 판정)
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
}

/// Why the fleet refused an order at intake (ADR-034).
///
/// A **fixed vocabulary**, not free text: the reason is issued here, carried
/// over gRPC, and counted upstream, and a string would let those three drift
/// apart one typo at a time.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum RejectionReason {
    /// No world or no robots — nothing can be judged, let alone carried.
    FleetNotReady,
    /// An order with this upstream identifier is already held.
    DuplicateOrder,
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
}

impl RejectionReason {
    /// Discriminant name — what rides the wire and the event lane.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::FleetNotReady => "FleetNotReady",
            Self::DuplicateOrder => "DuplicateOrder",
            Self::QueueOverflow => "QueueOverflow",
            Self::DestinationUnavailable => "DestinationUnavailable",
            Self::NoRoute => "NoRoute",
            Self::NoCapableRobot => "NoCapableRobot",
            Self::PositionUnknown => "PositionUnknown",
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
/// ⚠ **Today this means "dispatched", not "carrying"** (ADR-035): the binding
/// is made when the robot sets off *towards* the pickup, so a cancellation that
/// arrives before the transfer still reports `InFlight` while the payload is
/// still at the origin. Judging where the payload actually is needs the
/// evidence ladder ADR-035 describes; until then this is the optimistic answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CancelKind {
    /// No robot had been dispatched for the order's work yet.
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
            RejectionReason::DuplicateOrder => Self::DuplicateOrder,
            RejectionReason::QueueOverflow => Self::QueueOverflow,
            RejectionReason::DestinationUnavailable => Self::DestinationUnavailable,
            RejectionReason::NoRoute => Self::NoRoute,
            RejectionReason::NoCapableRobot => Self::NoCapableRobot,
            RejectionReason::PositionUnknown => Self::PositionUnknown,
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
                | (Self::Received | Self::Processing, Self::Cancelled)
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
    /// action for this, so the task type is ours (ADR-037 Amendment).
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
    /// order is then neither refused nor executed (#127).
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
    /// Route-node or zone id.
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

/// What the upstream system asked for: origin, destination, payload, priority,
/// and whatever else it needs the robot to know (ADR-036).
///
/// No `Eq`: [`extra_json`](Self::extra_json) is arbitrary JSON and
/// `serde_json::Value` is only `PartialEq`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OrderSpec {
    /// Source location identifier.
    pub origin: String,
    /// Destination location identifier.
    pub destination: String,
    /// Payload type identifier.
    pub payload_type: String,
    /// Priority — higher values are more urgent.
    pub priority: u32,
    /// The upstream's opaque extra data (ADR-036). On the spec, not the
    /// aggregate: `rejection`/`cancellation` are what *we* decided, this is
    /// what we were given. Carried to every task; no key is ever read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub extra_json: Option<Value>,
    /// Job sequence the upstream dictated (ADR-037). Empty = 발행 모드 A.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub steps: Vec<OrderStep>,
}

impl OrderSpec {
    /// A spec with priority `0` (lowest) and no extra data.
    #[must_use]
    pub fn new(
        origin: impl Into<String>,
        destination: impl Into<String>,
        payload_type: impl Into<String>,
    ) -> Self {
        Self {
            origin: origin.into(),
            destination: destination.into(),
            payload_type: payload_type.into(),
            priority: 0,
            extra_json: None,
            steps: Vec::new(),
        }
    }

    /// Set the priority (higher = more urgent).
    #[must_use]
    pub fn with_priority(mut self, priority: u32) -> Self {
        self.priority = priority;
        self
    }

    /// Attach the upstream's opaque extra data.
    #[must_use]
    pub fn with_extra_json(mut self, extra: Option<Value>) -> Self {
        self.extra_json = extra;
        self
    }

    /// Dictate the job sequence instead of leaving it to 발행 모드 A.
    #[must_use]
    pub fn with_steps(mut self, steps: Vec<OrderStep>) -> Self {
        self.steps = steps;
        self
    }

    /// The sequence to plan: the upstream's, or 발행 모드 A's two legs.
    /// A default rather than a branch, so mode A cannot drift from the
    /// general path — it *is* the general path (ADR-037).
    #[must_use]
    pub fn effective_steps(&self) -> Vec<OrderStep> {
        if self.steps.is_empty() {
            vec![
                OrderStep::new(StepKind::Move, &self.origin),
                OrderStep::new(StepKind::Move, &self.destination),
            ]
        } else {
            self.steps.clone()
        }
    }
}

/// Aggregate root for an upstream command. Conversion to missions belongs to
/// [`order_manager`](crate::order_manager), not here — the order says *what*
/// the upstream wants, never *how* (ADR-021: `Order` is a thin trigger).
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
        OrderSpec::new("DOCK-1", "RACK-9", "pallet").with_priority(5)
    }

    #[test]
    fn order_happy_path() {
        let mut order = Order::new(OrderSource::Mes, sample_spec());
        assert_eq!(order.state(), OrderState::Received);
        assert_eq!(order.source(), OrderSource::Mes);
        assert_eq!(order.spec().priority, 5);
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

    // ── 거부 · 취소 (ADR-034) ────────────────────────────────────────────

    /// 사유 없는 `Rejected` 로 가는 길이 없어야 한다 — 상태와 사유는 한 호출로만
    /// 움직인다.
    #[test]
    fn rejecting_records_the_reason_with_the_state() {
        let mut order = Order::new(OrderSource::OrderSimulator, sample_spec());
        order.reject(RejectionReason::NoRoute).unwrap();
        assert_eq!(order.state(), OrderState::Rejected);
        assert_eq!(order.rejection(), Some(RejectionReason::NoRoute));
        assert!(order.state().is_terminal());
    }

    /// 시작한 뒤에 안 되는 것은 **실패**다. 거부는 수용 시점의 판정이고, 그
    /// 구분이 상위의 다음 수를 가른다(재발행 vs 사람 개입).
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
            "실패한 전이는 사유도 남기지 않는다"
        );
    }

    /// 취소 종류는 상위가 정하지 않는다 — 보내는 순간과 우리가 꺼내는 틱 사이에
    /// 로봇이 출발할 수 있다. 판정은 플릿의 것이고, 애그리거트는 받아 적는다.
    #[test]
    fn cancelling_records_the_kind_the_fleet_judged() {
        let mut order = Order::new(OrderSource::Mes, sample_spec());
        order.process().unwrap();
        order.cancel(CancelKind::BeforeStart).unwrap();
        assert_eq!(order.state(), OrderState::Cancelled);
        assert_eq!(order.cancellation(), Some(CancelKind::BeforeStart));
    }

    /// 늦게 도착한 취소는 오류가 아니라 정상 사실이다. 다만 종결된 주문을
    /// 되돌리지는 않는다.
    #[test]
    fn a_terminal_order_cannot_be_cancelled() {
        let mut order = Order::new(OrderSource::Mes, sample_spec());
        order.process().unwrap();
        order.complete().unwrap();
        assert!(order.cancel(CancelKind::InFlight).is_err());
        assert_eq!(order.state(), OrderState::Completed);
    }

    /// 이름이 곧 계약이다 — wire·proto·상위 카운터가 이 문자열로 조인한다.
    #[test]
    fn discriminant_names_are_stable() {
        assert_eq!(OrderState::PartiallyCompleted.name(), "PartiallyCompleted");
        assert_eq!(OrderState::Rejected.name(), "Rejected");
        assert_eq!(RejectionReason::PositionUnknown.name(), "PositionUnknown");
        assert_eq!(CancelKind::InFlight.name(), "InFlight");
    }
}
