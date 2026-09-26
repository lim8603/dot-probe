//! Generic best-effort batch-drain task.
//!
//! A tokio task drains a bounded channel, batches items by size / interval,
//! and writes each batch to a [`BatchSink`]. Every observability stream goes
//! through it, so the best-effort semantics live in one tested place.
//!
//! # Lifecycle vs. the process shutdown
//!
//! The task is **not** wired to the process [`ShutdownSignal`](crate::thread::ShutdownSignal).
//! It owns its own stop flag and runs until [`BatchHandle::join`] (or
//! [`BatchHandle::stop`]) is called. That lets `RobotProcess` join it *after*
//! the producer threads have stopped, so the final drain captures the tail of
//! the run — draining at process-trigger time (while producers are still
//! pushing) would strand whatever arrives during teardown.
//!
//! # Best-effort
//!
//! Recording / maintenance must never stall or crash the robot:
//! - a full channel **drops** the item ([`BatchHandle::submit`] returns
//!   `false`) — the producer is never blocked;
//! - a sink write error is the sink's concern ([`BatchSink::write_batch`]
//!   logs and swallows) — a batch is never retried, so it can never back up.

#![expect(
    clippy::disallowed_types,
    reason = "a tokio task draining observability streams, off the real-time path"
)]

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use crossbeam_channel as cbc;
use tokio::sync::Notify;

use crate::error::RuntimeError;
use crate::thread::Heartbeat;

/// Tuning for a batch-drain task.
#[derive(Debug, Clone, Copy)]
pub struct BatchConfig {
    /// Bounded ingress channel capacity. Items are dropped when full.
    pub channel_capacity: usize,
    /// Maximum items written in a single sink call.
    pub batch_size: usize,
    /// Maximum time a buffered item waits before being flushed (ms).
    pub flush_interval_ms: u64,
}

impl BatchConfig {
    /// Clamp each field to a safe minimum so an out-of-range config can
    /// never panic the task (a `0` capacity / batch / interval would
    /// otherwise be invalid). Returns `(capacity, batch, interval)`.
    fn sanitized(self) -> (usize, usize, Duration) {
        (
            self.channel_capacity.max(1),
            self.batch_size.max(1),
            Duration::from_millis(self.flush_interval_ms.max(1)),
        )
    }
}

/// Durable destination for batches of `T`.
///
/// Implementations are **best-effort**: `write_batch` logs and swallows its
/// own errors so a transport failure can never propagate back and stall the
/// task. Per-item validation that rejects only the bad item (rather than the
/// whole batch) belongs in the implementation.
#[async_trait::async_trait]
pub trait BatchSink<T>: Send + Sync {
    /// Durably write a batch. Logs and swallows transport errors.
    async fn write_batch(&self, items: &[T]);

    /// Flush any buffered state on shutdown. Default no-op.
    async fn flush(&self) {}
}

/// Handle to a running batch task.
pub struct BatchHandle<T> {
    sender: cbc::Sender<T>,
    stop: Arc<AtomicBool>,
    wake: Arc<Notify>,
    heartbeat: Heartbeat,
    join: Option<tokio::task::JoinHandle<()>>,
    name: &'static str,
}

impl<T> BatchHandle<T> {
    /// Submit an item. Non-blocking.
    ///
    /// Returns `false` when the item was dropped — either the channel is
    /// full (transient backpressure) or the task has been stopped. Recording
    /// / maintenance are best-effort and never block the producer.
    #[must_use]
    pub fn submit(&self, item: T) -> bool {
        if self.stop.load(Ordering::Acquire) {
            return false;
        }
        self.sender.try_send(item).is_ok()
    }

    /// Heartbeat, advanced once per drain cycle.
    #[must_use]
    pub fn heartbeat(&self) -> &Heartbeat {
        &self.heartbeat
    }

    /// Signal the task to stop after one final drain (non-blocking). Wakes
    /// it immediately rather than waiting out the flush interval.
    pub fn stop(&self) {
        self.stop.store(true, Ordering::Release);
        self.wake.notify_one();
    }

    /// Stop the task and await its final drain + flush.
    ///
    /// # Errors
    /// Returns [`RuntimeError::ThreadPanic`] if the task panicked.
    pub async fn join(mut self) -> Result<(), RuntimeError> {
        self.stop();
        if let Some(join) = self.join.take() {
            join.await.map_err(|e| RuntimeError::ThreadPanic {
                name: self.name.into(),
                message: format!("{e}"),
            })
        } else {
            Ok(())
        }
    }
}

/// Spawn a batch task. Must be called from within a tokio runtime context.
#[must_use]
pub fn spawn<T, S>(name: &'static str, sink: S, config: BatchConfig) -> BatchHandle<T>
where
    T: Send + 'static,
    S: BatchSink<T> + 'static,
{
    let (capacity, batch, interval) = config.sanitized();
    let (sender, receiver) = cbc::bounded::<T>(capacity);
    let stop = Arc::new(AtomicBool::new(false));
    let wake = Arc::new(Notify::new());
    let heartbeat = Heartbeat::new();

    let join = tokio::spawn(run(
        name,
        sink,
        receiver,
        batch,
        interval,
        stop.clone(),
        wake.clone(),
        heartbeat.clone(),
    ));

    BatchHandle {
        sender,
        stop,
        wake,
        heartbeat,
        join: Some(join),
        name,
    }
}

// RATIONALE: thread-task body — each argument is an owned resource captured
// for the task's lifetime (sink, receiver, paced config, stop/wake/heartbeat).
#[allow(clippy::too_many_arguments)]
async fn run<T, S>(
    name: &'static str,
    sink: S,
    receiver: cbc::Receiver<T>,
    batch: usize,
    interval: Duration,
    stop: Arc<AtomicBool>,
    wake: Arc<Notify>,
    heartbeat: Heartbeat,
) where
    S: BatchSink<T>,
{
    tracing::info!(task = name, batch, ?interval, "batch task started");
    let mut buf: Vec<T> = Vec::with_capacity(batch);

    loop {
        drain_into(&receiver, &mut buf, batch);
        if !buf.is_empty() {
            sink.write_batch(&buf).await;
            buf.clear();
        }
        heartbeat.beat();

        if stop.load(Ordering::Acquire) {
            break;
        }
        // Backlog still queued → keep draining greedily without sleeping so a
        // producer burst can't overflow the channel while we idle.
        if !receiver.is_empty() {
            continue;
        }
        // Sleep until the next interval, or wake immediately on stop.
        tokio::select! {
            () = tokio::time::sleep(interval) => {}
            () = wake.notified() => {}
        }
    }

    // Final drain after stop — producers are expected to be quiesced by now,
    // so this captures everything they left in the channel.
    drain_into(&receiver, &mut buf, usize::MAX);
    if !buf.is_empty() {
        sink.write_batch(&buf).await;
    }
    sink.flush().await;
    tracing::info!(task = name, "batch task stopped");
}

/// Move up to `max` items from the channel into `buf`.
fn drain_into<T>(receiver: &cbc::Receiver<T>, buf: &mut Vec<T>, max: usize) {
    while buf.len() < max {
        match receiver.try_recv() {
            Ok(item) => buf.push(item),
            Err(_) => break,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;
    use std::time::Duration;

    /// Test sink that records every batch it receives.
    #[derive(Default)]
    struct VecSink {
        items: Mutex<Vec<u64>>,
        flushed: AtomicBool,
    }

    #[async_trait::async_trait]
    impl BatchSink<u64> for Arc<VecSink> {
        async fn write_batch(&self, items: &[u64]) {
            self.items.lock().unwrap().extend_from_slice(items);
        }
        async fn flush(&self) {
            self.flushed.store(true, Ordering::Release);
        }
    }

    fn cfg(interval_ms: u64) -> BatchConfig {
        BatchConfig {
            channel_capacity: 16,
            batch_size: 4,
            flush_interval_ms: interval_ms,
        }
    }

    #[tokio::test]
    async fn drains_and_flushes_on_join() {
        let sink = Arc::new(VecSink::default());
        let handle = spawn("test", sink.clone(), cfg(5));
        assert!(handle.submit(1));
        assert!(handle.submit(2));
        tokio::time::sleep(Duration::from_millis(20)).await;
        assert!(handle.heartbeat().count() > 0);
        handle.join().await.unwrap();
        assert_eq!(*sink.items.lock().unwrap(), vec![1, 2]);
        assert!(sink.flushed.load(Ordering::Acquire));
    }

    #[tokio::test]
    async fn final_drain_captures_items_pushed_just_before_join() {
        let sink = Arc::new(VecSink::default());
        // Long interval: only the join-triggered final drain can flush.
        let handle = spawn("test", sink.clone(), cfg(10_000));
        for i in 0..3 {
            assert!(handle.submit(i));
        }
        handle.join().await.unwrap();
        assert_eq!(*sink.items.lock().unwrap(), vec![0, 1, 2]);
    }

    #[tokio::test]
    async fn join_is_prompt_despite_long_interval() {
        let sink = Arc::new(VecSink::default());
        // 1-hour interval; join must not wait it out (wake.notify).
        let handle = spawn(
            "test",
            sink.clone(),
            BatchConfig {
                channel_capacity: 16,
                batch_size: 4,
                flush_interval_ms: 3_600_000,
            },
        );
        assert!(handle.submit(42));
        // If join waited the interval this would hang; the test harness bounds it.
        handle.join().await.unwrap();
        assert_eq!(*sink.items.lock().unwrap(), vec![42]);
    }

    #[tokio::test]
    async fn submit_returns_false_when_full() {
        let sink = Arc::new(VecSink::default());
        let handle = spawn(
            "test",
            sink.clone(),
            BatchConfig {
                channel_capacity: 1,
                batch_size: 1,
                flush_interval_ms: 10_000,
            },
        );
        let first = handle.submit(0);
        let mut dropped = false;
        for i in 1..100 {
            if !handle.submit(i) {
                dropped = true;
                break;
            }
        }
        assert!(first);
        assert!(dropped, "a full channel must drop items");
        handle.join().await.unwrap();
    }

    #[tokio::test]
    async fn zero_config_is_sanitized_not_panicking() {
        let sink = Arc::new(VecSink::default());
        // 0 capacity/batch/interval would be invalid; sanitized() clamps them.
        let handle = spawn(
            "test",
            sink.clone(),
            BatchConfig {
                channel_capacity: 0,
                batch_size: 0,
                flush_interval_ms: 0,
            },
        );
        assert!(handle.submit(7));
        handle.join().await.unwrap();
        assert_eq!(*sink.items.lock().unwrap(), vec![7]);
    }

    #[tokio::test]
    async fn submit_after_stop_returns_false() {
        let sink = Arc::new(VecSink::default());
        let handle = spawn("test", sink.clone(), cfg(5));
        handle.stop();
        // Best-effort: once stopping, submissions are refused.
        assert!(!handle.submit(1));
        handle.join().await.unwrap();
    }
}
