//! `RecordingTask` — batches [`RecordPoint`]s to a [`RecordingSink`].
//!
//! TASK-089 (MS-010, ADR-006 §2 / §7). The robot records high-rate time
//! series (pose, velocity, sensor values) and ships them off-robot for
//! analysis. Producers push points through a non-blocking bounded channel; a
//! tokio task drains, batches, and writes them.
//!
//! This is a thin typed wrapper over the generic
//! [`batch_task`](crate::batch_task) — see there for the lifecycle and
//! best-effort semantics.

use probe_recording::{RecordPoint, RecordingSink};

use crate::batch_task::{self, BatchConfig, BatchHandle, BatchSink};

/// Configuration for the recording task.
#[derive(Debug, Clone, Copy)]
pub struct RecordingConfig {
    /// Bounded ingress channel capacity. Points are dropped when full.
    pub channel_capacity: usize,
    /// Maximum points written in a single sink call.
    pub batch_size: usize,
    /// Maximum time a buffered point waits before being flushed (ms).
    pub flush_interval_ms: u64,
}

impl Default for RecordingConfig {
    fn default() -> Self {
        Self {
            channel_capacity: 4096,
            batch_size: 512,
            flush_interval_ms: 1_000,
        }
    }
}

impl From<RecordingConfig> for BatchConfig {
    fn from(c: RecordingConfig) -> Self {
        Self {
            channel_capacity: c.channel_capacity,
            batch_size: c.batch_size,
            flush_interval_ms: c.flush_interval_ms,
        }
    }
}

/// Handle to a running recording task — submit [`RecordPoint`]s with
/// [`submit`](BatchHandle::submit), stop with [`join`](BatchHandle::join).
pub type RecordingHandle = BatchHandle<RecordPoint>;

/// Best-effort [`BatchSink`] adapter over a [`RecordingSink`]: swallows and
/// logs transport errors so a failed write never stalls the task.
struct RecordingFlush(Box<dyn RecordingSink>);

#[async_trait::async_trait]
impl BatchSink<RecordPoint> for RecordingFlush {
    async fn write_batch(&self, items: &[RecordPoint]) {
        if let Err(e) = self.0.write(items).await {
            tracing::warn!(error = %e, points = items.len(), "recording write failed");
        }
    }
    async fn flush(&self) {
        if let Err(e) = self.0.flush().await {
            tracing::warn!(error = %e, "recording final flush failed");
        }
    }
}

/// Spawn the recording task. Must be called from within a tokio runtime
/// context. The returned handle is stopped/joined by `RobotProcess` after the
/// producer threads have quiesced, so the final drain captures the tail.
#[must_use]
pub fn spawn(sink: Box<dyn RecordingSink>, config: RecordingConfig) -> RecordingHandle {
    batch_task::spawn("RecordingTask", RecordingFlush(sink), config.into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use probe_recording::{MemorySink, RecordingError};
    use std::sync::Arc;

    /// Shared-sink adapter so the test can both own and inspect the sink.
    struct ArcSink(Arc<MemorySink>);

    #[async_trait::async_trait]
    impl RecordingSink for ArcSink {
        async fn write(&self, points: &[RecordPoint]) -> Result<(), RecordingError> {
            self.0.write(points).await
        }
    }

    #[tokio::test]
    async fn records_and_flushes_on_join() {
        let sink = Arc::new(MemorySink::new());
        let handle = spawn(
            Box::new(ArcSink(sink.clone())),
            RecordingConfig {
                channel_capacity: 16,
                batch_size: 4,
                flush_interval_ms: 5,
            },
        );
        assert!(handle.submit(RecordPoint::new("pose").field("x", 1.0_f64)));
        assert!(handle.submit(RecordPoint::new("pose").field("x", 2.0_f64)));
        handle.join().await.unwrap();
        assert_eq!(sink.len(), 2);
    }

    #[tokio::test]
    async fn final_drain_captures_buffered_points() {
        let sink = Arc::new(MemorySink::new());
        let handle = spawn(
            Box::new(ArcSink(sink.clone())),
            RecordingConfig {
                channel_capacity: 16,
                batch_size: 4,
                flush_interval_ms: 10_000, // only the join-final-drain can flush
            },
        );
        for i in 0..3_u64 {
            assert!(handle.submit(RecordPoint::new("m").field("i", i)));
        }
        handle.join().await.unwrap();
        assert_eq!(sink.len(), 3);
    }

    #[test]
    fn default_config_tuning() {
        let c = RecordingConfig::default();
        assert_eq!(c.channel_capacity, 4096);
        assert_eq!(c.batch_size, 512);
        assert_eq!(c.flush_interval_ms, 1_000);
    }
}
