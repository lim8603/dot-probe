//! Redis Stream [`EventStream`] driver (ADR-003 layer 2, TASK-050).
//!
//! Each event is appended with `XADD key MAXLEN ~ <maxlen> <sim_time_ms>-* …`,
//! so the stream is **time-ordered by sim time** and `XRANGE <from> <to>`
//! becomes a Live-Rewind time-range read. `MAXLEN ~` keeps the buffer bounded
//! (approximate trim — the cheap, amortised variant). The two payload fields
//! are stored verbatim: `kind` (the event discriminant) and `payload` (opaque
//! JSON). No TLS — plaintext to an on-prem Redis (mirrors the `InfluxDB` driver).

use probe_event_stream::{EventStream, EventStreamError, StreamEvent};
use redis::aio::ConnectionManager;
use redis::streams::StreamRangeReply;
use tokio::sync::OnceCell;

/// Redis Stream field name carrying the event discriminant.
const FIELD_KIND: &str = "kind";
/// Redis Stream field name carrying the opaque JSON body.
const FIELD_PAYLOAD: &str = "payload";

/// A [`EventStream`] backed by a single Redis Stream key.
///
/// The client is lazy — [`connect`](Self::connect) validates the URL but does
/// not dial, so construction never blocks. The first operation opens **one**
/// managed connection and caches it; a [`ConnectionManager`] multiplexes every
/// later command over that socket **and re-dials when it drops** — a Redis
/// restart must cost only the operations issued while it was down, not the
/// rest of the server's lifetime (#119: a recreated container left a plain
/// multiplexed connection permanently broken, and `/rewind` answered 502
/// until the Fleet server itself was restarted).
pub struct RedisEventStream {
    client: redis::Client,
    conn: OnceCell<ConnectionManager>,
    stream_key: String,
    maxlen: usize,
}

impl RedisEventStream {
    /// Open a client for `url` (e.g. `redis://127.0.0.1:6379`). `stream_key`
    /// names the Redis Stream; `maxlen` is the approximate `MAXLEN ~` trim
    /// bound (older entries are evicted past it).
    ///
    /// # Errors
    ///
    /// Returns [`EventStreamError::Transport`] if `url` is not a valid Redis
    /// connection string.
    pub fn connect(
        url: &str,
        stream_key: impl Into<String>,
        maxlen: usize,
    ) -> Result<Self, EventStreamError> {
        let client =
            redis::Client::open(url).map_err(|e| EventStreamError::Transport(e.to_string()))?;
        Ok(Self {
            client,
            conn: OnceCell::new(),
            stream_key: stream_key.into(),
            maxlen,
        })
    }

    /// Delete the stream key, starting the buffer from empty.
    ///
    /// A producer restart resets its sim clock, and Redis rejects an XADD whose
    /// id is not greater than the stream's last — so a persisted key from a
    /// previous run would refuse every write of the new one (the
    /// [`EventStream::publish`] invariant). Call this once at startup; the
    /// rewind window then covers exactly the current run.
    ///
    /// # Errors
    ///
    /// Returns [`EventStreamError::Transport`] if the DEL cannot be executed.
    pub async fn clear(&self) -> Result<(), EventStreamError> {
        let mut conn = self.conn().await?;
        redis::cmd("DEL")
            .arg(&self.stream_key)
            .query_async::<()>(&mut conn)
            .await
            .map_err(|e| EventStreamError::Transport(e.to_string()))
    }

    /// The shared managed connection, opened once on first use. Cloning a
    /// [`ConnectionManager`] is cheap (an `Arc` handle to the same socket),
    /// so callers get an owned, command-ready connection without a new dial —
    /// and the manager re-establishes the socket behind it if Redis restarts.
    async fn conn(&self) -> Result<ConnectionManager, EventStreamError> {
        let conn = self
            .conn
            .get_or_try_init(|| async {
                ConnectionManager::new(self.client.clone())
                    .await
                    .map_err(|e| EventStreamError::Transport(e.to_string()))
            })
            .await?;
        Ok(conn.clone())
    }
}

#[async_trait::async_trait]
impl EventStream for RedisEventStream {
    async fn publish(&self, events: &[StreamEvent]) -> Result<(), EventStreamError> {
        if events.is_empty() {
            return Ok(());
        }
        let mut conn = self.conn().await?;
        let mut pipe = redis::pipe();
        for ev in events {
            // `<ms>-*` lets Redis assign the sequence, keeping ids strictly
            // increasing while preserving the sim-time as the millisecond part
            // (so XRANGE by ms is a time-range read).
            let id = format!("{}-*", ev.sim_time_ms);
            pipe.cmd("XADD")
                .arg(&self.stream_key)
                .arg("MAXLEN")
                .arg("~")
                .arg(self.maxlen)
                .arg(id)
                .arg(FIELD_KIND)
                .arg(&ev.kind)
                .arg(FIELD_PAYLOAD)
                .arg(&ev.payload)
                .ignore();
        }
        pipe.query_async::<()>(&mut conn)
            .await
            .map_err(|e| EventStreamError::Transport(e.to_string()))
    }

    async fn read_range(
        &self,
        from_ms: u64,
        to_ms: u64,
        limit: usize,
    ) -> Result<Vec<StreamEvent>, EventStreamError> {
        let mut conn = self.conn().await?;
        let mut cmd = redis::cmd("XRANGE");
        // Bare millisecond bounds: Redis reads `<from>` as `<from>-0` and
        // `<to>` as `<to>-<max-seq>`, so the window is inclusive on both ends.
        cmd.arg(&self.stream_key).arg(from_ms).arg(to_ms);
        if limit > 0 {
            cmd.arg("COUNT").arg(limit);
        }
        let reply: StreamRangeReply = cmd
            .query_async(&mut conn)
            .await
            .map_err(|e| EventStreamError::Transport(e.to_string()))?;

        let mut out = Vec::with_capacity(reply.ids.len());
        for entry in reply.ids {
            // Stream id is `<ms>-<seq>`; the ms part is the sim time we wrote.
            let sim_time_ms = entry
                .id
                .split('-')
                .next()
                .and_then(|s| s.parse::<u64>().ok())
                .ok_or_else(|| EventStreamError::Codec(format!("bad stream id `{}`", entry.id)))?;
            // Both fields are always written on publish, so a missing one is
            // corruption / external tampering — fail loud rather than emit a
            // blank event that breaks downstream replay.
            let kind = entry.get::<String>(FIELD_KIND).ok_or_else(|| {
                EventStreamError::Codec(format!("entry `{}` missing `{FIELD_KIND}`", entry.id))
            })?;
            let payload = entry.get::<String>(FIELD_PAYLOAD).ok_or_else(|| {
                EventStreamError::Codec(format!("entry `{}` missing `{FIELD_PAYLOAD}`", entry.id))
            })?;
            out.push(StreamEvent {
                sim_time_ms,
                kind,
                payload,
            });
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn connect_rejects_malformed_url() {
        assert!(RedisEventStream::connect("not-a-redis-url", "k", 10).is_err());
    }

    #[test]
    fn connect_accepts_valid_url() {
        // Lazy: no connection is opened, so this succeeds even with no server.
        assert!(RedisEventStream::connect("redis://127.0.0.1:6379", "k", 10).is_ok());
    }

    /// Round-trips publish → range read against a live Redis. Gated on
    /// `REDIS_URL` (e.g. `redis://127.0.0.1:6379`) — skipped when unset, like
    /// the `TEST_DATABASE_URL` integration tests.
    #[tokio::test]
    async fn publish_then_read_range_roundtrip() {
        let Ok(url) = std::env::var("REDIS_URL") else {
            eprintln!("skipping: REDIS_URL unset");
            return;
        };
        let key = "probe:test:eventstream";
        let stream = RedisEventStream::connect(&url, key, 1_000).unwrap();

        // Start from a clean key so the test is idempotent.
        {
            let mut conn = stream.conn().await.unwrap();
            let _: () = redis::cmd("DEL")
                .arg(key)
                .query_async(&mut conn)
                .await
                .unwrap();
        }

        stream
            .publish(&[
                StreamEvent::new(100, "MissionStarted", "{\"m\":1}"),
                StreamEvent::new(200, "TaskCompleted", "{\"t\":2}"),
            ])
            .await
            .unwrap();

        let all = stream.read_range(0, 10_000, 0).await.unwrap();
        assert_eq!(all.len(), 2);
        assert_eq!(all[0].kind, "MissionStarted");
        assert_eq!(all[0].sim_time_ms, 100);
        assert_eq!(all[1].payload, "{\"t\":2}");

        // Live Rewind window [150, 10000] keeps only the later event.
        let window = stream.read_range(150, 10_000, 0).await.unwrap();
        assert_eq!(window.len(), 1);
        assert_eq!(window[0].kind, "TaskCompleted");

        // Cleanup.
        let mut conn = stream.conn().await.unwrap();
        let _: () = redis::cmd("DEL")
            .arg(key)
            .query_async(&mut conn)
            .await
            .unwrap();
    }
}
