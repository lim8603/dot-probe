//! `SQLite` [`MaintenanceStore`](probe_recording::MaintenanceStore) driver
//! (ADR-006 §7, TASK-089).
//!
//! Concrete `plugins/adapters/maintenance` driver for the robot-local
//! predictive-maintenance store. One row per device holds the latest
//! cumulative counters (operating hours, actuation cycles, lifetime
//! errors); the fleet pulls or the robot exports them off-line. `SQLite` is
//! embedded, so this is a real driver with no external service — the
//! `bundled` feature compiles `SQLite` in-tree.
//!
//! `rusqlite` is synchronous; the async [`MaintenanceStore::upsert`] runs
//! its blocking work on [`tokio::task::spawn_blocking`], guarding the
//! shared [`rusqlite::Connection`] with a mutex.

use std::sync::{Arc, Mutex};

use probe_recording::{MaintenanceError, MaintenanceRecord, MaintenanceStore};
use rusqlite::{Connection, params};

/// Schema: one upsert-keyed row per device.
const SCHEMA: &str = "\
CREATE TABLE IF NOT EXISTS device_maintenance (
    device_id   TEXT    PRIMARY KEY,
    total_hours REAL    NOT NULL,
    cycle_count INTEGER NOT NULL,
    error_count INTEGER NOT NULL,
    updated_ms  INTEGER NOT NULL
);";

/// A [`MaintenanceStore`] backed by an embedded `SQLite` database.
#[derive(Clone)]
pub struct SqliteStore {
    conn: Arc<Mutex<Connection>>,
}

impl std::fmt::Debug for SqliteStore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SqliteStore").finish_non_exhaustive()
    }
}

impl SqliteStore {
    /// Open (creating if absent) a maintenance database at `path` and
    /// ensure the schema exists.
    ///
    /// # Errors
    ///
    /// Returns [`MaintenanceError::Store`] if the database cannot be opened
    /// or the schema cannot be created.
    pub fn open(path: impl AsRef<std::path::Path>) -> Result<Self, MaintenanceError> {
        let conn = Connection::open(path).map_err(store_err)?;
        Self::from_conn(conn)
    }

    /// Open an in-memory database (for tests / simulation).
    ///
    /// # Errors
    ///
    /// Returns [`MaintenanceError::Store`] if the schema cannot be created.
    pub fn open_in_memory() -> Result<Self, MaintenanceError> {
        let conn = Connection::open_in_memory().map_err(store_err)?;
        Self::from_conn(conn)
    }

    fn from_conn(conn: Connection) -> Result<Self, MaintenanceError> {
        conn.execute_batch(SCHEMA).map_err(store_err)?;
        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
        })
    }

    /// Read the stored record for `device_id`, if any. Synchronous —
    /// intended for inspection / tests.
    ///
    /// # Errors
    ///
    /// Returns [`MaintenanceError::Store`] on a query failure.
    pub fn get(&self, device_id: &str) -> Result<Option<MaintenanceRecord>, MaintenanceError> {
        let guard = self.conn.lock().map_err(|_| poisoned())?;
        let mut stmt = guard
            .prepare(
                "SELECT total_hours, cycle_count, error_count, updated_ms \
                 FROM device_maintenance WHERE device_id = ?1",
            )
            .map_err(store_err)?;
        let row = stmt.query_row(params![device_id], |row| {
            Ok(MaintenanceRecord::new(
                device_id,
                row.get::<_, f64>(0)?,
                u64_from_i64(row.get::<_, i64>(1)?),
                u64_from_i64(row.get::<_, i64>(2)?),
                u64_from_i64(row.get::<_, i64>(3)?),
            ))
        });
        match row {
            Ok(r) => Ok(Some(r)),
            Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
            Err(e) => Err(store_err(e)),
        }
    }

    /// Count of stored devices. Synchronous — for inspection / tests.
    ///
    /// # Errors
    ///
    /// Returns [`MaintenanceError::Store`] on a query failure.
    pub fn count(&self) -> Result<usize, MaintenanceError> {
        let guard = self.conn.lock().map_err(|_| poisoned())?;
        let n: i64 = guard
            .query_row("SELECT COUNT(*) FROM device_maintenance", [], |r| r.get(0))
            .map_err(store_err)?;
        Ok(usize::try_from(n).unwrap_or(0))
    }
}

#[async_trait::async_trait]
impl MaintenanceStore for SqliteStore {
    async fn upsert(&self, records: &[MaintenanceRecord]) -> Result<(), MaintenanceError> {
        for r in records {
            if r.device_id.is_empty() {
                return Err(MaintenanceError::EmptyDeviceId);
            }
        }
        if records.is_empty() {
            return Ok(());
        }
        let conn = self.conn.clone();
        let records = records.to_vec();
        tokio::task::spawn_blocking(move || -> Result<(), MaintenanceError> {
            let mut guard = conn.lock().map_err(|_| poisoned())?;
            let tx = guard.transaction().map_err(store_err)?;
            for r in &records {
                tx.execute(
                    "INSERT INTO device_maintenance \
                       (device_id, total_hours, cycle_count, error_count, updated_ms) \
                     VALUES (?1, ?2, ?3, ?4, ?5) \
                     ON CONFLICT(device_id) DO UPDATE SET \
                       total_hours = excluded.total_hours, \
                       cycle_count = excluded.cycle_count, \
                       error_count = excluded.error_count, \
                       updated_ms  = excluded.updated_ms",
                    params![
                        r.device_id,
                        r.total_hours,
                        i64_from_u64(r.cycle_count),
                        i64_from_u64(r.error_count),
                        i64_from_u64(r.timestamp_ms),
                    ],
                )
                .map_err(store_err)?;
            }
            tx.commit().map_err(store_err)?;
            Ok(())
        })
        .await
        .map_err(|e| MaintenanceError::Store(format!("spawn_blocking join failed: {e}")))?
    }
}

// RATIONALE: used as a `map_err` function which receives an owned
// `rusqlite::Error`; taking it by value avoids a closure at every call site.
#[allow(clippy::needless_pass_by_value)]
fn store_err(e: rusqlite::Error) -> MaintenanceError {
    MaintenanceError::Store(e.to_string())
}

fn poisoned() -> MaintenanceError {
    MaintenanceError::Store("connection mutex poisoned".to_owned())
}

/// Saturating `u64` → `i64` for `SQLite` INTEGER storage. Counts and
/// millisecond timestamps never approach `i64::MAX` in practice; saturating
/// avoids a silent wrap on the pathological case.
fn i64_from_u64(v: u64) -> i64 {
    i64::try_from(v).unwrap_or(i64::MAX)
}

/// `i64` → `u64`, clamping negatives to 0. Stored values are always
/// non-negative (written via [`i64_from_u64`]); the clamp is defensive.
fn u64_from_i64(v: i64) -> u64 {
    u64::try_from(v).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn upsert_then_get_roundtrip() {
        let store = SqliteStore::open_in_memory().unwrap();
        store
            .upsert(&[MaintenanceRecord::new("lift-1", 12.5, 7, 1, 1_000)])
            .await
            .unwrap();
        let got = store.get("lift-1").unwrap().expect("row present");
        assert!((got.total_hours - 12.5).abs() < f64::EPSILON);
        assert_eq!(got.cycle_count, 7);
        assert_eq!(got.error_count, 1);
        assert_eq!(got.timestamp_ms, 1_000);
        assert_eq!(store.count().unwrap(), 1);
    }

    #[tokio::test]
    async fn upsert_is_latest_wins_per_device() {
        let store = SqliteStore::open_in_memory().unwrap();
        store
            .upsert(&[MaintenanceRecord::new("lift-1", 1.0, 1, 0, 100)])
            .await
            .unwrap();
        store
            .upsert(&[MaintenanceRecord::new("lift-1", 2.0, 4, 1, 200)])
            .await
            .unwrap();
        assert_eq!(store.count().unwrap(), 1);
        let got = store.get("lift-1").unwrap().unwrap();
        assert_eq!(got.cycle_count, 4);
        assert_eq!(got.timestamp_ms, 200);
    }

    #[tokio::test]
    async fn upsert_batch_multiple_devices() {
        let store = SqliteStore::open_in_memory().unwrap();
        store
            .upsert(&[
                MaintenanceRecord::new("lift-1", 1.0, 1, 0, 100),
                MaintenanceRecord::new("bms-1", 50.0, 0, 3, 100),
            ])
            .await
            .unwrap();
        assert_eq!(store.count().unwrap(), 2);
        assert_eq!(store.get("bms-1").unwrap().unwrap().error_count, 3);
    }

    #[tokio::test]
    async fn get_missing_device_is_none() {
        let store = SqliteStore::open_in_memory().unwrap();
        assert!(store.get("nope").unwrap().is_none());
    }

    #[tokio::test]
    async fn rejects_empty_device_id_without_writing() {
        let store = SqliteStore::open_in_memory().unwrap();
        assert_eq!(
            store
                .upsert(&[MaintenanceRecord::new("", 0.0, 0, 0, 0)])
                .await,
            Err(MaintenanceError::EmptyDeviceId),
        );
        assert_eq!(store.count().unwrap(), 0);
    }

    #[tokio::test]
    async fn empty_batch_is_noop() {
        let store = SqliteStore::open_in_memory().unwrap();
        store.upsert(&[]).await.unwrap();
        assert_eq!(store.count().unwrap(), 0);
    }
}
