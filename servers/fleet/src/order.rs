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
    /// An operator entered this order by hand at the fleet console (TASK-064
    /// ④-d, B27). Not an upstream adapter — it arrives through the console's
    /// own command path, so it never becomes `OrderSource::from(HostSystem)`
    /// (that fallback would launder it into `OrderSimulator`). The ledger has
    /// to be able to answer *"a person here entered this,"* which no
    /// upstream-system value says.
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
            Self::Console => "CONSOLE",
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
    /// The payload outstayed its maximum exposure time before the order
    /// finished (TASK-066 ③-a). A terminal state distinct from `Failed`: no
    /// mission failed, the deadline the payload's master data set did. Reachable
    /// from `Received` (never planned in time) or `Processing` (still running
    /// when the clock ran out).
    DeadlineExceeded,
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
    /// The order named a job template the fleet does not hold (TASK-064 ④-b-①).
    UnknownJobTemplate,
    /// A job template placeholder had no value in the order's bindings.
    UnboundTemplateBinding,
    /// The order pinned a robot the fleet does not have — no connected robot
    /// carries that serial (TASK-064 ④-b-②). Refused rather than diverted to
    /// another robot: naming a robot and silently sending a different one would
    /// make the ledger lie about what ran.
    UnknownRobot,
    /// A software-update order named target robots, but there is no service point
    /// to park them at — the world declares none, or a target cannot reach one
    /// (TASK-064 ④-b-②b). "Where to stand the robot" is our decision, and with no
    /// answer the update does not start rather than parking it in a traffic lane.
    NoServicePoint,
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
            Self::UnknownJobTemplate => "UnknownJobTemplate",
            Self::UnboundTemplateBinding => "UnboundTemplateBinding",
            Self::UnknownRobot => "UnknownRobot",
            Self::NoServicePoint => "NoServicePoint",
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
            RejectionReason::UnknownJobTemplate => Self::UnknownJobTemplate,
            RejectionReason::UnboundTemplateBinding => Self::UnboundTemplateBinding,
            RejectionReason::UnknownRobot => Self::UnknownRobot,
            RejectionReason::NoServicePoint => Self::NoServicePoint,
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
                // order is ever planned or while it runs (TASK-066 ③-a).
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

/// 「원하는 것」의 어휘는 **포트가 든다** — 상위 시스템이 말하는 것과 Fleet 이 계획하는
/// 것이 같은 낱말이어야, 어댑터가 옮기다 뜻을 잃지 않는다 (Master #151).
pub use probe_host_interface::OrderIntent;

/// What the upstream system asked for: the intent, priority, and whatever else
/// it needs the robot to know (ADR-036).
///
/// No `Eq`: [`extra_json`](Self::extra_json) is arbitrary JSON and
/// `serde_json::Value` is only `PartialEq`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OrderSpec {
    /// 원하는 것. 종류마다 파라미터가 다르다.
    #[serde(flatten)]
    pub intent: OrderIntent,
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
    /// 원하는 것으로 만든다. 우선순위 `0`, 부가 데이터 없음.
    #[must_use]
    pub fn from_intent(intent: OrderIntent) -> Self {
        Self {
            intent,
            priority: 0,
            extra_json: None,
            steps: Vec::new(),
        }
    }

    /// 운반 주문 — 가장 흔한 모양이라 지름길을 둔다.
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

    /// 이동 주문 — *"거기 가 있어."*
    #[must_use]
    pub fn moving(destination: impl Into<String>) -> Self {
        Self::from_intent(OrderIntent::Move {
            destination: destination.into(),
            robot: None,
        })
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

    /// 계획할 스텝 — 상위가 불러 준 것이거나, **원하는 것에서 우리가 푼 기본형**.
    ///
    /// 분기가 아니라 기본값이라 발행 모드 A 가 일반 경로에서 갈라지지 않는다 —
    /// 그것이 **곧** 일반 경로다 (ADR-037).
    ///
    /// ⚠ **종류마다 기본형이 다르다.** 옛 판은 `[Move(origin), Move(destination)]` 을
    /// **모든 주문에** 썼는데, 그것은 운반의 기본형이지 주문의 기본형이 아니었다.
    ///
    /// | 종류 | 기본형 |
    /// | --- | --- |
    /// | 운반 | 집는 곳 → 놓는 곳 (두 다리) |
    /// | **이동** | **한 다리** — 갈 곳 하나 |
    /// | 작업양식 | ⛔ **비어 있다** — 양식이 스텝을 들고, 펼치는 것은 [`crate::order_manager`] 다 |
    /// | SW 업데이트 | ⛔ **비어 있다** — 어디에 세울지는 우리가 고른다 (④-b) |
    ///
    /// 뒤 둘이 빈 벡터인 것은 미완이 아니라 **자리가 다르다는 뜻**이다: 스텝의 출처가
    /// 주문 밖에 있어서, 주문 혼자서는 답을 낼 수 없다.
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
            // catch-all 을 두지 않는다. `#[non_exhaustive]` 는 **크레이트 밖에만**
            // 걸리므로, 여기서는 종류가 늘면 컴파일이 멈춘다 — 새 주문이 조용히
            // 「스텝 없음」으로 흘러가는 것보다 그쪽이 낫다.
            // 양식·SW 업데이트는 **스텝의 출처가 주문 밖**이라 주문 혼자서는 답을 낼
            // 수 없다. 모르는 종류(포트가 든 열거라 `#[non_exhaustive]`)도 같은 자리에
            // 떨어진다 — 스텝이 없으면 계획이 안 서서 **조용히 도는 일은 없다**.
            _ => Vec::new(),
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

    /// End an order whose payload outstayed its maximum exposure time (TASK-066
    /// ③-a). The fleet is the party that knows this — it holds the arrival clock
    /// the deadline is measured from — so the aggregate only records the verdict.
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

    // ── 기한 초과 (TASK-066 ③-a) ─────────────────────────────────────────

    /// 노출 시계는 접수부터 돈다 — 계획되기 전(`Received`)에도 넘길 수 있다.
    #[test]
    fn a_received_order_can_exceed_its_deadline() {
        let mut order = Order::new(OrderSource::OrderSimulator, sample_spec());
        order.expire().unwrap();
        assert_eq!(order.state(), OrderState::DeadlineExceeded);
        assert!(order.state().is_terminal());
    }

    /// 도는 중(`Processing`)에도 넘길 수 있다 — 미션이 아직 끝나기 전에 시계가 먼저 간다.
    #[test]
    fn a_processing_order_can_exceed_its_deadline() {
        let mut order = Order::new(OrderSource::Mes, sample_spec());
        order.process().unwrap();
        order.expire().unwrap();
        assert_eq!(order.state(), OrderState::DeadlineExceeded);
    }

    /// 종결된 주문의 시계는 더 돌지 않는다 — 이미 끝난 것을 기한 초과로 되돌리지 않는다.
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

    // ── 주문은 원하는 것을 담는다 (Master #151) ─────────────────────

    /// ⚠ **현장 결함 재현.** MES 가 *"A설비에서 20초 뒤 물건이 나오니 미리 이동해
    /// 있어"* 를 내린다(Master #151). 옛 계약은 `payload_type` 이 필수라 이 주문을
    /// **표현할 문법 자체가 없었다.**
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

    /// **이동은 다리가 하나다.** 옛 기본형(`[Move(origin), Move(destination)]`)은
    /// 운반의 기본형이지 주문의 기본형이 아니었다 — 이동에 그것을 쓰면 **가 본 적 없는
    /// 출발지로 먼저 가는** 계획이 선다.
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

    /// 상위가 스텝을 불러 주면(발행 모드 B) 종류와 무관하게 그것이 이긴다.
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

    /// 스텝의 출처가 **주문 밖**인 종류는 빈 벡터다 — 미완이 아니라 *"주문 혼자서는
    /// 답을 낼 수 없다"* 는 뜻이고, 채우는 것은 계획하는 쪽 일이다.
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

    /// **운반 주문의 전선은 안 바뀐다.** `kind` 를 안 실은 JSON 이 그대로 운반으로
    /// 읽혀야, 지금 도는 상위 시스템이 손대지 않고 계속 돈다.
    #[test]
    fn a_transport_intent_round_trips_and_names_itself() {
        let spec = OrderSpec::new("N-STK", "N-MCH", "pallet");
        let json = serde_json::to_value(&spec).unwrap();
        assert_eq!(json["kind"], "Transport");
        assert_eq!(json["origin"], "N-STK");

        let back: OrderSpec = serde_json::from_value(json).unwrap();
        assert_eq!(back.intent, spec.intent);
    }

    /// 이름이 곧 계약이다 — wire·proto·상위 카운터가 이 문자열로 조인한다.
    #[test]
    fn discriminant_names_are_stable() {
        assert_eq!(OrderState::PartiallyCompleted.name(), "PartiallyCompleted");
        assert_eq!(OrderState::DeadlineExceeded.name(), "DeadlineExceeded");
        assert_eq!(OrderState::Rejected.name(), "Rejected");
        assert_eq!(RejectionReason::PositionUnknown.name(), "PositionUnknown");
        assert_eq!(CancelKind::InFlight.name(), "InFlight");
    }
}
