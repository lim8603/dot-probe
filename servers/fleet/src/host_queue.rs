//! In-process intake buffer between an inbound adapter and the Fleet tick.
//!
//! The upstream system *calls us* (gRPC `OrderService`, or REST for a customer
//! MES), but [`HostInterfacePort`] is a **pull** contract — the Fleet drains it
//! on its own tick so the arrival instant is the Fleet's clock reading, not the
//! caller's: the time our own system measured is the authority. [`QueuedHost`]
//! is the seam between those two directions: the handler pushes, the tick pulls.
//!
//! It also holds the last status the Fleet reported per order, which is what
//! answers `GetOrderStatus` — without it the upstream could submit but never
//! learn what happened, and the reconciliation view would have nothing to compare.
//! Every unfinished order stays; of the finished ones only the newest
//! [`FINISHED_KEPT`] do. With a ledger, older ones are answered from there
//! (ADR-077 ⑧).

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::{Arc, Mutex};

use probe_host_interface::{
    HostInterfaceError, HostInterfacePort, HostOrder, HostSystem, HostWithdrawal, OrderStatusReport,
};
use tokio::sync::broadcast;

/// How many reports a subscriber may fall behind before it is told it lagged.
///
/// Lagging is recoverable here and that is why the buffer can be modest: a
/// subscriber that misses updates re-reads the current status, and the *latest*
/// status is the whole truth for an order. Growing this only delays the same
/// recovery.
const STATUS_BUFFER: usize = 256;

/// How many finished orders keep their status here.
///
/// A bound on memory, sized well above the status broadcast buffer so that a subscriber
/// which lagged by a buffer's worth still finds every order that finished in
/// the reports it missed when it re-reads the snapshot.
pub const FINISHED_KEPT: usize = 1024;

/// A status as published, with its place in the order ledger.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Published {
    /// The status.
    pub report: OrderStatusReport,
    /// The ledger event it was committed as (ADR-077); `None` when no ledger
    /// wrote it.
    pub seq: Option<i64>,
}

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
    status_tx: broadcast::Sender<Published>,
}

#[derive(Default)]
struct State {
    pending: Vec<HostOrder>,
    /// Withdrawals handed in, waiting for the tick to act on them (ADR-034).
    cancelling: Vec<HostWithdrawal>,
    /// Ledger ids handed in and not reported on yet: with `status`, every
    /// order this run has, so one handed in again is not taken twice.
    handed: HashSet<uuid::Uuid>,
    /// Withdrawal requests handed in that carry a message id, until their order
    /// ends: a second withdrawal ends a hold the first put on, and one refused
    /// is over, so one request sent twice is handed in once.
    withdrawn: HashSet<HostWithdrawal>,
    /// Latest reported status per upstream identifier.
    status: HashMap<String, Published>,
    /// Finished orders in `status`, oldest first, as `(external id, order id)`.
    finished: VecDeque<(String, uuid::Uuid)>,
    /// How many orders were handed in — the upstream-side count the
    /// reconciliation view checks the Fleet's own against.
    submitted: u64,
}

impl State {
    /// Keep `report` as its order's latest, and let the oldest finished order
    /// go past [`FINISHED_KEPT`]. A withdrawal refused earlier stays on it: the
    /// latest status is all an upstream that was cut off reads.
    fn hold(&mut self, published: &Published) {
        let report = &published.report;
        let finished = report.state.is_final();
        let before = self.status.get(&report.external_id);
        let before = before.filter(|held| held.report.order_id == report.order_id);
        let repeated = before.is_some_and(|held| held.report.state.is_final());
        let mut latest = published.clone();
        if latest.report.cancel_refusal.is_none() {
            latest.report.cancel_refusal =
                before.and_then(|held| held.report.cancel_refusal.clone());
        }
        self.handed.remove(&report.order_id);
        self.status.insert(report.external_id.clone(), latest);
        if !finished || repeated {
            return;
        }
        self.withdrawn
            .retain(|request| request.external_id != report.external_id);
        self.finished
            .push_back((report.external_id.clone(), report.order_id));
        while self.finished.len() > FINISHED_KEPT {
            let Some((external_id, order_id)) = self.finished.pop_front() else {
                break;
            };
            // The id may name a newer order by now; that one stays.
            if self.status.get(&external_id).is_some_and(|held| {
                held.report.order_id == order_id && held.report.state.is_final()
            }) {
                self.status.remove(&external_id);
            }
        }
    }
}

impl QueuedHost {
    /// An empty buffer labelled `host_id`, speaking for `system`.
    ///
    /// `system` is a parameter rather than a constant because this queue is not
    /// order-sim's alone — any inbound adapter that wants the Fleet to drain it
    /// on the tick pushes here. Whoever stands one up says who it speaks for,
    /// and that declaration is what the ledger stamps on the orders.
    #[must_use]
    pub fn new(host_id: impl Into<String>, system: HostSystem) -> Self {
        Self {
            host_id: host_id.into(),
            system,
            inner: Arc::new(Mutex::new(State::default())),
            status_tx: broadcast::channel(STATUS_BUFFER).0,
        }
    }

    /// Hands an order in. An order under a ledger id this run already has is
    /// left out, and not counted: it was handed in before.
    pub fn submit(&self, order: HostOrder) {
        if self.hand_in(order) {
            self.lock().submitted += 1;
        }
    }

    /// Hands in again, under its ledger id `order_id`, an order the ledger
    /// already holds unfinished, for a resend: its first hand-in may have been
    /// lost, when the call that wrote it ended between the commit and the
    /// hand-in. Not counted, as the resend
    /// is not a new publication. The tick takes a ledger id it already has, or
    /// restored, only once.
    pub fn submit_again(&self, order: HostOrder, order_id: uuid::Uuid) {
        self.hand_in(order.with_order_id(order_id));
    }

    /// Queues `order` unless this run already has its ledger id. Returns
    /// whether it was queued.
    fn hand_in(&self, order: HostOrder) -> bool {
        let mut state = self.lock();
        if let Some(order_id) = order.order_id {
            let reported = state
                .status
                .get(&order.external_id)
                .is_some_and(|held| held.report.order_id == order_id);
            if reported || !state.handed.insert(order_id) {
                return false;
            }
        }
        state.pending.push(order);
        true
    }

    /// Hands a withdrawal in.
    ///
    /// Not counted: a cancellation is not a publication, and folding it into
    /// `submitted` would make the reconciliation view's two sides disagree by design.
    pub fn cancel(&self, external_id: impl Into<String>) {
        let request = HostWithdrawal::new(external_id, "");
        self.lock().cancelling.push(request);
    }

    /// Hands in the withdrawal request `message_id` of `external_id`, once:
    /// the same request again is left out until the order ends. An empty id
    /// cannot be told from a new request and is always handed in.
    pub fn cancel_request(&self, external_id: &str, message_id: &str) {
        let request = HostWithdrawal::new(external_id, message_id);
        let mut state = self.lock();
        if request.message_id.is_some() && !state.withdrawn.insert(request.clone()) {
            return;
        }
        state.cancelling.push(request);
    }

    /// Notes withdrawal requests that a restore handed to the tick outside this
    /// queue: the same request sent again in this run is left out as one
    /// [`Self::cancel_request`] took. Without, a resend that comes before the
    /// tick's answer reaches the ledger would be handed in again, and end the
    /// hold the first one put on. Those with no message id are not noted: one
    /// sent again cannot be told from a new one.
    pub fn withdrawn_before(&self, requests: impl IntoIterator<Item = HostWithdrawal>) {
        let requests = requests.into_iter().filter(|r| r.message_id.is_some());
        self.lock().withdrawn.extend(requests);
    }

    /// The latest status the Fleet reported for `external_id`, if any.
    #[must_use]
    pub fn status_of(&self, external_id: &str) -> Option<OrderStatusReport> {
        self.published_of(external_id).map(|p| p.report)
    }

    /// [`Self::status_of`] with its place in the ledger.
    #[must_use]
    pub fn published_of(&self, external_id: &str) -> Option<Published> {
        self.lock().status.get(external_id).cloned()
    }

    /// Every status the Fleet reports from now on.
    ///
    /// Live only — a subscriber that also needs where things stand *now* reads
    /// [`Self::status_snapshot`] first. Keeping the two apart means the stream
    /// never has to decide how much history it owes a newcomer.
    #[must_use]
    pub fn subscribe_status(&self) -> broadcast::Receiver<Published> {
        self.status_tx.subscribe()
    }

    /// The latest status of every order the Fleet has reported on.
    ///
    /// This is what makes a lagged subscriber recoverable: the latest report per
    /// order is the whole truth about it, so re-reading beats replaying.
    ///
    /// In ledger order, those no ledger wrote first: an upstream cut off part
    /// way holds every status up to the highest `seq` it got, so resuming after
    /// that `seq` misses none of the rest.
    #[must_use]
    pub fn status_snapshot(&self) -> Vec<Published> {
        let mut snapshot: Vec<Published> = self.lock().status.values().cloned().collect();
        snapshot.sort_by_key(|published| published.seq);
        snapshot
    }

    /// Forget the status of `order_id` under `external_id`, if it is still the
    /// one held: the ledger no longer keeps that order either.
    pub fn forget(&self, external_id: &str, order_id: uuid::Uuid) {
        let mut state = self.lock();
        if state
            .status
            .get(external_id)
            .is_some_and(|held| held.report.order_id == order_id)
        {
            state.status.remove(external_id);
        }
    }

    /// Whether an order under `external_id` waits for the next tick to take it.
    #[must_use]
    pub fn is_pending(&self, external_id: &str) -> bool {
        self.lock()
            .pending
            .iter()
            .any(|order| order.external_id == external_id)
    }

    /// How many orders have been handed in, and how many are still waiting for
    /// the next tick to take them.
    #[must_use]
    pub fn counts(&self) -> (u64, usize) {
        let state = self.lock();
        (state.submitted, state.pending.len())
    }

    /// Publish a status the ledger committed as event `seq` (ADR-077).
    pub fn publish_committed(&self, report: &OrderStatusReport, seq: i64) {
        self.publish(Published {
            report: report.clone(),
            seq: Some(seq),
        });
    }

    fn publish(&self, published: Published) {
        self.lock().hold(&published);
        // The map is written before the fan-out, so a subscriber woken by this
        // send and reading the snapshot cannot see an older answer than the one
        // that woke it. `send` fails only when nobody is listening, which is the
        // normal state — the tick must not care whether anyone is watching.
        let _ = self.status_tx.send(published);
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

    fn poll_cancellations(&mut self) -> Result<Vec<HostWithdrawal>, HostInterfaceError> {
        Ok(std::mem::take(&mut self.lock().cancelling))
    }

    fn report_status(&mut self, report: &OrderStatusReport) -> Result<(), HostInterfaceError> {
        self.publish(Published {
            report: report.clone(),
            seq: None,
        });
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

    /// An order under a ledger id this run already has, waiting or reported on,
    /// is handed in once and counted once.
    #[test]
    fn a_ledger_order_handed_in_again_is_taken_once() {
        let host = QueuedHost::new("order-sim", HostSystem::Simulator);
        let mut port = host.clone();
        let id = Uuid::new_v4();
        host.submit(order("O-1").with_order_id(id));
        host.submit(order("O-1").with_order_id(id));
        assert_eq!(port.poll_orders().expect("poll").len(), 1);
        report(&host, "O-1", id, HostOrderState::Processing);
        host.submit(order("O-1").with_order_id(id));
        assert!(port.poll_orders().expect("poll").is_empty());
        assert_eq!(host.counts(), (1, 0));
    }

    /// The snapshot comes in ledger order whatever order the statuses came in,
    /// those no ledger wrote first.
    #[test]
    fn the_snapshot_is_in_ledger_order() {
        let host = QueuedHost::new("order-sim", HostSystem::Simulator);
        let status =
            |id: &str| OrderStatusReport::new(id, Uuid::new_v4(), HostOrderState::Processing, 0);
        host.publish_committed(&status("B"), 200);
        host.publish_committed(&status("A"), 100);
        report(&host, "V", Uuid::new_v4(), HostOrderState::Processing);
        let order: Vec<Option<i64>> = host.status_snapshot().iter().map(|p| p.seq).collect();
        assert_eq!(order, [None, Some(100), Some(200)]);
    }

    /// A withdrawal request sent twice is handed in once until its order ends;
    /// another request, or one with no id, is handed in each time.
    #[test]
    fn a_withdrawal_request_sent_twice_is_handed_in_once() {
        let host = QueuedHost::new("order-sim", HostSystem::Simulator);
        let mut port = host.clone();
        host.cancel_request("O-1", "m1");
        host.cancel_request("O-1", "m1");
        assert_eq!(port.poll_cancellations().expect("poll").len(), 1);
        host.cancel_request("O-1", "m2");
        host.cancel_request("O-1", "");
        host.cancel_request("O-1", "");
        assert_eq!(port.poll_cancellations().expect("poll").len(), 3);

        report(&host, "O-1", Uuid::new_v4(), HostOrderState::Cancelled);
        host.cancel_request("O-1", "m1");
        assert_eq!(port.poll_cancellations().expect("poll").len(), 1);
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
        assert_eq!(
            port.poll_cancellations().expect("poll"),
            [HostWithdrawal::new("O-1", "")]
        );
        assert!(port.poll_cancellations().expect("poll").is_empty());
    }

    /// A cancellation is not a publication: counting it would make the two
    /// sides of the reconciliation view disagree by construction.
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

    fn report(host: &QueuedHost, external_id: &str, order_id: Uuid, state: HostOrderState) {
        host.clone()
            .report_status(&OrderStatusReport::new(external_id, order_id, state, 0))
            .expect("report");
    }

    /// The last refusal of a withdrawal stays on the latest status of its order, for whoever
    /// reads where the order stands, until the next one; a stream hears it once.
    #[test]
    fn the_latest_status_keeps_the_last_refusal() {
        use probe_host_interface::{HostCancelRefusal, HostCancelRefusalReason};
        let host = QueuedHost::new("order-sim", HostSystem::Simulator);
        let mut stream = host.subscribe_status();
        let id = Uuid::new_v4();
        let refuses = |request: &str| {
            let reason = HostCancelRefusalReason::PayloadAboard;
            let refusal = HostCancelRefusal::new(Some(request.to_owned()), reason);
            let report = OrderStatusReport::new("O-1", id, HostOrderState::Processing, 0);
            let mut port = host.clone();
            let told = port.report_status(&report.with_cancel_refusal(refusal));
            told.expect("report");
        };
        let last = || {
            let refusal = host.status_of("O-1").expect("a status").cancel_refusal;
            refusal.and_then(|refusal| refusal.message_id)
        };
        refuses("m-1");
        report(&host, "O-1", id, HostOrderState::Processing);
        assert_eq!(last().as_deref(), Some("m-1"));
        refuses("m-2");
        report(&host, "O-1", id, HostOrderState::Completed);
        assert_eq!(last().as_deref(), Some("m-2"));
        let heard: Vec<bool> = std::iter::from_fn(|| stream.try_recv().ok())
            .map(|told| told.report.cancel_refusal.is_some())
            .collect();
        assert_eq!(heard, [true, false, true, false]);
        // Another order under the same id is not the one that was refused.
        report(&host, "O-1", Uuid::new_v4(), HostOrderState::Processing);
        assert_eq!(last(), None);
    }

    /// Memory stays bounded however many orders finish: the oldest finished
    /// ones go, an unfinished one never does.
    #[test]
    fn only_the_newest_finished_orders_keep_their_status() {
        let host = QueuedHost::new("order-sim", HostSystem::Simulator);
        report(&host, "LIVE", Uuid::new_v4(), HostOrderState::Processing);
        for n in 0..FINISHED_KEPT + 10 {
            let id = Uuid::new_v4();
            report(&host, &format!("O-{n}"), id, HostOrderState::Processing);
            report(&host, &format!("O-{n}"), id, HostOrderState::Completed);
        }
        assert_eq!(host.status_snapshot().len(), FINISHED_KEPT + 1);
        assert!(host.status_of("LIVE").is_some());
        assert!(host.status_of("O-9").is_none(), "the oldest finished went");
        assert!(host.status_of("O-10").is_some());
    }

    /// A finished order's status leaving does not take a newer order that
    /// reused the external id with it, and a repeated final report is counted
    /// once.
    #[test]
    fn a_reused_external_id_keeps_the_newer_order() {
        let host = QueuedHost::new("order-sim", HostSystem::Simulator);
        let old = Uuid::new_v4();
        report(&host, "O-1", old, HostOrderState::Rejected);
        report(&host, "O-1", old, HostOrderState::Rejected);
        let newer = Uuid::new_v4();
        report(&host, "O-1", newer, HostOrderState::Processing);
        for n in 0..FINISHED_KEPT {
            report(
                &host,
                &format!("F-{n}"),
                Uuid::new_v4(),
                HostOrderState::Completed,
            );
        }
        assert_eq!(host.status_of("O-1").unwrap().order_id, newer);

        host.forget("O-1", old);
        assert!(
            host.status_of("O-1").is_some(),
            "forgetting names the order"
        );
        host.forget("O-1", newer);
        assert!(host.status_of("O-1").is_none());
    }

    /// A committed status keeps its ledger place in the held answer and on the
    /// fan-out; a report no ledger wrote has none.
    #[test]
    fn a_committed_status_carries_its_ledger_place() {
        let host = QueuedHost::new("order-sim", HostSystem::Simulator);
        let mut rx = host.subscribe_status();
        let id = Uuid::new_v4();
        host.publish_committed(
            &OrderStatusReport::new("O-1", id, HostOrderState::Processing, 0),
            41,
        );
        assert_eq!(host.published_of("O-1").unwrap().seq, Some(41));
        assert_eq!(rx.try_recv().unwrap().seq, Some(41));

        report(&host, "O-2", Uuid::new_v4(), HostOrderState::Processing);
        assert_eq!(host.published_of("O-2").unwrap().seq, None);
        assert_eq!(rx.try_recv().unwrap().seq, None);
    }
}
