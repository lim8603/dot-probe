//! Predictive-maintenance port — [`MaintenanceStore`] + [`MaintenanceRecord`].
//!
//! TASK-089 (MS-010, ADR-006 §7). Where [`recording`](crate::recording)
//! captures high-rate time series, this captures the slow-moving
//! **cumulative aggregates** used for predictive maintenance: operating
//! hours, actuation cycles, and lifetime error counts per device. The
//! runtime's `MaintenanceTask` periodically upserts one
//! [`MaintenanceRecord`] per device to the robot-local store (`SQLite` in
//! production), keyed by [`MaintenanceRecord::device_id`].

use thiserror::Error;

/// A cumulative maintenance snapshot for one device.
///
/// Mirrors the device's `MaintenanceCounters` (from `probe-device`) plus
/// its id and a capture timestamp. Defined independently of `probe-device`
/// so this port crate stays dependency-light.
///
/// A producer — e.g. a runtime sampler that reads each device's
/// `device_id()` + `maintenance()` counters + a clock — builds these and
/// pushes them to the runtime's `MaintenanceTask`. **That sampler wiring is a
/// follow-up and does not yet exist in the runtime**; today only tests
/// construct records, so a deployed `MaintenanceTask` persists nothing until
/// the sampler lands.
/// `#[non_exhaustive]`: semver-stable ports API (ADR-019 §4) — construct via
/// [`new`](Self::new).
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct MaintenanceRecord {
    /// Device this record describes — the upsert key.
    pub device_id: String,
    /// Total operating hours over the device's lifetime.
    pub total_hours: f64,
    /// Completed actuation cycles.
    pub cycle_count: u64,
    /// Cumulative lifetime error / fault count.
    pub error_count: u64,
    /// Millisecond timestamp this snapshot was captured.
    pub timestamp_ms: u64,
}

impl MaintenanceRecord {
    /// Construct a record for `device_id`.
    #[must_use]
    pub fn new(
        device_id: impl Into<String>,
        total_hours: f64,
        cycle_count: u64,
        error_count: u64,
        timestamp_ms: u64,
    ) -> Self {
        Self {
            device_id: device_id.into(),
            total_hours,
            cycle_count,
            error_count,
            timestamp_ms,
        }
    }
}

/// Failure upserting to a [`MaintenanceStore`].
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[non_exhaustive]
pub enum MaintenanceError {
    /// The record carried an empty `device_id` — not a valid upsert key.
    #[error("maintenance record has an empty device_id")]
    EmptyDeviceId,
    /// The underlying store failed (open, schema, write).
    #[error("maintenance store error: {0}")]
    Store(String),
}

/// A store that persists the latest [`MaintenanceRecord`] per device.
///
/// Implementations: the `SQLite` driver (`plugins/adapters/maintenance`),
/// the in-memory [`MemoryStore`] for tests, and no-op/simulation stores.
///
/// `upsert` is keyed by [`MaintenanceRecord::device_id`] — a later record
/// for the same device replaces the earlier one.
#[async_trait::async_trait]
pub trait MaintenanceStore: Send + Sync {
    /// Upsert a batch of records (latest-wins per `device_id`). An empty
    /// slice is a no-op success.
    ///
    /// # Errors
    ///
    /// Returns [`MaintenanceError::EmptyDeviceId`] if any record has an
    /// empty id, or [`MaintenanceError::Store`] if the backing store fails.
    async fn upsert(&self, records: &[MaintenanceRecord]) -> Result<(), MaintenanceError>;

    /// Flush any buffered writes. Default no-op for synchronous stores.
    ///
    /// # Errors
    ///
    /// Returns [`MaintenanceError::Store`] if a buffered flush fails.
    async fn flush(&self) -> Result<(), MaintenanceError> {
        Ok(())
    }
}

/// In-memory [`MaintenanceStore`] holding the latest record per device —
/// for tests and simulation.
#[derive(Debug, Default)]
pub struct MemoryStore {
    records: std::sync::Mutex<std::collections::HashMap<String, MaintenanceRecord>>,
}

#[expect(
    clippy::expect_used,
    reason = "in-memory test double: a poisoned mutex means another thread panicked holding it, and the inherent accessors are infallible. RSK-014 (3) / TASK-140"
)]
impl MemoryStore {
    /// Create an empty store.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Latest record for `device_id`, if any.
    ///
    /// # Panics
    /// Panics if the internal mutex is poisoned.
    #[must_use]
    pub fn get(&self, device_id: &str) -> Option<MaintenanceRecord> {
        self.records
            .lock()
            .expect("MemoryStore mutex poisoned")
            .get(device_id)
            .cloned()
    }

    /// Number of distinct devices stored.
    ///
    /// # Panics
    /// Panics if the internal mutex is poisoned.
    #[must_use]
    pub fn len(&self) -> usize {
        self.records
            .lock()
            .expect("MemoryStore mutex poisoned")
            .len()
    }

    /// Whether no records are stored.
    ///
    /// # Panics
    /// Panics if the internal mutex is poisoned.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.records
            .lock()
            .expect("MemoryStore mutex poisoned")
            .is_empty()
    }
}

#[expect(
    clippy::expect_used,
    reason = "in-memory test double: a poisoned mutex means another thread panicked holding it — there is no consistent state left to report and the trait method's error type describes storage failures, not that. RSK-014 (3) / TASK-140"
)]
#[async_trait::async_trait]
impl MaintenanceStore for MemoryStore {
    async fn upsert(&self, records: &[MaintenanceRecord]) -> Result<(), MaintenanceError> {
        for r in records {
            if r.device_id.is_empty() {
                return Err(MaintenanceError::EmptyDeviceId);
            }
        }
        let mut guard = self.records.lock().expect("MemoryStore mutex poisoned");
        for r in records {
            guard.insert(r.device_id.clone(), r.clone());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn memory_store_upserts_latest_per_device() {
        let store = MemoryStore::new();
        assert!(store.is_empty());
        store
            .upsert(&[
                MaintenanceRecord::new("lift-1", 10.0, 5, 0, 1_000),
                MaintenanceRecord::new("bms-1", 100.0, 0, 2, 1_000),
            ])
            .await
            .unwrap();
        assert_eq!(store.len(), 2);

        // Later record for the same device wins.
        store
            .upsert(&[MaintenanceRecord::new("lift-1", 11.0, 6, 1, 2_000)])
            .await
            .unwrap();
        assert_eq!(store.len(), 2);
        let lift = store.get("lift-1").unwrap();
        assert_eq!(lift.cycle_count, 6);
        assert_eq!(lift.timestamp_ms, 2_000);
    }

    #[tokio::test]
    async fn memory_store_rejects_empty_device_id() {
        let store = MemoryStore::new();
        assert_eq!(
            store
                .upsert(&[MaintenanceRecord::new("", 0.0, 0, 0, 0)])
                .await,
            Err(MaintenanceError::EmptyDeviceId),
        );
        assert!(store.is_empty());
    }

    #[tokio::test]
    async fn memory_store_empty_batch_and_flush() {
        let store = MemoryStore::new();
        store.upsert(&[]).await.unwrap();
        store.flush().await.unwrap();
        assert!(store.is_empty());
    }
}
