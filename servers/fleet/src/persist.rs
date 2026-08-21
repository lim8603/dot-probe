//! Fleet restart recovery — the persistence seam (ADR-051 D1, TASK-170 S3·S4).
//!
//! The fleet holds its order ledger, mission DAGs, and robot bindings in memory,
//! so a process restart loses them. [`RecoveryPolicy`] is the operator's choice
//! (ADR-051 D1) for what happens then, and [`PersistPort`] is the hexagonal seam
//! the `FleetPersist` policy writes through.
//!
//! What ships here is the seam plus an in-process stub adapter
//! ([`InMemoryPersist`]). A **durable** adapter (file / `SQLite` / Redis) behind the
//! same port is the follow-up that makes recovery survive a real process restart;
//! the stub survives only a `FleetCore` rebuild within one process, which is
//! exactly enough to exercise save → restore in a test.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use uuid::Uuid;

use crate::ids::MissionId;
use crate::mission::Mission;
use crate::order_manager::OrderRecord;

/// What the fleet does with in-flight and queued orders across a restart
/// (ADR-051 D1 — Master #160: the operator chooses).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RecoveryPolicy {
    /// Persist nothing; the upstream re-submits queued orders after a restart
    /// (order-sim orphan→republish, a real MES re-send). In-flight work is not
    /// stored — the robot holds the mission it is executing, so its execution core
    /// is recovered from the robot's report rather than a store (the binding today;
    /// the mission progress once S3 wires it). What this policy gives up is the
    /// fidelity **beyond VDA5050's expressiveness** — the Probe-specific
    /// mission/task detail the dispatch projection dropped, plus the order wrapper
    /// — which only `FleetPersist` or the upstream restores. The default: it keeps
    /// the fleet stateless, extending ADR-039's "recovery is free".
    #[default]
    UpstreamResubmit,
    /// Persist the order ledger, mission DAGs, and bindings, reloading them on
    /// restart so in-flight and queued orders both survive independently of the
    /// upstream. Costs a durable store — the operator picks this when the site
    /// has no upstream re-submission contract to lean on.
    FleetPersist,
}

/// The recoverable slice of fleet state — the work-in-progress the restart would
/// otherwise lose. Master data (roster, world, templates, deadlines) is **not**
/// here: it comes back on its own when Solution re-pushes `InitFleet`/`SyncFleet`
/// (ADR-039), so persisting it would be a second, staler source of truth.
#[derive(Debug, Clone, Default)]
pub struct FleetPersistSnapshot {
    /// The order ledger.
    pub orders: Vec<OrderRecord>,
    /// The missions those orders became, with their task DAGs.
    pub missions: Vec<Mission>,
    /// task → robot pins (which robot is on which task).
    pub task_robot: HashMap<Uuid, Uuid>,
    /// mission → robot pins.
    pub mission_robot: HashMap<MissionId, Uuid>,
}

/// The seam the `FleetPersist` policy writes through. A durable implementation
/// serialises the snapshot; the stub below just keeps it in process memory.
pub trait PersistPort: Send {
    /// Store the latest snapshot, replacing any prior one.
    fn save(&mut self, snapshot: &FleetPersistSnapshot);
    /// Load the last stored snapshot, or `None` if nothing was ever saved.
    fn load(&self) -> Option<FleetPersistSnapshot>;
}

/// In-process persistence stub — the seam's default adapter.
///
/// Shares its store through an `Arc<Mutex<_>>`, so a clone handed to a second
/// [`FleetCore`] reads what the first saved. It does **not** survive a real
/// process restart (the store dies with the process); a durable adapter behind
/// [`PersistPort`] is the follow-up. Cloning shares the store, not copies it.
#[derive(Clone, Default)]
pub struct InMemoryPersist {
    store: Arc<Mutex<Option<FleetPersistSnapshot>>>,
}

impl InMemoryPersist {
    /// An empty store.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }
}

impl PersistPort for InMemoryPersist {
    fn save(&mut self, snapshot: &FleetPersistSnapshot) {
        // A poisoned lock means a prior holder panicked; recovering the guard is
        // correct here — the stored snapshot is plain data, not a broken invariant.
        *self
            .store
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(snapshot.clone());
    }

    fn load(&self) -> Option<FleetPersistSnapshot> {
        self.store
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }
}
