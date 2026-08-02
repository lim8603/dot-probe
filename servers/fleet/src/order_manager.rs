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
use crate::ids::{MissionId, OrderId, TaskId};
use crate::mission::{Mission, MissionSpec};
use crate::order::{CancelKind, Order, OrderState, RejectionReason};
use crate::task::{Task, TaskDag};

/// Task type for a transport leg.
const NAVIGATE: &str = "navigate";

/// Turn an upstream order into the missions that carry it out.
///
/// The sequence is variable length and free order (ADR-037) — *load alternates
/// with unload* is not an invariant we may encode. Each step becomes drive-then-
/// act, chained linearly; the drive is skipped when the previous step left the
/// robot there, the act is skipped for `Move`.
///
/// # Errors
/// [`FleetDomainError`] if the DAG constructor rejects the graph.
pub fn plan_missions(order: &Order) -> Result<Vec<Mission>, FleetDomainError> {
    let spec = order.spec();
    let extra = spec.extra_json.as_ref();

    let mut tasks: Vec<Task> = Vec::new();
    let mut previous: Option<TaskId> = None;
    let mut standing_at: Option<String> = None;

    for step in spec.effective_steps() {
        // Two `Pick`s at one node is a station handing over twice, not a robot
        // leaving and coming back.
        if standing_at.as_deref() != Some(step.target.as_str()) {
            let mut nav = Task::new(NAVIGATE)
                .with_target(&step.target)
                .with_capability(capability::NAVIGATION);
            if let Some(dep) = previous {
                nav = nav.with_dependency(dep);
            }
            let nav = with_host_extra(nav, extra);
            previous = Some(nav.id());
            standing_at = Some(step.target.clone());
            tasks.push(nav);
        }

        if let Some(task_type) = step.kind.action_task_type() {
            let mut action = Task::new(task_type).with_target(&step.target);
            if let Some(cap) = step.kind.action_capability() {
                action = action.with_capability(cap);
            }
            if let Some(dep) = previous {
                action = action.with_dependency(dep);
            }
            let action = with_host_extra(action, extra);
            previous = Some(action.id());
            tasks.push(action);
        }
    }

    let dag = TaskDag::new(tasks)?;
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

/// Every task of the order carries the same extras (ADR-036) — an order-level
/// fact does not pick a leg. Per-step extras would be a separate slot.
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
    pub fn cancel(&mut self, order_id: OrderId, kind: CancelKind) -> Result<(), FleetDomainError> {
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

    /// The missions an order was converted into, empty for one not held or not
    /// yet linked.
    ///
    /// The status report reads this so the upstream can ask which legs its
    /// order became (이월 B25) — the mapping already existed here, it just had
    /// no way out.
    #[must_use]
    pub fn missions_of(&self, order_id: OrderId) -> &[MissionId] {
        self.records
            .iter()
            .find(|r| r.order.id() == order_id)
            .map_or(&[], |r| r.missions.as_slice())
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
    use crate::order::{OrderSource, OrderSpec, OrderStep, StepKind};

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
            assert_eq!(
                task.to_task_spec().parameters.get(HOST_EXTRA_KEY),
                Some(&extra),
            );
        }
        assert_eq!(missions[0].spec().source[HOST_EXTRA_KEY], extra);
    }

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

    #[test]
    fn an_order_without_extras_adds_no_key() {
        let missions = plan_missions(&order()).expect("plan");
        for task in missions[0].dag().tasks() {
            assert!(!task.parameters().contains_key(HOST_EXTRA_KEY));
        }
        assert!(missions[0].spec().source.get(HOST_EXTRA_KEY).is_none());
    }

    /// 다중 집하 + 연속 적재 (Master #125). Two picks at one station is a
    /// machine handing over twice — no second drive.
    #[test]
    fn a_dictated_sequence_plans_drive_then_act_and_skips_a_repeat_node() {
        let order = Order::new(
            OrderSource::OrderSimulator,
            OrderSpec::new("P-1", "P-4", "foup").with_steps(vec![
                OrderStep::new(StepKind::Pick, "EQ-A"),
                OrderStep::new(StepKind::Pick, "EQ-A"),
                OrderStep::new(StepKind::Pick, "EQ-B"),
                OrderStep::new(StepKind::Drop, "P-4"),
            ]),
        );
        let missions = plan_missions(&order).expect("plan");
        let tasks = missions[0].dag().tasks();

        let shape: Vec<(&str, Option<&str>)> =
            tasks.iter().map(|t| (t.task_type(), t.target())).collect();
        assert_eq!(
            shape,
            [
                ("navigate", Some("EQ-A")),
                ("pick", Some("EQ-A")),
                ("pick", Some("EQ-A")),
                ("navigate", Some("EQ-B")),
                ("pick", Some("EQ-B")),
                ("navigate", Some("P-4")),
                ("drop", Some("P-4")),
            ],
        );
        assert!(
            tasks[1]
                .required_capabilities()
                .iter()
                .any(|c| c.as_str() == capability::LOAD_HANDLING)
        );
    }

    /// Mode A must stay byte-identical: its default sequence is two `Move`s.
    #[test]
    fn an_order_without_steps_still_plans_two_navigate_legs() {
        let missions = plan_missions(&order()).expect("plan");
        let tasks = missions[0].dag().tasks();
        assert_eq!(tasks.len(), 2);
        assert!(tasks.iter().all(|t| t.task_type() == "navigate"));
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
