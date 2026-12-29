//! How urgent the orders waiting for a robot are: changed by the upstream or a
//! person, and raised by waiting where the site's policy says so. See ADR-114.

use std::cmp::Reverse;

use super::{
    FleetCore, HashMap, HashSet, Mission, MissionId, OrderId, OrderRecord, Task, TaskView, Uuid,
};
use crate::order::{OrderPriority, OrderSource, PrioritySetBy};

/// Which order a change names.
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

/// Why no order under way answers to a key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum OrderAbsent {
    /// No such order.
    Unknown,
    /// Accepted, and still on its way in.
    NotTakenIn,
    /// It has ended.
    Ended,
}

impl From<OrderAbsent> for PriorityRefusal {
    fn from(absent: OrderAbsent) -> Self {
        match absent {
            OrderAbsent::Unknown => Self::Unknown,
            OrderAbsent::NotTakenIn => Self::NotTakenIn,
            OrderAbsent::Ended => Self::Ended,
        }
    }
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
            .filter(|m| self.awaits_robot(m))
            .map(Mission::id)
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

    /// Whether nothing of `mission` has gone to a robot, and none was chosen for it but by its
    /// order. A dispatch the robot has yet to answer has gone out, and so has a drive taken
    /// back to go another way: the mission stays with its robot. Work offered anew, as that of
    /// a robot taken off the roster, waits again. Held work waits for a person, and work being
    /// cancelled for nobody.
    ///
    /// The one judgement of it: what the console counts as unassigned is what takes another
    /// priority.
    #[must_use]
    pub fn awaits_robot(&self, mission: &Mission) -> bool {
        let id = mission.id();
        if mission.state().is_terminal()
            || self.held.contains_key(&id)
            || self.withdrawn.contains_key(&id)
        {
            return false;
        }
        if self.named_missions.contains(&id) {
            return self.nothing_sent(mission);
        }
        !Self::under_way(mission)
            && !self.mission_robot.contains_key(&id)
            && !mission.dag().tasks().iter().any(|t| self.answer_due(t))
    }

    /// Whether `task` was sent and no answer to that has settled whether its robot has it.
    pub(super) fn answer_due(&self, task: &Task) -> bool {
        let task = task.id().as_uuid();
        self.unanswered.contains_key(&task) || self.awaited_answers.contains_key(&task)
    }

    /// Whether no task of `mission` ever went out to a robot. A dispatch whose answer is yet
    /// to come, or was lost, went out: the robot may have it. One the robot refused did not.
    /// Asked of a mission that is ending too, before its tasks are cancelled.
    pub(super) fn nothing_sent(&self, mission: &Mission) -> bool {
        let mut tasks = mission.dag().tasks().iter();
        tasks.all(|t| !t.went_out() && !self.answer_due(t))
    }

    /// The dispatches sent and not yet answered, whose tasks still read pending, each
    /// with the robot it went to.
    pub fn set_awaited_answers(&mut self, sent: HashMap<Uuid, Uuid>) {
        self.awaited_answers = sent;
    }

    /// The order under way that `key` names.
    pub(super) fn live_order(&self, key: &OrderKey) -> Result<&OrderRecord, OrderAbsent> {
        let named = |record: &&OrderRecord| match key {
            OrderKey::Id(id) => record.order().id().as_uuid() == *id,
            OrderKey::External {
                source,
                external_id,
            } => record.order().source() == *source && record.external_id() == external_id,
        };
        let mut live = self.orders.records().iter().filter(named);
        if let Some(record) = live.find(|r| !r.order().state().is_terminal()) {
            return Ok(record);
        }
        let mut entering = self.restored_intake.iter();
        let waits_to_enter = entering.any(|(source, order)| match key {
            OrderKey::Id(id) => order.order_id == Some(*id),
            OrderKey::External {
                source: asked,
                external_id,
            } => source == asked && order.external_id == *external_id,
        });
        let mut held = self.recent.iter().chain(self.orders.records());
        Err(if waits_to_enter {
            OrderAbsent::NotTakenIn
        } else if held.any(|r| named(&r)) {
            OrderAbsent::Ended
        } else {
            OrderAbsent::Unknown
        })
    }

    /// Changes how urgent a waiting order is, for `by`. Asking for the priority
    /// it has is no change and never refused while the order lives, so a request
    /// sent again after its answer was lost is answered as the first was. Over a
    /// level waiting raised it to, it makes the level the asker's own.
    ///
    /// `request` names the request, if anything does. One carried out before is
    /// not carried out again: what changed since stands.
    ///
    /// # Errors
    /// See [`PriorityRefusal`].
    pub fn change_priority(
        &mut self,
        key: &OrderKey,
        to: OrderPriority,
        by: PrioritySetBy,
        request: Option<&str>,
    ) -> Result<PriorityChange, PriorityRefusal> {
        let record = self.live_order(key)?;
        let id = record.order().id();
        let from = record.order().spec().priority;
        let raised = record.priority_by() == PrioritySetBy::Waiting;
        let mut change = PriorityChange {
            order: id.as_uuid(),
            from,
            to,
            changed: false,
        };
        if request.is_some_and(|request| record.carried_out(request)) {
            change.to = from;
            return Ok(change);
        }
        let waits = self.orders_awaiting_robot().contains(&change.order);
        if from != to || (raised && waits) {
            if !waits {
                return Err(PriorityRefusal::Assigned);
            }
            let now = self.clock_reading();
            change.changed = self.orders.set_priority(id, to, by, now).is_ok();
        }
        if let Some(request) = request {
            self.orders.note_request(id, request);
        }
        Ok(change)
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
        let due: Vec<(usize, OrderId, OrderPriority)> = self
            .orders
            .records()
            .iter()
            .enumerate()
            .filter(|(_, r)| {
                !r.order().state().is_terminal() && r.stood_at_level_ms(now_ms) >= after_ms
            })
            .map(|(place, r)| (place, r.order().id(), r.order().spec().priority))
            .filter(|(_, _, priority)| *priority < OrderPriority::Urgent)
            .collect();
        if due.is_empty() {
            return;
        }
        let waiting = self.orders_awaiting_robot();
        let now = self.clock_reading();
        for (place, id, from) in due {
            if !waiting.contains(&id.as_uuid()) {
                continue;
            }
            let to = OrderPriority::from(u32::from(from) + 1);
            self.orders
                .set_priority_at(place, to, PrioritySetBy::Waiting, now);
            self.priority_raises.push(PriorityChange {
                order: id.as_uuid(),
                from,
                to,
                changed: true,
            });
        }
    }

    /// Raise orders after `ms` of waiting, finer than a policy says it.
    #[cfg(test)]
    pub(crate) fn raise_after_ms(&mut self, ms: u64) {
        self.site.raise_after_ms = Some(ms);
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
                .and_then(|id| self.missions.of_id(id))
                .is_some_and(|mission| self.awaits_robot(mission));
            waits.then(|| Reverse(self.task_priority(view.task_id)))
        });
        pinned
    }
}

#[cfg(test)]
mod tests;
