//! The order ledger in memory: what the last commit wrote, as the text the
//! database would hold it in, and nothing a fleet run had not handed over.

use std::collections::{BTreeSet, VecDeque};
use std::sync::Arc;
use std::time::Duration;

use probe_host_interface::{
    HostEndReason, HostOrder, HostOrderState, HostWithdrawal, OrderStatusReport,
};
use tokio::sync::broadcast::error::TryRecvError;
use tokio::sync::{Notify, broadcast};
use tokio::time::Instant;
use uuid::Uuid;

use crate::fleet_core::{LedgerOffer, OrderLedgerRow, SENT_RECORDS};
use crate::host_queue::{Published, QueuedHost};
use crate::order::{OrderSource, OrderState};
use crate::persist::{FleetPersistSnapshot, FleetStateRow, StoredOrder};
use crate::runtime::{DispatchGate, Unwritten};

#[derive(PartialEq)]
struct Row {
    order_id: Uuid,
    external_id: String,
    source: OrderSource,
    state: OrderState,
    record: String,
    missions: String,
    bindings: String,
}

impl Row {
    fn of(row: &OrderLedgerRow) -> Self {
        Self {
            order_id: row.order_id,
            external_id: row.external_id.clone(),
            source: row.source,
            state: row.state,
            record: row.record.to_string(),
            missions: row.missions.to_string(),
            bindings: row.bindings.to_string(),
        }
    }
}

/// An unfinished order as the ledger holds it.
pub(super) struct UnderWay<'a> {
    pub(super) external_id: &'a str,
    pub(super) order_id: Uuid,
    /// All its row says.
    pub(super) text: String,
    /// The robots it has to do with: those its row binds it to, and those the fleet
    /// decided something about one of its tasks for, as work held for a robot not
    /// heard to answer is bound to none in the row.
    pub(super) robots: Vec<Uuid>,
}

/// One thing the ledger was handed, or read, in the order it was.
#[cfg_attr(
    not(feature = "serve"),
    expect(dead_code, reason = "a build without the database plays no tape")
)]
pub(super) enum Taped {
    /// A fleet run connected.
    Connected,
    Received(HostOrder),
    Withdrawn(HostWithdrawal),
    Committed {
        reports: Vec<OrderStatusReport>,
        offer: LedgerOffer,
    },
    /// The run connected is gone, with what a next one would restore from.
    Gone(Box<FleetPersistSnapshot>),
}

/// What a fleet run handed over and the ledger has yet to write.
struct Handed {
    at: Instant,
    /// When the tick that handed it over began.
    tick: std::time::Instant,
    reports: Vec<OrderStatusReport>,
    offer: LedgerOffer,
}

/// See the module.
#[derive(Default)]
pub(crate) struct MemoryLedger {
    /// How long after it is handed something the ledger holds it. What it does not hold yet
    /// goes with the run that handed it over.
    pub(crate) lag: Duration,
    /// Not written yet, the first handed over first.
    waiting: VecDeque<Handed>,
    /// When the tick under way began, where a bench says.
    pub(super) tick: Option<std::time::Instant>,
    /// All it was handed, from when a test asks for it on.
    pub(super) tape: Option<Vec<Taped>>,
    /// Every order ever handed over, the first first. A finished one stays.
    rows: Vec<Row>,
    /// Robot, kind and body.
    fleet_state: Vec<(Uuid, String, String)>,
    /// Orders finished since the last [`Self::take_committed`].
    finished: Vec<Uuid>,
    /// What the run connected tells the upstream, written with the next commit.
    reports: Option<broadcast::Receiver<Published>>,
    /// Every status written, the first first, each with when the tick that said it began.
    statuses: Vec<(std::time::Instant, OrderStatusReport)>,
    /// Each withdrawal asked for, with its order and how many statuses stood before it.
    withdrawals: Vec<(HostWithdrawal, Uuid, usize)>,
    /// The robots the last change written leaves with a payload aboard.
    laden: BTreeSet<Uuid>,
    /// Told once the ledger holds what a tick is about to send. The ledger answers that
    /// tick no more: the run is to be cut off there.
    cut_once_written: Option<Arc<Notify>>,
}

impl MemoryLedger {
    /// Has what `host` is told from here on written with the commits.
    pub(super) fn connect(&mut self, host: &QueuedHost) {
        self.reports = Some(host.subscribe_status());
        self.note(|| Taped::Connected);
    }

    fn note(&mut self, what: impl FnOnce() -> Taped) {
        if let Some(tape) = &mut self.tape {
            tape.push(what());
        }
    }

    /// The run connected is gone, and what it had not written with it.
    pub(super) fn disconnect(&mut self) {
        self.reports = None;
        self.waiting.clear();
        self.cut_once_written = None;
        if self.tape.is_some() {
            let holds = Box::new(self.read_back());
            self.note(|| Taped::Gone(holds));
        }
    }

    /// Has the ledger hold from a day before that `robot` stood at `at`.
    pub(super) fn knows_place(&mut self, robot: Uuid, (x, y): (f64, f64)) {
        let place = serde_json::json!({"x": x, "y": y}).to_string();
        self.fleet_state
            .push((robot, "last_place".to_owned(), place));
    }

    /// Has the ledger not hold what it does of `robot` as `kind`: the run that decided it
    /// was gone before it was written.
    pub(super) fn forget(&mut self, robot: Uuid, kind: &str) {
        self.fleet_state
            .retain(|(of, is, _)| *of != robot || is != kind);
    }

    /// Writes `order`, which carries its id, as the server does before it says it took
    /// the order.
    pub(super) fn receive(&mut self, order: &HostOrder) {
        self.note(|| Taped::Received(order.clone()));
        let mut submitted = order.clone();
        self.rows.push(Row {
            order_id: submitted.order_id.take().expect("an order with its id"),
            external_id: order.external_id.clone(),
            source: OrderSource::Mes,
            state: OrderState::Received,
            record: serde_json::to_string(&submitted).expect("an order"),
            missions: "[]".to_owned(),
            bindings: "{}".to_owned(),
        });
    }

    /// Writes that the upstream asked to withdraw an order, as the server does before it
    /// says it heard. Returns whether that order was open.
    pub(super) fn withdraw(&mut self, request: &HostWithdrawal) -> bool {
        self.note(|| Taped::Withdrawn(request.clone()));
        let open = self
            .unfinished()
            .find(|row| row.external_id == request.external_id)
            .map(|row| row.order_id);
        self.withdrawals
            .extend(open.map(|order| (request.clone(), order, self.statuses.len())));
        open.is_some()
    }

    /// Whether a status written refuses `request`.
    pub(super) fn is_refused(&self, request: &HostWithdrawal) -> bool {
        let mut statuses = self.statuses.iter().map(|(_, status)| status);
        statuses.any(|status| status.external_id == request.external_id && refuses(status, request))
    }

    /// Whether `external_id` is an order that is not finished, taken in by a tick or not.
    pub(super) fn is_open(&self, external_id: &str) -> bool {
        self.unfinished().any(|row| row.external_id == external_id)
    }

    /// Where the row of `external_id`, an order that is not finished, has its payload go;
    /// `None` until a tick has taken the order in.
    pub(super) fn destination_of(&self, external_id: &str) -> Option<String> {
        let row = self
            .unfinished()
            .find(|row| row.external_id == external_id)?;
        let record: crate::order_manager::OrderRecord = serde_json::from_str(&row.record).ok()?;
        record.order().spec().destination().map(str::to_owned)
    }

    /// How many statuses written refuse a withdrawal of `external_id`.
    pub(super) fn refusals_of(&self, external_id: &str) -> usize {
        let statuses = self.statuses.iter().map(|(_, status)| status);
        let its = statuses.filter(|status| status.external_id == external_id);
        its.filter(|status| status.cancel_refusal.is_some()).count()
    }

    /// Has the next write a dispatch waits for be the last the run connected does, and
    /// says when it is done.
    pub(super) fn cut_once_written(&mut self) -> Arc<Notify> {
        Arc::clone(self.cut_once_written.insert(Arc::default()))
    }

    /// The last status written of `external_id`, with when the tick that said it began:
    /// what the upstream has heard of it, whichever run said so.
    pub(super) fn status_of(
        &self,
        external_id: &str,
    ) -> Option<&(std::time::Instant, OrderStatusReport)> {
        let mut last = self.statuses.iter().rev();
        last.find(|(_, status)| status.external_id == external_id)
    }

    /// Takes `offer` with what the upstream was told since the last one, to hold it once
    /// [`Self::lag`] has passed.
    pub(crate) fn hand_over(&mut self, offer: LedgerOffer) {
        let mut reports = Vec::new();
        while let Some(said) = &mut self.reports {
            match said.try_recv() {
                Ok(published) => reports.push(published.report),
                Err(TryRecvError::Lagged(lost)) => panic!("{lost} statuses came to no commit"),
                Err(TryRecvError::Empty | TryRecvError::Closed) => break,
            }
        }
        let at = Instant::now();
        let tick = self.tick.unwrap_or_else(crate::clock::now);
        self.waiting.push_back(Handed {
            at,
            tick,
            reports,
            offer,
        });
        self.write_due();
    }

    /// Writes what was handed over [`Self::lag`] ago or longer.
    fn write_due(&mut self) {
        while let Some(first) = self.waiting.front()
            && first.at.elapsed() >= self.lag
        {
            let first = self.waiting.pop_front().expect("the first");
            self.commit(first);
        }
    }

    /// Writes an offer whole with the reports made since the one before, as one
    /// transaction of the ledger's does. Orders that waiting raised go to the event history
    /// alone, which no restart reads.
    fn commit(&mut self, handed: Handed) {
        let Handed {
            tick,
            reports,
            offer,
            ..
        } = handed;
        self.note(|| Taped::Committed {
            reports: reports.clone(),
            offer: offer.clone(),
        });
        let said = reports.into_iter().map(|report| (tick, report));
        self.statuses.extend(said);
        for mark in offer.payload_marks {
            assert!(mark.slots.is_empty(), "no robot of the bench names a slot");
            if mark.aboard {
                self.laden.insert(mark.robot);
            } else {
                self.laden.remove(&mark.robot);
            }
        }
        for row in offer.rows {
            let row = Row::of(&row);
            let id = row.order_id;
            let ended = row.state.is_terminal();
            let known = self.rows.iter_mut().find(|held| held.order_id == id);
            let had_ended = known.as_ref().is_some_and(|held| held.state.is_terminal());
            match known {
                Some(held) => *held = row,
                None => self.rows.push(row),
            }
            if ended && !had_ended {
                self.finished.push(id);
            }
        }
        if let Some(state) = offer.fleet_state {
            self.fleet_state = state.iter().map(text_of).collect();
        }
    }

    /// The orders whose ending was written since the last call, which the core may
    /// let go of.
    pub(super) fn take_committed(&mut self) -> Vec<Uuid> {
        std::mem::take(&mut self.finished)
    }

    /// What the next fleet run restores from.
    pub(super) fn read_back(&self) -> FleetPersistSnapshot {
        let stored = self.unfinished().map(|row| StoredOrder {
            order_id: row.order_id,
            source: row.source,
            record: read(&row.record),
            missions: read(&row.missions),
            bindings: read(&row.bindings),
        });
        let (mut snapshot, unreadable) = FleetPersistSnapshot::from_stored(stored);
        assert!(
            unreadable.is_empty(),
            "every row reads back: {unreadable:?}"
        );
        snapshot.fleet_state = self
            .fleet_state
            .iter()
            .map(|(robot_id, kind, body)| FleetStateRow {
                robot_id: *robot_id,
                kind: kind.clone(),
                body: read(body),
            })
            .collect();
        let ended = self.rows.iter().filter(|row| row.state.is_terminal());
        snapshot.ended_tasks = ended
            .flat_map(|row| tasks_of(&read(&row.missions)))
            .collect();
        // No robot is known empty: only a person's word says so, and none is on the bench.
        snapshot.laden = self.laden.iter().copied().collect();
        snapshot.withdrawals = self
            .withdrawals
            .iter()
            .filter(|(request, order, before)| {
                let mut rows = self.unfinished();
                let row = rows.find(|row| row.order_id == *order);
                row.is_some_and(|row| self.withdrawal_stands(row, request, *before))
            })
            .map(|(request, ..)| request.clone())
            .collect();
        snapshot
    }

    /// Whether nothing written after the first `before` statuses answered `request` to
    /// withdraw `row`'s order, judged as the ledger's own query does.
    fn withdrawal_stands(&self, row: &Row, request: &HostWithdrawal, before: usize) -> bool {
        let since = self.statuses[before..].iter().map(|(_, status)| status);
        let mut since = since.filter(|status| status.order_id == row.order_id);
        let answered = since.any(|status| {
            let ends = status.end_reason == Some(HostEndReason::UpstreamCancel);
            ends && status.state != HostOrderState::Exception || refuses(status, request)
        });
        let bindings = read(&row.bindings);
        let holds = bindings["holds"].as_object().into_iter().flatten();
        let sent_on = bindings["redirects"].as_object().into_iter().flatten();
        let winding_up = bindings["winding_up"].as_object().into_iter().flatten();
        let mut holds = holds
            .map(|(_, hold)| hold)
            .chain(sent_on.map(|(_, on)| &on["hold"]))
            .chain(winding_up.map(|(_, hold)| hold));
        !answered
            && !holds.any(|hold| {
                let ends_as = &hold["outcome"]["kind"];
                hold["cause"] == "upstream_cancel"
                    && ends_as != "mission_failed"
                    && ends_as != "payload_mismatch"
                    || ends_as == "cancelled"
            })
    }

    fn unfinished(&self) -> impl Iterator<Item = &Row> {
        self.rows.iter().filter(|row| !row.state.is_terminal())
    }

    /// The unfinished orders among those `robots`.
    pub(super) fn under_way(&self, robots: &[Uuid]) -> Vec<UnderWay<'_>> {
        let robots_of = |row: &'_ Row| {
            let tasks: Vec<String> = tasks_of(&read(&row.missions))
                .iter()
                .map(Uuid::to_string)
                .collect();
            let held = |robot: &Uuid| {
                let mut state = self.fleet_state.iter().filter(|(id, ..)| id == robot);
                state.any(|(.., body)| tasks.iter().any(|task| body.contains(task)))
            };
            let named = |robot: &Uuid| row.bindings.contains(&robot.to_string());
            robots
                .iter()
                .copied()
                .filter(|robot| named(robot) || held(robot))
                .collect()
        };
        self.unfinished()
            .map(|row| UnderWay {
                external_id: &row.external_id,
                order_id: row.order_id,
                text: [&*row.record, &*row.missions, &*row.bindings].join("\n"),
                robots: robots_of(row),
            })
            .collect()
    }

    /// All that a run started now would know, for the log.
    pub(super) fn holds(&self) -> Vec<String> {
        let orders = self
            .unfinished()
            .map(|row| format!("{} {:?} {}", row.external_id, row.state, row.bindings));
        let state = self.fleet_state.iter();
        let state = state.map(|(robot, kind, body)| format!("{robot} {kind} {body}"));
        orders.chain(state).collect()
    }

    /// What the fleet decided about `robot` of `kind`, as text.
    pub(super) fn fleet_state(&self, robot: Uuid, kind: &str) -> Option<&str> {
        let mut rows = self.fleet_state.iter();
        rows.find(|(id, k, _)| *id == robot && k == kind)
            .map(|(.., body)| body.as_str())
    }
}

/// Whether `status` answers `request` with a refusal.
fn refuses(status: &OrderStatusReport, request: &HostWithdrawal) -> bool {
    let refusal = status.cancel_refusal.as_ref();
    refusal.is_some_and(|refusal| refusal.message_id == request.message_id)
}

/// `row` as the ledger holds it.
fn text_of(row: &FleetStateRow) -> (Uuid, String, String) {
    (row.robot_id, row.kind.clone(), row.body.to_string())
}

fn read(text: &str) -> serde_json::Value {
    serde_json::from_str(text).expect("the ledger holds JSON")
}

/// The tasks in an order's `missions` and those they took the place of, read where the
/// ledger's own query does.
pub(crate) fn tasks_of(missions: &serde_json::Value) -> Vec<Uuid> {
    let list = |value: &serde_json::Value| value.as_array().cloned().unwrap_or_default();
    list(missions)
        .iter()
        .flat_map(|mission| list(&mission["dag"]["tasks"]))
        .flat_map(|task| {
            let mut ids = list(&task["instead_of"]);
            ids.push(task["id"].clone());
            ids
        })
        .map(|id| {
            let id = id.as_str().expect("a task has an id");
            id.parse().expect("a task's id is a UUID")
        })
        .collect()
}

impl DispatchGate for MemoryLedger {
    fn keeps_up(&self) -> bool {
        self.waiting.is_empty()
    }

    fn holds(&self, order: Uuid) -> bool {
        let mut handed = self.waiting.iter().flat_map(|handed| &handed.offer.rows);
        !handed.any(|row| row.order_id == order && !self.rows.contains(&Row::of(row)))
    }

    async fn settle(&mut self, offer: LedgerOffer, within: Duration) -> Unwritten {
        let asked: Vec<Row> = offer.rows.iter().map(Row::of).collect();
        let records = offer.fleet_state.iter().flatten().map(text_of);
        let records: Vec<_> = records
            .filter(|(_, kind, _)| SENT_RECORDS.contains(&kind.as_str()))
            .collect();
        self.hand_over(offer);
        if let Some(last) = self.waiting.back() {
            let written = last.at + self.lag;
            tokio::time::sleep_until(written.min(Instant::now() + within)).await;
            self.write_due();
        }
        // Held is what no change still on its way takes back, were it only for a moment.
        let changes_order = |row: &Row| {
            let mut handed = self.waiting.iter().flat_map(|handed| &handed.offer.rows);
            handed.any(|other| other.order_id == row.order_id && Row::of(other) != *row)
        };
        let changes_record = |record: &(Uuid, String, String)| {
            let handed = self.waiting.iter();
            let mut handed = handed.filter_map(|handed| handed.offer.fleet_state.as_ref());
            handed.any(|rows| rows.iter().all(|row| text_of(row) != *record))
        };
        let orders = asked
            .iter()
            .filter(|row| !self.rows.contains(row) || changes_order(row));
        let robots = records
            .iter()
            .filter(|row| !self.fleet_state.contains(row) || changes_record(row));
        let unwritten = Unwritten {
            orders: orders.map(|row| row.order_id).collect(),
            robots: robots.map(|(robot, ..)| *robot).collect(),
        };
        if let Some(cut) = &self.cut_once_written
            && unwritten == Unwritten::default()
        {
            cut.notify_one();
            std::future::pending::<()>().await;
        }
        unwritten
    }
}
