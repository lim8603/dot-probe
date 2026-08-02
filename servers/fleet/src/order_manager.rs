//! Order → Mission conversion and order lifecycle bookkeeping (TASK-066 ①).
//!
//! [`order.rs`](crate::order) said conversion was "the Order Adapter's
//! responsibility (not modelled here)". This module is that adapter: it turns
//! an upstream [`Order`] into the missions that carry it out, remembers which
//! missions belong to which order, and resolves the order when the last of them
//! finishes.
//!
//! # Why `Vec<Mission>` and not one
//!
//! [`plan_missions`] returns a vector even though 발행 모드 A produces exactly
//! one. Order:Mission is 1:N in the domain — a single upstream order can fan
//! out to independent transports (UC-D1), and a cooperative carry of one large
//! payload is several robot-missions under one order (UC-D2). Cardinality is a
//! property of the interface, not a scope decision, so the signature carries it
//! from the start while the first implementation returns one element
//! (ADR-021 §5(c): 포괄 모델 ≠ 포괄 구현).

use probe_fleet_interface::{HOST_EXTRA_KEY, capability};

use crate::error::FleetDomainError;
use crate::ids::{MissionId, OrderId};
use crate::mission::{Mission, MissionSpec};
use crate::order::{CancelKind, Order, OrderState, RejectionReason};
use crate::task::{Task, TaskDag};

/// Task type for a transport leg.
const NAVIGATE: &str = "navigate";

/// Turn an upstream order into the missions that carry it out.
///
/// **발행 모드 A (순수 이송)** — two chained legs: drive to the pickup, then
/// drive to the drop-off. Two tasks rather than one because the origin is not
/// decoration: a transport that teleports to the destination is not a transport,
/// and the console would draw a route that never visits the pickup.
///
/// # Errors
/// [`FleetDomainError`] if the task graph is rejected (it cannot be — two
/// linearly dependent tasks form no cycle — but the DAG constructor is the
/// single authority on that and we do not bypass it).
pub fn plan_missions(order: &Order) -> Result<Vec<Mission>, FleetDomainError> {
    let spec = order.spec();
    let pickup = with_host_extra(
        Task::new(NAVIGATE)
            .with_target(&spec.origin)
            .with_capability(capability::NAVIGATION),
        spec.extra_json.as_ref(),
    );
    let dropoff = with_host_extra(
        Task::new(NAVIGATE)
            .with_target(&spec.destination)
            .with_capability(capability::NAVIGATION)
            .with_dependency(pickup.id()),
        spec.extra_json.as_ref(),
    );

    let dag = TaskDag::new(vec![pickup, dropoff])?;
    let name = format!(
        "{} {} → {}",
        spec.payload_type, spec.origin, spec.destination
    );
    // The source order rides in the mission spec so anything reading a mission
    // in isolation can still name the order it serves.
    let mut source = serde_json::json!({
        "order_id": order.id().to_string(),
        "origin": spec.origin,
        "destination": spec.destination,
        "payload_type": spec.payload_type,
        "priority": spec.priority,
    });
    if let (Some(extra), Some(map)) = (spec.extra_json.as_ref(), source.as_object_mut()) {
        map.insert(HOST_EXTRA_KEY.to_string(), extra.clone());
    }
    Ok(vec![Mission::new(
        MissionSpec::new(name).with_source(source),
        dag,
    )])
}

/// Put the upstream's extra data on a task, if there is any (ADR-036).
///
/// **Every** task of the order gets the same document. The extra is an
/// order-level fact, so it does not pick a leg: a lift height the upstream sent
/// is as true at the pickup as at the drop-off, and a robot that only saw it on
/// one leg would have to remember it across a dispatch it may not have made.
/// Per-leg extras are a different slot and arrive with variable-length job
/// sequences (발행 모드 B/C).
fn with_host_extra(task: Task, extra: Option<&serde_json::Value>) -> Task {
    match extra {
        Some(value) => task.with_param(HOST_EXTRA_KEY, value.clone()),
        None => task,
    }
}

/// One order the fleet is carrying, plus the missions doing it.
#[derive(Debug, Clone)]
pub struct OrderRecord {
    order: Order,
    external_id: String,
    missions: Vec<MissionId>,
    finished: usize,
    failed: usize,
}

impl OrderRecord {
    /// The order aggregate.
    #[must_use]
    pub fn order(&self) -> &Order {
        &self.order
    }

    /// The upstream system's own identifier.
    #[must_use]
    pub fn external_id(&self) -> &str {
        &self.external_id
    }

    /// Missions this order was converted into.
    #[must_use]
    pub fn missions(&self) -> &[MissionId] {
        &self.missions
    }
}

/// What resolving an order produced, for the caller to emit and report upstream.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OrderOutcome {
    /// The order that resolved.
    pub order_id: OrderId,
    /// The upstream system's identifier for it.
    pub external_id: String,
    /// Terminal state reached.
    pub state: OrderState,
}

/// Orders the fleet has accepted, and their link to missions.
#[derive(Debug, Clone, Default)]
pub struct OrderManager {
    records: Vec<OrderRecord>,
}

impl OrderManager {
    /// An empty manager.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Accept an order in its `Received` state.
    pub fn accept(&mut self, order: Order, external_id: impl Into<String>) {
        self.records.push(OrderRecord {
            order,
            external_id: external_id.into(),
            missions: Vec::new(),
            finished: 0,
            failed: 0,
        });
    }

    /// Link the missions an order was converted into and move it to
    /// `Processing`.
    ///
    /// # Errors
    /// [`FleetDomainError::OrderNotFound`] if no such order is held, or
    /// [`FleetDomainError::InvalidOrderTransition`] if it is not `Received`.
    pub fn link(
        &mut self,
        order_id: OrderId,
        missions: Vec<MissionId>,
    ) -> Result<(), FleetDomainError> {
        let record = self.record_mut(order_id)?;
        record.order.process()?;
        record.missions = missions;
        Ok(())
    }

    /// Refuse an order the fleet decided not to take (ADR-034).
    ///
    /// # Errors
    /// [`FleetDomainError::OrderNotFound`] if no such order is held, or
    /// [`FleetDomainError::InvalidOrderTransition`] if it is not `Received`.
    pub fn reject(
        &mut self,
        order_id: OrderId,
        reason: RejectionReason,
    ) -> Result<(), FleetDomainError> {
        self.record_mut(order_id)?.order.reject(reason)
    }

    /// Withdraw an order at the upstream's request.
    ///
    /// # Errors
    /// [`FleetDomainError::OrderNotFound`] if no such order is held, or
    /// [`FleetDomainError::InvalidOrderTransition`] if it is already terminal.
    pub fn cancel(
        &mut self,
        order_id: OrderId,
        kind: CancelKind,
    ) -> Result<(), FleetDomainError> {
        self.record_mut(order_id)?.order.cancel(kind)
    }

    /// Whether an order with this upstream identifier was **taken**.
    ///
    /// Refused orders do not count: the fleet never took ownership, so the
    /// upstream re-issuing that identifier is a fresh request, not a duplicate.
    #[must_use]
    pub fn holds(&self, external_id: &str) -> bool {
        self.records
            .iter()
            .any(|r| r.external_id == external_id && r.order.state() != OrderState::Rejected)
    }

    /// How many held orders have not reached a terminal state.
    #[must_use]
    pub fn live_count(&self) -> usize {
        self.records
            .iter()
            .filter(|r| !r.order.state().is_terminal())
            .count()
    }

    fn record_mut(&mut self, order_id: OrderId) -> Result<&mut OrderRecord, FleetDomainError> {
        self.records
            .iter_mut()
            .find(|r| r.order.id() == order_id)
            .ok_or(FleetDomainError::OrderNotFound(order_id))
    }

    /// Record that a linked mission reached a terminal state.
    ///
    /// Returns the [`OrderOutcome`] when this was the **last** outstanding
    /// mission of its order — that is the instant the order resolves. `None` for
    /// a mission that belongs to no order, or whose siblings are still running.
    pub fn note_mission_finished(
        &mut self,
        mission_id: MissionId,
        ok: bool,
    ) -> Option<OrderOutcome> {
        let record = self
            .records
            .iter_mut()
            .find(|r| !r.order.state().is_terminal() && r.missions.contains(&mission_id))?;
        record.finished += 1;
        if !ok {
            record.failed += 1;
        }
        if record.finished < record.missions.len() {
            return None;
        }

        // All missions resolved. Every one failed → the order failed; a mix →
        // partial. The distinction matters upstream: nothing moved vs. some of
        // it did, and the payload of the rest is somewhere.
        let outcome = if record.failed == 0 {
            record.order.complete()
        } else if record.failed == record.missions.len() {
            record.order.fail()
        } else {
            record.order.partially_complete()
        };
        outcome.ok()?;

        Some(OrderOutcome {
            order_id: record.order.id(),
            external_id: record.external_id.clone(),
            state: record.order.state(),
        })
    }

    /// Every order held, oldest first (terminal ones included).
    #[must_use]
    pub fn records(&self) -> &[OrderRecord] {
        &self.records
    }

    /// Drop terminal orders older than the newest `keep` of them.
    ///
    /// The fanout only shows live orders, but a finished order must linger long
    /// enough for the console to see it resolve — dropping it the same tick it
    /// completes makes the row vanish before the operator reads why. Retention
    /// is by count, not by time, so a paused clock cannot strand them.
    pub fn retain_recent_terminal(&mut self, keep: usize) {
        let terminal = self
            .records
            .iter()
            .filter(|r| r.order.state().is_terminal())
            .count();
        if terminal <= keep {
            return;
        }
        let mut drop_count = terminal - keep;
        self.records.retain(|r| {
            if drop_count > 0 && r.order.state().is_terminal() {
                drop_count -= 1;
                false
            } else {
                true
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::order::{OrderSource, OrderSpec};

    fn order() -> Order {
        Order::new(
            OrderSource::OrderSimulator,
            OrderSpec::new("P-1", "P-4", "tote").with_priority(2),
        )
    }

    /// 발행 모드 A is a *transport*: the pickup is a real stop, and the drop-off
    /// must wait for it. One task would silently teleport past the origin.
    #[test]
    fn mode_a_plans_pickup_then_dropoff() {
        let order = order();
        let missions = plan_missions(&order).expect("plan");
        assert_eq!(missions.len(), 1);

        let tasks = missions[0].dag().tasks();
        assert_eq!(tasks.len(), 2);
        assert_eq!(tasks[0].target(), Some("P-1"));
        assert_eq!(tasks[1].target(), Some("P-4"));
        assert!(tasks[0].dependencies().is_empty());
        assert_eq!(tasks[1].dependencies(), &[tasks[0].id()]);
    }

    /// The extra has to reach **every** leg: a document dropped on one of them
    /// is a robot that never learns the height it was told to lift to.
    #[test]
    fn every_leg_carries_the_upstream_extra_data() {
        let extra = serde_json::json!({"lift": {"height_mm": 350}});
        let order = Order::new(
            OrderSource::OrderSimulator,
            OrderSpec::new("P-1", "P-4", "tote").with_extra_json(Some(extra.clone())),
        );
        let missions = plan_missions(&order).expect("plan");

        let tasks = missions[0].dag().tasks();
        assert_eq!(tasks.len(), 2);
        for task in tasks {
            assert_eq!(
                task.parameters().get(HOST_EXTRA_KEY),
                Some(&extra),
                "leg {:?} lost the upstream extra",
                task.target(),
            );
            // And it survives the dispatch DTO — that hop is where the robot
            // actually reads it.
            assert_eq!(
                task.to_task_spec().parameters.get(HOST_EXTRA_KEY),
                Some(&extra),
            );
        }
        assert_eq!(missions[0].spec().source[HOST_EXTRA_KEY], extra);
    }

    /// The upstream does not know our key list, so its keys must not be able to
    /// reach the ones we authored — `target_x` here would move the robot.
    #[test]
    fn upstream_keys_cannot_collide_with_ours() {
        let order = Order::new(
            OrderSource::OrderSimulator,
            OrderSpec::new("P-1", "P-4", "tote")
                .with_extra_json(Some(serde_json::json!({"target_x": 999.0}))),
        );
        let missions = plan_missions(&order).expect("plan");
        let params = missions[0].dag().tasks()[0].parameters();

        assert!(
            !params.contains_key("target_x"),
            "an upstream key leaked into our parameter namespace",
        );
        assert_eq!(params[HOST_EXTRA_KEY]["target_x"], serde_json::json!(999.0));
    }

    /// Absence stays absence — an order without extras must not grow an empty
    /// key that adapters then have to special-case.
    #[test]
    fn an_order_without_extras_adds_no_key() {
        let missions = plan_missions(&order()).expect("plan");
        for task in missions[0].dag().tasks() {
            assert!(!task.parameters().contains_key(HOST_EXTRA_KEY));
        }
        assert!(missions[0].spec().source.get(HOST_EXTRA_KEY).is_none());
    }

    #[test]
    fn planned_mission_names_the_order_it_serves() {
        let order = order();
        let missions = plan_missions(&order).expect("plan");
        assert_eq!(missions[0].spec().name, "tote P-1 → P-4");
        assert_eq!(
            missions[0].spec().source["order_id"],
            serde_json::json!(order.id().to_string())
        );
    }

    #[test]
    fn linking_moves_the_order_to_processing() {
        let mut manager = OrderManager::new();
        let order = order();
        let id = order.id();
        manager.accept(order, "MES-1");
        assert_eq!(manager.records()[0].order().state(), OrderState::Received);

        manager.link(id, vec![MissionId::new()]).expect("link");
        assert_eq!(manager.records()[0].order().state(), OrderState::Processing);
    }

    /// The error names the id that was asked for — a bare "not found" makes a
    /// mis-routed report impossible to trace back to its order.
    #[test]
    fn linking_an_unknown_order_names_the_id() {
        let mut manager = OrderManager::new();
        let missing = OrderId::new();
        assert_eq!(
            manager.link(missing, vec![]).unwrap_err(),
            FleetDomainError::OrderNotFound(missing),
        );
    }

    #[test]
    fn order_completes_only_when_its_last_mission_does() {
        let mut manager = OrderManager::new();
        let order = order();
        let id = order.id();
        let (m1, m2) = (MissionId::new(), MissionId::new());
        manager.accept(order, "MES-1");
        manager.link(id, vec![m1, m2]).expect("link");

        assert!(manager.note_mission_finished(m1, true).is_none());
        let outcome = manager.note_mission_finished(m2, true).expect("resolved");
        assert_eq!(outcome.order_id, id);
        assert_eq!(outcome.external_id, "MES-1");
        assert_eq!(outcome.state, OrderState::Completed);
    }

    /// A mix is neither success nor failure upstream: some of the payload moved
    /// and the rest is somewhere. `PartiallyCompleted` exists for exactly this.
    #[test]
    fn mixed_mission_outcomes_partially_complete_the_order() {
        let mut manager = OrderManager::new();
        let order = order();
        let id = order.id();
        let (m1, m2) = (MissionId::new(), MissionId::new());
        manager.accept(order, "MES-1");
        manager.link(id, vec![m1, m2]).expect("link");

        manager.note_mission_finished(m1, true);
        let outcome = manager.note_mission_finished(m2, false).expect("resolved");
        assert_eq!(outcome.state, OrderState::PartiallyCompleted);
    }

    #[test]
    fn all_missions_failing_fails_the_order() {
        let mut manager = OrderManager::new();
        let order = order();
        let id = order.id();
        let m1 = MissionId::new();
        manager.accept(order, "MES-1");
        manager.link(id, vec![m1]).expect("link");

        let outcome = manager.note_mission_finished(m1, false).expect("resolved");
        assert_eq!(outcome.state, OrderState::Failed);
    }

    #[test]
    fn a_mission_of_no_order_resolves_nothing() {
        let mut manager = OrderManager::new();
        assert!(
            manager
                .note_mission_finished(MissionId::new(), true)
                .is_none()
        );
    }

    /// A resolved order must not resolve twice — a late duplicate event would
    /// otherwise emit a second `OrderCompleted` and double the upstream's count.
    #[test]
    fn a_resolved_order_ignores_further_mission_events() {
        let mut manager = OrderManager::new();
        let order = order();
        let id = order.id();
        let m1 = MissionId::new();
        manager.accept(order, "MES-1");
        manager.link(id, vec![m1]).expect("link");

        assert!(manager.note_mission_finished(m1, true).is_some());
        assert!(manager.note_mission_finished(m1, true).is_none());
    }

    #[test]
    fn retention_keeps_live_orders_and_the_newest_terminal_ones() {
        let mut manager = OrderManager::new();
        let mut terminal = Vec::new();
        for _ in 0..4 {
            let order = order();
            let id = order.id();
            let m = MissionId::new();
            manager.accept(order, "MES");
            manager.link(id, vec![m]).expect("link");
            manager.note_mission_finished(m, true);
            terminal.push(id);
        }
        let live = order();
        let live_id = live.id();
        manager.accept(live, "MES");

        manager.retain_recent_terminal(2);
        let kept: Vec<OrderId> = manager.records().iter().map(|r| r.order().id()).collect();
        assert_eq!(kept.len(), 3);
        assert!(kept.contains(&live_id));
        // The two dropped are the oldest terminal ones.
        assert!(!kept.contains(&terminal[0]));
        assert!(!kept.contains(&terminal[1]));
        assert!(kept.contains(&terminal[2]));
        assert!(kept.contains(&terminal[3]));
    }
}
