//! Predictive-maintenance port: [`MaintenanceStore`] + [`MaintenanceRecord`].
//!
//! See ADR-006 §7. Where [`recording`](crate::recording) captures high-rate
//! time series, this captures the slow-moving **cumulative aggregates** used
//! for predictive maintenance: operating hours, actuation cycles, and lifetime
//! error counts per device. The runtime's `MaintenanceTask` periodically
//! upserts one [`MaintenanceRecord`] per device to the robot-local store
//! (`SQLite` in production), keyed by [`MaintenanceRecord::device_id`].
//!
//! The same store keeps the robot's **lifetime counters**: values the robot counts
//! itself, for the robot as a whole and for each part, read back at start-up so
//! counting goes on from the last committed value
//! ([`MaintenanceStore::load_counters`]) and committed in batches
//! ([`MaintenanceStore::commit_counters`]). A committed value never goes down. See
//! ADR-091.

use thiserror::Error;

/// One lifetime counter: what it counts, its value, its unit and where the value
/// comes from.
///
/// `#[non_exhaustive]`: construct via [`new`](Self::new).
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct CounterValue {
    /// The counter's stable name, such as `server_starts`.
    pub item: String,
    /// The cumulative value.
    pub value: f64,
    /// Its unit, such as `count`, `s`, `m` or `Ah`.
    pub unit: String,
    /// What produced it: the robot's own count, or a device that reports the value.
    pub source: String,
}

impl CounterValue {
    /// A counter `item` at `value`, in `unit`, produced by `source`.
    #[must_use]
    pub fn new(
        item: impl Into<String>,
        value: f64,
        unit: impl Into<String>,
        source: impl Into<String>,
    ) -> Self {
        Self {
            item: item.into(),
            value,
            unit: unit.into(),
            source: source.into(),
        }
    }
}

/// Which part counters belong to: the device's name in the model, and its serial
/// when the device reports one. One part is current under a name at a time; a
/// replaced part keeps what it counted.
///
/// `#[non_exhaustive]`: construct via [`new`](Self::new).
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[non_exhaustive]
pub struct PartKey {
    /// The device's name in the model configuration.
    pub name: String,
    /// The serial the device reports, if it reports one.
    pub serial: Option<String>,
}

impl PartKey {
    /// The part named `name`, with `serial` if known.
    #[must_use]
    pub fn new(name: impl Into<String>, serial: Option<String>) -> Self {
        Self {
            name: name.into(),
            serial,
        }
    }
}

/// The counters of one part.
///
/// `#[non_exhaustive]`: construct via [`new`](Self::new).
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct PartCounters {
    pub part: PartKey,
    pub values: Vec<CounterValue>,
}

impl PartCounters {
    #[must_use]
    pub fn new(part: PartKey, values: Vec<CounterValue>) -> Self {
        Self { part, values }
    }
}

/// The lifetime counters at one moment: the robot's own and its current parts'.
///
/// `#[non_exhaustive]`: construct via [`new`](Self::new).
#[derive(Debug, Clone, PartialEq, Default)]
#[non_exhaustive]
pub struct CounterSnapshot {
    pub robot: Vec<CounterValue>,
    pub parts: Vec<PartCounters>,
    /// Wall-clock milliseconds the snapshot was taken, for the record only.
    pub taken_ms: u64,
}

impl CounterSnapshot {
    #[must_use]
    pub fn new(robot: Vec<CounterValue>, parts: Vec<PartCounters>, taken_ms: u64) -> Self {
        Self {
            robot,
            parts,
            taken_ms,
        }
    }
}

/// The last link of the report chain: its sequence number and hash.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChainHead {
    pub seq: u64,
    pub hash: [u8; 32],
}

/// What a store held at start-up.
///
/// `#[non_exhaustive]`: construct via [`new`](Self::new).
#[derive(Debug, Clone, PartialEq, Default)]
#[non_exhaustive]
pub struct StoredCounters {
    /// The last committed values of the robot and its current parts.
    pub counters: CounterSnapshot,
    /// The last link of the report chain; `None` while this store has reported
    /// nothing.
    pub chain_head: Option<ChainHead>,
}

impl StoredCounters {
    #[must_use]
    pub fn new(counters: CounterSnapshot, chain_head: Option<ChainHead>) -> Self {
        Self {
            counters,
            chain_head,
        }
    }

    /// Nothing from this store has been reported yet.
    ///
    /// Only such a store may take a copy restored from elsewhere: no one else holds a
    /// copy of anything it counted, so the copy and its own counts add up without
    /// counting anything twice. Counting alone does not end this — a fresh controller
    /// counts its first starts before it ever reaches the fleet.
    #[must_use]
    pub fn never_reported(&self) -> bool {
        self.chain_head.is_none()
    }
}

/// A cumulative maintenance snapshot for one device.
///
/// Mirrors the device's `MaintenanceCounters` (from `probe-device`) plus
/// its id and a capture timestamp. Defined independently of `probe-device`
/// so this port crate stays dependency-light.
///
/// A producer (e.g. a runtime sampler that reads each device's
/// `device_id()` + `maintenance()` counters + a clock) builds these and
/// pushes them to the runtime's `MaintenanceTask`. **That sampler does not
/// exist in the runtime yet**; today only tests construct records, so a
/// deployed `MaintenanceTask` persists nothing.
///
/// `#[non_exhaustive]`: semver-stable ports API (ADR-019 §4); construct via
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
    /// The store does not keep lifetime counters.
    #[error("this maintenance store does not keep lifetime counters")]
    Unsupported,
}

/// A store that persists the latest [`MaintenanceRecord`] per device.
///
/// Implementations: the `SQLite` driver (`plugins/adapters/maintenance`)
/// and the in-memory [`MemoryStore`] for tests.
///
/// `upsert` is keyed by [`MaintenanceRecord::device_id`]: a later record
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

    /// The last committed lifetime counters, read once at start-up so counting goes
    /// on from them.
    ///
    /// # Errors
    ///
    /// [`MaintenanceError::Unsupported`] by default; [`MaintenanceError::Store`] if
    /// the backing store fails.
    async fn load_counters(&self) -> Result<StoredCounters, MaintenanceError> {
        Err(MaintenanceError::Unsupported)
    }

    /// Commits `snapshot` as one batch, durably before it returns: only a committed
    /// value may be reported, so a report never runs ahead of what survives a power
    /// cut. A part not yet known under its name
    /// becomes the current one. A value lower than the one committed leaves the
    /// committed one: a lifetime counter does not go down.
    ///
    /// # Errors
    ///
    /// [`MaintenanceError::Unsupported`] by default; [`MaintenanceError::Store`] if
    /// the backing store fails, in which case nothing of the batch is committed.
    async fn commit_counters(&self, snapshot: &CounterSnapshot) -> Result<(), MaintenanceError> {
        let _ = snapshot;
        Err(MaintenanceError::Unsupported)
    }
}

/// In-memory [`MaintenanceStore`] holding the latest record per device and the
/// lifetime counters — for tests and simulation. It keeps no report chain.
#[derive(Debug, Default)]
pub struct MemoryStore {
    records: std::sync::Mutex<std::collections::HashMap<String, MaintenanceRecord>>,
    counters: std::sync::Mutex<CounterSnapshot>,
}

/// Folds `batch` into `held`: each value rises to the batch's and never falls; a new
/// item or part is added.
fn fold_counters(held: &mut CounterSnapshot, batch: &CounterSnapshot) {
    fn fold(held: &mut Vec<CounterValue>, batch: &[CounterValue]) {
        for value in batch {
            match held.iter_mut().find(|h| h.item == value.item) {
                Some(h) => {
                    h.value = h.value.max(value.value);
                    h.unit.clone_from(&value.unit);
                    h.source.clone_from(&value.source);
                }
                None => held.push(value.clone()),
            }
        }
    }
    fold(&mut held.robot, &batch.robot);
    for part in &batch.parts {
        match held
            .parts
            .iter_mut()
            .find(|h| h.part.name == part.part.name)
        {
            Some(h) => fold(&mut h.values, &part.values),
            None => held.parts.push(part.clone()),
        }
    }
    held.taken_ms = batch.taken_ms;
}

#[expect(
    clippy::expect_used,
    reason = "in-memory test double: a poisoned mutex means another thread panicked holding it, and the inherent accessors are infallible."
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
    reason = "in-memory test double: a poisoned mutex means another thread panicked holding it — there is no consistent state left to report and the trait method's error type describes storage failures, not that."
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

    async fn load_counters(&self) -> Result<StoredCounters, MaintenanceError> {
        let held = self
            .counters
            .lock()
            .expect("MemoryStore mutex poisoned")
            .clone();
        Ok(StoredCounters::new(held, None))
    }

    async fn commit_counters(&self, snapshot: &CounterSnapshot) -> Result<(), MaintenanceError> {
        fold_counters(
            &mut self.counters.lock().expect("MemoryStore mutex poisoned"),
            snapshot,
        );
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
    async fn memory_store_counters_rise_and_never_fall() {
        let store = MemoryStore::new();
        assert!(store.load_counters().await.unwrap().never_reported());
        let snapshot = |starts: f64, cycles: f64| {
            CounterSnapshot::new(
                vec![CounterValue::new("server_starts", starts, "count", "robot")],
                vec![PartCounters::new(
                    PartKey::new("brake", None),
                    vec![CounterValue::new("cycles", cycles, "count", "robot")],
                )],
                0,
            )
        };
        store.commit_counters(&snapshot(3.0, 10.0)).await.unwrap();
        store.commit_counters(&snapshot(2.0, 12.0)).await.unwrap();
        let held = store.load_counters().await.unwrap().counters;
        assert!(
            (held.robot[0].value - 3.0).abs() < f64::EPSILON,
            "a lower value leaves the higher one"
        );
        assert_eq!(held.parts.len(), 1);
        assert!((held.parts[0].values[0].value - 12.0).abs() < f64::EPSILON);
    }

    #[tokio::test]
    async fn memory_store_empty_batch_and_flush() {
        let store = MemoryStore::new();
        store.upsert(&[]).await.unwrap();
        store.flush().await.unwrap();
        assert!(store.is_empty());
    }
}
