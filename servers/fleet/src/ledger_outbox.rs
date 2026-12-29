//! The tick's order changes go to the ledger first and reach the upstream only
//! once committed there (ADR-077 ③ ④).
//!
//! [`LedgerHost`] stands where the [`QueuedHost`] stood in front of the core:
//! orders and cancellations still drain from the queue, but a status report is
//! handed to the writer task instead of being published. After each tick the
//! loop offers every order's snapshot through [`OutboxHandle`], which forwards
//! only the ones that changed and then marks the tick's end. The writer commits
//! whole ticks only (row updates plus one `OrderStatus` event per report, one
//! transaction), so a tick's reports never land without its snapshots, and
//! only then publishes the reports to the queue, in the order they were made.
//! It hands back the finished orders whose final snapshot it committed
//! ([`OutboxHandle::take_committed`]); only those may leave the core's memory.
//! A person's act on an order ([`OutboxHandle::act`]) commits in the same
//! transaction as the tick that carried it out, and is confirmed only then; so
//! does a change to what the fleet remembers aboard a robot
//! ([`OutboxHandle::payload`]), and the lines an order's work made for the
//! record of payload instances commit with its row.
//!
//! A pair that shares its ledger writes each batch under the lease. Once the lease
//! is another run's the writer commits nothing more, publishes nothing and stops, as
//! what it holds is older than what the new holder goes by; the lease's keeper ends
//! the run. See ADR-081.
//!
//! The writer also says how far it has got ([`Committed`]): a robot command
//! waits for that ([`OutboxHandle::settle`]), so nothing is sent to a robot that
//! the ledger does not hold yet (ADR-077 Amendment 2).

use std::collections::{BTreeMap, HashMap, HashSet};
use std::hash::{DefaultHasher, Hash as _, Hasher as _};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use probe_host_interface::{
    HostInterfaceError, HostInterfacePort, HostOrder, HostPayloadGrounds, HostPayloadLocation,
    HostSystem, HostWithdrawal, OrderStatusReport,
};
use tokio::sync::{mpsc, watch};
use uuid::Uuid;

use crate::fleet_core::{
    DestinationChange, LedgerOffer, LedgerStamp, OrderLedgerRow, PayloadMark, PriorityChange,
    SENT_RECORDS, SentToPutAway, SlotMark,
};
use crate::host_queue::QueuedHost;
use crate::ledger::{Actor, EVENT_ORDER_STATUS, Ledger, not_the_holder, snake_name};
use crate::order::{OrderSource, PrioritySetBy};
use crate::payload_moves::PayloadMove;
use crate::runtime::Unwritten;

/// Uncommitted messages past which the writer warns (once per crossing).
/// Nothing is dropped past it; the warning is the operator's cue that the
/// ledger is not keeping up.
pub const BACKLOG_WARN: usize = 10_000;

/// First retry delay after a failed commit.
const MIN_BACKOFF: Duration = Duration::from_millis(200);
/// Retry delay ceiling.
const MAX_BACKOFF: Duration = Duration::from_secs(5);

/// One thing for the writer to make durable.
enum Message {
    /// A report the core made; published upstream after commit.
    Report(Box<OrderStatusReport>),
    /// An order's latest snapshot.
    Row(Box<OrderLedgerRow>),
    /// A person's act on an order.
    Act(Box<Act>),
    /// A change to what the fleet remembers aboard a robot.
    Payload(Box<PayloadRow>),
    /// A change to what the fleet decided about a robot that no report brings
    /// back.
    State(Box<StateChange>),
    /// Everything sent before this belongs to finished ticks, this one the
    /// numbered tick.
    TickEnd(u64),
}

/// How far the writer has got.
#[derive(Clone, Debug, Default)]
pub struct Committed {
    /// Every tick up to this one is in the ledger, `refused` aside.
    pub tick: u64,
    /// What is not in it all the same.
    pub refused: Arc<Refused>,
}

/// The rows the ledger refuses: a statement error with the database up.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Refused {
    /// The orders whose rows it refuses.
    pub orders: HashSet<Uuid>,
    /// The fleet state rows it refuses, by robot and kind.
    pub states: HashSet<(Uuid, String)>,
    /// The robots with a row of a slot it refuses.
    pub slots: HashSet<Uuid>,
}

impl Refused {
    fn is_empty(&self) -> bool {
        self.orders.is_empty() && self.states.is_empty() && self.slots.is_empty()
    }
}

/// An act on an order — a person resuming, sending on or settling a held one,
/// or a change of its priority or destination. Not a status for the upstream, so it is written
/// as delivered.
pub struct Act {
    /// The order acted on.
    pub order_id: Uuid,
    /// What to write. `None` when the act changed nothing: it only waits, for
    /// `done`, behind what the ledger is still to write of the order.
    pub event: Option<ActEvent>,
    /// Hears once the act and the tick that carried it out are committed.
    pub done: Option<tokio::sync::oneshot::Sender<()>>,
}

/// What an [`Act`] writes.
pub struct ActEvent {
    /// The event kind ([`crate::ledger::EVENT_PAYLOAD_RESUMED`], …).
    pub kind: &'static str,
    /// What was done.
    pub body: serde_json::Value,
    /// The person who did it; `None` for the upstream or the fleet itself.
    pub actor: Option<Actor>,
}

impl ActEvent {
    /// The event of `change`, set by `by`, a person when `actor` is given.
    pub(crate) fn priority(
        change: &PriorityChange,
        by: PrioritySetBy,
        actor: Option<Actor>,
    ) -> Self {
        Self {
            kind: crate::ledger::EVENT_PRIORITY_CHANGED,
            body: serde_json::json!({ "from": change.from, "to": change.to, "by": by }),
            actor,
        }
    }
}

impl ActEvent {
    /// The event of `sent`, which the site's policy has the fleet do.
    pub(crate) fn put_away(sent: &SentToPutAway) -> Self {
        Self {
            kind: crate::ledger::EVENT_PAYLOAD_PUT_AWAY,
            body: serde_json::json!({
                "mission_id": sent.mission, "robot_id": sent.robot, "place": sent.place,
                "cause": sent.cause
            }),
            actor: None,
        }
    }

    /// The event of `change`, which the upstream asked for.
    pub(crate) fn destination(change: &DestinationChange) -> Self {
        Self {
            kind: crate::ledger::EVENT_DESTINATION_CHANGED,
            body: serde_json::json!({
                "from": change.from, "to": change.to, "resumed_robot_id": change.went_on
            }),
            actor: None,
        }
    }
}

/// A change to what the fleet remembers aboard a robot, made by an order's
/// ending or settled by a person. See ADR-035 Amendment 2.
pub struct PayloadRow {
    /// The robot.
    pub robot_id: Uuid,
    /// Whether it carries a payload from here on, in whichever slot.
    pub aboard: bool,
    /// What the slots it changed hold from here on; none for a robot of one slot.
    pub slots: Vec<SlotMark>,
    /// The order whose ending made the change.
    pub order_id: Option<Uuid>,
    /// The person who settled it.
    pub actor: Option<Actor>,
    /// Hears once the row and the tick that carried it out are committed.
    pub done: Option<tokio::sync::oneshot::Sender<()>>,
}

impl From<PayloadMark> for PayloadRow {
    fn from(mark: PayloadMark) -> Self {
        Self {
            robot_id: mark.robot,
            aboard: mark.aboard,
            slots: mark.slots,
            order_id: mark.order,
            actor: None,
            done: None,
        }
    }
}

/// One row of `ledger.fleet_state` as it now stands: its body, or `None` once
/// the fleet no longer holds it.
struct StateChange {
    robot_id: Uuid,
    kind: String,
    body: Option<serde_json::Value>,
}

/// The host port the core reports through when the ledger is on.
///
/// Draining delegates to the queue. Reporting never publishes: the writer does,
/// after the report is committed.
pub struct LedgerHost {
    inner: QueuedHost,
    tx: mpsc::UnboundedSender<Message>,
    backlog: Arc<AtomicUsize>,
}

impl HostInterfacePort for LedgerHost {
    fn host_id(&self) -> &str {
        self.inner.host_id()
    }

    fn system(&self) -> HostSystem {
        self.inner.system()
    }

    fn poll_orders(&mut self) -> Result<Vec<HostOrder>, HostInterfaceError> {
        self.inner.poll_orders()
    }

    fn poll_cancellations(&mut self) -> Result<Vec<HostWithdrawal>, HostInterfaceError> {
        self.inner.poll_cancellations()
    }

    fn report_status(&mut self, report: &OrderStatusReport) -> Result<(), HostInterfaceError> {
        self.backlog.fetch_add(1, Ordering::Relaxed);
        self.tx
            .send(Message::Report(Box::new(report.clone())))
            .map_err(|_| HostInterfaceError::ReportFailed("order ledger writer stopped".into()))
    }

    fn advance(&mut self, dt_ms: u64) {
        self.inner.advance(dt_ms);
    }
}

/// An order's snapshot as it was last sent to the writer.
#[derive(Clone, Copy)]
struct Sent {
    /// Content hash of the snapshot.
    digest: u64,
    /// The tick it was sent in: the ledger holds it once that tick is marked.
    /// [`NEVER_SENT`] for an order whose row was owed and did not come.
    tick: u64,
    /// The stamp the order had when its row was last read; `None` for a row
    /// that came with none, or was owed and did not come.
    stamp: Option<LedgerStamp>,
}

/// A fleet state row as it was last sent to the writer.
#[derive(Clone, Copy)]
struct StateSent {
    /// Hash of its body.
    digest: u64,
    /// The tick it was sent in: the ledger holds it once that tick is marked.
    tick: u64,
}

/// The tick of an order whose row was owed and did not come: past every tick
/// the writer will mark, so the order stays unwritten until its row comes.
const NEVER_SENT: u64 = u64::MAX;

/// The tick loop's side of the writer: offers order snapshots and forwards the
/// ones that changed since they were last sent.
pub struct OutboxHandle {
    tx: mpsc::UnboundedSender<Message>,
    backlog: Arc<AtomicUsize>,
    /// The snapshot last sent, per order.
    sent: HashMap<Uuid, Sent>,
    /// The lines about payload instances sent already, by their order: a row brings every
    /// line of its order each time, and one the Solution has taken is not to come again.
    moves_sent: HashMap<Uuid, HashSet<Uuid>>,
    /// Each fleet state row last sent, by robot and kind.
    state_sent: HashMap<(Uuid, String), StateSent>,
    /// The tick the last row of a slot of each robot was sent in.
    slots_sent: HashMap<Uuid, u64>,
    /// Finished orders whose final snapshot the writer committed.
    committed: mpsc::UnboundedReceiver<Uuid>,
    /// Ticks ended so far.
    ticks: u64,
    /// How far the writer has got.
    marks: watch::Receiver<Committed>,
    /// The writer has stopped taking messages (said once).
    writer_gone: bool,
    /// The ledger, once reached: its health says whether it takes writes.
    ledger: watch::Receiver<Option<Ledger>>,
}

impl OutboxHandle {
    /// Let go of the writer and wait until it has committed what it was given
    /// and stopped. The writer stops once every sender is gone, so the ledger
    /// host inside the core must be dropped first.
    pub async fn closed(self) {
        let Self {
            tx, mut committed, ..
        } = self;
        drop(tx);
        while committed.recv().await.is_some() {}
    }

    /// The finished orders whose final state the ledger now holds, since the
    /// last call. The core may let go of them.
    pub fn take_committed(&mut self) -> Vec<Uuid> {
        let mut ids = Vec::new();
        while let Ok(id) = self.committed.try_recv() {
            ids.push(id);
        }
        ids
    }

    /// Hand over `act`, carried out since the last offer: it commits with the
    /// next offer's rows.
    pub fn act(&mut self, act: Act) {
        self.backlog.fetch_add(1, Ordering::Relaxed);
        if self.tx.send(Message::Act(Box::new(act))).is_err() {
            tracing::warn!("order ledger writer stopped; an act on an order is not recorded");
        }
    }

    /// Hand over a change to a robot's payload memory, made since the last
    /// offer: it commits with the next offer's rows.
    pub fn payload(&mut self, row: PayloadRow) {
        if !row.slots.is_empty() {
            self.slots_sent.insert(row.robot_id, self.ticks + 1);
        }
        self.backlog.fetch_add(1, Ordering::Relaxed);
        if self.tx.send(Message::Payload(Box::new(row))).is_err() {
            tracing::warn!("order ledger writer stopped; a robot's payload memory is not recorded");
        }
    }

    /// Forward the rows whose content changed since the last offer, then mark
    /// the tick's end: what was reported and offered up to here may commit.
    /// Orders no longer offered are forgotten. Returns the tick's number.
    ///
    /// A row that does not reach the writer is still taken as sent in this
    /// tick: the writer has stopped, so the tick is never marked and the order
    /// stays unwritten in [`settle`](Self::settle).
    pub fn offer(&mut self, rows: Vec<OrderLedgerRow>) -> u64 {
        self.hand_over(rows.into_iter().map(|row| (row.order_id, None, Some(row))))
    }

    /// The orders among `stamps` whose rows [`offer_stamped`](Self::offer_stamped)
    /// needs: those not last handed over under the stamp they have now. The
    /// row of any other is the one last read, as its stamp stands.
    #[must_use]
    pub fn wants(&self, stamps: &[(Uuid, LedgerStamp)]) -> HashSet<Uuid> {
        stamps
            .iter()
            .filter(|(order, stamp)| {
                self.sent
                    .get(order)
                    .is_none_or(|sent| sent.stamp != Some(*stamp))
            })
            .map(|(order, _)| *order)
            .collect()
    }

    /// [`offer`](Self::offer) every order of `offer.stamps`, reading only the
    /// rows of those whose stamp moved (see [`wants`](Self::wants)): an order
    /// whose stamp stands is taken as it was last sent. One whose stamp moved
    /// and whose row is not among `offer.rows` stays unwritten until its row
    /// comes: nothing says what it holds now. The fleet state rows that
    /// changed go with the tick, those no longer offered as deleted.
    pub fn offer_stamped(&mut self, offer: LedgerOffer) -> u64 {
        for mark in offer.payload_marks {
            self.payload(mark.into());
        }
        for raise in offer.priority_raises {
            self.act(Act {
                order_id: raise.order,
                event: Some(ActEvent::priority(&raise, PrioritySetBy::Waiting, None)),
                done: None,
            });
        }
        for put_away in offer.put_aways {
            self.act(Act {
                order_id: put_away.order,
                event: Some(ActEvent::put_away(&put_away)),
                done: None,
            });
        }
        if let Some(state) = offer.fleet_state {
            self.hand_over_state(state);
        }
        let mut rows: HashMap<Uuid, OrderLedgerRow> = offer
            .rows
            .into_iter()
            .map(|row| (row.order_id, row))
            .collect();
        let offered: Vec<_> = offer
            .stamps
            .into_iter()
            .map(|(order, stamp)| (order, Some(stamp), rows.remove(&order)))
            .collect();
        self.hand_over(offered.into_iter())
    }

    /// Sends the fleet state rows whose body changed since they were last
    /// sent, and a deletion for each row last sent and no longer held. A
    /// change that does not reach the writer is caught as the tick's end is
    /// sent after it.
    fn hand_over_state(&mut self, rows: Vec<crate::persist::FleetStateRow>) {
        // The tick these rows are ended with.
        let tick = self.ticks + 1;
        let mut now = HashMap::with_capacity(rows.len());
        let mut changes = Vec::new();
        for row in rows {
            let key = (row.robot_id, row.kind);
            let mut hasher = DefaultHasher::new();
            row.body.to_string().hash(&mut hasher);
            let digest = hasher.finish();
            let before = self.state_sent.get(&key).copied();
            let sent = before
                .filter(|sent| sent.digest == digest)
                .unwrap_or_else(|| {
                    changes.push(StateChange {
                        robot_id: key.0,
                        kind: key.1.clone(),
                        body: Some(row.body),
                    });
                    StateSent { digest, tick }
                });
            now.insert(key, sent);
        }
        for (robot_id, kind) in self.state_sent.keys() {
            if !now.contains_key(&(*robot_id, kind.clone())) {
                changes.push(StateChange {
                    robot_id: *robot_id,
                    kind: kind.clone(),
                    body: None,
                });
            }
        }
        self.state_sent = now;
        for change in changes {
            self.backlog.fetch_add(1, Ordering::Relaxed);
            let _ = self.tx.send(Message::State(Box::new(change)));
        }
    }

    /// Takes each order `offered` as held this tick, with its stamp and its row
    /// where they came, forwards the rows whose content changed, and marks the
    /// tick's end. Returns the tick's number.
    fn hand_over(
        &mut self,
        offered: impl Iterator<Item = (Uuid, Option<LedgerStamp>, Option<OrderLedgerRow>)>,
    ) -> u64 {
        let tick = self.ticks + 1;
        let mut seen = HashMap::new();
        let mut lost = false;
        for (order, stamp, row) in offered {
            let before = self.sent.get(&order).copied();
            let Some(mut row) = row else {
                let stands = before.filter(|sent| stamp.is_some() && sent.stamp == stamp);
                seen.insert(
                    order,
                    stands.unwrap_or(Sent {
                        digest: 0,
                        tick: NEVER_SENT,
                        stamp: None,
                    }),
                );
                continue;
            };
            let digest = digest(&row);
            if let Some(sent) = before.filter(|s| s.tick != NEVER_SENT && s.digest == digest) {
                seen.insert(order, Sent { stamp, ..sent });
                continue;
            }
            seen.insert(
                order,
                Sent {
                    digest,
                    tick,
                    stamp,
                },
            );
            if !row.moves.is_empty() {
                let told = self.moves_sent.entry(order).or_default();
                row.moves.retain(|line| told.insert(line.id));
            }
            self.backlog.fetch_add(1, Ordering::Relaxed);
            lost |= self.tx.send(Message::Row(Box::new(row))).is_err();
        }
        self.moves_sent.retain(|order, _| seen.contains_key(order));
        self.sent = seen;
        self.ticks = tick;
        lost |= self.tx.send(Message::TickEnd(tick)).is_err();
        if lost && !self.writer_gone {
            tracing::error!(
                "order ledger writer stopped; order changes are not recorded and their \
                 robot commands are held back"
            );
        }
        self.writer_gone |= lost;
        tick
    }

    /// Whether the ledger is not taking writes: not reached yet, its writer
    /// failing, or its check finding the database gone.
    #[must_use]
    pub fn ledger_down(&self) -> bool {
        self.ledger
            .borrow()
            .as_ref()
            .is_none_or(|ledger| ledger.health().is_down())
    }

    /// Whether the ledger holds everything offered so far: every tick, and no
    /// row it refuses.
    #[must_use]
    pub fn keeps_up(&self) -> bool {
        let committed = self.marks.borrow();
        committed.tick >= self.ticks && committed.refused.is_empty()
    }

    /// Whether the ledger holds `order` as it was last handed over, however far behind it is
    /// with the rest. An order never handed over it does not hold.
    #[must_use]
    pub fn holds(&self, order: Uuid) -> bool {
        let committed = self.marks.borrow();
        let sent = self.sent.get(&order);
        sent.is_some_and(|sent| sent.tick <= committed.tick)
            && !committed.refused.orders.contains(&order)
    }

    /// [`offer`](Self::offer) `rows`, then wait up to `within` for the ledger
    /// to hold them. Returns what it does not hold: the orders, the robots'
    /// records and their slots whose content changed after the last tick it wrote,
    /// and those it refuses to write. One that has not changed since a written tick is
    /// held, however far behind the writer is with the rest.
    pub async fn settle(&mut self, rows: Vec<OrderLedgerRow>, within: Duration) -> Unwritten {
        let tick = self.offer(rows);
        self.unwritten_after(tick, within).await
    }

    /// [`settle`](Self::settle) with [`offer_stamped`](Self::offer_stamped).
    pub async fn settle_stamped(&mut self, offer: LedgerOffer, within: Duration) -> Unwritten {
        let tick = self.offer_stamped(offer);
        self.unwritten_after(tick, within).await
    }

    /// Waits up to `within` for the ledger to hold `tick`, then returns what
    /// it does not hold.
    async fn unwritten_after(&mut self, tick: u64, within: Duration) -> Unwritten {
        let _ = tokio::time::timeout(within, self.marks.wait_for(|c| c.tick >= tick)).await;
        let Committed { tick, refused } = &*self.marks.borrow();
        let orders = self.sent.iter();
        let orders =
            orders.filter(|(order, sent)| sent.tick > *tick || refused.orders.contains(order));
        let records = self.state_sent.iter();
        let records = records
            .filter(|((_, kind), _)| SENT_RECORDS.contains(&kind.as_str()))
            .filter(|(row, sent)| sent.tick > *tick || refused.states.contains(row));
        let slots = self.slots_sent.iter();
        let slots = slots.filter(|(robot, sent)| **sent > *tick || refused.slots.contains(robot));
        Unwritten {
            orders: orders.map(|(order, _)| *order).collect(),
            robots: records
                .map(|((robot, _), _)| *robot)
                .chain(slots.map(|(robot, _)| *robot))
                .collect(),
        }
    }
}

impl crate::runtime::DispatchGate for OutboxHandle {
    fn keeps_up(&self) -> bool {
        OutboxHandle::keeps_up(self)
    }

    fn ledger_down(&self) -> bool {
        OutboxHandle::ledger_down(self)
    }

    fn holds(&self, order: Uuid) -> bool {
        OutboxHandle::holds(self, order)
    }

    fn wants(&self, stamps: &[(Uuid, LedgerStamp)]) -> HashSet<Uuid> {
        OutboxHandle::wants(self, stamps)
    }

    fn settle(
        &mut self,
        offer: LedgerOffer,
        within: Duration,
    ) -> impl std::future::Future<Output = Unwritten> + Send {
        OutboxHandle::settle_stamped(self, offer, within)
    }
}

/// The ledger once `ledger` holds one; `None` if it never will.
async fn connected(mut ledger: watch::Receiver<Option<Ledger>>) -> Option<Ledger> {
    if let Some(ready) = ledger.borrow().as_ref() {
        return Some(ready.clone());
    }
    ledger
        .wait_for(Option::is_some)
        .await
        .ok()
        .and_then(|ready| ready.clone())
}

fn digest(row: &OrderLedgerRow) -> u64 {
    let mut hasher = DefaultHasher::new();
    serde_json::to_string(&(&row.record, &row.missions, &row.bindings))
        .unwrap_or_default()
        .hash(&mut hasher);
    hasher.finish()
}

/// Wrap `host` so reports go through the ledger, and start the writer.
///
/// Must be called inside a Tokio runtime.
#[must_use]
pub fn spawn(ledger: &Ledger, host: QueuedHost) -> (LedgerHost, OutboxHandle) {
    spawn_when_connected(watch::channel(Some(ledger.clone())).1, host)
}

/// [`spawn`] for a ledger that is still being reached: the writer holds what
/// it is given until `ledger` holds one. Intake refuses orders until then, so
/// there is nothing of substance to hold.
///
/// Must be called inside a Tokio runtime.
#[must_use]
pub fn spawn_when_connected(
    ledger: watch::Receiver<Option<Ledger>>,
    host: QueuedHost,
) -> (LedgerHost, OutboxHandle) {
    let (tx, rx) = mpsc::unbounded_channel();
    let (committed_tx, committed) = mpsc::unbounded_channel();
    let (marks_tx, marks) = watch::channel(Committed::default());
    let backlog = Arc::new(AtomicUsize::new(0));
    let writer_host = host.clone();
    let writer_backlog = Arc::clone(&backlog);
    let held = ledger.clone();
    tokio::spawn(async move {
        if let Some(ledger) = connected(ledger).await {
            ledger.spawn_check();
            run_writer(
                ledger,
                writer_host,
                rx,
                writer_backlog,
                committed_tx,
                marks_tx,
            )
            .await;
        }
    });
    (
        LedgerHost {
            inner: host,
            tx: tx.clone(),
            backlog: Arc::clone(&backlog),
        },
        OutboxHandle {
            tx,
            backlog,
            sent: HashMap::new(),
            moves_sent: HashMap::new(),
            state_sent: HashMap::new(),
            slots_sent: HashMap::new(),
            committed,
            ticks: 0,
            marks,
            writer_gone: false,
            ledger: held,
        },
    )
}

/// The coalesced state of one order within a batch.
struct RowPatch {
    external_id: String,
    source: Option<OrderSource>,
    state: String,
    cancel_kind: Option<String>,
    end_reason: Option<String>,
    payload_location: Option<serde_json::Value>,
    terminal: bool,
    /// `record`, `missions`, `bindings` from the latest snapshot, if any came.
    snapshot: Option<(serde_json::Value, serde_json::Value, serde_json::Value)>,
    /// The lines about payload instances the snapshots brought.
    moves: Vec<PayloadMove>,
}

/// What the writer holds until it commits.
#[derive(Default)]
struct Batch {
    /// Keyed and iterated by order id, so concurrent writers lock rows in one order.
    rows: BTreeMap<Uuid, RowPatch>,
    /// Reports in the order the core made them.
    events: Vec<OrderStatusReport>,
    /// Acts on orders, in the order they were carried out.
    acts: Vec<Act>,
    /// Robot payload memory changes by the number they were made under, in that
    /// order. A per-order retry commits those an ending order made with that
    /// order, so none is ended with its payload forgotten, and the rest on their
    /// own. The last row of a robot is what a restart reads, and that of each of
    /// its slots, so none is written after a newer one of the same (see
    /// [`Self::drop_superseded`]).
    payloads: Vec<(u64, PayloadRow)>,
    /// The payload changes above whose robot's own row a newer one has overtaken, by
    /// number: they are written for their slots alone.
    slots_only: HashSet<u64>,
    /// How many payload changes were numbered.
    payloads_made: u64,
    /// Fleet state rows as they last stood, by robot and kind: a body to
    /// write, or `None` to delete. They belong to no order, as payloads.
    states: BTreeMap<(Uuid, String), Option<serde_json::Value>>,
}

impl Batch {
    fn is_empty(&self) -> bool {
        self.rows.is_empty()
            && self.events.is_empty()
            && self.acts.is_empty()
            && self.payloads.is_empty()
            && self.states.is_empty()
    }

    /// Takes in one message. The JSON it brings is written without a NUL ([`without_nul`]).
    fn push(&mut self, message: Message) {
        match message {
            Message::Report(report) => {
                let patch = self
                    .rows
                    .entry(report.order_id)
                    .or_insert_with(|| RowPatch {
                        external_id: report.external_id.clone(),
                        source: None,
                        state: String::new(),
                        cancel_kind: None,
                        end_reason: None,
                        payload_location: None,
                        terminal: false,
                        snapshot: None,
                        moves: Vec::new(),
                    });
                patch.state = snake_name(&report.state);
                if let Some(kind) = report.cancel_kind {
                    patch.cancel_kind = Some(snake_name(&kind));
                }
                patch.terminal = report.state.is_final();
                // Why and where are the order's end. A held order's report
                // carries its cause and the payload's place too, but the order
                // may still resume and complete: those stay in the event only.
                if patch.terminal {
                    let told = || report.end_reason.map(|reason| snake_name(&reason));
                    if let Some(reason) = report.fleet_reason.clone().or_else(told) {
                        patch.end_reason = Some(reason);
                    }
                    if let Some(location) = &report.payload_location {
                        let grounds = report.payload_grounds.as_ref();
                        patch.payload_location = Some(location_json(location, grounds));
                    }
                }
                self.events.push(*report);
            }
            Message::TickEnd(_) => {}
            Message::Act(mut act) => {
                if let Some(event) = &mut act.event {
                    without_nul(&mut event.body);
                }
                self.acts.push(*act);
            }
            Message::Payload(row) => {
                self.payloads_made += 1;
                self.payloads.push((self.payloads_made, *row));
            }
            Message::State(change) => {
                let StateChange {
                    robot_id,
                    kind,
                    mut body,
                } = *change;
                body.iter_mut().for_each(without_nul);
                self.states.insert((robot_id, kind), body);
            }
            Message::Row(row) => {
                let OrderLedgerRow {
                    order_id,
                    external_id,
                    source,
                    state,
                    cancel_kind,
                    mut record,
                    mut missions,
                    mut bindings,
                    moves,
                } = *row;
                for json in [&mut record, &mut missions, &mut bindings] {
                    without_nul(json);
                }
                let patch = self.rows.entry(order_id).or_insert_with(|| RowPatch {
                    external_id: external_id.clone(),
                    source: None,
                    state: String::new(),
                    cancel_kind: None,
                    end_reason: None,
                    payload_location: None,
                    terminal: false,
                    snapshot: None,
                    moves: Vec::new(),
                });
                patch.source = Some(source);
                patch.state = snake_name(&state);
                if let Some(kind) = cancel_kind {
                    patch.cancel_kind = Some(snake_name(&kind));
                }
                patch.terminal = state.is_terminal();
                patch.snapshot = Some((record, missions, bindings));
                patch.moves.extend(moves);
            }
        }
    }

    /// Split off the part that concerns `order_id`.
    fn take_order(&mut self, order_id: Uuid) -> Self {
        let mut part = Self::default();
        if let Some(patch) = self.rows.remove(&order_id) {
            part.rows.insert(order_id, patch);
        }
        let (mine, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut self.events)
            .into_iter()
            .partition(|r| r.order_id == order_id);
        part.events = mine;
        self.events = rest;
        let (mine, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut self.acts)
            .into_iter()
            .partition(|a| a.order_id == order_id);
        part.acts = mine;
        self.acts = rest;
        let (mine, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut self.payloads)
            .into_iter()
            .partition(|(_, p)| p.order_id == Some(order_id));
        part.payloads = mine;
        self.payloads = rest;
        part.slots_only.clone_from(&self.slots_only);
        part
    }

    fn absorb(&mut self, other: Self) {
        self.rows.extend(other.rows);
        self.events.extend(other.events);
        self.acts.extend(other.acts);
        self.payloads.extend(other.payloads);
        self.payloads.sort_by_key(|(made, _)| *made);
        self.payloads_made = self.payloads_made.max(other.payloads_made);
        self.slots_only.extend(other.slots_only);
        self.states.extend(other.states);
    }

    fn message_count(&self) -> usize {
        self.rows.len()
            + self.events.len()
            + self.acts.len()
            + self.payloads.len()
            + self.states.len()
    }

    /// The robots with a row of a slot among these.
    fn robots_with_slots(&self) -> HashSet<Uuid> {
        let rows = self.payloads.iter().map(|(_, row)| row);
        let rows = rows.filter(|row| !row.slots.is_empty());
        rows.map(|row| row.robot_id).collect()
    }

    /// Every order this batch touches, in row order first.
    fn order_ids(&self) -> Vec<Uuid> {
        let mut ids: Vec<Uuid> = self.rows.keys().copied().collect();
        for act in &self.acts {
            if !ids.contains(&act.order_id) {
                ids.push(act.order_id);
            }
        }
        ids
    }

    /// Tell each act's author that it is committed.
    fn confirm_acts(&mut self) {
        for act in self.acts.drain(..) {
            if let Some(done) = act.done {
                let _ = done.send(());
            }
        }
        for (_, row) in self.payloads.drain(..) {
            if let Some(done) = row.done {
                let _ = done.send(());
            }
        }
    }

    /// Takes the batch apart to be committed piece by piece: each order it
    /// touches, each payload change made by no order here, the fleet state rows
    /// to delete, and those to write robot by robot, so one refused holds back no
    /// other robot's. The deletions come first: work that went from one robot to
    /// another is then never read back as both's. The pieces with payload changes
    /// stand in the order those were made.
    fn take_apart(&mut self) -> Vec<(Option<Uuid>, Self)> {
        let mut parts: Vec<(Option<Uuid>, Self)> = self
            .order_ids()
            .into_iter()
            .map(|id| (Some(id), self.take_order(id)))
            .collect();
        for payload in std::mem::take(&mut self.payloads) {
            let part = Self {
                slots_only: self.slots_only.clone(),
                payloads: vec![payload],
                ..Self::default()
            };
            parts.push((None, part));
        }
        parts.sort_by_key(|(_, part)| part.payloads.first().map(|(made, _)| *made));
        let (written, deleted): (BTreeMap<_, _>, BTreeMap<_, _>) = std::mem::take(&mut self.states)
            .into_iter()
            .partition(|(_, body)| body.is_some());
        let mut by_robot: BTreeMap<Uuid, BTreeMap<_, _>> = BTreeMap::new();
        for (row, body) in written {
            by_robot.entry(row.0).or_default().insert(row, body);
        }
        let states = std::iter::once(deleted).chain(by_robot.into_values());
        for states in states.filter(|states| !states.is_empty()) {
            let part = Self {
                states,
                ..Self::default()
            };
            parts.push((None, part));
        }
        parts
    }

    /// Lets go of each payload change older than one of its robot already
    /// written, by `written`. Written after it, the older would be the robot's
    /// last word. Whoever waits to hear of its commit hears of none, so a person's
    /// is said in the log, the one place left that holds it. See ADR-035.
    ///
    /// A slot is overtaken by a newer row of that slot alone: a change with one left
    /// stays for it, without the row of the whole robot.
    fn drop_superseded(&mut self, written: &Written) {
        let slots_only = &mut self.slots_only;
        self.payloads.retain_mut(|(made, row)| {
            let robot = row.robot_id;
            row.slots.retain(|mark| {
                let slot = (robot, mark.slot.clone());
                written.slots.get(&slot).is_none_or(|newest| *newest < *made)
            });
            let newest = written.robots.get(&robot);
            let whole = newest.is_none_or(|newest| *newest < *made);
            if !whole {
                slots_only.insert(*made);
            }
            let kept = whole || !row.slots.is_empty();
            if !kept && let Some(actor) = &row.actor {
                tracing::error!(
                    "order ledger: robot {}: a person's payload change is not recorded, a later one was written before it: aboard = {}, by {} ({})",
                    row.robot_id,
                    row.aboard,
                    actor.sub,
                    actor.role
                );
            }
            kept
        });
    }

    /// Tell the tick which finished orders this batch wrote in their final
    /// form. Only a row carrying a snapshot counts: a report alone moves the
    /// state column but not the stored record.
    fn announce_finished(&self, committed: &mpsc::UnboundedSender<Uuid>) {
        for (order_id, patch) in &self.rows {
            if patch.terminal && patch.snapshot.is_some() {
                let _ = committed.send(*order_id);
            }
        }
    }
}

/// The numbers of the last payload changes written while a batch is taken apart.
#[derive(Default)]
struct Written {
    /// By robot.
    robots: HashMap<Uuid, u64>,
    /// By robot and slot.
    slots: HashMap<(Uuid, Option<String>), u64>,
}

impl Written {
    fn note(&mut self, payloads: &[(u64, PayloadRow)]) {
        for (made, row) in payloads {
            let robot = self.robots.entry(row.robot_id).or_default();
            *robot = (*robot).max(*made);
            for mark in &row.slots {
                let slot = (row.robot_id, mark.slot.clone());
                self.slots.insert(slot, *made);
            }
        }
    }
}

/// Takes every NUL out of the text in `json`: `PostgreSQL` keeps none, and refuses the row.
///
/// Robots put words of their own into the rows (why they refuse work, the map they are on),
/// and a refused row does more than wait: the writer pauses after each failure, and every
/// robot's next command waits for the ledger.
fn without_nul(json: &mut serde_json::Value) {
    match json {
        serde_json::Value::String(text) if text.contains('\0') => text.retain(|c| c != '\0'),
        serde_json::Value::Array(items) => items.iter_mut().for_each(without_nul),
        serde_json::Value::Object(fields) => fields.values_mut().for_each(without_nul),
        _ => {}
    }
}

/// A payload location as the ledger column holds it: `kind` in snake case
/// beside the one field that kind carries, and what is said of how it is known.
fn location_json(
    location: &HostPayloadLocation,
    grounds: Option<&HostPayloadGrounds>,
) -> serde_json::Value {
    let (kind, field) = match location {
        HostPayloadLocation::Origin { target } => ("origin", ("target", serde_json::json!(target))),
        HostPayloadLocation::OnRobot { robot_id } => {
            ("on_robot", ("robot_id", serde_json::json!(robot_id)))
        }
        HostPayloadLocation::Destination { target } => {
            ("destination", ("target", serde_json::json!(target)))
        }
        HostPayloadLocation::Named { place } => ("named", ("place", serde_json::json!(place))),
        _ => return serde_json::json!({ "kind": "unknown" }),
    };
    let mut json = serde_json::json!({ "kind": kind, field.0: field.1 });
    if let Some(grounds) = grounds {
        if let Some(node_id) = &grounds.node_id {
            json["node_id"] = serde_json::json!(node_id);
        }
        if let Some(evidence) = grounds.evidence {
            json["evidence"] = serde_json::json!(evidence);
        }
        if let Some(known_at_ms) = grounds.known_at_ms {
            json["known_at_ms"] = serde_json::json!(known_at_ms);
        }
    }
    json
}

/// Commit `batch` in one transaction, under the lease where the ledger is
/// fenced. Returns the event sequence numbers in report order.
async fn commit(
    ledger: &Ledger,
    batch: &Batch,
    system: HostSystem,
) -> Result<Vec<i64>, sqlx::Error> {
    let upstream_host = snake_name(&system);
    let upstream_source = snake_name(&OrderSource::from(system));
    let mut tx = ledger.begin_fenced().await?;
    for (order_id, patch) in &batch.rows {
        // A row missing here entered without the intake handler; it is written
        // whole rather than lost.
        let (host_system, source) = match patch.source {
            Some(OrderSource::Console) => ("console".to_owned(), snake_name(&OrderSource::Console)),
            Some(source) => (upstream_host.clone(), snake_name(&source)),
            None => (upstream_host.clone(), upstream_source.clone()),
        };
        let (record, missions, bindings) = match &patch.snapshot {
            Some((r, m, b)) => (Some(r), Some(m), Some(b)),
            None => (None, None, None),
        };
        sqlx::query(
            "INSERT INTO ledger.orders \
                 (order_id, host_system, external_id, source, state, cancel_kind, \
                  record, missions, bindings, finished_at, end_reason, payload_location) \
             VALUES ($1, $2, $3, $4, $5, $6, \
                     COALESCE($7, '{}'::jsonb), COALESCE($8, '[]'::jsonb), \
                     COALESCE($9, '{}'::jsonb), CASE WHEN $10 THEN now() END, $11, $12) \
             ON CONFLICT (order_id) DO UPDATE SET \
                 state = EXCLUDED.state, \
                 cancel_kind = COALESCE(EXCLUDED.cancel_kind, ledger.orders.cancel_kind), \
                 end_reason = COALESCE(EXCLUDED.end_reason, ledger.orders.end_reason), \
                 payload_location = COALESCE(EXCLUDED.payload_location, \
                                             ledger.orders.payload_location), \
                 record = COALESCE($7, ledger.orders.record), \
                 missions = COALESCE($8, ledger.orders.missions), \
                 bindings = COALESCE($9, ledger.orders.bindings), \
                 updated_at = now(), \
                 finished_at = CASE WHEN $10 \
                     THEN COALESCE(ledger.orders.finished_at, now()) END",
        )
        .bind(order_id)
        .bind(&host_system)
        .bind(&patch.external_id)
        .bind(&source)
        .bind(&patch.state)
        .bind(patch.cancel_kind.as_deref())
        .bind(record)
        .bind(missions)
        .bind(bindings)
        .bind(patch.terminal)
        .bind(patch.end_reason.as_deref())
        .bind(patch.payload_location.as_ref())
        .execute(&mut *tx)
        .await?;
        crate::ledger_payload_moves::insert(&mut tx, *order_id, &patch.moves).await?;
    }
    let mut seqs = Vec::with_capacity(batch.events.len());
    for report in &batch.events {
        let mut body = serde_json::to_value(report).unwrap_or_default();
        without_nul(&mut body);
        let (seq,): (i64,) = sqlx::query_as(
            "INSERT INTO ledger.order_events (order_id, sim_time_ms, kind, body) \
             VALUES ($1, $2, $3, $4) RETURNING seq",
        )
        .bind(report.order_id)
        .bind(i64::try_from(report.sim_time_ms).unwrap_or(i64::MAX))
        .bind(EVENT_ORDER_STATUS)
        .bind(body)
        .fetch_one(&mut *tx)
        .await?;
        seqs.push(seq);
    }
    for act in &batch.acts {
        let Some(event) = &act.event else {
            continue;
        };
        crate::ledger::insert_act(
            &mut tx,
            act.order_id,
            event.kind,
            &event.body,
            event.actor.as_ref(),
        )
        .await?;
    }
    for (made, row) in &batch.payloads {
        write_payload(&mut tx, row, batch.slots_only.contains(made)).await?;
    }
    write_states(&mut tx, &batch.states).await?;
    ledger.commit_fenced(tx).await?;
    Ok(seqs)
}

/// Write what `row` says of the whole robot, unless it is written for its `slots_only`, and
/// what it says of each slot.
async fn write_payload(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    row: &PayloadRow,
    slots_only: bool,
) -> Result<(), sqlx::Error> {
    let actor = row.actor.as_ref();
    let mut summary = None;
    if !slots_only {
        let id: i64 = sqlx::query_scalar(
            "INSERT INTO ledger.robot_payload \
                 (robot_id, aboard, order_id, actor_sub, actor_role) \
             VALUES ($1, $2, $3, $4, $5) RETURNING id",
        )
        .bind(row.robot_id)
        .bind(row.aboard)
        .bind(row.order_id)
        .bind(actor.map(|a| a.sub.as_str()))
        .bind(actor.map(|a| a.role.as_str()))
        .fetch_one(&mut **tx)
        .await?;
        summary = Some(id);
    }
    let by = (row.order_id, actor);
    crate::ledger_slots::insert(tx, row.robot_id, summary, &row.slots, by).await
}

/// Write each fleet state row as it last stood: its body, or deleted.
async fn write_states(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    states: &BTreeMap<(Uuid, String), Option<serde_json::Value>>,
) -> Result<(), sqlx::Error> {
    for ((robot_id, kind), body) in states {
        match body {
            Some(body) => {
                sqlx::query(
                    "INSERT INTO ledger.fleet_state (robot_id, kind, body) VALUES ($1, $2, $3) \
                     ON CONFLICT (robot_id, kind) DO UPDATE SET \
                         body = EXCLUDED.body, updated_at = now()",
                )
                .bind(robot_id)
                .bind(kind)
                .bind(body)
                .execute(&mut **tx)
                .await?;
            }
            None => {
                sqlx::query("DELETE FROM ledger.fleet_state WHERE robot_id = $1 AND kind = $2")
                    .bind(robot_id)
                    .bind(kind)
                    .execute(&mut **tx)
                    .await?;
            }
        }
    }
    Ok(())
}

/// Publish committed reports in order, then mark them sent.
async fn publish(ledger: &Ledger, host: &QueuedHost, batch: &Batch, seqs: &[i64]) {
    for (report, seq) in batch.events.iter().zip(seqs) {
        host.publish_committed(report, *seq);
    }
    if seqs.is_empty() {
        return;
    }
    if let Err(e) = ledger.mark_sent(seqs).await {
        tracing::warn!(
            "order ledger: could not mark {} events sent: {e}",
            seqs.len()
        );
    }
}

/// Commit what `batch` holds. On a statement error with the database up, each
/// order is retried alone so one bad row does not hold back the others; what
/// still fails stays in `batch`. Once the lease is another run's
/// ([`not_the_holder`]) nothing more is tried.
async fn flush(
    ledger: &Ledger,
    host: &QueuedHost,
    batch: &mut Batch,
    system: HostSystem,
    finished: &mpsc::UnboundedSender<Uuid>,
) -> Result<(), sqlx::Error> {
    match commit(ledger, batch, system).await {
        Ok(seqs) => {
            publish(ledger, host, batch, &seqs).await;
            batch.announce_finished(finished);
            batch.confirm_acts();
            *batch = Batch::default();
            Ok(())
        }
        Err(sqlx::Error::Database(first)) => {
            let mut failed = Batch {
                payloads_made: batch.payloads_made,
                ..Batch::default()
            };
            let mut last = None;
            let mut written = Written::default();
            for (id, mut part) in batch.take_apart() {
                part.drop_superseded(&written);
                match commit(ledger, &part, system).await {
                    Ok(seqs) => {
                        written.note(&part.payloads);
                        publish(ledger, host, &part, &seqs).await;
                        part.announce_finished(finished);
                        part.confirm_acts();
                    }
                    Err(e) if not_the_holder(&e) => return Err(e),
                    Err(e) => {
                        if let Some(id) = id {
                            tracing::error!(
                                "order ledger: order {id} cannot be written and is held: {e}"
                            );
                        } else {
                            tracing::error!(
                                "order ledger: robot payload memory or fleet state cannot be written and is held: {e}"
                            );
                        }
                        last = Some(e);
                        failed.absorb(part);
                    }
                }
            }
            failed.drop_superseded(&written);
            *batch = failed;
            match last {
                Some(e) => Err(e),
                None if batch.is_empty() => Ok(()),
                None => Err(sqlx::Error::Database(first)),
            }
        }
        Err(e) => Err(e),
    }
}

/// Say that every tick up to `tick` is in the ledger, `refused` aside.
fn mark(marks: &watch::Sender<Committed>, tick: u64, refused: Refused) {
    marks.send_if_modified(|committed| {
        if tick < committed.tick || (tick == committed.tick && *committed.refused == refused) {
            return false;
        }
        *committed = Committed {
            tick,
            refused: Arc::new(refused),
        };
        true
    });
}

async fn run_writer(
    ledger: Ledger,
    host: QueuedHost,
    mut rx: mpsc::UnboundedReceiver<Message>,
    backlog: Arc<AtomicUsize>,
    finished: mpsc::UnboundedSender<Uuid>,
    marks: watch::Sender<Committed>,
) {
    let system = host.system();
    // Whole ticks, waiting to commit; and what arrived since the last tick end.
    let mut batch = Batch::default();
    let mut open: Vec<Message> = Vec::new();
    // The last tick whose messages are in `batch` or already written.
    let mut ended = 0_u64;
    let mut take = |message: Message, batch: &mut Batch, ended: &mut u64| match message {
        Message::TickEnd(tick) => {
            for message in open.drain(..) {
                batch.push(message);
            }
            *ended = tick;
        }
        message => {
            backlog.fetch_sub(1, Ordering::Relaxed);
            open.push(message);
        }
    };
    let mut backoff = MIN_BACKOFF;
    let mut stalled = false;
    let mut backlogged = false;
    loop {
        while batch.is_empty() {
            // Nothing waits to be written: every ended tick is in.
            mark(&marks, ended, Refused::default());
            match rx.recv().await {
                Some(message) => take(message, &mut batch, &mut ended),
                None => return,
            }
        }
        while let Ok(message) = rx.try_recv() {
            take(message, &mut batch, &mut ended);
        }

        let held = backlog.load(Ordering::Relaxed) + batch.message_count();
        if held >= BACKLOG_WARN && !backlogged {
            tracing::warn!("order ledger: {held} order changes waiting to be written");
        }
        backlogged = held >= BACKLOG_WARN;

        match flush(&ledger, &host, &mut batch, system, &finished).await {
            Ok(()) => {
                mark(&marks, ended, Refused::default());
                if stalled {
                    tracing::info!("order ledger: writing again; held reports published");
                }
                stalled = false;
                ledger.health().writer_failing(false);
                backoff = MIN_BACKOFF;
            }
            Err(e) if not_the_holder(&e) => {
                tracing::error!(
                    "order ledger: {e}; what it had not written is dropped and nothing more is \
                     written — the fleet that holds the lease goes by its own"
                );
                // The ledger answered. Read as one that takes no writes, it would have
                // the robots' own moves sent without it.
                ledger.health().writer_failing(false);
                return;
            }
            Err(e) => {
                // With the database up, what is left is what it refuses; the
                // rest of the ended ticks is in and must not wait on it.
                if matches!(e, sqlx::Error::Database(_)) {
                    let refused = Refused {
                        orders: batch.order_ids().into_iter().collect(),
                        states: batch.states.keys().cloned().collect(),
                        slots: batch.robots_with_slots(),
                    };
                    mark(&marks, ended, refused);
                }
                if !stalled {
                    tracing::warn!(
                        "order ledger: write failed, holding {} reports and retrying — \
                         the upstream hears nothing until they are written: {e}",
                        batch.events.len()
                    );
                }
                stalled = true;
                // A refused order is the ledger answering; only a database
                // that cannot be reached is down.
                ledger
                    .health()
                    .writer_failing(!matches!(e, sqlx::Error::Database(_)));
                tokio::time::sleep(backoff).await;
                backoff = (backoff * 2).min(MAX_BACKOFF);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use probe_host_interface::{HostEndReason, HostOrderState};

    fn report(state: HostOrderState) -> Message {
        Message::Report(Box::new(
            OrderStatusReport::new("MES-1", Uuid::nil(), state, 0).with_ending(
                Some(HostEndReason::TaskFailed),
                Some(HostPayloadLocation::Unknown),
            ),
        ))
    }

    /// A held order's report does not end its row: the order is restored on a
    /// restart, and its cause is not written as the order's end reason until
    /// the order does end.
    #[test]
    fn an_exception_report_leaves_the_order_open() {
        let mut batch = Batch::default();
        batch.push(report(HostOrderState::Exception));
        let patch = &batch.rows[&Uuid::nil()];
        assert!(!patch.terminal);
        assert_eq!(patch.end_reason, None);
        assert_eq!(patch.payload_location, None);

        batch.push(report(HostOrderState::Failed));
        let patch = &batch.rows[&Uuid::nil()];
        assert!(patch.terminal);
        assert_eq!(patch.end_reason.as_deref(), Some("task_failed"));
        assert!(patch.payload_location.is_some());
    }

    /// The row keeps the fleet's own reason, where the upstream hears a coarser one or none.
    #[test]
    fn a_row_keeps_the_reason_the_fleet_has() {
        for (told, own) in [
            (Some(HostEndReason::OperatorCancel), "held_by_person"),
            (None, "payload_unread"),
        ] {
            let ended = OrderStatusReport::new("MES-1", Uuid::nil(), HostOrderState::Failed, 0)
                .with_ending(told, None)
                .with_fleet_reason(Some(own.to_owned()));
            let mut batch = Batch::default();
            batch.push(Message::Report(Box::new(ended)));
            let patch = &batch.rows[&Uuid::nil()];
            assert_eq!(patch.end_reason.as_deref(), Some(own));
        }
    }

    /// The ledger keeps what says where the payload ended up beside the place, and writes a
    /// place with nothing said of it as before.
    #[test]
    fn a_payload_location_is_kept_with_its_grounds() {
        use probe_host_interface::HostPayloadEvidence;

        let robot_id = Uuid::nil();
        let report = |grounds| {
            let location = Some(HostPayloadLocation::OnRobot { robot_id });
            Message::Report(Box::new(
                OrderStatusReport::new("MES-1", Uuid::nil(), HostOrderState::Failed, 0)
                    .with_ending(None, location)
                    .with_payload_grounds(grounds),
            ))
        };
        let kept = |message| {
            let mut batch = Batch::default();
            batch.push(message);
            batch.rows[&Uuid::nil()].payload_location.clone()
        };
        assert_eq!(
            kept(report(None)),
            Some(serde_json::json!({ "kind": "on_robot", "robot_id": robot_id }))
        );
        let said = HostPayloadGrounds {
            node_id: Some("B".to_owned()),
            evidence: Some(HostPayloadEvidence::Handshake),
            known_at_ms: Some(1_700),
        };
        assert_eq!(
            kept(report(Some(said))),
            Some(serde_json::json!({
                "kind": "on_robot",
                "robot_id": robot_id,
                "node_id": "B",
                "evidence": "handshake",
                "known_at_ms": 1_700,
            }))
        );
    }

    /// A handle whose writer is the test: what it sends, and the marks to move.
    fn handle() -> (
        OutboxHandle,
        mpsc::UnboundedReceiver<Message>,
        watch::Sender<Committed>,
    ) {
        let (tx, sent) = mpsc::unbounded_channel();
        let (_, committed) = mpsc::unbounded_channel();
        let (marks_tx, marks) = watch::channel(Committed::default());
        let outbox = OutboxHandle {
            tx,
            backlog: Arc::new(AtomicUsize::new(0)),
            sent: HashMap::new(),
            moves_sent: HashMap::new(),
            state_sent: HashMap::new(),
            slots_sent: HashMap::new(),
            committed,
            ticks: 0,
            marks,
            writer_gone: false,
            ledger: watch::channel(None).1,
        };
        (outbox, sent, marks_tx)
    }

    fn refuses(order: Uuid) -> Refused {
        Refused {
            orders: HashSet::from([order]),
            ..Refused::default()
        }
    }

    fn row(order_id: Uuid, record: &str) -> OrderLedgerRow {
        OrderLedgerRow {
            order_id,
            external_id: String::new(),
            source: OrderSource::OrderSimulator,
            state: crate::order::OrderState::Processing,
            cancel_kind: None,
            record: serde_json::json!(record),
            missions: serde_json::json!([]),
            bindings: serde_json::json!({}),
            moves: Vec::new(),
        }
    }

    /// An order is held back while the ledger lacks its latest snapshot and no
    /// longer: one whose snapshot is written is free even when the writer is
    /// behind with another's, and one the ledger refuses stays out.
    #[tokio::test]
    async fn an_order_is_unwritten_until_its_own_snapshot_is_in() {
        let (mut outbox, _sent, marks) = handle();
        let (steady, changing) = (Uuid::new_v4(), Uuid::new_v4());
        let rows = |changing_record| vec![row(steady, "a"), row(changing, changing_record)];

        let unwritten = outbox.settle(rows("a"), Duration::ZERO).await;
        assert_eq!(unwritten.orders, HashSet::from([steady, changing]));
        assert!(!outbox.keeps_up());

        mark(&marks, 1, Refused::default());
        assert!(outbox.keeps_up());
        let unwritten = outbox.settle(rows("b"), Duration::ZERO).await;
        assert_eq!(unwritten.orders, HashSet::from([changing]));

        mark(&marks, 2, refuses(steady));
        let unwritten = outbox.settle(rows("b"), Duration::ZERO).await;
        assert_eq!(unwritten.orders, HashSet::from([steady]));
    }

    /// A writer that has stopped writes nothing more: a new order, and a new
    /// snapshot of one already written, stay held; an unchanged one stays free.
    #[tokio::test]
    async fn a_stopped_writer_holds_every_change_after_it() {
        let (mut outbox, receiver, marks) = handle();
        let (steady, changing) = (Uuid::new_v4(), Uuid::new_v4());
        outbox
            .settle(vec![row(steady, "a"), row(changing, "a")], Duration::ZERO)
            .await;
        mark(&marks, 1, Refused::default());
        drop(receiver);

        let new = Uuid::new_v4();
        let unwritten = outbox
            .settle(
                vec![row(steady, "a"), row(changing, "b"), row(new, "a")],
                Duration::ZERO,
            )
            .await;
        assert_eq!(unwritten.orders, HashSet::from([changing, new]));
        assert!(!outbox.keeps_up());
    }

    /// An order the ledger refuses is not held: the ledger has not caught up
    /// while it waits, so the tick is not given another wait for it.
    #[tokio::test]
    async fn a_refused_order_keeps_the_ledger_behind() {
        let (mut outbox, _sent, marks) = handle();
        let id = Uuid::new_v4();
        outbox.settle(vec![row(id, "a")], Duration::ZERO).await;
        mark(&marks, 1, refuses(id));
        assert!(!outbox.keeps_up());
        mark(&marks, 1, Refused::default());
        assert!(outbox.keeps_up());
    }

    /// Work goes out on the ledger's word of its robot: a robot is held back while its
    /// record lacks its latest change and no longer, however far behind the writer is with
    /// another's, and stays held back while the ledger refuses the record. What else the
    /// fleet decided about a robot holds nothing back.
    #[tokio::test]
    async fn a_robot_is_unwritten_until_the_record_of_its_work_is_in() {
        let (mut outbox, _sent, marks) = handle();
        let (steady, changing) = (Uuid::from_u128(1), Uuid::from_u128(2));
        let [work, way] = SENT_RECORDS;
        let offer = |rows: &[(Uuid, &str, u32)]| LedgerOffer {
            fleet_state: Some(
                rows.iter()
                    .map(|(robot_id, kind, body)| crate::persist::FleetStateRow {
                        robot_id: *robot_id,
                        kind: (*kind).to_owned(),
                        body: serde_json::json!(body),
                    })
                    .collect(),
            ),
            ..LedgerOffer::default()
        };
        let first = [(steady, work, 1), (changing, way, 1)];
        let unwritten = outbox.settle_stamped(offer(&first), Duration::ZERO).await;
        assert_eq!(unwritten.robots, HashSet::from([steady, changing]));

        mark(&marks, 1, Refused::default());
        let second = [(steady, work, 1), (changing, way, 2)];
        for _ in 0..2 {
            let unwritten = outbox.settle_stamped(offer(&second), Duration::ZERO).await;
            assert_eq!(unwritten.robots, HashSet::from([changing]));
        }
        // Its change went with the first of the two ticks since.
        mark(&marks, 2, Refused::default());
        let other = [
            (steady, work, 1),
            (steady, "own_move", 1),
            (changing, way, 2),
        ];
        let unwritten = outbox.settle_stamped(offer(&other), Duration::ZERO).await;
        assert_eq!(unwritten, Unwritten::default());

        let refused = Refused {
            states: HashSet::from([(steady, work.to_owned())]),
            ..Refused::default()
        };
        mark(&marks, 4, refused);
        let unwritten = outbox.settle_stamped(offer(&other), Duration::ZERO).await;
        assert_eq!(unwritten.robots, HashSet::from([steady]));
        mark(&marks, 5, Refused::default());
        assert!(outbox.keeps_up());
    }

    fn slot(slot: &str, aboard: bool) -> SlotMark {
        SlotMark {
            slot: Some(slot.to_owned()),
            aboard,
            ..SlotMark::default()
        }
    }

    fn change(robot_id: Uuid, order_id: Option<Uuid>, slots: Vec<SlotMark>) -> PayloadRow {
        PayloadRow {
            robot_id,
            aboard: true,
            slots,
            order_id,
            actor: None,
            done: None,
        }
    }

    /// No work goes to a robot while the ledger lacks what one of its slots holds, or refuses
    /// it: the next run would take the slot for what it was. A robot of one slot is held back
    /// for nothing it was not before.
    #[tokio::test]
    async fn a_robot_is_unwritten_until_the_rows_of_its_slots_are_in() {
        let (mut outbox, _sent, marks) = handle();
        let (by_slot, of_one) = (Uuid::from_u128(1), Uuid::from_u128(2));
        outbox.payload(change(by_slot, None, vec![slot("A1", true)]));
        outbox.payload(change(of_one, None, Vec::new()));
        let nothing = LedgerOffer::default;
        let unwritten = outbox.settle_stamped(nothing(), Duration::ZERO).await;
        assert_eq!(unwritten.robots, HashSet::from([by_slot]));
        let refused = Refused {
            slots: HashSet::from([by_slot]),
            ..Refused::default()
        };
        mark(&marks, 1, refused);
        assert!(!outbox.keeps_up());
        let unwritten = outbox.settle_stamped(nothing(), Duration::ZERO).await;
        assert_eq!(unwritten.robots, HashSet::from([by_slot]));
        mark(&marks, 2, Refused::default());
        let unwritten = outbox.settle_stamped(nothing(), Duration::ZERO).await;
        assert_eq!(unwritten, Unwritten::default());
    }

    /// A change held back while a newer one of its robot is written stays for the slots the
    /// newer one said nothing of, without the robot's own row, and is let go with none left.
    #[test]
    fn a_change_held_back_is_written_for_the_slots_none_has_spoken_of_since() {
        let (robot, other) = (Uuid::new_v4(), Uuid::new_v4());
        let mut batch = Batch::default();
        for row in [
            change(robot, None, vec![slot("A1", true), slot("A2", true)]),
            change(robot, None, vec![slot("A2", true)]),
            change(other, None, vec![slot("A2", true)]),
            change(robot, None, vec![slot("A2", false)]),
        ] {
            batch.push(Message::Payload(Box::new(row)));
        }
        let newest = batch.payloads.pop().expect("the last");
        let mut written = Written::default();
        written.note(&[newest]);
        batch.drop_superseded(&written);
        let left: Vec<_> = batch
            .payloads
            .iter()
            .map(|(made, row)| (*made, row.robot_id, row.slots.clone()))
            .collect();
        assert_eq!(
            left,
            [
                (1, robot, vec![slot("A1", true)]),
                (3, other, vec![slot("A2", true)]),
            ]
        );
        assert!(
            batch.slots_only.contains(&1),
            "its robot's row is overtaken"
        );
        assert!(!batch.slots_only.contains(&3));
        assert_eq!(batch.robots_with_slots(), HashSet::from([robot, other]));
    }

    /// Taken apart, what the fleet decided about each robot stands alone, after all that is
    /// to be deleted.
    #[test]
    fn a_refused_row_of_one_robot_holds_back_no_other_robots() {
        let robots = [1, 2, 3].map(Uuid::from_u128);
        let mut batch = Batch::default();
        for (robot_id, kind, body) in [
            (robots[0], "a", Some(1)),
            (robots[0], "b", Some(1)),
            (robots[1], "a", Some(1)),
            (robots[2], "a", None),
        ] {
            batch.push(Message::State(Box::new(StateChange {
                robot_id,
                kind: kind.to_owned(),
                body: body.map(|body| serde_json::json!(body)),
            })));
        }
        let parts = batch.take_apart();
        let rows: Vec<Vec<(Uuid, &str)>> = parts
            .iter()
            .map(|(_, part)| {
                let rows = part.states.keys();
                rows.map(|(robot, kind)| (*robot, kind.as_str())).collect()
            })
            .collect();
        assert_eq!(
            rows,
            [
                vec![(robots[2], "a")],
                vec![(robots[0], "a"), (robots[0], "b")],
                vec![(robots[1], "a")],
            ]
        );
    }

    /// The orders whose rows the writer was sent since last asked, in order.
    fn rows_sent(sent: &mut mpsc::UnboundedReceiver<Message>) -> Vec<Uuid> {
        let mut rows = Vec::new();
        while let Ok(message) = sent.try_recv() {
            if let Message::Row(row) = message {
                rows.push(row.order_id);
            }
        }
        rows
    }

    /// An offer of `orders`, each under the stamp of its number, with `rows`.
    fn stamped(orders: &[(Uuid, u64)], rows: Vec<OrderLedgerRow>) -> LedgerOffer {
        LedgerOffer {
            stamps: orders
                .iter()
                .map(|(order, n)| (*order, LedgerStamp::numbered(*n)))
                .collect(),
            rows,
            ..LedgerOffer::default()
        }
    }

    /// An order whose stamp stands is not asked for and, with no row handed over,
    /// stays as written as it was; one whose stamp moved is asked for alone, and
    /// its row is sent if its content changed and not if it did not.
    #[tokio::test]
    async fn only_an_order_whose_stamp_moved_has_its_row_read() {
        let (mut outbox, mut sent, marks) = handle();
        let (steady, changing) = (Uuid::new_v4(), Uuid::new_v4());
        let under = |n| [(steady, 1), (changing, n)];
        let wanted = |outbox: &OutboxHandle, n| outbox.wants(&stamped(&under(n), vec![]).stamps);

        assert_eq!(
            wanted(&outbox, 1),
            HashSet::from([steady, changing]),
            "never handed over"
        );
        let first = stamped(&under(1), vec![row(steady, "a"), row(changing, "a")]);
        let unwritten = outbox.settle_stamped(first, Duration::ZERO).await;
        assert_eq!(unwritten.orders, HashSet::from([steady, changing]));
        assert_eq!(rows_sent(&mut sent), [steady, changing]);
        mark(&marks, 1, Refused::default());

        // No stamp moved: no row is asked for, none is sent, both stay written.
        assert!(wanted(&outbox, 1).is_empty());
        let unwritten = outbox
            .settle_stamped(stamped(&under(1), vec![]), Duration::ZERO)
            .await;
        assert!(unwritten.orders.is_empty(), "{unwritten:?}");
        assert!(rows_sent(&mut sent).is_empty());
        mark(&marks, 2, Refused::default());

        // One stamp moved over a row that changed: asked for alone, and sent.
        assert_eq!(wanted(&outbox, 2), HashSet::from([changing]));
        let unwritten = outbox
            .settle_stamped(stamped(&under(2), vec![row(changing, "b")]), Duration::ZERO)
            .await;
        assert_eq!(unwritten.orders, HashSet::from([changing]));
        assert_eq!(rows_sent(&mut sent), [changing]);
        mark(&marks, 3, Refused::default());

        // A stamp that moved over a row that did not: read, not sent again, and
        // the order stays written under its new stamp.
        assert_eq!(wanted(&outbox, 3), HashSet::from([changing]));
        let unwritten = outbox
            .settle_stamped(stamped(&under(3), vec![row(changing, "b")]), Duration::ZERO)
            .await;
        assert!(unwritten.orders.is_empty(), "{unwritten:?}");
        assert!(rows_sent(&mut sent).is_empty());
        assert!(wanted(&outbox, 3).is_empty());
    }

    /// An order whose stamp moved and whose row did not come stays unwritten,
    /// whatever the writer marks, and is asked for again; once its row comes it
    /// is sent, though its content is what was last sent, and written when that
    /// tick is.
    #[tokio::test]
    async fn an_order_owed_its_row_stays_unwritten_until_the_row_comes() {
        let (mut outbox, mut sent, marks) = handle();
        let order = Uuid::new_v4();
        outbox
            .settle_stamped(
                stamped(&[(order, 1)], vec![row(order, "a")]),
                Duration::ZERO,
            )
            .await;
        mark(&marks, 1, Refused::default());
        assert_eq!(rows_sent(&mut sent), [order]);

        for tick in 2..=3 {
            let unwritten = outbox
                .settle_stamped(stamped(&[(order, 2)], vec![]), Duration::ZERO)
                .await;
            assert_eq!(unwritten.orders, HashSet::from([order]), "tick {tick}");
            mark(&marks, tick, Refused::default());
        }
        assert!(rows_sent(&mut sent).is_empty());
        let moved = stamped(&[(order, 2)], vec![]).stamps;
        assert_eq!(outbox.wants(&moved), HashSet::from([order]));

        let unwritten = outbox
            .settle_stamped(
                stamped(&[(order, 2)], vec![row(order, "a")]),
                Duration::ZERO,
            )
            .await;
        assert_eq!(
            unwritten.orders,
            HashSet::from([order]),
            "sent, not yet marked"
        );
        assert_eq!(rows_sent(&mut sent), [order]);
        mark(&marks, 4, Refused::default());
        assert!(outbox.wants(&moved).is_empty());
        let unwritten = outbox
            .settle_stamped(stamped(&[(order, 2)], vec![]), Duration::ZERO)
            .await;
        assert!(unwritten.orders.is_empty(), "{unwritten:?}");
    }

    /// The ledger holds an order once the tick its row last changed in is written, and not
    /// where it refuses that row. One it was never handed it does not hold.
    #[tokio::test]
    async fn an_order_is_held_once_its_last_row_is_written() {
        let (mut outbox, _sent, marks) = handle();
        let (order, other) = (Uuid::new_v4(), Uuid::new_v4());
        assert!(!outbox.holds(order));
        outbox.offer(vec![row(order, "a")]);
        assert!(!outbox.holds(order));
        mark(&marks, 1, Refused::default());
        assert!(outbox.holds(order));
        outbox.offer(vec![row(order, "a"), row(other, "a")]);
        assert!(outbox.holds(order) && !outbox.holds(other));
        let refused = Refused {
            orders: HashSet::from([order]),
            ..Refused::default()
        };
        mark(&marks, 2, refused);
        assert!(!outbox.holds(order) && outbox.holds(other));
    }

    /// An order handed over with no stamp, and one that was let go and is held
    /// again, are asked for: nothing says their row is the one last read.
    #[tokio::test]
    async fn an_order_with_no_stamp_on_record_is_asked_for() {
        let (mut outbox, mut sent, _marks) = handle();
        let order = Uuid::new_v4();
        let held = stamped(&[(order, 1)], vec![]).stamps;
        outbox.offer(vec![row(order, "a")]);
        assert_eq!(rows_sent(&mut sent), [order]);
        assert_eq!(outbox.wants(&held), HashSet::from([order]), "no stamp");

        outbox.offer_stamped(stamped(&[(order, 1)], vec![row(order, "a")]));
        assert!(rows_sent(&mut sent).is_empty(), "the row it already sent");
        assert!(outbox.wants(&held).is_empty());

        outbox.offer_stamped(LedgerOffer::default());
        assert_eq!(outbox.wants(&held), HashSet::from([order]), "let go");
    }

    /// Where each order is retried alone, what its ending left aboard a robot
    /// goes with it; a payload a person settled goes with no order.
    #[test]
    fn an_order_retried_alone_takes_its_payload_mark_along() {
        let (order, other) = (Uuid::new_v4(), Uuid::new_v4());
        let mark = |order_id: Option<Uuid>| {
            Message::Payload(Box::new(PayloadRow {
                robot_id: Uuid::new_v4(),
                aboard: true,
                slots: Vec::new(),
                order_id,
                actor: None,
                done: None,
            }))
        };
        let mut batch = Batch::default();
        for message in [mark(Some(order)), mark(None), mark(Some(other))] {
            batch.push(message);
        }
        let part = batch.take_order(order);
        assert_eq!(part.payloads.len(), 1);
        assert_eq!(part.payloads[0].1.order_id, Some(order));
        assert_eq!(batch.payloads.len(), 2);
    }

    /// Taken apart, payload changes keep the order they were made in, an order's
    /// between two a person made too. Held back while a newer one of its robot is
    /// written, the older is let go, not written after it as the robot's last word;
    /// one of another robot, and a newer one of the same, stay.
    #[test]
    fn a_payload_change_held_back_is_let_go_once_a_newer_one_is_written() {
        let (robot, other) = (Uuid::new_v4(), Uuid::new_v4());
        // The greater id first: orders are committed by id, not as they ended.
        let orders = [Uuid::from_u128(2), Uuid::from_u128(1)];
        let mark = |robot_id, aboard, order_id| {
            Message::Payload(Box::new(PayloadRow {
                robot_id,
                aboard,
                slots: Vec::new(),
                order_id,
                actor: None,
                done: None,
            }))
        };
        let mut batch = Batch::default();
        for order in orders {
            batch.push(Message::Row(Box::new(row(order, "a"))));
        }
        batch.push(mark(robot, true, Some(orders[0])));
        batch.push(mark(other, true, Some(orders[0])));
        batch.push(mark(robot, false, None));
        batch.push(mark(robot, true, Some(orders[1])));
        let mut parts = batch.take_apart();
        let made: Vec<(Option<Uuid>, Vec<u64>)> = parts
            .iter()
            .map(|(id, part)| (*id, part.payloads.iter().map(|(made, _)| *made).collect()))
            .collect();
        assert_eq!(
            made,
            [
                (Some(orders[0]), vec![1, 2]),
                (None, vec![3]),
                (Some(orders[1]), vec![4]),
            ]
        );
        let (_, mut held) = parts.remove(0);
        let written = Written {
            robots: HashMap::from([(robot, 3)]),
            ..Written::default()
        };
        held.drop_superseded(&written);
        assert_eq!(
            held.payloads
                .iter()
                .map(|(_, row)| row.robot_id)
                .collect::<Vec<_>>(),
            [other]
        );
        assert_eq!(held.rows.len(), 1, "its order is written all the same");
        let (_, mut newer) = parts.remove(1);
        newer.drop_superseded(&written);
        assert_eq!(newer.payloads.len(), 1);
        held.payloads_made = 4;
        held.absorb(newer);
        held.push(mark(robot, false, None));
        let made: Vec<u64> = held.payloads.iter().map(|(made, _)| *made).collect();
        assert_eq!(made, [2, 4, 5], "numbered on after those held back");
    }
}
