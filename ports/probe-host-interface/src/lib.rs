//! Upstream-system port — [`HostInterfacePort`] (ADR-006 §1.7, TASK-066).
//!
//! The Fleet talks to whatever sits above it — a customer MES, an MCS, a WMS,
//! or the Order Simulation server we ship — through one trait. Whichever it is,
//! the contract is the same: **orders come down, status goes up** (ADR-006 §1.7
//! "주문 계약은 동일").
//!
//! # Why polling, not a subscription
//!
//! [`FleetInterfacePort`] hands the host an `mpsc::Receiver` because robot state
//! arrives continuously and the runtime drains it per tick. Orders are different:
//! the Fleet decides *when* an order enters its world, and that instant is what
//! every later duration is measured against. So the adapter buffers internally
//! and the Fleet [`poll_orders`](HostInterfacePort::poll_orders) once per tick —
//! the arrival timestamp is then the Fleet's own clock reading, not the upstream
//! system's (#122: "내 시스템이 측정한 시간이 권위"). A real REST/MQTT adapter
//! still receives asynchronously; it just answers the poll from its buffer.
//!
//! The trait is synchronous and I/O-free at the call site for the same reason
//! [`ChargerPort`] is: the Fleet decision core must stay sans-IO (ADR-015 §1).
//!
//! [`FleetInterfacePort`]: https://docs.rs/probe-fleet-interface
//! [`ChargerPort`]: https://docs.rs/probe-charger

use serde::{Deserialize, Serialize};
use thiserror::Error;
use uuid::Uuid;

/// One unit of work in an order's sequence (ADR-037).
///
/// VDA5050 action names: `task_type` goes to the adapter unchanged, so our own
/// words would mean translating and shipping actions no vendor knows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[non_exhaustive]
pub enum HostStepKind {
    Move,
    Pick,
    Drop,
    /// Execute a work instruction at the target — VDA5050 has no standard
    /// action for this, so the task type is ours. Judged by capability
    /// (`work_instruction_execution`); pack delivery is MS-008.
    WorkInstruction,
}

/// One step of an order's job sequence: what, and where (ADR-037).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct HostOrderStep {
    pub kind: HostStepKind,
    /// Route-node or zone id.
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

/// **원하는 것.** 푸는 방법은 여기 없다 — 그것은 미션이 든다 (Master #151).
///
/// > *"주문은 고객이 원하는 걸 말하는 게 주문이지, 어떻게 누가 만드냐는 우리가
/// > 해결해야 할 일이고."*
///
/// 그래서 종류마다 **자기 파라미터만** 든다. 옛 판은 `origin`·`destination`·
/// `payload_type` 셋을 **모든 주문에 필수**로 두었는데, 그것은 운반이라는 **한 종류의
/// 해법 모양**이었다. 현장은 그렇지 않다 — MES 가 *"A설비에서 20초 뒤 물건이 나오니
/// 미리 이동해 있어"* 라는 **이동만** 내리기도 하고(Master #151 현장 지식), 그 주문은
/// 운반물이 없어서 옛 계약에서는 **문법이 없어 거절당했다.**
///
/// 직렬화는 `kind` 로 갈린다. **기본값이 없다** — 다만 전선 호환은 상위 층
/// (`SubmitOrderRequest`)이 지고, 거기서 `kind` 를 안 실으면 운반으로 읽는다.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind")]
#[non_exhaustive]
pub enum OrderIntent {
    /// **운반** — *"이 운반물이 목적지에 있기를."*
    Transport {
        /// 집는 곳.
        origin: String,
        /// 놓는 곳.
        destination: String,
        /// 무엇을 옮기나.
        payload_type: String,
    },
    /// **이동** — *"로봇이 거기 있기를."* 운반물이 없다.
    ///
    /// 현장에서 실재하는 주문이다 (Master #151): 상위 시스템이 설비 산출 시점을 알고
    /// **미리 로봇을 붙여 둔다.** 옛 계약은 `payload_type` 이 필수라 이것을 표현할 수
    /// 없었다.
    Move {
        /// 가 있을 곳.
        destination: String,
        /// 특정 로봇을 지목했으면 그 로봇. **비어 있는 것이 정상**이다 — 누가 갈지는
        /// 대개 우리가 정한다.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        robot: Option<String>,
    },
    /// **작업양식** — *"이 코스로 해줘."* (Master #151: *"코스요리 시키듯이"*)
    ///
    /// 스텝은 주문이 아니라 **양식이 든다.** 양식은 `InitFleet` 이 세계·로봇 기준정보와
    /// **같은 자리에서** 넘겨준 것이라, 펼치는 데 새 방향이 필요 없다.
    JobTemplate {
        /// 어느 양식인가.
        template_id: String,
        /// 양식이 비워 둔 자리를 채우는 값. 같은 코스라도 *"오늘은 STK-01 에서"* 가
        /// 바뀐다. 양식이 자리를 안 비웠으면 빈 맵이다.
        #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
        bindings: std::collections::BTreeMap<String, String>,
    },
    /// **SW 업데이트** — *"이 로봇들이 이 릴리즈를 돌기를"* (ADR-048 §2 채널 1).
    ///
    /// ⚠ **계약만 서 있고 미션 변환은 아직이다** (TASK-064 ④-b). 로봇을 어디에 세울지는
    /// **원하는 것이 아니라 푸는 방법**이라 여기 없다 — 우리가 고른다.
    SoftwareUpdate {
        /// 깔 릴리즈.
        release_id: String,
        /// 대상 로봇. 비어 있으면 **조건으로 고른다**(그 조건도 우리 몫이다).
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        robots: Vec<String>,
    },
}

impl OrderIntent {
    /// 운반의 세 값 — 운반이 아니면 `None`.
    ///
    /// 옛 필드를 읽던 자리가 한 번에 옮겨 갈 수 있게 둔다. **판정에 쓰지 말 것** —
    /// *"운반인가"* 를 묻고 싶으면 `matches!` 로 물어야 종류가 늘어도 안전하다.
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

    /// 이 주문이 로봇을 지목했는가.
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
/// *what the upstream wants moved*, never which robot or route does it — that
/// is the Fleet's decision, and an upstream that could name a robot would be
/// doing the Fleet's job.
///
/// `#[non_exhaustive]`: publishing modes B (job template) and C (work
/// instruction pack) add fields here without breaking implementors
/// (TASK-066 슬라이스 ②).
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
    /// **원하는 것** — 종류마다 파라미터가 다르다 ([`OrderIntent`]).
    ///
    /// 옛 판은 `origin`·`destination`·`payload_type` 셋을 **모든 주문에 필수**로
    /// 두었고, 그래서 상위가 이동만 내리는 주문을 표현할 수 없었다.
    #[serde(flatten)]
    pub intent: OrderIntent,
    /// Priority — higher values are more urgent.
    pub priority: u32,
    /// The upstream's own data, a JSON object carried verbatim (ADR-036).
    /// The Fleet reads none of its keys — not to admit, not to route.
    pub extra_json: Option<serde_json::Value>,
    /// Job sequence, if the upstream dictates one (ADR-037). Empty = 발행 모드
    /// A, planned as `[Move(origin), Move(destination)]`.
    ///
    /// Typed where `extra_json` is opaque: we execute this, we never read that.
    pub steps: Vec<HostOrderStep>,
}

impl HostOrder {
    /// A priority-`0` order with no extra data.
    #[must_use]
    pub fn from_intent(external_id: impl Into<String>, intent: OrderIntent) -> Self {
        Self {
            external_id: external_id.into(),
            intent,
            priority: 0,
            extra_json: None,
            steps: Vec::new(),
        }
    }

    /// 운반 주문 — 가장 흔한 모양이라 지름길을 둔다.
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

    /// 이동 주문 — *"거기 가 있어."* 운반물이 없다.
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

    /// Set the priority (higher = more urgent).
    #[must_use]
    pub fn with_priority(mut self, priority: u32) -> Self {
        self.priority = priority;
        self
    }

    /// Attach the upstream's opaque extra data.
    #[must_use]
    pub fn with_extra_json(mut self, extra: serde_json::Value) -> Self {
        self.extra_json = Some(extra);
        self
    }

    /// Dictate the job sequence rather than leaving it to 발행 모드 A.
    #[must_use]
    pub fn with_steps(mut self, steps: Vec<HostOrderStep>) -> Self {
        self.steps = steps;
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
    /// finished (TASK-066 ③-a). Distinct from [`Failed`](Self::Failed): no
    /// mission failed — the deadline the payload's master data set did. The
    /// upstream counts it apart because the next move differs (the payload is
    /// somewhere past its limit).
    DeadlineExceeded,
}

/// Why the Fleet refused an order (ADR-034).
///
/// Mirrors the Fleet's own `RejectionReason` at the boundary. A **closed
/// vocabulary of seven** rather than a message: the upstream counts these per
/// reason, and a count keyed on free text is a count that silently splits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[non_exhaustive]
pub enum HostRejectionReason {
    /// No world or no robots — nothing could be judged.
    FleetNotReady,
    /// An order with this `external_id` is already held.
    DuplicateOrder,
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
    /// The order named a job template the fleet does not hold (TASK-064 ④-b-①).
    /// The upstream's fix differs from a bad binding's: register the template,
    /// not supply a value — so it counts as its own reason.
    UnknownJobTemplate,
    /// A job template placeholder had no value in the order's bindings. The
    /// template exists; the order under-specified it.
    UnboundTemplateBinding,
    /// The order pinned a robot the fleet does not have (TASK-064 ④-b-②). An
    /// order that names a robot ([`OrderIntent::Move`]'s `robot`) is refused, not
    /// diverted to whoever is free — the upstream's fix is to name a robot that
    /// is connected, not to re-issue and hope.
    UnknownRobot,
    /// A software-update order ([`OrderIntent::SoftwareUpdate`]) named target
    /// robots, but there is no service point in the world to park them at — or a
    /// target cannot reach one (TASK-064 ④-b-②b). The fleet will not start an
    /// update with nowhere safe to stand the robot.
    NoServicePoint,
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
    /// refused — a rejected order never became work. This is how an upstream
    /// asks *"which legs are left"* after a `PartiallyCompleted`: without it,
    /// the partial state names a problem the caller has no way to look into
    /// (이월 B25).
    pub mission_ids: Vec<Uuid>,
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

    /// Attach a detail string (failure cause).
    #[must_use]
    pub fn with_detail(mut self, detail: impl Into<String>) -> Self {
        self.detail = Some(detail.into());
        self
    }

    /// Name the missions the order became.
    #[must_use]
    pub fn with_missions(mut self, mission_ids: Vec<Uuid>) -> Self {
        self.mission_ids = mission_ids;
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
/// **Declared by the adapter, not read off each message** (#140 Master
/// decision). A per-message field would let a simulator claim it is an MES,
/// and the whole point of recording provenance is answering *"you people
/// entered those orders, didn't you?"* — a claim the claimant controls proves
/// nothing. The adapter declares once, at the boundary it was installed at.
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
    /// Label for logs and the console's 대조 view (e.g. `"order-sim"`).
    fn host_id(&self) -> &str;

    /// Which upstream this adapter speaks for — stamped on every order it hands in.
    ///
    /// **No default on purpose.** A default would be a value some future
    /// adapter forgets to override, and the ledger would then record orders as
    /// coming from whatever that default happened to be — which is exactly the
    /// state this method exists to end (the Fleet used to hard-code
    /// `OrderSimulator` at intake). Adding an adapter must not compile until it
    /// has said who it speaks for.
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
    /// Returns the upstream identifiers to withdraw. A cancellation naming an
    /// order that is unknown or already finished is **not an error** — the
    /// upstream's view lags ours by design.
    ///
    /// The default returns nothing, so an adapter for an upstream protocol
    /// without cancellation stays a two-method implementation.
    ///
    /// # Errors
    /// Returns [`HostInterfaceError`] if the upstream link cannot be read.
    fn poll_cancellations(&mut self) -> Result<Vec<String>, HostInterfaceError> {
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
        assert_eq!(order.priority, 0);
        assert_eq!(order.with_priority(7).priority, 7);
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
        assert_eq!(report.with_detail("boom").detail.as_deref(), Some("boom"));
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

    #[test]
    fn order_serde_roundtrip() {
        let order = HostOrder::new("O-1", "A", "B", "tote").with_priority(3);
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
            // Required, not defaulted — this compile error is the point: an
            // adapter cannot exist without saying who it speaks for (#140).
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
