//! Order aggregate — an external command from an upstream system or the Order
//! Simulation server. Conversion to missions lives in
//! [`order_manager`](crate::order_manager).

use serde::{Deserialize, Serialize};

use crate::error::FleetDomainError;
use crate::ids::OrderId;

/// Origin of an [`Order`].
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

/// Lifecycle state of an [`Order`] (`domain_model` Aggregate: Order).
///
/// ```text
/// Received -> Processing -> Completed
///                        -> PartiallyCompleted
///                        -> Failed
/// ```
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
}

impl OrderState {
    /// Whether no further transition is possible from this state.
    #[must_use]
    pub fn is_terminal(self) -> bool {
        matches!(
            self,
            Self::Completed | Self::PartiallyCompleted | Self::Failed
        )
    }

    /// Whether `to` is a legal next state from `self`.
    #[must_use]
    pub fn can_transition_to(self, to: Self) -> bool {
        matches!(
            (self, to),
            (Self::Received, Self::Processing)
                | (
                    Self::Processing,
                    Self::Completed | Self::PartiallyCompleted | Self::Failed
                )
        )
    }
}

/// What the upstream system asked for: origin, destination, payload, priority.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OrderSpec {
    /// Source location identifier.
    pub origin: String,
    /// Destination location identifier.
    pub destination: String,
    /// Payload type identifier.
    pub payload_type: String,
    /// Priority — higher values are more urgent.
    pub priority: u32,
}

impl OrderSpec {
    /// A spec with priority `0` (lowest).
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
        }
    }

    /// Set the priority (higher = more urgent).
    #[must_use]
    pub fn with_priority(mut self, priority: u32) -> Self {
        self.priority = priority;
        self
    }
}

/// Aggregate root for an upstream command. Conversion to missions belongs to
/// [`order_manager`](crate::order_manager), not here — the order says *what*
/// the upstream wants, never *how* (ADR-021: `Order` is a thin trigger).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Order {
    id: OrderId,
    source: OrderSource,
    spec: OrderSpec,
    state: OrderState,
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
}
