//! A restarted fleet brings back every order its ledger holds unfinished and
//! tells the upstream where each one stands (ADR-077 ⑧).
//!
//! Order of events: the unfinished rows are read and restored into the core
//! ([`FleetCore::restore`](crate::FleetCore::restore)), the upstream queue hears
//! the events the previous process committed but never delivered and then the
//! current status of every unfinished order, and only then does intake open.
//! A ledger reached at boot does all of it before the tick loop starts
//! ([`restore_at_boot`]); one reached later does it through the running tick
//! loop ([`restore_then_open`]).
//!
//! The same ledger answers for statuses the queue no longer holds
//! ([`status_of`]) and replays them to a stream resuming after a cursor
//! ([`statuses_after`]).

use std::collections::HashSet;
use std::time::Duration;

use probe_host_interface::{HostInterfacePort, HostOrderState, HostWithdrawal, OrderStatusReport};
use tokio::sync::{mpsc, oneshot, watch};
use uuid::Uuid;

use crate::host_queue::{Published, QueuedHost};
use crate::ledger::{EVENT_ORDER_STATUS, Ledger, PreviousRun, snake_name};
use crate::order::OrderSource;
use crate::persist::{FleetPersistSnapshot, StoredOrder};
use crate::runtime::FleetRuntime;
use crate::serve::ServerCommand;

/// How often a start tries to record its run before it goes on without.
const RECORD_TRIES: u32 = 5;

/// First retry delay when a late restore hits a database error.
const RETRY_MIN: Duration = Duration::from_secs(1);
/// Retry delay ceiling.
const RETRY_MAX: Duration = Duration::from_secs(30);

/// Alarm code of an order ledger the fleet reached but could not restore from,
/// or write its held orders to, past [`STALL_ALARM_AFTER`]: intake stays closed
/// and every order is refused until it can. Clears once intake opens.
pub const RESTORE_STALLED_CODE: &str = "fleet_ledger_restore_stalled";

/// How long a late restore may go on failing before it stands as an alarm; a
/// passing database error is retried within it.
const STALL_ALARM_AFTER: Duration = Duration::from_secs(30);

/// How often a restore attempt that has not come back is looked at against
/// [`STALL_ALARM_AFTER`].
const STALL_LOOK_EVERY: Duration = Duration::from_secs(1);

/// A late restore that has not gone through, raised as [`RESTORE_STALLED_CODE`]
/// once that has lasted past [`STALL_ALARM_AFTER`]: whether its attempts keep
/// failing or one does not come back at all, as a read waiting on a lock.
struct Stall<'a> {
    commands: &'a mpsc::Sender<ServerCommand>,
    after: Duration,
    since: Option<std::time::Instant>,
    raised: bool,
}

impl<'a> Stall<'a> {
    fn new(commands: &'a mpsc::Sender<ServerCommand>) -> Self {
        Self {
            commands,
            after: STALL_ALARM_AFTER,
            since: None,
            raised: false,
        }
    }

    /// The restore begins: its grace runs from now.
    fn started(&mut self) {
        self.since.get_or_insert_with(std::time::Instant::now);
    }

    /// One more failure, of what `step` names.
    async fn failed(&mut self, step: &str, error: &sqlx::Error) {
        let since = *self.since.get_or_insert_with(std::time::Instant::now);
        if self.raised || since.elapsed() < self.after {
            return;
        }
        let secs = since.elapsed().as_secs();
        let message = format!(
            "The order ledger has failed to {step} for {secs} s — new orders are refused until \
             it does; the fleet keeps trying ({error})"
        );
        self.raise(message, secs).await;
    }

    /// An attempt at what `step` names has not come back yet. No error came,
    /// so nothing retries it: past the grace it stands as the alarm while the
    /// attempt goes on. The attempt is not cut short — one cut after the tick
    /// loop took its withdrawals would hand them again on the next one.
    async fn waiting(&mut self, step: &str) {
        let since = *self.since.get_or_insert_with(std::time::Instant::now);
        if self.raised || since.elapsed() < self.after {
            return;
        }
        let secs = since.elapsed().as_secs();
        let message = format!(
            "The order ledger has not answered for {secs} s as the fleet tries to {step} — new \
             orders are refused until it does; the fleet keeps waiting"
        );
        self.raise(message, secs).await;
    }

    /// Awaits `work`, an attempt at what `step` names, looking at it every
    /// [`STALL_LOOK_EVERY`] as [`Self::waiting`] does. Every step that keeps
    /// intake closed goes through here: one left out stalls it unseen.
    async fn watch<T>(&mut self, step: &str, work: impl std::future::Future<Output = T>) -> T {
        tokio::pin!(work);
        loop {
            tokio::select! {
                result = &mut work => return result,
                () = tokio::time::sleep(STALL_LOOK_EVERY) => self.waiting(step).await,
            }
        }
    }

    async fn raise(&mut self, message: String, secs: u64) {
        let params = crate::fleet_core::alarm_params([("secs", secs.to_string())]);
        self.raised = self
            .commands
            .send(ServerCommand::FleetCondition {
                code: RESTORE_STALLED_CODE,
                text: Some((message, params)),
            })
            .await
            .is_ok();
    }

    /// The restore is through: the alarm, if raised, clears.
    async fn cleared(&mut self) {
        if self.raised {
            let _ = self
                .commands
                .send(ServerCommand::FleetCondition {
                    code: RESTORE_STALLED_CODE,
                    text: None,
                })
                .await;
            self.raised = false;
        }
    }
}

/// What a restore brought back, for the banner.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Restored {
    /// Orders the previous process had taken in.
    pub orders: usize,
    /// Their missions.
    pub missions: usize,
    /// Orders accepted but never taken in; the next tick takes them in.
    pub received: usize,
    /// Rows whose `record` could not be read, by order id. Left in the ledger
    /// untouched.
    pub unreadable: Vec<Uuid>,
    /// Committed events the previous process never delivered, now delivered.
    pub republished: usize,
    /// Unfinished orders whose current status was announced again.
    pub announced: usize,
}

impl std::fmt::Display for Restored {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "restored {} orders under way ({} missions) and {} accepted orders to take in; \
             re-published {} undelivered status events, re-announced {} order statuses",
            self.orders, self.missions, self.received, self.republished, self.announced
        )?;
        if !self.unreadable.is_empty() {
            write!(
                f,
                "; !!! {} UNREADABLE rows left in the ledger: {:?}",
                self.unreadable.len(),
                self.unreadable
            )?;
        }
        Ok(())
    }
}

/// Why a late restore stopped without opening intake.
#[derive(Debug, thiserror::Error)]
enum RestoreError {
    #[error("{0}")]
    Database(#[from] sqlx::Error),
    #[error("the tick loop stopped")]
    Stopped,
}

/// The ledger's `source` value back as an [`OrderSource`].
fn parse_source(stored: &str) -> OrderSource {
    [
        OrderSource::Mes,
        OrderSource::Wms,
        OrderSource::OrderSimulator,
        OrderSource::Console,
    ]
    .into_iter()
    .find(|source| snake_name(source) == stored)
    .unwrap_or_else(|| {
        // The same conservative claim `From<HostSystem>` makes: not a real upstream.
        tracing::warn!("order ledger: unknown source `{stored}`, restored as the simulator");
        OrderSource::OrderSimulator
    })
}

/// How far back the tasks of finished orders are remembered at a restore: a
/// robot that was cut off longer than this is taken for a stranger (an alarm).
const ENDED_TASK_WINDOW: Duration = Duration::from_hours(24);

/// At most this many of them.
const ENDED_TASK_SEED: i64 = 4096;

/// Read everything a restore brings back and shape it for
/// [`FleetCore::restore`](crate::FleetCore::restore): every unfinished order,
/// the withdrawals `host_system` asked for that no tick carried out, the
/// tasks of orders that ended lately, the robots left carrying a payload, and
/// what the fleet had decided about its robots that no report brings back.
/// Both restore paths read through here, so neither brings back less than the
/// other.
///
/// The order retention saved from the console is applied to `ledger` here, ahead
/// of the first sweep: one going by a shorter period of the host's would delete
/// orders the site chose to keep.
///
/// # Errors
///
/// Any database error.
pub async fn load(
    ledger: &Ledger,
    host_system: &str,
) -> Result<(FleetPersistSnapshot, Vec<Uuid>), sqlx::Error> {
    type Row = (
        Uuid,
        String,
        serde_json::Value,
        serde_json::Value,
        serde_json::Value,
    );
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT order_id, source, record, missions, bindings FROM ledger.orders \
         WHERE finished_at IS NULL ORDER BY received_at, order_id",
    )
    .fetch_all(ledger.pool())
    .await?;
    let (mut snapshot, unreadable) = FleetPersistSnapshot::from_stored(rows.into_iter().map(
        |(order_id, source, record, missions, bindings)| StoredOrder {
            order_id,
            source: parse_source(&source),
            record,
            missions,
            bindings,
        },
    ));
    snapshot.withdrawals = ledger.pending_withdrawals(host_system).await?;
    snapshot.ended_tasks = ledger
        .recently_ended_tasks(ENDED_TASK_WINDOW, ENDED_TASK_SEED)
        .await?;
    snapshot.laden = ledger.laden_robots().await?;
    snapshot.confirmed_empty = ledger.confirmed_empty_robots().await?;
    (snapshot.slots, snapshot.slots_overtaken) = ledger.slot_payloads().await?;
    snapshot.fleet_state = ledger.fleet_state().await?;
    snapshot.settings = crate::fleet_settings::at_restore(ledger).await?;
    ledger
        .retention()
        .apply_saved(crate::fleet_settings::saved_order_retention(ledger).await?);
    Ok((snapshot, unreadable))
}

/// An unfinished order the ledger holds whose record this fleet cannot read:
/// another fleet version wrote it, and nobody drives it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnreadableOrder {
    /// Probe order id.
    pub order_id: Uuid,
    /// Who the order came from, as stored.
    pub host_system: String,
    /// The upstream's id.
    pub external_id: String,
    /// When it was received, as the database wrote it.
    pub received_at: String,
}

/// The unfinished orders whose record this fleet cannot read, oldest first.
/// Judged row by row as a restore reads them, so a fleet version that can read
/// them finds none.
///
/// # Errors
///
/// Any database error.
pub async fn unreadable(ledger: &Ledger) -> Result<Vec<UnreadableOrder>, sqlx::Error> {
    type Row = (
        Uuid,
        String,
        serde_json::Value,
        serde_json::Value,
        serde_json::Value,
        String,
        String,
        String,
    );
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT order_id, source, record, missions, bindings, host_system, external_id, \
                received_at::text \
           FROM ledger.orders WHERE finished_at IS NULL ORDER BY received_at, order_id",
    )
    .fetch_all(ledger.pool())
    .await?;
    Ok(rows
        .into_iter()
        .filter_map(
            |(order_id, source, record, missions, bindings, host_system, external_id, at)| {
                let stored = StoredOrder {
                    order_id,
                    source: parse_source(&source),
                    record,
                    missions,
                    bindings,
                };
                let (_, unread) = FleetPersistSnapshot::from_stored([stored]);
                (!unread.is_empty()).then_some(UnreadableOrder {
                    order_id,
                    host_system,
                    external_id,
                    received_at: at,
                })
            },
        )
        .collect())
}

/// SQL: the last refusal of a withdrawal of the order `o`, or NULL. `$1` is
/// [`EVENT_ORDER_STATUS`].
const LAST_REFUSAL: &str = "(SELECT r.body->'cancel_refusal' FROM ledger.order_events r \
     WHERE r.order_id = o.order_id AND r.kind = $1 AND r.body ? 'cancel_refusal' \
     ORDER BY r.seq DESC LIMIT 1)";

/// [`report_of`] an order's latest status, which carries the last refusal of a
/// withdrawal of the order (`refused`) where it is not one itself, as the status
/// kept in memory does.
fn latest_report_of(
    order_id: Uuid,
    mut body: serde_json::Value,
    refused: Option<serde_json::Value>,
) -> Option<OrderStatusReport> {
    if let (Some(refused), Some(body)) = (refused, body.as_object_mut()) {
        body.entry("cancel_refusal").or_insert(refused);
    }
    report_of(order_id, body)
}

/// A report stored as an event body, or `None` (logged) if it does not parse.
fn report_of(order_id: Uuid, body: serde_json::Value) -> Option<OrderStatusReport> {
    serde_json::from_value(body)
        .map_err(|e| {
            tracing::warn!("order ledger: status event of order {order_id} unreadable: {e}");
        })
        .ok()
}

/// Deliver to `host` what the previous process committed but never delivered,
/// marking each delivered, and announce the current status of every unfinished
/// order `host` speaks for and of every order an undelivered event belonged to,
/// so an older event delivered here never has the last word. Everything goes
/// out in one `seq` order: a stream already open skips a `seq` at or below the
/// highest it holds. Returns `(republished, announced)`. No event rows are
/// added: every state announced is already committed.
///
/// # Errors
///
/// Any database error, before anything is marked delivered; announcing again
/// repeats only what a subscriber already treats as the same state.
pub async fn announce(
    ledger: &Ledger,
    host: &mut QueuedHost,
) -> Result<(usize, usize), sqlx::Error> {
    type Current = (
        Uuid,
        String,
        Option<i64>,
        Option<serde_json::Value>,
        Option<serde_json::Value>,
    );
    let pool = ledger.pool();
    let host_system = snake_name(&host.system());

    let unsent: Vec<(i64, Uuid, serde_json::Value)> = sqlx::query_as(
        "SELECT e.seq, e.order_id, e.body FROM ledger.order_events e \
           JOIN ledger.orders o ON o.order_id = e.order_id \
          WHERE e.upstream_sent_at IS NULL AND e.kind = $1 AND o.host_system = $2 \
          ORDER BY e.seq",
    )
    .bind(EVENT_ORDER_STATUS)
    .bind(&host_system)
    .fetch_all(pool)
    .await?;
    let mut delivered = Vec::with_capacity(unsent.len());
    let mut touched = Vec::with_capacity(unsent.len());
    let mut committed = Vec::new();
    for (seq, order_id, body) in unsent {
        touched.push(order_id);
        if let Some(report) = report_of(order_id, body) {
            committed.push((seq, report));
            delivered.push(seq);
        }
    }

    let current: Vec<Current> = sqlx::query_as(&format!(
        "SELECT o.order_id, o.external_id, e.seq, e.body, {LAST_REFUSAL} \
           FROM ledger.orders o \
           LEFT JOIN LATERAL (SELECT e.seq, e.body FROM ledger.order_events e \
                               WHERE e.order_id = o.order_id AND e.kind = $1 \
                               ORDER BY e.seq DESC LIMIT 1) e ON true \
          WHERE o.host_system = $2 AND (o.finished_at IS NULL OR o.order_id = ANY($3)) \
          ORDER BY o.received_at, o.order_id",
    ))
    .bind(EVENT_ORDER_STATUS)
    .bind(&host_system)
    .bind(&touched)
    .fetch_all(pool)
    .await?;
    let mut announced = 0;
    let mut received = Vec::new();
    for (order_id, external_id, seq, body, refused) in current {
        if let (Some(seq), Some(body)) = (seq, body) {
            if let Some(report) = latest_report_of(order_id, body, refused) {
                committed.push((seq, report));
                announced += 1;
            }
        } else {
            // Accepted, never taken in: it stands where the receipt left it.
            received.push(OrderStatusReport::new(
                external_id,
                order_id,
                HostOrderState::Received,
                0,
            ));
            announced += 1;
        }
    }
    // Stable: an undelivered event goes before the same event announced.
    committed.sort_by_key(|(seq, _)| *seq);
    for (seq, report) in &committed {
        host.publish_committed(report, *seq);
    }
    for report in &received {
        // `QueuedHost` never fails a report.
        let _ = host.report_status(report);
    }
    if !delivered.is_empty() {
        sqlx::query("UPDATE ledger.order_events SET upstream_sent_at = now() WHERE seq = ANY($1)")
            .bind(&delivered)
            .execute(pool)
            .await?;
    }
    Ok((delivered.len(), announced))
}

/// The status the ledger holds for `external_id` from `host_system`: the latest
/// `OrderStatus` event of the order holding that id (the live one, else the
/// latest refused one), or `Received` for one accepted and never taken in.
/// Finished orders answer too, within the retention period, which is what makes
/// them answerable after a restart and once they left memory.
///
/// # Errors
///
/// Any database error.
pub async fn status_of(
    ledger: &Ledger,
    host_system: &str,
    external_id: &str,
) -> Result<Option<Published>, sqlx::Error> {
    type Row = (
        Uuid,
        Option<i64>,
        Option<serde_json::Value>,
        Option<serde_json::Value>,
    );
    let row: Option<Row> = sqlx::query_as(&format!(
        "SELECT o.order_id, e.seq, e.body, {LAST_REFUSAL} \
           FROM ledger.orders o \
           LEFT JOIN LATERAL (SELECT e.seq, e.body FROM ledger.order_events e \
                               WHERE e.order_id = o.order_id AND e.kind = $1 \
                               ORDER BY e.seq DESC LIMIT 1) e ON true \
          WHERE o.host_system = $2 AND o.external_id = $3 \
            AND (o.finished_at IS NULL \
                 OR o.finished_at >= now() - make_interval(days => $4)) \
          ORDER BY (o.state <> 'rejected') DESC, o.received_at DESC \
          LIMIT 1",
    ))
    .bind(EVENT_ORDER_STATUS)
    .bind(host_system)
    .bind(external_id)
    .bind(ledger.retention_arg())
    .fetch_optional(ledger.pool())
    .await?;
    Ok(
        row.and_then(|(order_id, seq, body, refused)| match (seq, body) {
            (Some(seq), Some(body)) => {
                latest_report_of(order_id, body, refused).map(|report| Published {
                    report,
                    seq: Some(seq),
                })
            }
            _ => Some(Published {
                report: OrderStatusReport::new(external_id, order_id, HostOrderState::Received, 0),
                seq: None,
            }),
        }),
    )
}

/// Whether a status stream may resume after event `seq`: the ledger still holds
/// it inside the retention period, so no status committed after it was pruned.
/// A cursor from a reset ledger or past retention is not.
///
/// # Errors
///
/// Any database error.
pub async fn resumable(ledger: &Ledger, seq: i64) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM ledger.order_events \
                         WHERE seq = $1 AND at >= now() - make_interval(days => $2))",
    )
    .bind(seq)
    .bind(ledger.retention_arg())
    .fetch_one(ledger.pool())
    .await
}

/// The statuses committed after event `after` for orders from `host_system`,
/// oldest first, at most `limit` — only `external_id`'s when one is given.
///
/// # Errors
///
/// Any database error.
pub async fn statuses_after(
    ledger: &Ledger,
    host_system: &str,
    after: i64,
    external_id: Option<&str>,
    limit: i64,
) -> Result<Vec<Published>, sqlx::Error> {
    let rows: Vec<(i64, Uuid, serde_json::Value)> = sqlx::query_as(
        "SELECT e.seq, e.order_id, e.body FROM ledger.order_events e \
           JOIN ledger.orders o ON o.order_id = e.order_id \
          WHERE e.kind = $1 AND o.host_system = $2 AND e.seq > $3 \
            AND ($4::text IS NULL OR o.external_id = $4) \
          ORDER BY e.seq \
          LIMIT $5",
    )
    .bind(EVENT_ORDER_STATUS)
    .bind(host_system)
    .bind(after)
    .bind(external_id)
    .bind(limit)
    .fetch_all(ledger.pool())
    .await?;
    Ok(rows
        .into_iter()
        .filter_map(|(seq, order_id, body)| {
            report_of(order_id, body).map(|report| Published {
                report,
                seq: Some(seq),
            })
        })
        .collect())
}

fn counted(snapshot: &FleetPersistSnapshot, unreadable: Vec<Uuid>) -> Restored {
    Restored {
        orders: snapshot.orders.len(),
        missions: snapshot.missions.len(),
        received: snapshot.received.len(),
        unreadable,
        ..Restored::default()
    }
}

/// Restore into `runtime` before its tick loop starts, then tell `host`.
///
/// # Errors
///
/// Any database error; the caller must not open intake.
pub async fn restore_at_boot(
    ledger: &Ledger,
    runtime: &mut FleetRuntime,
    host: &mut QueuedHost,
) -> Result<Restored, sqlx::Error> {
    let system = snake_name(&host.system());
    let (snapshot, unreadable) = load(ledger, &system).await?;
    let requests = snapshot.withdrawals.clone();
    let mut restored = counted(&snapshot, unreadable);
    runtime.restore(snapshot);
    host.withdrawn_before(requests);
    (restored.republished, restored.announced) = announce(ledger, host).await?;
    Ok(restored)
}

/// One attempt of the late restore. `handed` holds the withdrawals an earlier
/// attempt already gave the tick loop: a tick may have judged one by now, and
/// asking again would end the hold it put the order on, or judge anew what was
/// refused.
async fn restore_through(
    ledger: &Ledger,
    commands: &mpsc::Sender<ServerCommand>,
    host: &mut QueuedHost,
    handed: &mut HashSet<HostWithdrawal>,
) -> Result<Restored, RestoreError> {
    let system = snake_name(&host.system());
    let (mut snapshot, unreadable) = load(ledger, &system).await?;
    let requests = snapshot.withdrawals.clone();
    snapshot
        .withdrawals
        .retain(|request| !handed.contains(request));
    let withdrawals = snapshot.withdrawals.clone();
    let mut restored = counted(&snapshot, unreadable);
    let (reply, applied) = oneshot::channel();
    commands
        .send(ServerCommand::Restore {
            snapshot: Box::new(snapshot),
            reply,
        })
        .await
        .map_err(|_| RestoreError::Stopped)?;
    applied.await.map_err(|_| RestoreError::Stopped)?;
    handed.extend(withdrawals);
    host.withdrawn_before(requests);
    (restored.republished, restored.announced) = announce(ledger, host).await?;
    Ok(restored)
}

/// Records run `epoch` in `ledger`, reached as the fleet starts, and returns the run before
/// it.
///
/// Tried [`RECORD_TRIES`] times: without the run before this one, neither what it served is
/// asked for again nor a crash loop seen. The robots drive on unled the while, so the start
/// waits no longer, and the run's beat records it once the ledger takes that.
pub async fn record_run(ledger: &Ledger, epoch: Uuid) -> Option<PreviousRun> {
    let host = crate::ledger::host_name();
    let mut previous = None;
    for left in (0..RECORD_TRIES).rev() {
        let begun = ledger.begin_run(epoch, &host, env!("CARGO_PKG_VERSION"));
        match begun.await {
            Ok(before) => {
                previous = before;
                break;
            }
            Err(e) => {
                eprintln!("order ledger: this run is not recorded yet, {left} tries left: {e}");
                if left > 0 {
                    tokio::time::sleep(RETRY_MIN).await;
                }
            }
        }
    }
    ledger.spawn_beat(epoch);
    previous
}

/// For a ledger reached after boot: once `connected` holds it, restore through
/// the tick loop behind `commands`, tell `host`, and only then hand the ledger
/// to `open` — what intake and the ledger writer wait on. Intake refused every
/// order until now, so nothing new is in the ledger that this could miss.
///
/// A database error is retried; a repeated restore adds nothing twice. Returns
/// `None` when the ledger never connects or the tick loop is gone. The run
/// `epoch` is recorded first, and a run before it that ended unclean raised.
pub async fn restore_then_open(
    mut connected: watch::Receiver<Option<Ledger>>,
    open: watch::Sender<Option<Ledger>>,
    commands: mpsc::Sender<ServerCommand>,
    mut host: QueuedHost,
    epoch: Uuid,
) -> Option<Restored> {
    let ledger = connected.wait_for(Option::is_some).await.ok()?.clone()?;
    let host_name = crate::ledger::host_name();
    let mut stall = Stall::new(&commands);
    stall.started();
    let mut delay = RETRY_MIN;
    // A ledger that takes no record of the run takes no order either.
    let previous = loop {
        let begun = ledger.begin_run(epoch, &host_name, env!("CARGO_PKG_VERSION"));
        match stall.watch("record this run", begun).await {
            Ok(previous) => break previous,
            Err(_) if commands.is_closed() => return None,
            Err(e) => {
                tracing::warn!("order ledger: this run is not recorded yet; retrying: {e}");
                stall.failed("record this run", &e).await;
                tokio::time::sleep(delay).await;
                delay = (delay * 2).min(RETRY_MAX);
            }
        }
    };
    ledger.spawn_beat(epoch);
    for (code, message, params) in
        crate::ledger::boot_alarms(previous.as_ref(), &host_name, env!("CARGO_PKG_VERSION"))
    {
        tracing::warn!("{message}");
        let _ = commands
            .send(ServerCommand::FleetEvent {
                event: (code, message, params),
                noted: None,
            })
            .await;
    }
    let mut delay = RETRY_MIN;
    let mut handed = HashSet::new();
    loop {
        let result = stall
            .watch(
                "restore the unfinished orders",
                restore_through(&ledger, &commands, &mut host, &mut handed),
            )
            .await;
        match result {
            Ok(restored) => {
                if let Some((_, message, _)) =
                    crate::ledger::unreadable_orders_alarm(&restored.unreadable)
                {
                    tracing::warn!("{message}");
                }
                let _ = commands
                    .send(ServerCommand::UnreadableOrders(restored.unreadable.clone()))
                    .await;
                quarantine_late(&ledger, &commands, epoch, &mut stall).await;
                open.send_replace(Some(ledger));
                stall.cleared().await;
                return Some(restored);
            }
            Err(RestoreError::Stopped) => return None,
            Err(RestoreError::Database(e)) => {
                tracing::warn!("order ledger: restore failed, intake stays closed; retrying: {e}");
                stall.failed("restore the unfinished orders", &e).await;
                tokio::time::sleep(delay).await;
                delay = (delay * 2).min(RETRY_MAX);
            }
        }
    }
}

/// Writes the rows of the orders a crash-loop check held apart, retrying until
/// the ledger takes them.
///
/// The holds must be in the ledger before the run goes on. Until a tick writes
/// its own snapshot they live only in memory, and once the run takes work the
/// next boot judges a different pair of runs and may not hold the same orders
/// again, so a hold lost here is not put back.
///
/// At boot this runs before the loop and the console are up, so it only logs;
/// the late path raises its failures through [`Stall`].
pub async fn save_holds(ledger: &Ledger, rows: &[crate::fleet_core::OrderLedgerRow]) {
    save_holds_watched(ledger, rows, None).await;
}

async fn save_holds_watched(
    ledger: &Ledger,
    rows: &[crate::fleet_core::OrderLedgerRow],
    mut stall: Option<&mut Stall<'_>>,
) {
    let mut delay = RETRY_MIN;
    loop {
        let attempt = ledger.save_snapshots(rows);
        let result = match stall.as_deref_mut() {
            Some(stall) => {
                stall
                    .watch("write the orders a crash-loop check held", attempt)
                    .await
            }
            None => attempt.await,
        };
        let Err(e) = result else {
            break;
        };
        tracing::warn!(
            "order ledger: the held orders were not written; retrying before going on: {e}"
        );
        if let Some(stall) = stall.as_deref_mut() {
            stall
                .failed("write the orders a crash-loop check held", &e)
                .await;
        }
        tokio::time::sleep(delay).await;
        delay = (delay * 2).min(RETRY_MAX);
    }
}

/// The late path's crash-loop check: the orders go to the loop to be held
/// apart, and their holds are in the ledger before intake opens.
async fn quarantine_late(
    ledger: &Ledger,
    commands: &mpsc::Sender<ServerCommand>,
    epoch: Uuid,
    stall: &mut Stall<'_>,
) {
    let decision = stall
        .watch("read the crash-loop policy", ledger.boot_quarantine())
        .await;
    let _ = commands.send(ServerCommand::BootQuarantine(decision)).await;
    if !decision.on {
        return;
    }
    match stall
        .watch(
            "find the orders of a crash loop",
            ledger.crash_loop_suspects(epoch),
        )
        .await
    {
        Ok(Some(orders)) => {
            let (code, message, params) = crate::ledger::crash_loop_alarm(orders.len());
            tracing::warn!("{message}");
            let (reply, rows) = tokio::sync::oneshot::channel();
            let _ = commands
                .send(ServerCommand::Quarantine { orders, reply })
                .await;
            if let Ok(rows) = rows.await {
                save_holds_watched(ledger, &rows, Some(stall)).await;
            }
            let _ = commands
                .send(ServerCommand::FleetEvent {
                    event: (code, message, params),
                    noted: None,
                })
                .await;
        }
        Ok(None) => {}
        Err(e) => tracing::warn!("order ledger: the crash-loop check failed: {e}"),
    }
}

#[cfg(test)]
mod tests {
    use super::{RESTORE_STALLED_CODE, Stall, parse_source};
    use crate::ledger::snake_name;
    use crate::order::OrderSource;
    use crate::serve::ServerCommand;

    /// A late restore that keeps failing stands as one alarm once past its
    /// grace, and clears when it goes through; within the grace nothing is
    /// raised.
    #[tokio::test]
    async fn a_restore_failing_past_its_grace_stands_until_it_goes_through() {
        let (commands, mut loop_side) = tokio::sync::mpsc::channel(8);
        let error = sqlx::Error::PoolTimedOut;
        let mut within = Stall::new(&commands);
        within.failed("restore", &error).await;
        within.cleared().await;
        assert!(loop_side.try_recv().is_err(), "nothing within the grace");

        let mut stall = Stall::new(&commands);
        stall.after = std::time::Duration::ZERO;
        stall.failed("restore", &error).await;
        stall.failed("restore", &error).await;
        assert!(matches!(
            loop_side.try_recv(),
            Ok(ServerCommand::FleetCondition {
                code: RESTORE_STALLED_CODE,
                text: Some(_)
            })
        ));
        assert!(loop_side.try_recv().is_err(), "raised once");
        stall.cleared().await;
        assert!(matches!(
            loop_side.try_recv(),
            Ok(ServerCommand::FleetCondition {
                code: RESTORE_STALLED_CODE,
                text: None
            })
        ));
    }

    #[test]
    fn every_stored_source_reads_back() {
        for source in [
            OrderSource::Mes,
            OrderSource::Wms,
            OrderSource::OrderSimulator,
            OrderSource::Console,
        ] {
            assert_eq!(parse_source(&snake_name(&source)), source);
        }
    }
}
