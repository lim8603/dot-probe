//! Real-time event streaming port — [`EventStream`] + [`StreamEvent`].
//!
//! TASK-050 (MS-005, ADR-003 layer 2). The Fleet server publishes each domain
//! event to a bounded, time-ordered stream so independent consumers — the
//! WebSocket fanout, **Live Rewind** ("replay the last N minutes"), and a later
//! `TimescaleDB` micro-batch consumer — can read it without touching the SSOT
//! file or the tick loop.
//!
//! The port is transport- and event-type agnostic: a [`StreamEvent`] carries a
//! logical `sim_time_ms` ordering key, a `kind` tag for filtering, and an opaque
//! JSON `payload`. The fleet maps its `ProbeEvent`s onto this shape, so the port
//! stays free of any domain dependency (mirrors `probe-recording`'s neutral
//! `RecordPoint`). The production driver is a Redis Stream
//! (`plugins/adapters/eventstream/probe-event-stream-redis`, XADD/XRANGE); the
//! in-memory [`MemoryStream`] backs unit tests.

use thiserror::Error;

/// One event on the stream.
///
/// `sim_time_ms` is the ordering key: the Redis driver maps it to the
/// `{sim_time_ms}-*` stream id, so a [`read_range`](EventStream::read_range)
/// becomes a time-range query. A producer must publish with non-decreasing
/// `sim_time_ms` (the fleet emits monotonically per tick).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StreamEvent {
    /// Logical millisecond timestamp — the stream ordering key.
    pub sim_time_ms: u64,
    /// Event type tag for filtering (e.g. the `ProbeEvent` discriminant name).
    pub kind: String,
    /// Opaque JSON-encoded event body. The port never interprets it.
    pub payload: String,
}

impl StreamEvent {
    /// Build a stream event.
    pub fn new(sim_time_ms: u64, kind: impl Into<String>, payload: impl Into<String>) -> Self {
        Self {
            sim_time_ms,
            kind: kind.into(),
            payload: payload.into(),
        }
    }
}

/// Failure publishing to or reading from an [`EventStream`].
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[non_exhaustive]
pub enum EventStreamError {
    /// The underlying transport failed (connection, command error).
    #[error("event stream transport error: {0}")]
    Transport(String),
    /// A stream entry could not be encoded or decoded.
    #[error("event stream codec error: {0}")]
    Codec(String),
}

/// A time-ordered, bounded event stream with range reads (ADR-003 layer 2).
///
/// Implementations: the Redis Stream driver
/// (`plugins/adapters/eventstream/probe-event-stream-redis`) and the in-memory
/// [`MemoryStream`].
#[async_trait::async_trait]
pub trait EventStream: Send + Sync {
    /// Publish a batch in order (XADD with MAXLEN trim). An empty slice is a
    /// no-op success. Publishing is best-effort from the caller's view — the
    /// SSOT file is the source of truth (BR-FLT-05).
    ///
    /// # Invariant — non-decreasing `sim_time_ms`
    ///
    /// A producer MUST publish with `sim_time_ms` non-decreasing across the
    /// stream's lifetime: the Redis driver maps it to the time-ordered stream
    /// id, which Redis requires to strictly increase, so a lower value is
    /// rejected. The fleet emits monotonically per tick, satisfying this within
    /// a run. **Reusing a persisted stream key across a restart or a sim-clock
    /// reset can violate it** — start a fresh key (or clear the stream) per run.
    ///
    /// # Errors
    ///
    /// Returns [`EventStreamError::Transport`] if the backend rejects the write
    /// or [`EventStreamError::Codec`] if an entry cannot be encoded.
    async fn publish(&self, events: &[StreamEvent]) -> Result<(), EventStreamError>;

    /// Read events whose `sim_time_ms` falls in `[from_ms, to_ms]` (inclusive),
    /// oldest first, capped at `limit` entries (XRANGE … COUNT). A `limit` of
    /// `0` means no cap. This backs Live Rewind: a recent time window served
    /// from the in-memory buffer, no DB round-trip.
    ///
    /// # Errors
    ///
    /// Returns [`EventStreamError::Transport`] if the read fails or
    /// [`EventStreamError::Codec`] if an entry cannot be decoded.
    async fn read_range(
        &self,
        from_ms: u64,
        to_ms: u64,
        limit: usize,
    ) -> Result<Vec<StreamEvent>, EventStreamError>;
}

/// In-memory [`EventStream`] that appends every published event to a shared
/// vector — for tests and simulation. Events are kept in publish order, which
/// (given non-decreasing `sim_time_ms`) is also time order.
#[derive(Debug, Default)]
pub struct MemoryStream {
    events: std::sync::Mutex<Vec<StreamEvent>>,
}

#[expect(
    clippy::expect_used,
    reason = "in-memory test double: a poisoned mutex means another thread panicked holding it, and snapshot()/len()/is_empty() are infallible accessors with no Result to carry it. RSK-014 (3) / TASK-140"
)]
impl MemoryStream {
    /// Create an empty stream.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Snapshot of every event published so far.
    ///
    /// # Panics
    /// Panics if the internal mutex is poisoned.
    #[must_use]
    pub fn snapshot(&self) -> Vec<StreamEvent> {
        self.events.lock().expect("MemoryStream poisoned").clone()
    }

    /// Number of events published so far.
    ///
    /// # Panics
    /// Panics if the internal mutex is poisoned.
    #[must_use]
    pub fn len(&self) -> usize {
        self.events.lock().expect("MemoryStream poisoned").len()
    }

    /// Whether no events have been published.
    ///
    /// # Panics
    /// Panics if the internal mutex is poisoned.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.events
            .lock()
            .expect("MemoryStream poisoned")
            .is_empty()
    }
}

#[expect(
    clippy::expect_used,
    reason = "in-memory test double: a poisoned mutex means another thread panicked holding it, and snapshot()/len()/is_empty() are infallible accessors with no Result to carry it. RSK-014 (3) / TASK-140"
)]
#[async_trait::async_trait]
impl EventStream for MemoryStream {
    async fn publish(&self, events: &[StreamEvent]) -> Result<(), EventStreamError> {
        self.events
            .lock()
            .expect("MemoryStream poisoned")
            .extend_from_slice(events);
        Ok(())
    }

    async fn read_range(
        &self,
        from_ms: u64,
        to_ms: u64,
        limit: usize,
    ) -> Result<Vec<StreamEvent>, EventStreamError> {
        let guard = self.events.lock().expect("MemoryStream poisoned");
        let mut out: Vec<StreamEvent> = guard
            .iter()
            .filter(|e| e.sim_time_ms >= from_ms && e.sim_time_ms <= to_ms)
            .cloned()
            .collect();
        if limit > 0 && out.len() > limit {
            out.truncate(limit);
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stream_event_builder() {
        let e = StreamEvent::new(1_000, "MissionStarted", "{\"a\":1}");
        assert_eq!(e.sim_time_ms, 1_000);
        assert_eq!(e.kind, "MissionStarted");
        assert_eq!(e.payload, "{\"a\":1}");
    }

    #[tokio::test]
    async fn memory_stream_publishes_and_reads_window() {
        let stream = MemoryStream::new();
        assert!(stream.is_empty());
        stream
            .publish(&[
                StreamEvent::new(100, "A", "{}"),
                StreamEvent::new(200, "B", "{}"),
                StreamEvent::new(300, "C", "{}"),
            ])
            .await
            .unwrap();
        assert_eq!(stream.len(), 3);

        // Full range, oldest first.
        let all = stream.read_range(0, 1_000, 0).await.unwrap();
        assert_eq!(
            all.iter().map(|e| e.kind.as_str()).collect::<Vec<_>>(),
            ["A", "B", "C"]
        );

        // Inclusive window [200, 300] drops the first event.
        let window = stream.read_range(200, 300, 0).await.unwrap();
        assert_eq!(window.len(), 2);
        assert_eq!(window[0].kind, "B");
    }

    #[tokio::test]
    async fn memory_stream_respects_limit_and_empty_batch() {
        let stream = MemoryStream::new();
        // Empty publish is a no-op success.
        stream.publish(&[]).await.unwrap();
        assert!(stream.is_empty());

        for ms in [10, 20, 30, 40] {
            stream
                .publish(&[StreamEvent::new(ms, "E", "{}")])
                .await
                .unwrap();
        }
        let capped = stream.read_range(0, 100, 2).await.unwrap();
        assert_eq!(capped.len(), 2);
        assert_eq!(capped[0].sim_time_ms, 10);
    }
}
