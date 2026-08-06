//! In-process intake buffer between an inbound adapter and the Fleet tick
//! (TASK-066 ①).
//!
//! The upstream system *calls us* (gRPC `OrderService`, or REST for a customer
//! MES), but [`HostInterfacePort`] is a **pull** contract — the Fleet drains it
//! on its own tick so the arrival instant is the Fleet's clock reading, not the
//! caller's (#122: 내 시스템이 측정한 시간이 권위). [`QueuedHost`] is the seam
//! between those two directions: the handler pushes, the tick pulls.
//!
//! It also holds the last status the Fleet reported per order, which is what
//! answers `GetOrderStatus` — without it the upstream could submit but never
//! learn what happened, and the 대조 view would have nothing to compare.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use probe_host_interface::{
    HostInterfaceError, HostInterfacePort, HostOrder, HostSystem, OrderStatusReport,
};
use tokio::sync::broadcast;

/// How many reports a subscriber may fall behind before it is told it lagged.
///
/// Lagging is recoverable here and that is why the buffer can be modest: a
/// subscriber that misses updates re-reads the current status, and the *latest*
/// status is the whole truth for an order. Growing this only delays the same
/// recovery.
const STATUS_BUFFER: usize = 256;

/// Shared intake buffer. Cheap to clone — every clone shares one queue.
#[derive(Clone)]
pub struct QueuedHost {
    host_id: String,
    /// Who this queue speaks for — declared once at construction, stamped on
    /// every order drained from it.
    system: HostSystem,
    inner: Arc<Mutex<State>>,
    /// Fan-out of every status the Fleet reports, for `StreamOrderStatus`.
    /// Independent of `State` so a subscriber never holds the intake lock.
    status_tx: broadcast::Sender<OrderStatusReport>,
}

#[derive(Default)]
struct State {
    pending: Vec<HostOrder>,
    /// Withdrawals handed in, waiting for the tick to act on them (ADR-034).
    cancelling: Vec<String>,
    /// Latest reported status per upstream identifier.
    status: HashMap<String, OrderStatusReport>,
    /// How many orders were handed in — the upstream-side count the 대조 view
    /// checks the Fleet's own against.
    submitted: u64,
}

impl QueuedHost {
    /// An empty buffer labelled `host_id`, speaking for `system`.
    ///
    /// `system` is a parameter rather than a constant because this queue is not
    /// order-sim's alone — any inbound adapter that wants the Fleet to drain it
    /// on the tick pushes here. Whoever stands one up says who it speaks for,
    /// and that declaration is what the ledger stamps on the orders (#140).
    #[must_use]
    pub fn new(host_id: impl Into<String>, system: HostSystem) -> Self {
        Self {
            host_id: host_id.into(),
            system,
            inner: Arc::new(Mutex::new(State::default())),
            status_tx: broadcast::channel(STATUS_BUFFER).0,
        }
    }

    /// Hand an order in (called by the inbound adapter).
    pub fn submit(&self, order: HostOrder) {
        let mut state = self.lock();
        state.submitted += 1;
        state.pending.push(order);
    }

    /// Hand a withdrawal in (called by the inbound adapter).
    ///
    /// Not counted: a cancellation is not a publication, and folding it into
    /// `submitted` would make the 대조 view's two sides disagree by design.
    pub fn cancel(&self, external_id: impl Into<String>) {
        self.lock().cancelling.push(external_id.into());
    }

    /// The latest status the Fleet reported for `external_id`, if any.
    #[must_use]
    pub fn status_of(&self, external_id: &str) -> Option<OrderStatusReport> {
        self.lock().status.get(external_id).cloned()
    }

    /// Every status the Fleet reports from now on.
    ///
    /// Live only — a subscriber that also needs where things stand *now* reads
    /// [`Self::status_snapshot`] first. Keeping the two apart means the stream
    /// never has to decide how much history it owes a newcomer.
    #[must_use]
    pub fn subscribe_status(&self) -> broadcast::Receiver<OrderStatusReport> {
        self.status_tx.subscribe()
    }

    /// The latest status of every order the Fleet has reported on.
    ///
    /// This is what makes a lagged subscriber recoverable: the latest report per
    /// order is the whole truth about it, so re-reading beats replaying.
    #[must_use]
    pub fn status_snapshot(&self) -> Vec<OrderStatusReport> {
        self.lock().status.values().cloned().collect()
    }

    /// How many orders have been handed in, and how many are still waiting for
    /// the next tick to take them.
    #[must_use]
    pub fn counts(&self) -> (u64, usize) {
        let state = self.lock();
        (state.submitted, state.pending.len())
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, State> {
        self.inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

impl std::fmt::Debug for QueuedHost {
    /// Counts rather than the queue contents — a shared buffer printed in full
    /// would dump every pending order into a log line.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let (submitted, pending) = self.counts();
        f.debug_struct("QueuedHost")
            .field("host_id", &self.host_id)
            .field("submitted", &submitted)
            .field("pending", &pending)
            .finish_non_exhaustive()
    }
}

impl HostInterfacePort for QueuedHost {
    fn host_id(&self) -> &str {
        &self.host_id
    }

    fn system(&self) -> HostSystem {
        self.system
    }

    fn poll_orders(&mut self) -> Result<Vec<HostOrder>, HostInterfaceError> {
        Ok(std::mem::take(&mut self.lock().pending))
    }

    fn poll_cancellations(&mut self) -> Result<Vec<String>, HostInterfaceError> {
        Ok(std::mem::take(&mut self.lock().cancelling))
    }

    fn report_status(&mut self, report: &OrderStatusReport) -> Result<(), HostInterfaceError> {
        self.lock()
            .status
            .insert(report.external_id.clone(), report.clone());
        // The map is written before the fan-out, so a subscriber woken by this
        // send and reading the snapshot cannot see an older answer than the one
        // that woke it. `send` fails only when nobody is listening, which is the
        // normal state — the tick must not care whether anyone is watching.
        let _ = self.status_tx.send(report.clone());
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use probe_host_interface::HostOrderState;
    use uuid::Uuid;

    fn order(id: &str) -> HostOrder {
        HostOrder::new(id, "P-1", "P-4", "tote")
    }

    #[test]
    fn a_submitted_order_is_handed_over_once() {
        let host = QueuedHost::new("order-sim", HostSystem::Simulator);
        host.submit(order("O-1"));
        let mut port = host.clone();
        assert_eq!(port.poll_orders().expect("poll").len(), 1);
        assert!(port.poll_orders().expect("poll").is_empty());
    }

    /// Every clone shares one queue — the handler and the tick hold different
    /// clones and must see the same orders.
    #[test]
    fn clones_share_the_queue() {
        let host = QueuedHost::new("order-sim", HostSystem::Simulator);
        let mut port = host.clone();
        host.submit(order("O-1"));
        assert_eq!(port.poll_orders().expect("poll").len(), 1);
    }

    #[test]
    fn status_is_readable_by_the_upstream_identifier() {
        let host = QueuedHost::new("order-sim", HostSystem::Simulator);
        let mut port = host.clone();
        assert!(host.status_of("O-1").is_none());

        port.report_status(&OrderStatusReport::new(
            "O-1",
            Uuid::new_v4(),
            HostOrderState::Processing,
            200,
        ))
        .expect("report");
        let seen = host.status_of("O-1").expect("status");
        assert_eq!(seen.state, HostOrderState::Processing);

        // A later report replaces the earlier one — the upstream asks "where is
        // it now", not "where has it been".
        port.report_status(&OrderStatusReport::new(
            "O-1",
            seen.order_id,
            HostOrderState::Completed,
            900,
        ))
        .expect("report");
        assert_eq!(
            host.status_of("O-1").expect("status").state,
            HostOrderState::Completed
        );
    }

    /// Withdrawals drain like orders do — the tick takes each one once.
    #[test]
    fn a_cancellation_is_handed_over_once() {
        let host = QueuedHost::new("order-sim", HostSystem::Simulator);
        host.cancel("O-1");
        let mut port = host.clone();
        assert_eq!(port.poll_cancellations().expect("poll"), vec!["O-1"]);
        assert!(port.poll_cancellations().expect("poll").is_empty());
    }

    /// A cancellation is not a publication: counting it would make the two
    /// sides of the 대조 view disagree by construction.
    #[test]
    fn cancelling_does_not_move_the_submitted_count() {
        let host = QueuedHost::new("order-sim", HostSystem::Simulator);
        host.submit(order("O-1"));
        host.cancel("O-1");
        assert_eq!(host.counts(), (1, 1));
    }

    #[test]
    fn counts_track_handed_in_and_still_waiting() {
        let host = QueuedHost::new("order-sim", HostSystem::Simulator);
        host.submit(order("O-1"));
        host.submit(order("O-2"));
        assert_eq!(host.counts(), (2, 2));
        let mut port = host.clone();
        port.poll_orders().expect("poll");
        // Submitted is cumulative; pending is what the next tick would take.
        assert_eq!(host.counts(), (2, 0));
    }
}
