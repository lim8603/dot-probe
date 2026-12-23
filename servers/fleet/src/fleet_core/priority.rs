//! How urgent the orders waiting for a robot are: changed by the upstream or a
//! person, and raised by waiting where the site's policy says so. See ADR-114.

use std::cmp::Reverse;

use super::{FleetCore, HashSet, MissionId, OrderId, TaskView, Uuid};
use crate::order::{OrderPriority, OrderSource, PrioritySetBy};

/// Which order a priority change names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OrderKey {
    /// The Probe order id.
    Id(Uuid),
    /// The upstream's own identifier, among the orders that came from `source`:
    /// an upstream reaches no order but its own.
    External {
        /// Who asks.
        source: OrderSource,
        /// The identifier it submitted the order under.
        external_id: String,
    },
}

/// A priority change carried out, or found to be in effect already.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PriorityChange {
    /// The order.
    pub order: Uuid,
    /// What it had.
    pub from: OrderPriority,
    /// What it has now.
    pub to: OrderPriority,
    /// Whether anything changed.
    pub changed: bool,
}

/// Why an order's priority was not changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum PriorityRefusal {
    /// No such order.
    #[error("no such order")]
    Unknown,
    /// Accepted, and still on its way in: the same request does once it is.
    #[error("the order is not taken in yet: send the change again")]
    NotTakenIn,
    /// It has ended.
    #[error("the order has ended")]
    Ended,
    /// A robot has it: its place in the queue is behind it.
    #[error("the order is already assigned to a robot")]
    Assigned,
}

impl FleetCore {
    /// The unfinished orders none of whose work has gone to a robot. One that
    /// names its robot counts until that robot starts.
    ///
    /// Read for all orders at once, as finding one order's missions reads them all.
    fn orders_awaiting_robot(&self) -> HashSet<Uuid> {
        let untouched: HashSet<MissionId> = self
            .missions
            .iter()
            .filter(|m| !m.state().is_terminal() && !Self::under_way(m))
            .map(crate::mission::Mission::id)
            .filter(|id| {
                !self.held.contains_key(id)
                    && (self.named_missions.contains(id) || !self.mission_robot.contains_key(id))
            })
            .collect();
        self.orders
            .records()
            .iter()
            .filter(|r| !r.order().state().is_terminal())
            .filter(|r| {
                !r.missions().is_empty() && r.missions().iter().all(|m| untouched.contains(m))
            })
            .map(|r| r.order().id().as_uuid())
            .collect()
    }

    /// Changes how urgent a waiting order is, for `by`. Asking for the priority
    /// it has is no change and never refused while the order lives, so a request
    /// sent again after its answer was lost is answered as the first was. Over a
    /// level waiting raised it to, it makes the level the asker's own.
    ///
    /// # Errors
    /// See [`PriorityRefusal`].
    pub fn change_priority(
        &mut self,
        key: &OrderKey,
        to: OrderPriority,
        by: PrioritySetBy,
    ) -> Result<PriorityChange, PriorityRefusal> {
        let named = |record: &&crate::order_manager::OrderRecord| match key {
            OrderKey::Id(id) => record.order().id().as_uuid() == *id,
            OrderKey::External {
                source,
                external_id,
            } => record.order().source() == *source && record.external_id() == external_id,
        };
        let live = self
            .orders
            .records()
            .iter()
            .filter(named)
            .find(|r| !r.order().state().is_terminal());
        let Some(record) = live else {
            let waits_to_enter = self
                .restored_intake
                .iter()
                .any(|(source, order)| match key {
                    OrderKey::Id(id) => order.order_id == Some(*id),
                    OrderKey::External {
                        source: asked,
                        external_id,
                    } => source == asked && order.external_id == *external_id,
                });
            return Err(if waits_to_enter {
                PriorityRefusal::NotTakenIn
            } else if self
                .recent
                .iter()
                .chain(self.orders.records())
                .any(|r| named(&r))
            {
                PriorityRefusal::Ended
            } else {
                PriorityRefusal::Unknown
            });
        };
        let id = record.order().id();
        let from = record.order().spec().priority;
        let raised = record.priority_by() == PrioritySetBy::Waiting;
        let mut change = PriorityChange {
            order: id.as_uuid(),
            from,
            to,
            changed: false,
        };
        let waits = self.orders_awaiting_robot().contains(&change.order);
        if from == to && !(raised && waits) {
            return Ok(change);
        }
        if !waits {
            return Err(PriorityRefusal::Assigned);
        }
        change.changed = self.set_priority(id, to, by);
        Ok(change)
    }

    fn set_priority(&mut self, order: OrderId, to: OrderPriority, by: PrioritySetBy) -> bool {
        let now = self.clock_reading();
        self.orders.set_priority(order, to, by, now).is_ok()
    }

    /// Raises by one level each order that has waited for a robot at the level
    /// it has for as long as the site's policy allows. Nothing goes up while the
    /// fleet gives no work out: before the handover or while it stops.
    pub(super) fn raise_waiting_orders(&mut self) {
        let Some(after_ms) = self.site.raise_after_ms else {
            return;
        };
        if self.awaiting_handover || self.stopping {
            return;
        }
        let now_ms = self.clock.sim_time_ms();
        let due: Vec<(OrderId, OrderPriority)> = self
            .orders
            .records()
            .iter()
            .filter(|r| !r.order().state().is_terminal() && r.stood_at_level_ms(now_ms) >= after_ms)
            .map(|r| (r.order().id(), r.order().spec().priority))
            .filter(|(_, priority)| *priority < OrderPriority::Urgent)
            .collect();
        if due.is_empty() {
            return;
        }
        let waiting = self.orders_awaiting_robot();
        for (id, from) in due {
            if !waiting.contains(&id.as_uuid()) {
                continue;
            }
            let to = OrderPriority::from(u32::from(from) + 1);
            if self.set_priority(id, to, PrioritySetBy::Waiting) {
                self.priority_raises.push(PriorityChange {
                    order: id.as_uuid(),
                    from,
                    to,
                    changed: true,
                });
            }
        }
    }

    /// The orders waiting raised since the last call, oldest first.
    pub fn take_priority_raises(&mut self) -> Vec<PriorityChange> {
        std::mem::take(&mut self.priority_raises)
    }

    /// Work bound to its robot in the order it is offered: work under way first,
    /// then the orders that name a robot and wait for it, the most urgent first
    /// and of two alike the one received first.
    pub(super) fn pinned_by_urgency(&self, mut pinned: Vec<TaskView>) -> Vec<TaskView> {
        pinned.sort_by_cached_key(|view| {
            let waits = self
                .mission_of_task(view.task_id)
                .filter(|id| self.named_missions.contains(id))
                .and_then(|id| self.missions.iter().find(|m| m.id() == id))
                .is_some_and(|mission| !Self::under_way(mission));
            waits.then(|| Reverse(self.task_priority(view.task_id)))
        });
        pinned
    }
}

#[cfg(test)]
mod tests;
