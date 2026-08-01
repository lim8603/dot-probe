//! Upstream-system port — [`HostInterfacePort`] (ADR-006 §1.7, TASK-066).
//!
//! The Fleet talks to whatever sits above it — a customer MES, an MCS, a WMS,
//! or the Order Simulation server we ship — through one trait. Whichever it is,
//! the contract is the same: **orders come down, status goes up** (ADR-006 §1.7
//! "오더 계약은 동일").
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
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct HostOrder {
    /// The upstream system's own identifier for this order.
    ///
    /// Kept verbatim and echoed back in every [`OrderStatusReport`]: the
    /// upstream cannot look up a Probe-issued id, and status that it cannot
    /// join to its own record is status it cannot act on.
    pub external_id: String,
    /// Where the payload is picked up (a route-node or zone id).
    pub origin: String,
    /// Where the payload is dropped off.
    pub destination: String,
    /// Payload type identifier (joins 기준정보 › 페이로드).
    pub payload_type: String,
    /// Priority — higher values are more urgent.
    pub priority: u32,
}

impl HostOrder {
    /// A priority-`0` order.
    #[must_use]
    pub fn new(
        external_id: impl Into<String>,
        origin: impl Into<String>,
        destination: impl Into<String>,
        payload_type: impl Into<String>,
    ) -> Self {
        Self {
            external_id: external_id.into(),
            origin: origin.into(),
            destination: destination.into(),
            payload_type: payload_type.into(),
            priority: 0,
        }
    }

    /// Set the priority (higher = more urgent).
    #[must_use]
    pub fn with_priority(mut self, priority: u32) -> Self {
        self.priority = priority;
        self
    }
}

/// Lifecycle state of an order as the upstream system sees it.
///
/// Mirrors the Fleet's own `OrderState` at the boundary, the same way `TaskSpec`
/// mirrors `Task` — the port must not depend on the server crate.
///
/// `#[non_exhaustive]`: `Rejected` and `Cancelled` land in TASK-066 슬라이스 ②
/// (refusal is not failure — the upstream's next move differs, #122 Master ⑥).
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
        }
    }

    /// Attach a detail string (failure cause).
    #[must_use]
    pub fn with_detail(mut self, detail: impl Into<String>) -> Self {
        self.detail = Some(detail.into());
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

/// Port trait for the system above the Fleet (ADR-006 §1.7).
///
/// One implementation per upstream protocol: the shipped Order Simulation
/// server speaks gRPC (`proto/order.proto`), a customer MES might speak REST or
/// OPC-UA. The Fleet programs against this trait and never learns which.
pub trait HostInterfacePort: Send + Sync {
    /// Label for logs and the console's 대조 view (e.g. `"order-sim"`).
    fn host_id(&self) -> &str;

    /// Take every order the upstream has issued since the last poll.
    ///
    /// Drains — an order handed over once is never handed over again. Returning
    /// an empty vec is the normal case (most ticks bring nothing).
    ///
    /// # Errors
    /// Returns [`HostInterfaceError`] if the upstream link cannot be read. The
    /// Fleet logs and retries next tick: a dead upstream must not stop the tick.
    fn poll_orders(&mut self) -> Result<Vec<HostOrder>, HostInterfaceError>;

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

    /// The upstream joins status to its own record by `external_id`, so it has
    /// to survive the round trip verbatim.
    #[test]
    fn report_echoes_the_upstream_identifier() {
        let report = OrderStatusReport::new(
            "MES-1",
            Uuid::new_v4(),
            HostOrderState::Completed,
            12_000,
        );
        assert_eq!(report.external_id, "MES-1");
        assert!(report.detail.is_none());
        assert_eq!(
            report.with_detail("boom").detail.as_deref(),
            Some("boom")
        );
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
    }
}
