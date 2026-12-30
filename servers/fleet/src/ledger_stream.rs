//! Order events reach the event stream only as copies of committed ledger rows
//! (ADR-077 ④ ⑤).
//!
//! The relay reads the `order_events` rows the stream does not have yet
//! (`stream_sent_at IS NULL`) in `seq` order, publishes each as a
//! [`StreamEvent`] carrying its `seq`, then marks them. Only committed rows are
//! visible to it, so the stream can lag the ledger but never run ahead of it.
//! A row whose publish succeeded but whose mark was lost is published again and
//! skipped by the stream on its `seq`, so a crash, a restart or a stream outage
//! costs time, never an event and never a duplicate.
//!
//! The two fleets of a pair on one ledger may each have a stream of their own. A row marked by
//! the one that lost the lease would never reach the other's, so a fenced ledger
//! ([`Ledger::fenced_by`]) shows no row to a run whose lease it no longer is.
//!
//! Every row goes this one way — the intake's `OrderReceived` as well as the
//! writer's `OrderStatus` reports, and at a restart whatever the previous
//! process left unsent — so the relay polls instead of being told about each
//! commit. Rows committed out of `seq` order (intake and writer are separate
//! transactions) are picked up by the next poll.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use probe_event_stream::{EventStream, EventStreamError, StreamEvent};
use sqlx::PgPool;
use tokio::sync::watch;
use uuid::Uuid;

use crate::ledger::{Intake, Ledger, under_lease};

/// Wait between polls once the stream has caught up (one default tick).
pub const POLL: Duration = Duration::from_millis(200);
/// Rows read per round trip; a full batch is followed at once by the next.
const BATCH: i64 = 500;
/// First retry delay after a failed round.
const MIN_BACKOFF: Duration = Duration::from_millis(500);
/// Retry delay ceiling.
const MAX_BACKOFF: Duration = Duration::from_secs(10);
/// How often the backlog is measured for [`StreamLag`].
const MEASURE_EVERY: Duration = Duration::from_secs(5);

/// How far the stream is behind the ledger: the health signal of ADR-077 ⑤.
///
/// Rows unsent for longer than the stream's retention will not be in its
/// window even once published — the ledger and the recording still hold them.
/// That is "beyond retention", not a divergence.
#[derive(Debug)]
pub struct StreamLag {
    /// Events unsent at the last measurement; `u64::MAX` = not measured (yet, or
    /// the last measurement failed).
    unsent: AtomicU64,
    /// Age of the oldest unsent row in ms; `u64::MAX` = none unsent.
    oldest_ms: AtomicU64,
}

impl Default for StreamLag {
    fn default() -> Self {
        Self {
            unsent: AtomicU64::new(u64::MAX),
            oldest_ms: AtomicU64::new(u64::MAX),
        }
    }
}

impl StreamLag {
    /// A lag already measured: `unsent` events waiting, the oldest for `oldest`.
    #[must_use]
    pub fn measured(unsent: u64, oldest: Option<Duration>) -> Self {
        let lag = Self::default();
        lag.set(unsent, oldest);
        lag
    }

    /// Order events committed but not yet on the stream, as last measured;
    /// `None` while nothing is measured: before the first measurement, or while
    /// the ledger does not answer. Not the same as `Some(0)`, caught up.
    #[must_use]
    pub fn unsent(&self) -> Option<u64> {
        match self.unsent.load(Ordering::Relaxed) {
            u64::MAX => None,
            n => Some(n),
        }
    }

    /// Forget the measurement: the ledger did not answer.
    fn clear(&self) {
        self.unsent.store(u64::MAX, Ordering::Relaxed);
        self.oldest_ms.store(u64::MAX, Ordering::Relaxed);
    }

    /// How long the oldest of them has waited, as last measured.
    #[must_use]
    pub fn oldest_unsent_age(&self) -> Option<Duration> {
        match self.oldest_ms.load(Ordering::Relaxed) {
            u64::MAX => None,
            ms => Some(Duration::from_millis(ms)),
        }
    }

    /// Note a measurement: `unsent` events waiting, the oldest for `oldest`.
    fn set(&self, unsent: u64, oldest: Option<Duration>) {
        self.unsent
            .store(unsent.min(u64::MAX - 1), Ordering::Relaxed);
        self.oldest_ms.store(
            oldest.map_or(u64::MAX, |d| {
                u64::try_from(d.as_millis()).unwrap_or(u64::MAX - 1)
            }),
            Ordering::Relaxed,
        );
    }
}

/// Why a relay round stopped.
#[derive(Debug, thiserror::Error)]
enum RelayError {
    #[error("ledger: {0}")]
    Ledger(#[from] sqlx::Error),
    #[error("{0}")]
    Stream(#[from] EventStreamError),
}

/// One ledger row as the stream entry that copies it.
///
/// `kind` and `sim_time_ms` are the row's (a row without a sim time, such as
/// the intake's `OrderReceived`, reads as `0`), and the payload is
/// `{"order_id", "body"}`: the `OrderReceived` body is the order as submitted,
/// which does not carry the id the intake gave it.
#[must_use]
pub fn stream_event(
    seq: i64,
    order_id: Uuid,
    sim_time_ms: Option<i64>,
    kind: String,
    body: serde_json::Value,
) -> StreamEvent {
    let mut payload = serde_json::Map::with_capacity(2);
    payload.insert("order_id".to_owned(), order_id.to_string().into());
    payload.insert("body".to_owned(), body);
    let payload = serde_json::Value::Object(payload).to_string();
    StreamEvent::new(
        sim_time_ms
            .and_then(|ms| u64::try_from(ms).ok())
            .unwrap_or(0),
        kind,
        payload,
    )
    .with_seq(u64::try_from(seq).unwrap_or(0))
}

/// Publish up to one batch of unsent rows and mark them. Returns how many.
async fn relay_once(ledger: &Ledger, stream: &dyn EventStream) -> Result<usize, RelayError> {
    type Row = (i64, Uuid, Option<i64>, String, serde_json::Value);
    let rows: Vec<Row> = sqlx::query_as(concat!(
        "SELECT seq, order_id, sim_time_ms, kind, body FROM ledger.order_events \
         WHERE stream_sent_at IS NULL AND ",
        under_lease!(2),
        " ORDER BY seq LIMIT $1"
    ))
    .bind(BATCH)
    .bind(ledger.fence())
    .fetch_all(ledger.pool())
    .await?;
    if rows.is_empty() {
        return Ok(0);
    }
    let seqs: Vec<i64> = rows.iter().map(|row| row.0).collect();
    let events: Vec<StreamEvent> = rows
        .into_iter()
        .map(|(seq, order_id, sim, kind, body)| stream_event(seq, order_id, sim, kind, body))
        .collect();
    stream.publish(&events).await?;
    sqlx::query(concat!(
        "UPDATE ledger.order_events SET stream_sent_at = now() WHERE seq = ANY($1) AND ",
        under_lease!(2)
    ))
    .bind(&seqs)
    .bind(ledger.fence())
    .execute(ledger.pool())
    .await?;
    Ok(seqs.len())
}

/// Count the unsent rows and age the oldest.
async fn measure(pool: &PgPool) -> Result<(u64, Option<Duration>), sqlx::Error> {
    let (count, oldest_ms): (i64, Option<i64>) = sqlx::query_as(
        "SELECT count(*), \
                (EXTRACT(EPOCH FROM now() - min(at)) * 1000)::bigint \
           FROM ledger.order_events WHERE stream_sent_at IS NULL",
    )
    .fetch_one(pool)
    .await?;
    Ok((
        u64::try_from(count).unwrap_or(0),
        oldest_ms.map(|ms| Duration::from_millis(u64::try_from(ms).unwrap_or(0))),
    ))
}

/// The ledger once `ledger` holds one; `None` if it never will.
async fn connected(mut ledger: watch::Receiver<Option<Ledger>>) -> Option<Ledger> {
    let ready = ledger.wait_for(Option::is_some).await.ok()?;
    ready.clone()
}

/// Start relaying ledger rows to `stream` once `ledger` holds a ledger.
/// `retention` is the stream's; it only decides when lag is logged as beyond it.
///
/// Must be called inside a Tokio runtime.
#[must_use]
pub fn spawn(
    ledger: watch::Receiver<Option<Ledger>>,
    stream: Arc<dyn EventStream>,
    retention: Duration,
) -> Arc<StreamLag> {
    let lag = Arc::new(StreamLag::default());
    let status = Arc::clone(&lag);
    tokio::spawn(async move {
        if let Some(ledger) = connected(ledger).await {
            run(&ledger, &*stream, retention, &status).await;
        }
    });
    lag
}

/// [`spawn`] for how intake stands: nothing to relay without a ledger.
///
/// Must be called inside a Tokio runtime.
#[must_use]
pub fn spawn_for(
    intake: &Intake,
    stream: Arc<dyn EventStream>,
    retention: Duration,
) -> Option<Arc<StreamLag>> {
    let ledger = match intake {
        Intake::Ledger(ledger) => watch::channel(Some(ledger.clone())).1,
        Intake::Connecting(ledger) => ledger.clone(),
        Intake::Volatile | Intake::Unavailable => return None,
    };
    Some(spawn(ledger, stream, retention))
}

async fn run(ledger: &Ledger, stream: &dyn EventStream, retention: Duration, lag: &StreamLag) {
    let mut failing = false;
    let mut beyond = false;
    let mut backoff = MIN_BACKOFF;
    let mut measured: Option<Instant> = None;
    loop {
        let round = relay_once(ledger, stream).await;
        match &round {
            Ok(_) => {
                if failing {
                    tracing::info!("order stream: publishing again; unsent order events follow");
                }
                failing = false;
                backoff = MIN_BACKOFF;
            }
            Err(e) => {
                if !failing {
                    tracing::warn!(
                        "order stream: relay failed, retrying — the event stream lags the \
                         ledger until it recovers: {e}"
                    );
                }
                failing = true;
            }
        }

        if measured.is_none_or(|at| at.elapsed() >= MEASURE_EVERY) {
            let measurement = measure(ledger.pool()).await;
            if measurement.is_err() {
                lag.clear();
            }
            if let Ok((unsent, oldest)) = measurement {
                lag.set(unsent, oldest);
                let now_beyond = oldest.is_some_and(|age| age > retention);
                if now_beyond && !beyond {
                    tracing::warn!(
                        "order stream: {unsent} order events unsent, the oldest {}s old — beyond \
                         the stream's {}s retention; the ledger keeps them, the rewind tail \
                         will not show them",
                        oldest.unwrap_or_default().as_secs(),
                        retention.as_secs()
                    );
                } else if beyond && !now_beyond {
                    tracing::info!("order stream: back within retention ({unsent} unsent)");
                }
                beyond = now_beyond;
            }
            measured = Some(Instant::now());
        }

        match round {
            Ok(n) if i64::try_from(n).unwrap_or(i64::MAX) >= BATCH => {}
            Ok(_) => tokio::time::sleep(POLL).await,
            Err(_) => {
                tokio::time::sleep(backoff).await;
                backoff = (backoff * 2).min(MAX_BACKOFF);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_row_maps_to_an_entry_keyed_by_its_seq() {
        let order_id = Uuid::new_v4();
        let event = stream_event(
            17,
            order_id,
            Some(1_234),
            "OrderStatus".to_owned(),
            serde_json::json!({"state": "Completed"}),
        );
        assert_eq!(event.seq, Some(17));
        assert_eq!(event.sim_time_ms, 1_234);
        assert_eq!(event.kind, "OrderStatus");
        let payload: serde_json::Value = serde_json::from_str(&event.payload).unwrap_or_default();
        assert_eq!(payload["order_id"], order_id.to_string());
        assert_eq!(payload["body"]["state"], "Completed");
    }

    #[test]
    fn a_row_without_a_sim_time_reads_as_zero() {
        let event = stream_event(
            1,
            Uuid::nil(),
            None,
            "OrderReceived".to_owned(),
            serde_json::json!({}),
        );
        assert_eq!(event.sim_time_ms, 0);
    }

    #[test]
    fn lag_reads_back_what_was_measured() {
        let lag = StreamLag::default();
        assert_eq!((lag.unsent(), lag.oldest_unsent_age()), (None, None));
        lag.set(3, Some(Duration::from_secs(9)));
        assert_eq!(lag.unsent(), Some(3));
        assert_eq!(lag.oldest_unsent_age(), Some(Duration::from_secs(9)));
        lag.clear();
        assert_eq!((lag.unsent(), lag.oldest_unsent_age()), (None, None));
        lag.set(0, None);
        assert_eq!(lag.unsent(), Some(0), "caught up is a measurement");
    }
}
