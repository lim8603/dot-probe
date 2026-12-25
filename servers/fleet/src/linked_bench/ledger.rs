//! The order ledger in memory: what the last commit wrote, as the text the
//! database would hold it in, and nothing a fleet run had not handed over.

use std::collections::HashSet;
use std::time::Duration;

use uuid::Uuid;

use crate::fleet_core::{LedgerOffer, OrderLedgerRow};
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

/// See the module.
#[derive(Default)]
pub(super) struct MemoryLedger {
    /// Every order ever handed over, the first first. A finished one stays.
    rows: Vec<Row>,
    /// Robot, kind and body.
    fleet_state: Vec<(Uuid, String, String)>,
    /// Orders finished since the last [`Self::take_committed`].
    finished: Vec<Uuid>,
}

impl MemoryLedger {
    /// Writes `offer` whole, as one transaction of the ledger's does. Orders that
    /// waiting raised go to the event history alone, which no restart reads.
    ///
    /// # Panics
    ///
    /// When a payload changed hands: this ledger does not keep that, and would
    /// lose it without a word.
    pub(super) fn commit(&mut self, offer: LedgerOffer) {
        assert!(
            offer.payload_marks.is_empty(),
            "the bench ledger keeps no payloads: {:?}",
            offer.payload_marks
        );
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
        let read = |text: &str| serde_json::from_str(text).expect("the ledger holds JSON");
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
        snapshot
    }

    fn unfinished(&self) -> impl Iterator<Item = &Row> {
        self.rows.iter().filter(|row| !row.state.is_terminal())
    }

    /// Each unfinished order by its upstream id, with all its row says.
    pub(super) fn under_way(&self) -> impl Iterator<Item = (&str, String)> {
        self.unfinished().map(|row| {
            let text = [&*row.record, &*row.missions, &*row.bindings].join("\n");
            (row.external_id.as_str(), text)
        })
    }

    pub(super) fn holds(&self, external_id: &str) -> bool {
        self.rows.iter().any(|row| row.external_id == external_id)
    }
}

/// The tasks in an order's `missions`, read where the ledger's own query does.
fn tasks_of(missions: &serde_json::Value) -> Vec<Uuid> {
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
        HashSet::new()
    }
}
