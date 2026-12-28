//! Real-time event streaming port: [`EventStream`] and [`StreamEvent`].
//!
//! See ADR-003 (layer 2) and ADR-077 ⑤. The Fleet server publishes its domain
//! events and rewind frames to a time-trimmed stream whose one job is the
//! **Live Rewind** tail: what the open recording segment has not sealed yet.
//! Order events reach it only as copies of committed order-ledger rows.
//!
//! The port is transport- and event-type agnostic: a [`StreamEvent`] carries a
//! logical `sim_time_ms`, a `kind` tag for filtering, an opaque JSON `payload`,
//! and, for a copy of a durable log's row, that row's `seq`. The fleet maps its
//! `ProbeEvent`s and ledger rows onto this shape, so the port stays free of any
//! domain dependency, like `probe-recording`'s neutral `RecordPoint`. The
//! production driver is a Redis Stream
//! (`plugins/adapters/eventstream/probe-event-stream-redis`, XADD/XREVRANGE);
//! the in-memory [`MemoryStream`] backs unit tests.
//!
//! # Stream time and sim time
//!
//! Entries are ordered and trimmed by **stream time**: a wall-clock millisecond
//! the backend assigns on append and never lets go backwards, across producer
//! restarts included. The sim clock restarts at 0 with every fleet run, so it
//! cannot order a stream that outlives a run; `sim_time_ms` travels in the entry
//! body instead, and reads select by it within one run.

use thiserror::Error;

/// One event on the stream.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StreamEvent {
    /// Logical (sim-clock) millisecond timestamp of the event.
    pub sim_time_ms: u64,
    /// Event type tag for filtering (e.g. the `ProbeEvent` discriminant name).
    pub kind: String,
    /// Opaque JSON-encoded event body. The port never interprets it.
    pub payload: String,
    /// Sequence number of the durable-log row this event copies, if any.
    ///
    /// An event carrying one is appended at most once while the stream still
    /// retains the earlier copy, so a producer may re-publish rows it is unsure
    /// were delivered. Such copies can also arrive late: their `sim_time_ms` is
    /// exempt from the ordering invariant of [`EventStream::publish`].
    pub seq: Option<u64>,
}

impl StreamEvent {
    /// Build a stream event without a `seq`.
    pub fn new(sim_time_ms: u64, kind: impl Into<String>, payload: impl Into<String>) -> Self {
        Self {
            sim_time_ms,
            kind: kind.into(),
            payload: payload.into(),
            seq: None,
        }
    }

    /// The same event as the copy of durable-log row `seq`.
    #[must_use]
    pub fn with_seq(mut self, seq: u64) -> Self {
        self.seq = Some(seq);
        self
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

/// A time-trimmed event stream with sim-time reads (ADR-003 layer 2).
///
/// Implementations: the Redis Stream driver
/// (`plugins/adapters/eventstream/probe-event-stream-redis`) and the in-memory
/// [`MemoryStream`].
#[async_trait::async_trait]
pub trait EventStream: Send + Sync {
    /// Append a batch in order. An empty slice is a no-op success.
    ///
    /// The backend stamps each entry with its stream time and trims entries
    /// older than its retention window. A `seq` already retained is skipped.
    ///
    /// # Invariant — non-decreasing `sim_time_ms` within a run
    ///
    /// Entries **without** a `seq` MUST be published with non-decreasing
    /// `sim_time_ms` within one producer run (the fleet's tick is). A reader
    /// relies on it to stop scanning at the first such entry below its range.
    /// A restart may start the sim clock over; readers separate runs by
    /// stream time (`since_wall_ms` of [`read_range`](Self::read_range)).
    ///
    /// # Errors
    ///
    /// Returns [`EventStreamError::Transport`] if the backend rejects the write
    /// or [`EventStreamError::Codec`] if an entry cannot be encoded. Nothing of
    /// a failed batch is guaranteed to be retained or absent: re-publish with
    /// `seq` where it matters.
    async fn publish(&self, events: &[StreamEvent]) -> Result<(), EventStreamError>;

    /// The stream clock now (Unix ms): every entry appended from here on has
    /// this stream time or a later one. A producer run takes it at its start
    /// as the `since_wall_ms` of its reads, so the bound comes from the same
    /// clock that stamps the entries, not from a host clock that may be skewed
    /// against it.
    ///
    /// # Errors
    ///
    /// Returns [`EventStreamError::Transport`] if the backend cannot be asked.
    async fn clock_ms(&self) -> Result<u64, EventStreamError>;

    /// Read the entries appended at stream time `since_wall_ms` (Unix ms) or
    /// later whose `sim_time_ms` falls in `[from_ms, to_ms]` (inclusive), in
    /// stream order, keeping the oldest `limit` when more match. A `limit` of
    /// `0` means no cap.
    ///
    /// `since_wall_ms` must be at or after the start of the producer run whose
    /// sim clock `from_ms`/`to_ms` refer to: an earlier run's entries repeat
    /// its sim times, and the invariant of [`publish`](Self::publish) holds
    /// only within one run. `0` reads the whole retained stream.
    ///
    /// # Errors
    ///
    /// Returns [`EventStreamError::Transport`] if the read fails or
    /// [`EventStreamError::Codec`] if an entry cannot be decoded.
    async fn read_range(
        &self,
        since_wall_ms: u64,
        from_ms: u64,
        to_ms: u64,
        limit: usize,
    ) -> Result<Vec<StreamEvent>, EventStreamError>;
}

/// In-memory [`EventStream`] for tests and simulation: keeps every appended
/// event with the wall-clock time it was appended, skips a retained `seq`, and
/// never trims. [`set_unavailable`](Self::set_unavailable) makes it refuse
/// publishes, standing in for a backend outage.
#[derive(Debug, Default)]
pub struct MemoryStream {
    entries: std::sync::Mutex<Vec<(u64, StreamEvent)>>,
    unavailable: std::sync::atomic::AtomicBool,
}

/// Unix milliseconds now; `0` if the system clock is before 1970.
fn wall_now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

#[expect(
    clippy::expect_used,
    reason = "in-memory test double: a poisoned mutex means another thread panicked holding it, and snapshot()/len()/is_empty() are infallible accessors with no Result to carry it."
)]
impl MemoryStream {
    /// Create an empty stream.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// While `true`, every publish fails with [`EventStreamError::Transport`]
    /// and appends nothing.
    pub fn set_unavailable(&self, unavailable: bool) {
        self.unavailable
            .store(unavailable, std::sync::atomic::Ordering::SeqCst);
    }

    /// Snapshot of every event retained, in stream order.
    ///
    /// # Panics
    /// Panics if the internal mutex is poisoned.
    #[must_use]
    pub fn snapshot(&self) -> Vec<StreamEvent> {
        self.entries
            .lock()
            .expect("MemoryStream poisoned")
            .iter()
            .map(|(_, e)| e.clone())
            .collect()
    }

    /// Number of events retained.
    ///
    /// # Panics
    /// Panics if the internal mutex is poisoned.
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.lock().expect("MemoryStream poisoned").len()
    }

    /// Whether no events are retained.
    ///
    /// # Panics
    /// Panics if the internal mutex is poisoned.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries
            .lock()
            .expect("MemoryStream poisoned")
            .is_empty()
    }
}

#[expect(
    clippy::expect_used,
    reason = "in-memory test double: a poisoned mutex means another thread panicked holding it, and snapshot()/len()/is_empty() are infallible accessors with no Result to carry it."
)]
#[async_trait::async_trait]
impl EventStream for MemoryStream {
    async fn publish(&self, events: &[StreamEvent]) -> Result<(), EventStreamError> {
        if self.unavailable.load(std::sync::atomic::Ordering::SeqCst) {
            return Err(EventStreamError::Transport(
                "memory stream unavailable".into(),
            ));
        }
        let mut entries = self.entries.lock().expect("MemoryStream poisoned");
        for event in events {
            if event.seq.is_some() && entries.iter().any(|(_, e)| e.seq == event.seq) {
                continue;
            }
            let last = entries.last().map_or(0, |(wall, _)| *wall);
            entries.push((wall_now_ms().max(last), event.clone()));
        }
        Ok(())
    }

    async fn clock_ms(&self) -> Result<u64, EventStreamError> {
        let last = self
            .entries
            .lock()
            .expect("MemoryStream poisoned")
            .last()
            .map_or(0, |(wall, _)| *wall);
        Ok(wall_now_ms().max(last))
    }

    async fn read_range(
        &self,
        since_wall_ms: u64,
        from_ms: u64,
        to_ms: u64,
        limit: usize,
    ) -> Result<Vec<StreamEvent>, EventStreamError> {
        let guard = self.entries.lock().expect("MemoryStream poisoned");
        let mut out: Vec<StreamEvent> = guard
            .iter()
            .filter(|(wall, e)| {
                *wall >= since_wall_ms && e.sim_time_ms >= from_ms && e.sim_time_ms <= to_ms
            })
            .map(|(_, e)| e.clone())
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
        assert_eq!(e.seq, None);
        assert_eq!(e.with_seq(7).seq, Some(7));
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
        let all = stream.read_range(0, 0, 1_000, 0).await.unwrap();
        assert_eq!(
            all.iter().map(|e| e.kind.as_str()).collect::<Vec<_>>(),
            ["A", "B", "C"]
        );

        // Inclusive window [200, 300] drops the first event.
        let window = stream.read_range(0, 200, 300, 0).await.unwrap();
        assert_eq!(window.len(), 2);
        assert_eq!(window[0].kind, "B");

        // Nothing was appended after the far future.
        assert!(
            stream
                .read_range(u64::MAX, 0, 1_000, 0)
                .await
                .unwrap()
                .is_empty()
        );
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
        let capped = stream.read_range(0, 0, 100, 2).await.unwrap();
        assert_eq!(capped.len(), 2);
        assert_eq!(capped[0].sim_time_ms, 10);
    }

    #[tokio::test]
    async fn memory_stream_appends_a_seq_once() {
        let stream = MemoryStream::new();
        let row = StreamEvent::new(5, "OrderStatus", "{}").with_seq(42);
        stream.publish(std::slice::from_ref(&row)).await.unwrap();
        stream
            .publish(&[row, StreamEvent::new(6, "Frame", "{}")])
            .await
            .unwrap();
        assert_eq!(
            stream
                .snapshot()
                .iter()
                .map(|e| e.kind.as_str())
                .collect::<Vec<_>>(),
            ["OrderStatus", "Frame"]
        );
    }

    #[tokio::test]
    async fn an_unavailable_memory_stream_refuses_publishes() {
        let stream = MemoryStream::new();
        stream.set_unavailable(true);
        assert!(
            stream
                .publish(&[StreamEvent::new(1, "E", "{}")])
                .await
                .is_err()
        );
        assert!(stream.is_empty());
        stream.set_unavailable(false);
        stream
            .publish(&[StreamEvent::new(1, "E", "{}")])
            .await
            .unwrap();
        assert_eq!(stream.len(), 1);
    }
}
