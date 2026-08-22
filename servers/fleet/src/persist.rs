//! Fleet restart recovery — the persistence seam (ADR-051 D1, TASK-170 S3·S4).
//!
//! The fleet holds its order ledger, mission DAGs, and robot bindings in memory,
//! so a process restart loses them. [`RecoveryPolicy`] is the operator's choice
//! (ADR-051 D1) for what happens then, and [`PersistPort`] is the hexagonal seam
//! the `FleetPersist` policy writes through.
//!
//! Two adapters ship behind the port. [`InMemoryPersist`] is the in-process stub
//! — it survives a `FleetCore` rebuild within one process, exactly enough to
//! exercise save → restore in a test, but dies with the process. [`SqlitePersist`]
//! (feature `persist-sqlite`, TASK-170 S3b) is the **durable** adapter that makes
//! recovery survive a real process restart: it serialises the snapshot into a
//! single-row `SQLite` table in WAL mode, so a fresh `fleet-serve` reloads the
//! order ledger, mission DAGs, and bindings the previous process wrote.
//!
//! `SQLite` (not the fleet crate's own DB) keeps the decision core free of a
//! database dependency — `rusqlite` is optional and gated by `persist-sqlite`
//! (which `serve` enables), so the default fleet lib still builds with no DB in
//! the tree (Master #164, following `probe-maintenance-sqlite`).

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};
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

/// The recovery policy a robot's capabilities *imply* (ADR-052 §6.1) — the
/// seam that makes [`RecoveryPolicy`] a capability derivation rather than a
/// manual toggle. A robot on a full-fidelity channel
/// ([`capability::FULL_FIDELITY_STATE`]) holds its complete execution truth, so
/// the fleet recovers in-flight work from the robot's report and needs no store
/// ([`RecoveryPolicy::UpstreamResubmit`], ADR-051 D2). A robot on a lossy
/// channel (VDA5050 — the projection drops Probe-specific mission/task detail,
/// [`VDA5050_CEILING`]) cannot be fully recovered from its report, so the fleet
/// must persist ([`RecoveryPolicy::FleetPersist`]).
///
/// Phase 0 contract fragment (conduit): nobody calls this yet. It anchors the
/// two ADRs together so the per-robot matcher (Phase 2) has the derivation to
/// call instead of an operator flag.
///
/// [`capability::FULL_FIDELITY_STATE`]: probe_fleet_interface::capability::FULL_FIDELITY_STATE
/// [`VDA5050_CEILING`]: probe_fleet_interface
#[must_use]
pub fn recovery_policy_for(caps: &probe_fleet_interface::Capabilities) -> RecoveryPolicy {
    if caps.has(probe_fleet_interface::capability::FULL_FIDELITY_STATE) {
        RecoveryPolicy::UpstreamResubmit
    } else {
        RecoveryPolicy::FleetPersist
    }
}

/// The recoverable slice of fleet state — the work-in-progress the restart would
/// otherwise lose. Master data (roster, world, templates, deadlines) is **not**
/// here: it comes back on its own when Solution re-pushes `InitFleet`/`SyncFleet`
/// (ADR-039), so persisting it would be a second, staler source of truth.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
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

/// Durable `SQLite` adapter for [`PersistPort`] (TASK-170 S3b).
///
/// The whole recoverable snapshot is one JSON blob in a single-row table, not a
/// normalised schema: the fleet reloads it atomically as a unit and never queries
/// a slice of it, so a row-per-order layout would buy nothing and cost a
/// migration every time [`FleetPersistSnapshot`] grows a field. WAL mode gives the
/// save its crash consistency — a half-written snapshot is never read back.
///
/// `rusqlite` is synchronous, matching [`PersistPort`]'s blocking `save`/`load`;
/// no async wrapper is needed. Cold-start reads happen once at startup, before the
/// tick loop spawns, so the blocking open is off the hot path.
#[cfg(feature = "persist-sqlite")]
pub struct SqlitePersist {
    conn: rusqlite::Connection,
}

#[cfg(feature = "persist-sqlite")]
impl SqlitePersist {
    /// Open (creating if absent) the store at `path` and ensure its schema.
    ///
    /// # Errors
    /// [`rusqlite::Error`] if the file cannot be opened or the schema cannot be
    /// created — the caller decides whether that is fatal (it is, at startup: a
    /// `FleetPersist` deployment that cannot reach its store must not come up
    /// silently stateless).
    pub fn open(path: impl AsRef<std::path::Path>) -> Result<Self, rusqlite::Error> {
        let conn = rusqlite::Connection::open(path)?;
        Self::from_conn(conn)
    }

    /// Open an in-memory store — for tests that want the real `SQLite` codec
    /// without a file. Does **not** survive a process restart (that is what
    /// [`open`](Self::open) is for); the round-trip test uses a real file.
    ///
    /// # Errors
    /// [`rusqlite::Error`] if the schema cannot be created.
    #[cfg(test)]
    pub fn open_in_memory() -> Result<Self, rusqlite::Error> {
        Self::from_conn(rusqlite::Connection::open_in_memory()?)
    }

    fn from_conn(conn: rusqlite::Connection) -> Result<Self, rusqlite::Error> {
        // WAL: a crash mid-save leaves the last committed snapshot intact rather
        // than a torn row (ADR-051 "번복 방지" — crash consistency without a WAL
        // of our own). `pragma_update` runs it as a statement, not a query.
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.execute(
            "CREATE TABLE IF NOT EXISTS fleet_snapshot (\
                 id INTEGER PRIMARY KEY CHECK (id = 1),\
                 json TEXT NOT NULL\
             )",
            [],
        )?;
        Ok(Self { conn })
    }
}

#[cfg(feature = "persist-sqlite")]
impl PersistPort for SqlitePersist {
    fn save(&mut self, snapshot: &FleetPersistSnapshot) {
        // Serialisation of plain data structs does not fail in practice; a write
        // that does (disk full, permissions) is logged, not panicked — losing a
        // save is recoverable (the next tick saves again), crashing the fleet is
        // not.
        let json = match serde_json::to_string(snapshot) {
            Ok(json) => json,
            Err(e) => {
                tracing::error!("fleet persist: serialise snapshot failed: {e}");
                return;
            }
        };
        if let Err(e) = self.conn.execute(
            "INSERT INTO fleet_snapshot (id, json) VALUES (1, ?1)\
             ON CONFLICT(id) DO UPDATE SET json = excluded.json",
            rusqlite::params![json],
        ) {
            tracing::error!("fleet persist: write snapshot failed: {e}");
        }
    }

    fn load(&self) -> Option<FleetPersistSnapshot> {
        let json: String = self
            .conn
            .query_row("SELECT json FROM fleet_snapshot WHERE id = 1", [], |row| {
                row.get(0)
            })
            .ok()?;
        match serde_json::from_str(&json) {
            Ok(snapshot) => Some(snapshot),
            Err(e) => {
                // A snapshot we cannot parse (a format the running build no longer
                // understands) is dropped, not fatal: the fleet comes up empty and
                // rebuilds from `InitFleet` + robot reports, which is the same floor
                // `UpstreamResubmit` stands on.
                tracing::error!("fleet persist: parse stored snapshot failed: {e}");
                None
            }
        }
    }
}

#[cfg(test)]
mod recovery_policy_tests {
    use super::{RecoveryPolicy, recovery_policy_for};
    use probe_fleet_interface::Capabilities;
    use probe_fleet_interface::capability;

    #[test]
    fn full_fidelity_channel_recovers_from_the_robot() {
        let mut caps = Capabilities::new();
        caps.add(capability::NAVIGATION)
            .add(capability::FULL_FIDELITY_STATE);
        // Holds full truth → no store needed (ADR-052 §6.1).
        assert_eq!(recovery_policy_for(&caps), RecoveryPolicy::UpstreamResubmit);
    }

    #[test]
    fn lossy_channel_must_persist() {
        // A VDA5050 robot: navigation but no full-fidelity channel.
        let mut caps = Capabilities::new();
        caps.add(capability::NAVIGATION);
        assert_eq!(recovery_policy_for(&caps), RecoveryPolicy::FleetPersist);
    }
}

#[cfg(all(test, feature = "persist-sqlite"))]
mod sqlite_tests {
    use super::{FleetPersistSnapshot, PersistPort, SqlitePersist};
    use crate::ids::MissionId;
    use uuid::Uuid;

    /// The durability the [`InMemoryPersist`](super::InMemoryPersist) stub cannot
    /// prove: what one `SqlitePersist` writes to a file, a **freshly opened** one on
    /// the same path reads back — the "process restart" the fleet must survive
    /// (TASK-170 S3b). The stub shares an `Arc`, so it only proves the codec; a real
    /// file proves the substrate.
    #[test]
    fn a_snapshot_survives_a_fresh_connection() {
        let path =
            std::env::temp_dir().join(format!("probe-fleet-persist-{}.sqlite", Uuid::new_v4()));

        let robot = Uuid::new_v4();
        let task = Uuid::new_v4();
        let mission = MissionId::new();
        let mut snapshot = FleetPersistSnapshot::default();
        snapshot.task_robot.insert(task, robot);
        snapshot.mission_robot.insert(mission, robot);

        // First process: open, save, drop (closing the connection).
        {
            let mut store = SqlitePersist::open(&path).expect("open store");
            store.save(&snapshot);
        }

        // Second process: a new connection on the same file reloads it.
        let restored = {
            let store = SqlitePersist::open(&path).expect("reopen store");
            store.load().expect("a saved snapshot is there")
        };
        assert_eq!(restored.task_robot.get(&task), Some(&robot));
        assert_eq!(restored.mission_robot.get(&mission), Some(&robot));

        // WAL leaves a -wal and -shm sidecar; clean all three.
        for suffix in ["", "-wal", "-shm"] {
            let _ = std::fs::remove_file(format!("{}{suffix}", path.display()));
        }
    }

    /// A path never written to loads as `None` — the fleet then comes up empty and
    /// rebuilds from `InitFleet` + robot reports rather than failing.
    #[test]
    fn an_untouched_store_loads_nothing() {
        let store = SqlitePersist::open_in_memory().expect("open store");
        assert!(store.load().is_none());
    }
}
