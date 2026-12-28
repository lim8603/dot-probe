//! Reads every agent host's clock against this server's.
//!
//! Four stamps, the NTP way: this server's send (`t1`) and receive (`t4`), the host's
//! arrival (`t2`) and reply (`t3`). `t4` is `t1` plus the monotonic time the call took,
//! so this server's own clock stepping mid-call cannot bend a reading. Of a few tries the
//! shortest round trip wins; its offset is off by at most half of that round trip.
//!
//! The reference is this server's clock, which follows the site NTP when there is one.
//! Measuring never sets a clock: that is the agent's job and needs its own permission.
//! A host whose clock this server keeps and that reads past the error tolerance is asked
//! to resync at once, as the console's sync would ([`AUTO_RESYNC_EVERY`]): a clock that
//! slipped is set back without anyone having to notice, and one that stays off after it
//! is the fault a person looks at.

use std::time::{Duration, Instant};

use futures_util::StreamExt as _;
use probe_proto::agent as pb;
use sqlx::PgPool;
use uuid::Uuid;

use crate::agent_client::connect_to;
use crate::entities::settings::clock_tolerance;

/// How often every host is read.
pub const MEASURE_INTERVAL: Duration = Duration::from_mins(1);
/// The least time between two automatic resyncs of one host, so a host whose time service
/// cannot hold its clock is not asked every round.
pub const AUTO_RESYNC_EVERY: Duration = Duration::from_mins(10);
/// Readings per host per round; the shortest round trip is kept.
const TRIES: usize = 3;
/// Hosts read at once. An unreachable host holds its slot for the connect timeout.
const PARALLEL: usize = 16;

/// One host's clock against this server's.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Reading {
    /// Host minus server; positive when the host is ahead.
    pub offset_ms: f64,
    /// Time on the wire, the host's own handling taken out.
    pub rtt_ms: f64,
}

/// Works out a reading from the server's send stamp, the call's monotonic duration and the
/// host's two stamps. All stamps are UTC nanoseconds since the epoch.
#[must_use]
#[allow(clippy::cast_precision_loss)] // nanosecond spans far below 2^52
pub fn reading(sent_unix_nanos: i64, took: Duration, received: i64, replied: i64) -> Reading {
    let t1 = i128::from(sent_unix_nanos);
    let t4 = t1 + i128::try_from(took.as_nanos()).unwrap_or(i128::MAX / 4);
    let (t2, t3) = (i128::from(received), i128::from(replied));
    let offset = i128::midpoint(t2 - t1, t3 - t4);
    let rtt = ((t4 - t1) - (t3 - t2)).max(0);
    Reading {
        offset_ms: offset as f64 / 1e6,
        rtt_ms: rtt as f64 / 1e6,
    }
}

/// `ok`, `warn` or `error` for an offset, whichever side of the server it falls.
#[must_use]
#[allow(clippy::cast_precision_loss)]
pub fn level(offset_ms: f64, warn_ms: u64, error_ms: u64) -> &'static str {
    let off = offset_ms.abs();
    if off >= error_ms as f64 {
        "error"
    } else if off >= warn_ms as f64 {
        "warn"
    } else {
        "ok"
    }
}

/// Whether a host last resynced automatically at `last` may be again at `now`.
#[must_use]
pub fn resync_due(last: Option<Instant>, now: Instant) -> bool {
    last.is_none_or(|at| now.saturating_duration_since(at) >= AUTO_RESYNC_EVERY)
}

/// When each host was last resynced automatically. Kept in memory: after a restart a host
/// still off is asked once more, which is what a person would do.
fn last_resyncs() -> &'static std::sync::Mutex<std::collections::HashMap<Uuid, Instant>> {
    static LAST: std::sync::OnceLock<std::sync::Mutex<std::collections::HashMap<Uuid, Instant>>> =
        std::sync::OnceLock::new();
    LAST.get_or_init(Default::default)
}

/// Asks the agent of a host past the error tolerance to resync now, at most every
/// [`AUTO_RESYNC_EVERY`].
async fn resync_off_host(id: Uuid, host: &str, address: &str, token: Option<&str>) {
    let now = Instant::now();
    {
        let mut last = last_resyncs()
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if !resync_due(last.get(&id).copied(), now) {
            return;
        }
        last.insert(id, now);
    }
    let outcome = crate::time_roles::resync(address, token)
        .await
        .and_then(|reply| crate::time_roles::refused(&reply).map_or(Ok(()), Err));
    match outcome {
        Ok(()) => tracing::warn!(%host, "host clock past the error tolerance: resynced it"),
        Err(fault) => tracing::error!(
            %host,
            code = fault.code,
            error = %fault.detail,
            "host clock past the error tolerance: the resync failed"
        ),
    }
}

fn unix_nanos_now() -> i64 {
    chrono::Utc::now().timestamp_nanos_opt().unwrap_or(i64::MAX)
}

/// Reads one host; `None` when it cannot be reached or never answers.
pub async fn read_host(address: &str) -> Option<Reading> {
    let mut client = connect_to(address, None).await?;
    let mut best: Option<Reading> = None;
    for _ in 0..TRIES {
        let sent = unix_nanos_now();
        let started = Instant::now();
        let Ok(answer) = client
            .read_clock(pb::ReadClockRequest { envelope: None })
            .await
        else {
            continue;
        };
        let took = started.elapsed();
        let answer = answer.into_inner();
        let r = reading(
            sent,
            took,
            answer.received_unix_nanos,
            answer.replied_unix_nanos,
        );
        if best.is_none_or(|b| r.rtt_ms < b.rtt_ms) {
            best = Some(r);
        }
    }
    best
}

/// Stores a host's reading and says what level it held before, `None` on its first.
///
/// # Errors
///
/// Database errors only.
pub async fn record(
    pool: &PgPool,
    instance_id: Uuid,
    reading: Reading,
    level: &str,
) -> Result<Option<String>, sqlx::Error> {
    sqlx::query_scalar(
        "WITH before AS (SELECT level FROM host_clock_readings WHERE instance_id = $1)
         INSERT INTO host_clock_readings (instance_id, offset_ms, rtt_ms, level)
         VALUES ($1, $2, $3, $4)
         ON CONFLICT (instance_id) DO UPDATE
             SET offset_ms   = EXCLUDED.offset_ms,
                 rtt_ms      = EXCLUDED.rtt_ms,
                 level_since = CASE WHEN host_clock_readings.level = EXCLUDED.level
                                    THEN host_clock_readings.level_since ELSE now() END,
                 level       = EXCLUDED.level,
                 measured_at = now()
         RETURNING (SELECT level FROM before)",
    )
    .bind(instance_id)
    .bind(reading.offset_ms)
    .bind(reading.rtt_ms)
    .bind(level)
    .fetch_one(pool)
    .await
}

/// Reads every approved agent host once and returns how many answered.
///
/// # Errors
///
/// Database errors only; a host that does not answer keeps its last row.
pub async fn measure_all(pool: &PgPool) -> Result<usize, sqlx::Error> {
    let (warn_ms, error_ms) = clock_tolerance(pool).await.unwrap_or((
        crate::entities::settings::DEFAULT_CLOCK_WARN_MS,
        crate::entities::settings::DEFAULT_CLOCK_ERROR_MS,
    ));
    let hosts: Vec<(Uuid, String, String, String, Option<String>)> = sqlx::query_as(
        "SELECT id, host_name, host_address, clock_management, agent_owner_token
           FROM sw_instances
          WHERE agent_id IS NOT NULL AND host_address IS NOT NULL",
    )
    .fetch_all(pool)
    .await?;

    let readings: Vec<_> = futures_util::stream::iter(hosts)
        .map(|(id, host, address, management, token)| async move {
            let reading = read_host(&address).await;
            (id, host, address, management, token, reading)
        })
        .buffer_unordered(PARALLEL)
        .collect()
        .await;

    let mut answered = 0;
    for (id, host, address, management, token, reading) in readings {
        let Some(reading) = reading else { continue };
        answered += 1;
        let now = level(reading.offset_ms, warn_ms, error_ms);
        if now == "error" && management == "solution" {
            resync_off_host(id, &host, &address, token.as_deref()).await;
        }
        let before = record(pool, id, reading, now).await?;
        if before.as_deref() != Some(now) {
            let offset_ms = reading.offset_ms;
            match now {
                "error" => {
                    tracing::error!(%host, offset_ms, "host clock is off by more than the error tolerance");
                }
                "warn" => {
                    tracing::warn!(%host, offset_ms, "host clock is off by more than the warning tolerance");
                }
                _ if before.is_some() => {
                    tracing::info!(%host, offset_ms, "host clock is back within tolerance");
                }
                _ => {}
            }
        }
    }
    Ok(answered)
}

/// The worker: every [`MEASURE_INTERVAL`], enroll the agents not enrolled yet
/// ([`crate::enrollment`]), bring each host to its time role and read its time service
/// ([`crate::time_roles`]), then read every host's clock.
pub async fn run(pool: PgPool) {
    let mut ticker = tokio::time::interval(MEASURE_INTERVAL);
    loop {
        ticker.tick().await;
        if let Err(e) = crate::enrollment::enroll_pending(&pool).await {
            tracing::warn!(error = %e, "cannot enroll pending agents");
        }
        if let Err(e) = crate::time_roles::push_roles(&pool, false).await {
            tracing::warn!(error = %e, "cannot send the hosts their time roles");
        }
        if let Err(e) = crate::time_roles::read_states(&pool).await {
            tracing::warn!(error = %e, "cannot read the hosts' time services");
        }
        if let Err(e) = measure_all(&pool).await {
            tracing::warn!(error = %e, "cannot record host clock readings");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{AUTO_RESYNC_EVERY, Duration, Instant, level, reading, resync_due};

    #[test]
    fn a_host_is_resynced_automatically_at_most_every_ten_minutes() {
        let now = Instant::now();
        assert!(resync_due(None, now), "never resynced");
        let recent = now.checked_sub(Duration::from_mins(3)).unwrap();
        assert!(!resync_due(Some(recent), now));
        let long_ago = now.checked_sub(AUTO_RESYNC_EVERY).unwrap();
        assert!(resync_due(Some(long_ago), now));
    }

    const S: i64 = 1_000_000_000;

    #[test]
    fn a_host_ahead_reads_positive_and_the_host_handling_is_not_wire_time() {
        // Host 2 s ahead; 10 ms each way; 5 ms spent inside the host.
        let t1 = 100 * S;
        let t2 = t1 + 2 * S + 10_000_000;
        let t3 = t2 + 5_000_000;
        let r = reading(t1, Duration::from_millis(25), t2, t3);
        assert!((r.offset_ms - 2000.0).abs() < 1e-6, "{r:?}");
        assert!((r.rtt_ms - 20.0).abs() < 1e-6, "{r:?}");
    }

    #[test]
    fn a_host_behind_reads_negative() {
        let t1 = 100 * S;
        let t2 = t1 - 3 * S;
        let r = reading(t1, Duration::ZERO, t2, t2);
        assert!((r.offset_ms + 3000.0).abs() < 1e-6, "{r:?}");
    }

    #[test]
    fn the_server_clock_stepping_mid_call_does_not_bend_the_reading() {
        // The receive stamp is t1 plus the monotonic duration, so a server-side step
        // between send and receive has nowhere to enter: the same inputs, the same answer.
        let t1 = 100 * S;
        let a = reading(t1, Duration::from_millis(4), t1 + 2_000_000, t1 + 2_000_000);
        assert!(
            a.offset_ms.abs() < 1e-6 && (a.rtt_ms - 4.0).abs() < 1e-6,
            "{a:?}"
        );
    }

    #[test]
    fn the_level_is_symmetric_and_the_tolerance_edges_belong_to_the_worse_side() {
        assert_eq!(level(999.9, 1000, 5000), "ok");
        assert_eq!(level(-1000.0, 1000, 5000), "warn");
        assert_eq!(level(4999.0, 1000, 5000), "warn");
        assert_eq!(level(-5000.0, 1000, 5000), "error");
    }
}
