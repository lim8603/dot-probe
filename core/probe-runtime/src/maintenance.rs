//! `MaintenanceTask` — upserts [`MaintenanceRecord`]s to a [`MaintenanceStore`].
//!
//! TASK-089 (MS-010, ADR-006 §2 / §7). Persists the slow-moving cumulative
//! aggregates used for predictive maintenance (operating hours, actuation
//! cycles, lifetime errors) to the robot-local store.
//!
//! Thin typed wrapper over the generic [`batch_task`](crate::batch_task) —
//! see there for lifecycle and best-effort semantics. A producer (e.g. a
//! periodic sampler reading each device's
//! [`maintenance()`](probe_device::DeviceInfo::maintenance)) is expected to
//! push records; that wiring is a follow-up and not part of this task.

use probe_recording::{MaintenanceRecord, MaintenanceStore};

use crate::batch_task::{self, BatchConfig, BatchHandle, BatchSink};

/// Configuration for the maintenance task.
#[derive(Debug, Clone, Copy)]
pub struct MaintenanceConfig {
    /// Bounded ingress channel capacity. Records are dropped when full.
    pub channel_capacity: usize,
    /// Maximum records upserted in a single store call.
    pub batch_size: usize,
    /// Maximum time a buffered record waits before being flushed (ms).
    pub flush_interval_ms: u64,
}

impl Default for MaintenanceConfig {
    fn default() -> Self {
        Self {
            channel_capacity: 256,
            batch_size: 64,
            // Maintenance aggregates move slowly — a coarse cadence is fine.
            flush_interval_ms: 5_000,
        }
    }
}

impl From<MaintenanceConfig> for BatchConfig {
    fn from(c: MaintenanceConfig) -> Self {
        Self {
            channel_capacity: c.channel_capacity,
            batch_size: c.batch_size,
            flush_interval_ms: c.flush_interval_ms,
        }
    }
}

/// Handle to a running maintenance task — submit [`MaintenanceRecord`]s with
/// [`submit`](BatchHandle::submit), stop with [`join`](BatchHandle::join).
pub type MaintenanceHandle = BatchHandle<MaintenanceRecord>;

/// Best-effort [`BatchSink`] adapter over a [`MaintenanceStore`].
struct MaintenanceFlush(Box<dyn MaintenanceStore>);

#[async_trait::async_trait]
impl BatchSink<MaintenanceRecord> for MaintenanceFlush {
    async fn write_batch(&self, items: &[MaintenanceRecord]) {
        if let Err(e) = self.0.upsert(items).await {
            tracing::warn!(error = %e, records = items.len(), "maintenance upsert failed");
        }
    }
    async fn flush(&self) {
        if let Err(e) = self.0.flush().await {
            tracing::warn!(error = %e, "maintenance final flush failed");
        }
    }
}

/// Spawn the maintenance task. Must be called from within a tokio runtime
/// context.
#[must_use]
pub fn spawn(store: Box<dyn MaintenanceStore>, config: MaintenanceConfig) -> MaintenanceHandle {
    batch_task::spawn("MaintenanceTask", MaintenanceFlush(store), config.into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use probe_recording::MemoryStore;
    use std::sync::Arc;

    /// Shared-store adapter so the test can both own and inspect the store.
    struct ArcStore(Arc<MemoryStore>);

    #[async_trait::async_trait]
    impl MaintenanceStore for ArcStore {
        async fn upsert(
            &self,
            records: &[MaintenanceRecord],
        ) -> Result<(), probe_recording::MaintenanceError> {
            self.0.upsert(records).await
        }
    }

    #[tokio::test]
    async fn upserts_and_flushes_on_join() {
        let store = Arc::new(MemoryStore::new());
        let handle = spawn(
            Box::new(ArcStore(store.clone())),
            MaintenanceConfig {
                channel_capacity: 16,
                batch_size: 4,
                flush_interval_ms: 5,
            },
        );
        assert!(handle.submit(MaintenanceRecord::new("lift-1", 10.0, 5, 0, 1_000)));
        assert!(handle.submit(MaintenanceRecord::new("bms-1", 100.0, 0, 1, 1_000)));
        handle.join().await.unwrap();
        assert_eq!(store.len(), 2);
        assert_eq!(store.get("lift-1").unwrap().cycle_count, 5);
    }

    #[tokio::test]
    async fn final_drain_captures_buffered_records() {
        let store = Arc::new(MemoryStore::new());
        let handle = spawn(
            Box::new(ArcStore(store.clone())),
            MaintenanceConfig {
                channel_capacity: 16,
                batch_size: 4,
                flush_interval_ms: 10_000,
            },
        );
        assert!(handle.submit(MaintenanceRecord::new("d", 1.0, 1, 0, 1)));
        handle.join().await.unwrap();
        assert_eq!(store.len(), 1);
    }

    #[test]
    fn default_config_tuning() {
        let c = MaintenanceConfig::default();
        assert_eq!(c.channel_capacity, 256);
        assert_eq!(c.batch_size, 64);
        assert_eq!(c.flush_interval_ms, 5_000);
    }
}
