//! Redis Stream [`EventStream`] driver (ADR-003 layer 2, ADR-077 ⑤).
//!
//! Each event is appended with `XADD key MINID <now - retention> * kind … payload
//! … sim … [seq …]`: Redis assigns the id from its own clock and never lets it
//! go backwards (not even across a Redis or producer restart), so the key is
//! kept from run to run, and `MINID` trims by time rather than by count. `now`
//! is Redis's `TIME`, the clock the ids come from, so this host's clock never
//! shifts the window. The trim is exact, not `~`: at a few appends per second
//! its cost is negligible, and the retention window then means exactly what it
//! says.
//!
//! Every append goes through one script. An event carrying a `seq` is appended
//! only if that `seq` is not in the companion sorted set `<key>:seq` (member =
//! seq, score = the entry's id milliseconds), trimmed with the stream. A
//! re-published ledger row therefore lands once while its first copy is
//! retained.
//!
//! The same script holds the publish invariant of [`EventStream::publish`] in
//! Redis itself, with the hash `<key>:head`: a write that timed out can still
//! land after a later one, so an entry without a `seq` that would step back in
//! sim time within its run, or that comes from an earlier run, is dropped
//! rather than appended out of order.
//!
//! No TLS — plaintext to an on-prem Redis.

use std::time::Duration;

use probe_event_stream::{EventStream, EventStreamError, StreamEvent};
use redis::aio::{ConnectionManager, ConnectionManagerConfig};
use redis::streams::{StreamId, StreamRangeReply};
use tokio::sync::Mutex;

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

/// Appends a batch, skipping every `seq` the companion set still holds, and
/// trims both keys to the retention window by Redis's own clock.
///
/// It also keeps the publish invariant readers rely on: an entry without a
/// `seq` whose `sim` is below the last one appended in its run, or that comes
/// from a run older than the latest, is dropped. Such an entry is a batch that
/// timed out on a dropped connection and reached Redis after a later one; its
/// tick was already given up, and appended it would end a newest-first read
/// before the newer entries behind it.
///
/// Each append also lifts the `runs` counter to at least its own mark, so a
/// head hash wiped under a running producer does not hand the next producer a
/// mark below it.
///
/// `KEYS[1]` = stream, `KEYS[2]` = seq set, `KEYS[3]` = head hash (`gen`, `sim`
/// of the last entry without a `seq`, beside the `runs` counter the marks come
/// from); `ARGV[1]` = retention ms, `ARGV[2]` = the producer run's mark, then
/// per event `seq` (`""` = none), `sim`, `kind`, `payload`. Returns the entries
/// appended.
const APPEND_ONCE: &str = r"
local now = redis.call('TIME')
local oldest = tonumber(now[1]) * 1000 + math.floor(tonumber(now[2]) / 1000) - tonumber(ARGV[1])
local minid = string.format('%.0f', math.max(oldest, 0))
local run = tonumber(ARGV[2])
local head_run = tonumber(redis.call('HGET', KEYS[3], 'gen') or '-1')
local head_sim = tonumber(redis.call('HGET', KEYS[3], 'sim') or '-1')
if run > head_run then
  head_run = run
  head_sim = -1
end
local stale_run = run < head_run
local added = 0
for i = 3, #ARGV, 4 do
  local seq = ARGV[i]
  if seq == '' then
    local sim = tonumber(ARGV[i + 1])
    if not stale_run and sim >= head_sim then
      redis.call('XADD', KEYS[1], 'MINID', minid, '*',
        'kind', ARGV[i + 2], 'payload', ARGV[i + 3], 'sim', ARGV[i + 1])
      head_sim = sim
      added = added + 1
    end
  elseif not redis.call('ZSCORE', KEYS[2], seq) then
    local id = redis.call('XADD', KEYS[1], 'MINID', minid, '*',
      'kind', ARGV[i + 2], 'payload', ARGV[i + 3], 'sim', ARGV[i + 1], 'seq', seq)
    redis.call('ZADD', KEYS[2], tonumber(string.match(id, '^%d+')), seq)
    added = added + 1
  end
end
redis.call('ZREMRANGEBYSCORE', KEYS[2], '-inf', '(' .. minid)
if not stale_run then
  redis.call('HSET', KEYS[3], 'gen', string.format('%.0f', head_run), 'sim', string.format('%.0f', head_sim))
  if tonumber(redis.call('HGET', KEYS[3], 'runs') or '0') < run then
    redis.call('HSET', KEYS[3], 'runs', string.format('%.0f', run))
  end
end
return added
";

/// Counts up the head hash's `runs` and returns the new count, a producer run's
/// mark.
///
/// A missing counter starts from Redis's `TIME` in µs, not from zero. The head
/// hash can be wiped under a running producer, and a write that producer sent
/// before the wipe can land after the next run's first one; a counter started
/// from zero would mark the next run below that write, which would then pass
/// for the newer run and drop the next run's frames for good. Started from the
/// clock, a mark taken after a wipe is above every mark taken before it, unless
/// Redis's clock also stepped back across the wipe by more than the time
/// between them.
///
/// `KEYS[1]` = head hash. Returns the mark.
const NEXT_RUN: &str = r"
if not redis.call('HGET', KEYS[1], 'runs') then
  local now = redis.call('TIME')
  local us = tonumber(now[1]) * 1000000 + tonumber(now[2])
  redis.call('HSET', KEYS[1], 'runs', string.format('%.0f', us))
end
return redis.call('HINCRBY', KEYS[1], 'runs', 1)
";

/// How long one write may wait for Redis's answer. A batch is one tick's
/// events and frame (a few hundred KB at fleet scale), answered in
/// milliseconds; past this the connection is taken for dead.
const WRITE_DEADLINE: Duration = Duration::from_secs(5);
/// How long one read page may wait for Redis's answer: up to [`READ_PAGE`]
/// frames, tens of MB at fleet scale.
const READ_DEADLINE: Duration = Duration::from_secs(20);
/// How long one dial may take.
const DIAL_DEADLINE: Duration = Duration::from_secs(5);

/// One managed connection and the deadline its commands get.
///
/// A [`ConnectionManager`] re-dials when the socket resets or closes, but a
/// socket that goes quiet without either leaves every command on it waiting
/// for ever, and a command that runs past its deadline does not make the
/// manager re-dial. A timed-out lane therefore drops its manager, and the next
/// call dials a fresh one.
struct Lane {
    deadline: Duration,
    /// The manager and the dial it came from, so a late timeout on an old
    /// manager never drops a newer one.
    slot: Mutex<(u64, Option<ConnectionManager>)>,
}

impl Lane {
    fn new(deadline: Duration) -> Self {
        Self {
            deadline,
            slot: Mutex::new((0, None)),
        }
    }

    /// The lane's manager, dialled on first use or after a timeout. Cloning a
    /// [`ConnectionManager`] is an `Arc` handle to the same socket.
    async fn get(
        &self,
        client: &redis::Client,
    ) -> Result<(u64, ConnectionManager), EventStreamError> {
        let mut slot = self.slot.lock().await;
        if let Some(conn) = &slot.1 {
            return Ok((slot.0, conn.clone()));
        }
        let config = ConnectionManagerConfig::new()
            .set_response_timeout(self.deadline)
            .set_connection_timeout(DIAL_DEADLINE)
            .set_number_of_retries(1)
            .set_max_delay(500);
        let conn = ConnectionManager::new_with_config(client.clone(), config)
            .await
            .map_err(|e| transport(&e))?;
        slot.0 += 1;
        slot.1 = Some(conn.clone());
        Ok((slot.0, conn))
    }

    /// Runs `cmd` on the lane; a timeout drops the manager it ran on.
    async fn query<T: redis::FromRedisValue>(
        &self,
        client: &redis::Client,
        cmd: &redis::Cmd,
    ) -> Result<T, EventStreamError> {
        let (dial, mut conn) = self.get(client).await?;
        match cmd.query_async(&mut conn).await {
            Ok(value) => Ok(value),
            Err(e) => {
                if e.is_timeout() {
                    let mut slot = self.slot.lock().await;
                    if slot.0 == dial {
                        slot.1 = None;
                    }
                }
                Err(transport(&e))
            }
        }
    }
}

/// A [`EventStream`] backed by a single Redis Stream key.
///
/// The client is lazy — [`connect`](Self::connect) validates the URL but does
/// not dial, so construction never blocks. Writes and reads each get a
/// [`Lane`] of their own: a page of frames read back does not hold up the
/// tick's write behind it, and a write or read that Redis does not answer in
/// time fails and re-dials instead of waiting for ever — a quiet socket must
/// cost only the calls issued on it.
pub struct RedisEventStream {
    client: redis::Client,
    write: Lane,
    read: Lane,
    stream_key: String,
    seq_key: String,
    head_key: String,
    retention_ms: u64,
    /// This producer run's mark, counted up in the head hash at its first
    /// append. A later run, as after a restart, gets a higher one, so the append
    /// script can drop a late write of an earlier run.
    ///
    /// A count and not a clock: Redis's clock can step back between two runs,
    /// and a later run marked lower would lose every frame it appends. The
    /// clock only starts the count when the counter is missing (see
    /// [`NEXT_RUN`]). The counter sits in the head hash itself so it cannot go
    /// missing while the head it orders stays.
    run: tokio::sync::OnceCell<u64>,
}

fn transport(e: &redis::RedisError) -> EventStreamError {
    EventStreamError::Transport(e.to_string())
}

impl RedisEventStream {
    /// Open a client for `url` (e.g. `redis://127.0.0.1:6379`). `stream_key`
    /// names the Redis Stream; entries older than `retention` by Redis's clock
    /// are trimmed on every append.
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
            write: Lane::new(WRITE_DEADLINE),
            read: Lane::new(READ_DEADLINE),
            seq_key: format!("{stream_key}:seq"),
            head_key: format!("{stream_key}:head"),
            stream_key,
            retention_ms: u64::try_from(retention.as_millis()).unwrap_or(u64::MAX),
            run: tokio::sync::OnceCell::new(),
        })
    }

    /// Redis's `TIME` in µs. Below 2^53 for centuries, so the append script's
    /// Lua numbers hold it exactly.
    async fn clock_us(&self) -> Result<u64, EventStreamError> {
        let (secs, micros): (u64, u64) = self.read.query(&self.client, &redis::cmd("TIME")).await?;
        Ok(secs.saturating_mul(1_000_000).saturating_add(micros))
    }

    /// This producer run's mark, from [`NEXT_RUN`].
    async fn next_run(&self) -> Result<u64, EventStreamError> {
        let mut eval = redis::cmd("EVAL");
        eval.arg(NEXT_RUN).arg(1).arg(&self.head_key);
        let run: i64 = self.write.query(&self.client, &eval).await?;
        u64::try_from(run)
            .map_err(|_| EventStreamError::Codec(format!("run counter went negative: {run}")))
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
        // Plain EVAL: Redis caches the compiled script by its body, and sending
        // it with each batch (a few per second) spares the `script` feature.
        let run = *self.run.get_or_try_init(|| self.next_run()).await?;
        let mut eval = redis::cmd("EVAL");
        eval.arg(APPEND_ONCE)
            .arg(3)
            .arg(&self.stream_key)
            .arg(&self.seq_key)
            .arg(&self.head_key)
            .arg(self.retention_ms)
            .arg(run);
        for ev in events {
            eval.arg(ev.seq.map(|s| s.to_string()).unwrap_or_default())
                .arg(ev.sim_time_ms)
                .arg(&ev.kind)
                .arg(&ev.payload);
        }
        let _appended: i64 = self.write.query(&self.client, &eval).await?;
        Ok(())
    }

    /// Redis's `TIME`: the clock `XADD *` stamps ids from. An id can run ahead
    /// of it only after the clock stepped back, and then only for entries
    /// already appended before the step.
    async fn clock_ms(&self) -> Result<u64, EventStreamError> {
        Ok(self.clock_us().await? / 1_000)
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
        let mut newest_first = Vec::new();
        let mut end = "+".to_owned();
        'pages: loop {
            let mut page = redis::cmd("XREVRANGE");
            page.arg(&self.stream_key)
                .arg(&end)
                .arg(since_wall_ms)
                .arg("COUNT")
                .arg(READ_PAGE);
            let reply: StreamRangeReply = self.read.query(&self.client, &page).await?;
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

    impl RedisEventStream {
        /// The read lane's connection, for checks straight on Redis.
        async fn conn(&self) -> Result<ConnectionManager, EventStreamError> {
            self.read.get(&self.client).await.map(|(_, conn)| conn)
        }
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
            .arg(&stream.head_key)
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
    async fn a_frame_applied_late_after_a_newer_one_does_not_hide_it() {
        let Some(url) = redis_url() else { return };
        let stream = fresh(&url, "late", HOUR).await;
        // A batch that timed out on a dropped connection lands after the next
        // tick's batch, sent on a fresh one.
        stream
            .publish(&[StreamEvent::new(200, "Frame", "{\"tick\":2}")])
            .await
            .unwrap();
        stream
            .publish(&[StreamEvent::new(100, "Frame", "{\"tick\":1}")])
            .await
            .unwrap();

        let window = stream.read_range(0, 150, 250, 0).await.unwrap();
        assert_eq!(
            window.iter().map(|e| e.sim_time_ms).collect::<Vec<_>>(),
            [200]
        );
        let all = stream.read_range(0, 0, u64::MAX, 0).await.unwrap();
        assert_eq!(
            all.iter().map(|e| e.sim_time_ms).collect::<Vec<_>>(),
            [200],
            "the late frame of a tick already given up is dropped"
        );
    }

    /// A producer that comes after the head hash was wiped under a running one
    /// still gets a higher mark than it, and keeps its frames.
    #[tokio::test]
    async fn a_run_after_the_head_was_wiped_under_a_running_one_keeps_its_frames() {
        let Some(url) = redis_url() else { return };
        let first = fresh(&url, "wiped-head", HOUR).await;
        first
            .publish(&[StreamEvent::new(5_000, "Frame", "{\"run\":1}")])
            .await
            .unwrap();
        let mut conn = first.conn().await.unwrap();
        let (): () = redis::cmd("DEL")
            .arg(&first.head_key)
            .query_async(&mut conn)
            .await
            .unwrap();
        first
            .publish(&[StreamEvent::new(6_000, "Frame", "{\"run\":1}")])
            .await
            .unwrap();

        let second =
            RedisEventStream::connect(&url, "probe:test:eventstream:wiped-head", HOUR).unwrap();
        let started = second.clock_ms().await.unwrap();
        second
            .publish(&[
                StreamEvent::new(10, "Frame", "{\"run\":2}"),
                StreamEvent::new(20, "Frame", "{\"run\":2}"),
            ])
            .await
            .unwrap();
        let run = second.read_range(started, 0, u64::MAX, 0).await.unwrap();
        assert_eq!(
            run.iter().map(|e| e.sim_time_ms).collect::<Vec<_>>(),
            [10, 20]
        );
    }

    /// A run that started after the head hash was wiped is marked above every
    /// run before the wipe, so a write of such a run that lands late is dropped
    /// rather than taken for a newer run.
    #[tokio::test]
    async fn a_late_write_of_a_run_from_before_the_head_was_wiped_is_dropped() {
        let Some(url) = redis_url() else { return };
        let first = fresh(&url, "wiped-head-late", HOUR).await;
        first
            .publish(&[StreamEvent::new(5_000, "Frame", "{\"run\":1}")])
            .await
            .unwrap();
        let mut conn = first.conn().await.unwrap();
        let (): () = redis::cmd("DEL")
            .arg(&first.head_key)
            .query_async(&mut conn)
            .await
            .unwrap();

        let second =
            RedisEventStream::connect(&url, "probe:test:eventstream:wiped-head-late", HOUR)
                .unwrap();
        let started = second.clock_ms().await.unwrap();
        second
            .publish(&[StreamEvent::new(10, "Frame", "{\"run\":2}")])
            .await
            .unwrap();
        // The earlier run's write, sent before the wipe, lands after the next
        // run's first one.
        first
            .publish(&[StreamEvent::new(6_000, "Frame", "{\"run\":1}")])
            .await
            .unwrap();
        second
            .publish(&[StreamEvent::new(20, "Frame", "{\"run\":2}")])
            .await
            .unwrap();

        let run = second.read_range(started, 0, u64::MAX, 0).await.unwrap();
        assert_eq!(
            run.iter()
                .map(|e| (e.sim_time_ms, e.payload.as_str()))
                .collect::<Vec<_>>(),
            [(10, "{\"run\":2}"), (20, "{\"run\":2}")]
        );
    }

    /// A run that started after Redis's clock stepped back keeps its frames,
    /// though the run before it was marked when the clock was ahead.
    #[tokio::test]
    async fn a_run_after_the_clock_stepped_back_keeps_its_frames() {
        let Some(url) = redis_url() else { return };
        let stream = fresh(&url, "clock-back", HOUR).await;
        let ahead_us = stream.clock_us().await.unwrap() + 3_600_000_000;
        let mut conn = stream.conn().await.unwrap();
        let (): () = redis::cmd("HSET")
            .arg(&stream.head_key)
            .arg("run")
            .arg(ahead_us)
            .arg("sim")
            .arg(9_000)
            .query_async(&mut conn)
            .await
            .unwrap();
        stream
            .publish(&[
                StreamEvent::new(10, "Frame", "{}"),
                StreamEvent::new(20, "Frame", "{}"),
            ])
            .await
            .unwrap();
        let kept = stream.read_range(0, 0, u64::MAX, 0).await.unwrap();
        assert_eq!(
            kept.iter().map(|e| e.sim_time_ms).collect::<Vec<_>>(),
            [10, 20]
        );
    }

    #[tokio::test]
    async fn a_late_frame_of_an_earlier_run_is_dropped() {
        let Some(url) = redis_url() else { return };
        let first = fresh(&url, "late-run", HOUR).await;
        first
            .publish(&[StreamEvent::new(5_000, "Frame", "{\"run\":1}")])
            .await
            .unwrap();
        tokio::time::sleep(Duration::from_millis(5)).await;

        let second =
            RedisEventStream::connect(&url, "probe:test:eventstream:late-run", HOUR).unwrap();
        let started = second.clock_ms().await.unwrap();
        second
            .publish(&[StreamEvent::new(10, "Frame", "{\"run\":2}")])
            .await
            .unwrap();
        // The earlier run's write lands after the next run began.
        first
            .publish(&[StreamEvent::new(6_000, "Frame", "{\"run\":1}")])
            .await
            .unwrap();
        second
            .publish(&[StreamEvent::new(20, "Frame", "{\"run\":2}")])
            .await
            .unwrap();

        let run = second.read_range(started, 0, u64::MAX, 0).await.unwrap();
        assert_eq!(
            run.iter().map(|e| e.sim_time_ms).collect::<Vec<_>>(),
            [10, 20]
        );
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

    /// A TCP relay to Redis whose open connections can be frozen: a frozen one
    /// stays open but carries nothing either way, the way a socket goes quiet
    /// without a reset. Connections opened after a freeze relay normally.
    struct Relay {
        url: String,
        live: std::sync::Arc<std::sync::Mutex<Vec<std::sync::Arc<std::sync::atomic::AtomicBool>>>>,
    }

    impl Relay {
        async fn start(redis_url: &str) -> Self {
            let upstream = redis_url
                .trim_start_matches("redis://")
                .trim_end_matches('/')
                .to_owned();
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let url = format!("redis://{}", listener.local_addr().unwrap());
            let live = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
            let conns = std::sync::Arc::clone(&live);
            tokio::spawn(async move {
                while let Ok((client, _)) = listener.accept().await {
                    let server = tokio::net::TcpStream::connect(&upstream).await.unwrap();
                    let frozen = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
                    conns.lock().unwrap().push(std::sync::Arc::clone(&frozen));
                    let (cr, cw) = client.into_split();
                    let (sr, sw) = server.into_split();
                    tokio::spawn(Self::pump(cr, sw, std::sync::Arc::clone(&frozen)));
                    tokio::spawn(Self::pump(sr, cw, frozen));
                }
            });
            Self { url, live }
        }

        async fn pump(
            mut from: tokio::net::tcp::OwnedReadHalf,
            mut to: tokio::net::tcp::OwnedWriteHalf,
            frozen: std::sync::Arc<std::sync::atomic::AtomicBool>,
        ) {
            use tokio::io::{AsyncReadExt, AsyncWriteExt};
            let mut buf = vec![0u8; 64 * 1024];
            loop {
                let Ok(n) = from.read(&mut buf).await else {
                    return;
                };
                if n == 0 {
                    return;
                }
                if frozen.load(std::sync::atomic::Ordering::SeqCst) {
                    // Hold both halves open and carry nothing.
                    std::future::pending::<()>().await;
                }
                if to.write_all(&buf[..n]).await.is_err() {
                    return;
                }
            }
        }

        fn freeze_open_connections(&self) {
            for conn in self.live.lock().unwrap().iter() {
                conn.store(true, std::sync::atomic::Ordering::SeqCst);
            }
        }
    }

    #[tokio::test]
    async fn a_connection_gone_quiet_fails_the_call_and_the_next_one_dials_again() {
        let Some(url) = redis_url() else { return };
        // Empty the key straight on Redis, then reach it through the relay.
        drop(fresh(&url, "quiet", HOUR).await);
        let relay = Relay::start(&url).await;
        let mut stream =
            RedisEventStream::connect(&relay.url, "probe:test:eventstream:quiet", HOUR).unwrap();
        stream.write = Lane::new(Duration::from_millis(500));
        stream.read = Lane::new(Duration::from_millis(500));
        stream
            .publish(&[StreamEvent::new(1, "Frame", "{}")])
            .await
            .unwrap();
        assert_eq!(stream.read_range(0, 0, u64::MAX, 0).await.unwrap().len(), 1);

        relay.freeze_open_connections();

        let bound = Duration::from_secs(10);
        let publish =
            tokio::time::timeout(bound, stream.publish(&[StreamEvent::new(2, "Frame", "{}")]))
                .await
                .expect("a publish on a quiet connection must fail, not wait for ever");
        assert!(publish.is_err(), "the quiet connection took nothing");
        let read = tokio::time::timeout(bound, stream.read_range(0, 0, u64::MAX, 0))
            .await
            .expect("a read on a quiet connection must fail, not wait for ever");
        assert!(read.is_err(), "the quiet connection returned nothing");

        // The next calls dial a fresh connection, which the relay carries.
        let again =
            tokio::time::timeout(bound, stream.publish(&[StreamEvent::new(3, "Frame", "{}")]))
                .await
                .expect("the next publish dials again");
        again.unwrap();
        let kept = tokio::time::timeout(bound, stream.read_range(0, 0, u64::MAX, 0))
            .await
            .expect("the next read dials again")
            .unwrap();
        assert_eq!(
            kept.iter().map(|e| e.sim_time_ms).collect::<Vec<_>>(),
            [1, 3]
        );
    }
}
