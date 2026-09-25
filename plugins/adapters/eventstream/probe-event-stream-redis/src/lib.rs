//! Redis Stream [`EventStream`] driver (ADR-003 layer 2, ADR-077 ⑤).
//!
//! Each event is appended with `XADD key MINID <now - retention> * kind … payload
//! … sim … [seq …]`: Redis assigns the id from its own clock and never lets it
//! go backwards (not even across a Redis or producer restart), so the key is
//! kept from run to run, and `MINID` trims by time rather than by count. The
//! trim is exact, not `~`: at a few appends per second its cost is negligible,
//! and the retention window then means exactly what it says.
//!
//! An event carrying a `seq` goes through a script that appends it only if that
//! `seq` is not in the companion sorted set `<key>:seq` (member = seq, score =
//! the entry's id milliseconds), trimmed with the stream. A re-published ledger
//! row therefore lands once while its first copy is retained.
//!
//! No TLS — plaintext to an on-prem Redis.

use std::time::Duration;

use probe_event_stream::{EventStream, EventStreamError, StreamEvent};
use redis::aio::ConnectionManager;
use redis::streams::{StreamId, StreamRangeReply};
use tokio::sync::OnceCell;

/// Redis Stream field name carrying the event discriminant.
const FIELD_KIND: &str = "kind";
/// Redis Stream field name carrying the opaque JSON body.
const FIELD_PAYLOAD: &str = "payload";
/// Redis Stream field name carrying the event's sim time (ms).
const FIELD_SIM: &str = "sim";
/// Redis Stream field name carrying the copied durable-log row's sequence number.
const FIELD_SEQ: &str = "seq";

/// Entries fetched per `XREVRANGE` round trip while reading.
const READ_PAGE: usize = 256;

/// Appends a batch, skipping every `seq` the companion set still holds.
///
/// `KEYS[1]` = stream, `KEYS[2]` = seq set; `ARGV[1]` = MINID, then per event
/// `seq` (`""` = none), `sim`, `kind`, `payload`. Returns the entries appended.
const APPEND_ONCE: &str = r"
local minid = ARGV[1]
local added = 0
for i = 2, #ARGV, 4 do
  local seq = ARGV[i]
  if seq == '' then
    redis.call('XADD', KEYS[1], 'MINID', minid, '*',
      'kind', ARGV[i + 2], 'payload', ARGV[i + 3], 'sim', ARGV[i + 1])
    added = added + 1
  elseif not redis.call('ZSCORE', KEYS[2], seq) then
    local id = redis.call('XADD', KEYS[1], 'MINID', minid, '*',
      'kind', ARGV[i + 2], 'payload', ARGV[i + 3], 'sim', ARGV[i + 1], 'seq', seq)
    redis.call('ZADD', KEYS[2], tonumber(string.match(id, '^%d+')), seq)
    added = added + 1
  end
end
redis.call('ZREMRANGEBYSCORE', KEYS[2], '-inf', '(' .. minid)
return added
";

/// A [`EventStream`] backed by a single Redis Stream key.
///
/// The client is lazy — [`connect`](Self::connect) validates the URL but does
/// not dial, so construction never blocks. The first operation opens **one**
/// managed connection and caches it; a [`ConnectionManager`] multiplexes every
/// later command over that socket **and re-dials when it drops** — a Redis
/// restart must cost only the operations issued while it was down. A plain
/// multiplexed connection stays broken after the server restarts, and every
/// later read fails until this process restarts too.
pub struct RedisEventStream {
    client: redis::Client,
    conn: OnceCell<ConnectionManager>,
    stream_key: String,
    seq_key: String,
    retention_ms: u64,
}

/// Unix milliseconds now; `0` if the system clock is before 1970.
fn wall_now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

fn transport(e: &redis::RedisError) -> EventStreamError {
    EventStreamError::Transport(e.to_string())
}

impl RedisEventStream {
    /// Open a client for `url` (e.g. `redis://127.0.0.1:6379`). `stream_key`
    /// names the Redis Stream; entries older than `retention` (by Redis's clock
    /// against this host's) are trimmed on every append.
    ///
    /// # Errors
    ///
    /// Returns [`EventStreamError::Transport`] if `url` is not a valid Redis
    /// connection string.
    pub fn connect(
        url: &str,
        stream_key: impl Into<String>,
        retention: Duration,
    ) -> Result<Self, EventStreamError> {
        let client = redis::Client::open(url).map_err(|e| transport(&e))?;
        let stream_key = stream_key.into();
        Ok(Self {
            client,
            conn: OnceCell::new(),
            seq_key: format!("{stream_key}:seq"),
            stream_key,
            retention_ms: u64::try_from(retention.as_millis()).unwrap_or(u64::MAX),
        })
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
                    .map_err(|e| transport(&e))
            })
            .await?;
        Ok(conn.clone())
    }
}

/// One stream entry back as a [`StreamEvent`].
///
/// `kind`, `payload` and `sim` are always written, so a missing one is
/// corruption or external tampering — fail loud rather than emit a blank event
/// that breaks downstream replay.
fn decode(entry: &StreamId) -> Result<StreamEvent, EventStreamError> {
    let field = |name: &str| {
        entry.get::<String>(name).ok_or_else(|| {
            EventStreamError::Codec(format!("entry `{}` missing `{name}`", entry.id))
        })
    };
    let number = |name: &str, raw: String| {
        raw.parse::<u64>().map_err(|_| {
            EventStreamError::Codec(format!("entry `{}` has a bad `{name}`: {raw}", entry.id))
        })
    };
    let seq = match entry.get::<String>(FIELD_SEQ) {
        Some(raw) => Some(number(FIELD_SEQ, raw)?),
        None => None,
    };
    Ok(StreamEvent {
        sim_time_ms: number(FIELD_SIM, field(FIELD_SIM)?)?,
        kind: field(FIELD_KIND)?,
        payload: field(FIELD_PAYLOAD)?,
        seq,
    })
}

#[async_trait::async_trait]
impl EventStream for RedisEventStream {
    async fn publish(&self, events: &[StreamEvent]) -> Result<(), EventStreamError> {
        if events.is_empty() {
            return Ok(());
        }
        let minid = wall_now_ms().saturating_sub(self.retention_ms);
        let mut conn = self.conn().await?;
        if events.iter().all(|e| e.seq.is_none()) {
            let mut pipe = redis::pipe();
            for ev in events {
                pipe.cmd("XADD")
                    .arg(&self.stream_key)
                    .arg("MINID")
                    .arg(minid)
                    .arg("*")
                    .arg(FIELD_KIND)
                    .arg(&ev.kind)
                    .arg(FIELD_PAYLOAD)
                    .arg(&ev.payload)
                    .arg(FIELD_SIM)
                    .arg(ev.sim_time_ms)
                    .ignore();
            }
            return pipe
                .query_async::<()>(&mut conn)
                .await
                .map_err(|e| transport(&e));
        }
        // Plain EVAL: the script is sent with each ledger batch (a few per
        // second at most), which spares the `script` feature and its hashing.
        let mut eval = redis::cmd("EVAL");
        eval.arg(APPEND_ONCE)
            .arg(2)
            .arg(&self.stream_key)
            .arg(&self.seq_key)
            .arg(minid);
        for ev in events {
            eval.arg(ev.seq.map(|s| s.to_string()).unwrap_or_default())
                .arg(ev.sim_time_ms)
                .arg(&ev.kind)
                .arg(&ev.payload);
        }
        let _appended: i64 = eval
            .query_async(&mut conn)
            .await
            .map_err(|e| transport(&e))?;
        Ok(())
    }

    /// Redis's `TIME`: the clock `XADD *` stamps ids from. An id can run ahead
    /// of it only after the clock stepped back, and then only for entries
    /// already appended before the step.
    async fn clock_ms(&self) -> Result<u64, EventStreamError> {
        let mut conn = self.conn().await?;
        let (secs, micros): (u64, u64) = redis::cmd("TIME")
            .query_async(&mut conn)
            .await
            .map_err(|e| transport(&e))?;
        Ok(secs.saturating_mul(1_000).saturating_add(micros / 1_000))
    }

    /// Scans newest first from the end of the stream down to `since_wall_ms`,
    /// and stops at the first entry without a `seq` below `from_ms`: by the
    /// publish invariant nothing older in the same run is in range, and a late
    /// ledger copy of an event in range was appended after that event's tick,
    /// so it has already been seen. A read near the live edge thus costs only
    /// the entries after `from_ms`.
    async fn read_range(
        &self,
        since_wall_ms: u64,
        from_ms: u64,
        to_ms: u64,
        limit: usize,
    ) -> Result<Vec<StreamEvent>, EventStreamError> {
        let mut conn = self.conn().await?;
        let mut newest_first = Vec::new();
        let mut end = "+".to_owned();
        'pages: loop {
            let reply: StreamRangeReply = redis::cmd("XREVRANGE")
                .arg(&self.stream_key)
                .arg(&end)
                .arg(since_wall_ms)
                .arg("COUNT")
                .arg(READ_PAGE)
                .query_async(&mut conn)
                .await
                .map_err(|e| transport(&e))?;
            let fetched = reply.ids.len();
            for entry in &reply.ids {
                let event = decode(entry)?;
                if event.seq.is_none() && event.sim_time_ms < from_ms {
                    break 'pages;
                }
                if (from_ms..=to_ms).contains(&event.sim_time_ms) {
                    newest_first.push(event);
                }
            }
            match reply.ids.last() {
                // `(` makes the next page start strictly before the last id seen.
                Some(last) if fetched == READ_PAGE => end = format!("({}", last.id),
                _ => break,
            }
        }
        newest_first.reverse();
        if limit > 0 && newest_first.len() > limit {
            newest_first.truncate(limit);
        }
        Ok(newest_first)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    const HOUR: Duration = Duration::from_hours(1);

    #[test]
    fn connect_rejects_malformed_url() {
        assert!(RedisEventStream::connect("not-a-redis-url", "k", HOUR).is_err());
    }

    #[test]
    fn connect_accepts_valid_url() {
        // Lazy: no connection is opened, so this succeeds even with no server.
        assert!(RedisEventStream::connect("redis://127.0.0.1:6379", "k", HOUR).is_ok());
    }

    /// The live Redis for these tests: `TEST_REDIS_URL`, or skip.
    /// `PROBE_REQUIRE_REDIS` turns the skip into a failure, so a run that must
    /// exercise Redis cannot report green without it.
    fn redis_url() -> Option<String> {
        let Ok(url) = std::env::var("TEST_REDIS_URL") else {
            assert!(
                std::env::var("PROBE_REQUIRE_REDIS").is_err(),
                "PROBE_REQUIRE_REDIS is set but TEST_REDIS_URL is not — this test would \
                 have skipped and reported green"
            );
            eprintln!("skipping: TEST_REDIS_URL is not set");
            return None;
        };
        Some(url)
    }

    /// A stream on a key of its own, emptied first.
    async fn fresh(url: &str, name: &str, retention: Duration) -> RedisEventStream {
        let key = format!("probe:test:eventstream:{name}");
        let stream = RedisEventStream::connect(url, key, retention).unwrap();
        let mut conn = stream.conn().await.unwrap();
        let (): () = redis::cmd("DEL")
            .arg(&stream.stream_key)
            .arg(&stream.seq_key)
            .query_async(&mut conn)
            .await
            .unwrap();
        stream
    }

    async fn ids(stream: &RedisEventStream) -> Vec<String> {
        let mut conn = stream.conn().await.unwrap();
        let reply: StreamRangeReply = redis::cmd("XRANGE")
            .arg(&stream.stream_key)
            .arg("-")
            .arg("+")
            .query_async(&mut conn)
            .await
            .unwrap();
        reply.ids.into_iter().map(|e| e.id).collect()
    }

    fn id_key(id: &str) -> (u64, u64) {
        let (ms, seq) = id.split_once('-').unwrap();
        (ms.parse().unwrap(), seq.parse().unwrap())
    }

    #[tokio::test]
    async fn publish_then_read_by_sim_time() {
        let Some(url) = redis_url() else { return };
        let stream = fresh(&url, "roundtrip", HOUR).await;

        stream
            .publish(&[
                StreamEvent::new(100, "MissionStarted", "{\"m\":1}"),
                StreamEvent::new(200, "TaskCompleted", "{\"t\":2}"),
            ])
            .await
            .unwrap();

        let all = stream.read_range(0, 0, 10_000, 0).await.unwrap();
        assert_eq!(all.len(), 2);
        assert_eq!(all[0].kind, "MissionStarted");
        assert_eq!(all[0].sim_time_ms, 100);
        assert_eq!(all[1].payload, "{\"t\":2}");

        // Live Rewind window [150, 10000] keeps only the later event.
        let window = stream.read_range(0, 150, 10_000, 0).await.unwrap();
        assert_eq!(window.len(), 1);
        assert_eq!(window[0].kind, "TaskCompleted");

        // The oldest `limit` are kept.
        let capped = stream.read_range(0, 0, 10_000, 1).await.unwrap();
        assert_eq!(capped[0].kind, "MissionStarted");
    }

    #[tokio::test]
    async fn reads_page_through_more_than_one_round_trip() {
        let Some(url) = redis_url() else { return };
        let stream = fresh(&url, "paging", HOUR).await;
        let events: Vec<StreamEvent> = (0..(READ_PAGE as u64 * 2 + 10))
            .map(|sim| StreamEvent::new(sim, "Frame", "{}"))
            .collect();
        stream.publish(&events).await.unwrap();

        let all = stream.read_range(0, 0, u64::MAX, 0).await.unwrap();
        assert_eq!(all.len(), events.len());
        assert!(all.windows(2).all(|w| w[0].sim_time_ms < w[1].sim_time_ms));
        let tail = stream.read_range(0, 5, 20, 0).await.unwrap();
        assert_eq!(tail.first().unwrap().sim_time_ms, 5);
        assert_eq!(tail.len(), 16);
    }

    #[tokio::test]
    async fn a_seq_is_appended_once() {
        let Some(url) = redis_url() else { return };
        let stream = fresh(&url, "seq", HOUR).await;
        let row =
            |seq| StreamEvent::new(50, "OrderStatus", format!("{{\"seq\":{seq}}}")).with_seq(seq);

        stream.publish(&[row(1), row(2)]).await.unwrap();
        // A replay of both plus one new row, as after a restart.
        stream.publish(&[row(1), row(2), row(3)]).await.unwrap();
        // Twice within one batch.
        stream.publish(&[row(4), row(4)]).await.unwrap();

        let all = stream.read_range(0, 0, u64::MAX, 0).await.unwrap();
        assert_eq!(
            all.iter().map(|e| e.seq).collect::<Vec<_>>(),
            [Some(1), Some(2), Some(3), Some(4)]
        );
    }

    #[tokio::test]
    async fn a_producer_restart_keeps_the_stream_and_ids_keep_rising() {
        let Some(url) = redis_url() else { return };
        let first = fresh(&url, "restart", HOUR).await;
        first
            .publish(&[
                StreamEvent::new(1_000, "Frame", "{\"run\":1}"),
                StreamEvent::new(2_000, "Frame", "{\"run\":1}"),
            ])
            .await
            .unwrap();
        let before = ids(&first).await;
        drop(first);

        // The next run's sim clock starts over below the last run's.
        let second =
            RedisEventStream::connect(&url, "probe:test:eventstream:restart", HOUR).unwrap();
        let started = second.clock_ms().await.unwrap();
        second
            .publish(&[StreamEvent::new(0, "Frame", "{\"run\":2}")])
            .await
            .unwrap();

        let after = ids(&second).await;
        assert_eq!(after.len(), 3, "the first run's entries are kept");
        assert_eq!(after[..2], before[..]);
        assert!(
            id_key(&after[2]) > id_key(&after[1]),
            "ids keep rising: {after:?}"
        );

        // A read since this run's start sees this run only.
        let run = second.read_range(started, 0, u64::MAX, 0).await.unwrap();
        assert_eq!(run.len(), 1);
        assert_eq!(run[0].payload, "{\"run\":2}");
    }

    #[tokio::test]
    async fn entries_are_trimmed_by_age() {
        let Some(url) = redis_url() else { return };
        let stream = fresh(&url, "trim", Duration::from_millis(300)).await;
        stream
            .publish(&[StreamEvent::new(1, "OrderStatus", "{}").with_seq(1)])
            .await
            .unwrap();
        stream
            .publish(&[StreamEvent::new(2, "Frame", "{}")])
            .await
            .unwrap();
        tokio::time::sleep(Duration::from_millis(600)).await;
        stream
            .publish(&[StreamEvent::new(3, "Frame", "{}")])
            .await
            .unwrap();
        let kept = stream.read_range(0, 0, u64::MAX, 0).await.unwrap();
        assert_eq!(
            kept.iter().map(|e| e.sim_time_ms).collect::<Vec<_>>(),
            [3],
            "older than the retention window is gone, however few entries there are"
        );

        // The seq set is trimmed with the stream on the next scripted append.
        stream
            .publish(&[StreamEvent::new(4, "OrderStatus", "{}").with_seq(2)])
            .await
            .unwrap();
        let mut conn = stream.conn().await.unwrap();
        let members: Vec<String> = redis::cmd("ZRANGE")
            .arg(&stream.seq_key)
            .arg(0)
            .arg(-1)
            .query_async(&mut conn)
            .await
            .unwrap();
        assert_eq!(members, ["2"]);
    }
}
