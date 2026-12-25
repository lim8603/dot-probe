//! The order ledger in memory: what the last commit wrote, as the text the
//! database would hold it in, and nothing a fleet run had not handed over.

use std::collections::{BTreeSet, HashSet};
use std::sync::Arc;
use std::time::Duration;

use probe_host_interface::{HostEndReason, HostOrder, OrderStatusReport};
use tokio::sync::broadcast::error::TryRecvError;
use tokio::sync::{Notify, broadcast};
use uuid::Uuid;

use crate::fleet_core::{LedgerOffer, OrderLedgerRow};
use crate::host_queue::{Published, QueuedHost};
use crate::order::{OrderSource, OrderState};
use crate::persist::{FleetPersistSnapshot, FleetStateRow, StoredOrder};
use crate::runtime::DispatchGate;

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
    Withdrawn(String),
    Committed {
        reports: Vec<OrderStatusReport>,
        offer: LedgerOffer,
    },
    /// The run connected is gone, with what a next one would restore from.
    Gone(Box<FleetPersistSnapshot>),
}

/// See the module.
#[derive(Default)]
pub(super) struct MemoryLedger {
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
    /// Every status written, the first first.
    statuses: Vec<OrderStatusReport>,
    /// By withdrawal asked for: its order, and how many statuses stood before it.
    withdrawals: Vec<(Uuid, usize)>,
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

    /// Writes that the upstream withdrew `external_id`, as the server does before it
    /// says it heard. Returns whether that order was open.
    pub(super) fn withdraw(&mut self, external_id: &str) -> bool {
        self.note(|| Taped::Withdrawn(external_id.to_owned()));
        let open = self
            .unfinished()
            .find(|row| row.external_id == external_id)
            .map(|row| row.order_id);
        self.withdrawals
            .extend(open.map(|order| (order, self.statuses.len())));
        open.is_some()
    }

    /// Has the next write a dispatch waits for be the last the run connected does, and
    /// says when it is done.
    pub(super) fn cut_once_written(&mut self) -> Arc<Notify> {
        Arc::clone(self.cut_once_written.insert(Arc::default()))
    }

    /// The last status written of `external_id`: what the upstream has heard of it,
    /// whichever run said so.
    pub(super) fn status_of(&self, external_id: &str) -> Option<&OrderStatusReport> {
        let mut last = self.statuses.iter().rev();
        last.find(|status| status.external_id == external_id)
    }

    /// Writes `offer` whole with what the upstream was told, as one transaction of the
    /// ledger's does. Orders that waiting raised go to the event history alone, which no
    /// restart reads.
    pub(super) fn commit(&mut self, offer: LedgerOffer) {
        let mut reports = Vec::new();
        while let Some(said) = &mut self.reports {
            match said.try_recv() {
                Ok(published) => reports.push(published.report),
                Err(TryRecvError::Lagged(lost)) => panic!("{lost} statuses came to no commit"),
                Err(TryRecvError::Empty | TryRecvError::Closed) => break,
            }
        }
        self.note(|| Taped::Committed {
            reports: reports.clone(),
            offer: offer.clone(),
        });
        self.statuses.append(&mut reports);
        for mark in offer.payload_marks {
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
            self.fleet_state = state
                .into_iter()
                .map(|row| (row.robot_id, row.kind, row.body.to_string()))
                .collect();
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
            .unfinished()
            .filter(|row| self.withdrawal_stands(row))
            .map(|row| row.external_id.clone())
            .collect();
        snapshot
    }

    /// Whether `row`'s order was withdrawn and nothing written since carried that out,
    /// judged as the ledger's own query does.
    fn withdrawal_stands(&self, row: &Row) -> bool {
        let mut asked = self.withdrawals.iter();
        let asked = asked.any(|(order, before)| {
            let mut since = self.statuses[*before..].iter();
            *order == row.order_id
                && !since.any(|status| {
                    status.order_id == *order
                        && status.end_reason == Some(HostEndReason::UpstreamCancel)
                })
        });
        let bindings = read(&row.bindings);
        let holds = bindings["holds"].as_object().into_iter().flatten();
        let sent_on = bindings["redirects"].as_object().into_iter().flatten();
        let mut holds = holds
            .map(|(_, hold)| hold)
            .chain(sent_on.map(|(_, on)| &on["hold"]));
        asked
            && !holds.any(|hold| {
                hold["cause"] == "upstream_cancel" || hold["outcome"]["kind"] == "cancelled"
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

fn read(text: &str) -> serde_json::Value {
    serde_json::from_str(text).expect("the ledger holds JSON")
}

/// The tasks in an order's `missions`, read where the ledger's own query does.
pub(super) fn tasks_of(missions: &serde_json::Value) -> Vec<Uuid> {
    let list = |value: &serde_json::Value| value.as_array().cloned().unwrap_or_default();
    list(missions)
        .iter()
        .flat_map(|mission| list(&mission["dag"]["tasks"]))
        .map(|task| {
            let id = task["id"].as_str().expect("a task has an id");
            id.parse().expect("a task's id is a UUID")
        })
        .collect()
}

impl DispatchGate for MemoryLedger {
    fn keeps_up(&self) -> bool {
        true
    }

    async fn settle(&mut self, offer: LedgerOffer, _: Duration) -> HashSet<Uuid> {
        self.commit(offer);
        if let Some(cut) = &self.cut_once_written {
            cut.notify_one();
            std::future::pending::<()>().await;
        }
        HashSet::new()
    }
}
