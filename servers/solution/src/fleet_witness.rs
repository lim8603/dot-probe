//! `FleetWitnessService` — this server as the third vote of a redundant fleet pair.
//! See ADR-081 D9.
//!
//! Two fleets that each keep their own ledger database hold their active lease
//! here. Whether a holder has lapsed is judged on this server's monotonic clock
//! only (the discipline of ADR-081 D7): a holder whose renewals stop for a lease
//! length has lapsed. After a restart this server has seen no renewal yet, so it
//! counts the lease length from its own start.
//!
//! The `fleet_pairs` row keeps what must outlive a restart: the holder, the host
//! that held it last, its lease length, the fencing generation and how the holder
//! last reported the other host's database. A standby whose database fell behind
//! is not promoted on its own; the host that held the lease last may always take
//! it back — its database is the primary.
//!
//! A pair made from a solution's fleet installs has a main (host A): its first
//! lease waits a while for the main before the backup may take it. One undone and made
//! again has had its first lease ([`crate::solution_fleets`]). See ADR-082.
//!
//! A pair whose settings are given its hosts from here has its lease taken only while the
//! other host was last given the settings of a pair that keeps its lease here. On any other
//! its fleet may be driving the robots without asking this server. The host that held the
//! lease last takes it back unless the other one was set so since: of one never given any
//! settings from here it knows as much as it did while it held the lease.
//!
//! While automatic failover is off, a person may start one fleet of such a pair to go on without
//! the other ([`crate::fleet_pair_guard`]). The lease is given to that one whatever is known of
//! the other host, so that its database is promoted on the same path as in a failover: the
//! person has said that the other fleet is stopped, and that orders only it answered may be
//! missing. A holder that still renews keeps its lease all the same. The word stands until the
//! other host drives again, so that the fleet also goes on when it dies and starts anew.
//!
//! The witness also settles the pair's databases, because it knows whom it gave the
//! lease to. The holder reports whether it promoted its standby with the lease; a host
//! that does not hold it reports its own database while it stands by. A primary behind
//! the holder's timeline is the old primary, and the witness has its host's agent rejoin
//! it ([`crate::fleet_rejoin`]); a database state it cannot place — the holder's promoted
//! by something else, or another primary it cannot put behind the holder's — is left to a
//! person and recorded for the active fleet to raise. See ADR-083.
//!
//! The two fleets of a pair must run one lease length. The active keeps running
//! on the standby's vote for its own length, and the standby counts the active's
//! silence on its own: a standby with a shorter length could claim while the
//! active still runs. A lapse is therefore waited for the longest length known,
//! and a lapsed holder's lease is not given to the other host when their lengths
//! differ.

use std::collections::HashMap;
use std::sync::{LazyLock, OnceLock};
use std::time::Duration;

use probe_proto::fleetsignal as pb;
use probe_proto::fleetsignal::fleet_witness_service_server::FleetWitnessService;
use sqlx::PgPool;
use tokio::sync::Mutex;
use tokio::time::Instant;
use tonic::{Request, Response, Status};
use uuid::Uuid;

use crate::fleet_pair_guard::{self, Waits};
use crate::fleet_pair_settings::Sent;

/// Lease length assumed when a request names none.
const DEFAULT_TTL: Duration = Duration::from_secs(10);

/// How many lease lengths a new pair's first lease waits for its main host.
const MAIN_WAIT_LEASES: u32 = 3;

/// The last renewal of each pair's holder, for a judgement outside the witness of whether it
/// still drives.
static RENEWED: LazyLock<std::sync::Mutex<HashMap<Uuid, Seen>>> = LazyLock::new(Default::default);

/// Since when renewals are heard here at all.
static HEARS_SINCE: OnceLock<Instant> = OnceLock::new();

/// Whether run `holder`, which holds the lease of `pair` and took it for `ttl`, still renews it.
/// Within a lease length of this server's start it counts as one that does: it has not been
/// heard yet.
pub(crate) fn renews(pair: Uuid, holder: Uuid, ttl: Option<Duration>) -> bool {
    let seen = RENEWED
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .get(&pair)
        .copied();
    match seen {
        Some(seen) if seen.epoch == holder => seen.at.elapsed() < seen.ttl,
        _ => HEARS_SINCE
            .get()
            .is_none_or(|since| since.elapsed() < ttl.unwrap_or(DEFAULT_TTL)),
    }
}

/// How the holder last reported the other host's database.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StandbyDb {
    Unknown,
    Synchronous,
    Behind,
}

impl StandbyDb {
    /// The `fleet_pairs.standby_db` value.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Unknown => "unknown",
            Self::Synchronous => "synchronous",
            Self::Behind => "behind",
        }
    }

    fn from_column(value: &str) -> Self {
        match value {
            "synchronous" => Self::Synchronous,
            "behind" => Self::Behind,
            _ => Self::Unknown,
        }
    }

    fn from_wire(value: i32) -> Self {
        match pb::StandbyDb::try_from(value) {
            Ok(pb::StandbyDb::Synchronous) => Self::Synchronous,
            Ok(pb::StandbyDb::Behind) => Self::Behind,
            _ => Self::Unknown,
        }
    }
}

/// A pair's lease as the `fleet_pairs` row keeps it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PairLease {
    pub main_host: String,
    pub backup_host: String,
    pub holder_epoch: Option<Uuid>,
    pub holder_host: Option<String>,
    /// The lease length the holder took it with.
    pub holder_ttl: Option<Duration>,
    pub generation: i64,
    pub standby_db: StandbyDb,
    pub lease_db: LeaseDb,
    /// Where the main's fleet waits for its lease, by the settings an install last gave it.
    /// Here as well while no install gave either host any: the pair is then set on its hosts,
    /// and this server knows nothing of it.
    pub main_waits: Waits,
    /// Likewise the backup's.
    pub backup_waits: Waits,
    /// The host whose fleet a person had go on without the other one, automatic failover off.
    pub alone_host: Option<String>,
    /// The generation under which a fleet was last recorded as driving beside the holder;
    /// `None` = none was, or it has stopped since.
    pub both_drive: Option<i64>,
}

impl PairLease {
    /// Whether no host is known to have held the lease: it is the pair's first, or the pair was
    /// made again after both fleets drove without it.
    fn is_first(&self) -> bool {
        self.holder_host.is_none()
    }

    /// Host names compare without case, as everywhere else a host is matched.
    fn member(&self, host: &str) -> bool {
        host.eq_ignore_ascii_case(&self.main_host) || host.eq_ignore_ascii_case(&self.backup_host)
    }

    /// Where the fleet of the host that is not `host` waits for its lease.
    fn other_waits(&self, host: &str) -> Waits {
        if host.eq_ignore_ascii_case(&self.main_host) {
            self.backup_waits
        } else {
            self.main_waits
        }
    }

    /// Whether `host` held the lease last.
    fn held_last_by(&self, host: &str) -> bool {
        self.holder_host
            .as_deref()
            .is_some_and(|h| h.eq_ignore_ascii_case(host))
    }

    /// Whether a person had the fleet of `host` go on without the other one.
    fn goes_on_alone(&self, host: &str) -> bool {
        self.alone_host
            .as_deref()
            .is_some_and(|h| h.eq_ignore_ascii_case(host))
    }
}

/// How the holder's database came to be the primary it writes under its lease.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LeaseDb {
    /// Not reported since the lease changed hands. `retaken` when the host that held it
    /// last took it again, or for the pair's first lease: that primary is its own.
    Pending { retaken: bool },
    /// Promoted by this lease, or the holder's own primary taken back.
    Explained { timeline: u32 },
    /// Already a primary the holder had not held: promoted by something else. Nothing is
    /// rewound onto it automatically.
    Unexplained { timeline: u32 },
}

impl LeaseDb {
    /// The `fleet_pairs.lease_db` and `lease_timeline` values.
    #[must_use]
    pub fn columns(self) -> (&'static str, Option<i64>) {
        match self {
            Self::Pending { retaken: false } => ("pending", None),
            Self::Pending { retaken: true } => ("pending_retaken", None),
            Self::Explained { timeline } => ("explained", Some(i64::from(timeline))),
            Self::Unexplained { timeline } => ("unexplained", Some(i64::from(timeline))),
        }
    }

    fn from_columns(value: &str, timeline: Option<i64>) -> Self {
        let timeline = timeline.and_then(|t| u32::try_from(t).ok()).unwrap_or(0);
        match value {
            "explained" => Self::Explained { timeline },
            "unexplained" => Self::Unexplained { timeline },
            "pending_retaken" => Self::Pending { retaken: true },
            _ => Self::Pending { retaken: false },
        }
    }
}

/// A reported primary's timeline; `None` for a standby, an unknown role or an unread
/// timeline.
fn primary_timeline(own: Option<&pb::OwnDb>) -> Option<u32> {
    let own = own?;
    (pb::DbRole::try_from(own.role) == Ok(pb::DbRole::Primary) && own.timeline > 0)
        .then_some(own.timeline)
}

/// Whether `host` taking the lease vouches for the primary its database already is: the
/// pair's very first holder, or the host that last held it while its database stood explained.
/// Not the first of a pair made again after both fleets drove: the other database may have the
/// later records.
///
/// Taking the lease again is no evidence of how a database became primary. A promotion
/// found unexplained, or never judged, stays for the new holder's own report to explain;
/// otherwise a restart on the same host would clear the mark that keeps the old primary,
/// and the writes only it holds, from being rewound.
fn retakes_a_trusted_lease(lease: &PairLease, host: &str) -> bool {
    lease.generation == 0
        || (lease.held_last_by(host)
            && matches!(
                lease.lease_db,
                LeaseDb::Explained { .. } | LeaseDb::Pending { retaken: true }
            ))
}

/// What the holder's report of its own database makes of a pending lease.
#[must_use]
pub fn settle_lease_db(state: LeaseDb, own: Option<&pb::OwnDb>) -> LeaseDb {
    let LeaseDb::Pending { retaken } = state else {
        return state;
    };
    match primary_timeline(own) {
        Some(timeline) if retaken || own.is_some_and(|o| o.promoted) => {
            LeaseDb::Explained { timeline }
        }
        Some(timeline) => LeaseDb::Unexplained { timeline },
        None => state,
    }
}

/// What a host that does not hold the lease has, by its own report.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OtherDb {
    /// A standby, not read, or the holder has not said which timeline it writes on yet.
    Fine,
    /// A primary behind the holder's timeline: the old primary, to be rejoined.
    OldPrimary { from: u32, to: u32 },
    /// A primary the witness cannot place behind the holder's: a person decides which
    /// database keeps its writes.
    Diverged { timeline: u32 },
}

/// Judge the report `own` of a host that does not hold the lease, against the holder's
/// database `state`.
#[must_use]
pub fn judge_other(state: LeaseDb, own: Option<&pb::OwnDb>) -> OtherDb {
    let Some(from) = primary_timeline(own) else {
        return OtherDb::Fine;
    };
    match state {
        LeaseDb::Pending { .. } => OtherDb::Fine,
        LeaseDb::Explained { timeline } if from < timeline => {
            OtherDb::OldPrimary { from, to: timeline }
        }
        LeaseDb::Explained { .. } | LeaseDb::Unexplained { .. } => {
            OtherDb::Diverged { timeline: from }
        }
    }
}

/// Reports in a row a judgement of another host's database must hold before the witness
/// acts: a database read in the moment of a promotion can look either way.
pub const CONFIRMATIONS: u32 = 2;

/// The last renewal this server saw from a pair's holder, on its own clock.
#[derive(Clone, Copy, Debug)]
pub struct Seen {
    pub epoch: Uuid,
    pub at: Instant,
    pub ttl: Duration,
}

/// What a request comes to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// Granted; `taken` when the lease changes hands with it.
    Granted { taken: bool },
    /// Refused, with the machine token the answer carries.
    Refused(&'static str),
}

/// Judge a claim by run `epoch` on `host` at `now`. `started` is when this server
/// started: a holder it has not heard from since counts from then.
///
/// `first_claim` is when this server first saw a claim for the pair. A fresh pair
/// gives its first lease to its main host; the backup gets it only once the main
/// has stayed silent for `MAIN_WAIT_LEASES` lease lengths since then (the main
/// down when the pair first starts). After a restart of this server the wait
/// starts over, which only delays the backup. See ADR-082.
///
/// The host a person had go on alone waits for nothing but a lease that is held.
#[must_use]
#[allow(clippy::too_many_arguments)]
pub fn judge_claim(
    lease: &PairLease,
    seen: Option<Seen>,
    started: Instant,
    now: Instant,
    epoch: Uuid,
    host: &str,
    ttl: Duration,
    first_claim: Instant,
) -> Verdict {
    if !lease.member(host) {
        return Verdict::Refused("not_a_member");
    }
    if let Some(holder) = lease.holder_epoch {
        if holder == epoch {
            return Verdict::Granted { taken: false };
        }
        let (last, seen_ttl) = match seen {
            Some(s) if s.epoch == holder => (s.at, s.ttl),
            _ => (started, Duration::ZERO),
        };
        let held_ttl = lease.holder_ttl.unwrap_or(ttl).max(seen_ttl);
        if now.saturating_duration_since(last) < ttl.max(held_ttl) {
            return Verdict::Refused("held");
        }
        // The other host gave the lapsed holder its vote for the holder's length
        // and counted its silence on its own: they must be the same.
        let other_host = !lease.held_last_by(host) && !lease.goes_on_alone(host);
        if other_host && lease.holder_ttl.is_some_and(|held| held != ttl) {
            return Verdict::Refused("lease_length_differs");
        }
    }
    if lease.goes_on_alone(host) {
        return Verdict::Granted { taken: true };
    }
    // Free or lapsed. The host that held it last owns the primary database; the
    // other host may take it only from a standby the holder reported synchronous.
    let first = lease.is_first();
    if first
        && !host.eq_ignore_ascii_case(&lease.main_host)
        && now.saturating_duration_since(first_claim) < ttl * MAIN_WAIT_LEASES
    {
        return Verdict::Refused("waiting_for_main");
    }
    let same_host = lease.held_last_by(host);
    if first || same_host || lease.standby_db == StandbyDb::Synchronous {
        Verdict::Granted { taken: true }
    } else {
        Verdict::Refused("standby_behind")
    }
}

/// The lease [`judge_claim`] granted, unless the claiming fleet runs on the other
/// host of a pair whose lease has changed hands before and has heard no beat of
/// the other fleet since it started (`peer_unheard`): what it last heard of its
/// database is gone with its restart, and the holder's report here may be older
/// than the beats that called it behind. A person promotes it, by having it go on
/// alone.
#[must_use]
pub fn judge_unconfirmed(
    lease: &PairLease,
    host: &str,
    peer_unheard: bool,
    verdict: Verdict,
) -> Verdict {
    match verdict {
        Verdict::Granted { taken: true }
            if peer_unheard
                && !lease.is_first()
                && !lease.held_last_by(host)
                && !lease.goes_on_alone(host) =>
        {
            Verdict::Refused("standby_unconfirmed")
        }
        other => other,
    }
}

/// The lease [`judge_claim`] granted, unless a host takes it while the other one's fleet was
/// last given settings on which it does not wait here: it would drive the robots beside the
/// new holder. When nothing is known of that one, only the host that held the lease last
/// takes it. A person sets both hosts alike, or has seen the other one stopped and has this one
/// go on alone.
#[must_use]
pub fn judge_settings(lease: &PairLease, host: &str, verdict: Verdict) -> Verdict {
    match verdict {
        Verdict::Granted { taken: true }
            if !lease.goes_on_alone(host)
                && match lease.other_waits(host) {
                    Waits::Here => false,
                    Waits::Elsewhere => true,
                    Waits::Unknown => !lease.held_last_by(host),
                } =>
        {
            Verdict::Refused("other_host_set_differently")
        }
        other => other,
    }
}

/// Judge a renewal by run `epoch` on `host`.
#[must_use]
pub fn judge_renewal(lease: &PairLease, epoch: Uuid, host: &str) -> Verdict {
    if !lease.member(host) {
        Verdict::Refused("not_a_member")
    } else if lease.holder_epoch == Some(epoch) {
        Verdict::Granted { taken: false }
    } else {
        Verdict::Refused("not_holder")
    }
}

/// The witness over the `fleet_pairs` rows.
pub struct FleetWitness {
    pool: PgPool,
    started: Instant,
    /// Held across a whole request: requests are rare (a renewal per pair every
    /// fifth of a lease), and one at a time keeps the row and the clock in step.
    memory: Mutex<Memory>,
}

/// What this server keeps per pair on its own clock; gone on a restart.
#[derive(Default)]
struct Memory {
    seen: HashMap<Uuid, Seen>,
    /// When a claim for the pair was first seen.
    first_claims: HashMap<Uuid, Instant>,
    /// The last judgement of each other host's database and how many reports in a row
    /// it held, keyed by pair and lower-case host.
    others: HashMap<(Uuid, String), (OtherDb, u32)>,
}

impl Memory {
    /// Notes that run `epoch` holds the lease of `pair` for `ttl` from `at` on.
    fn heard(&mut self, pair: Uuid, epoch: Uuid, at: Instant, ttl: Duration) {
        let seen = Seen { epoch, at, ttl };
        self.seen.insert(pair, seen);
        RENEWED
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .insert(pair, seen);
    }
}

impl FleetWitness {
    #[must_use]
    pub fn new(pool: PgPool) -> Self {
        HEARS_SINCE.get_or_init(Instant::now);
        Self {
            pool,
            started: Instant::now(),
            memory: Mutex::new(Memory::default()),
        }
    }
}

/// The pair and the run a request names.
fn ids(pair: &str, epoch: &str) -> Result<(Uuid, Uuid), &'static str> {
    let parse = |raw: &str| Uuid::parse_str(raw.trim()).ok();
    match (parse(pair), parse(epoch)) {
        (Some(pair), Some(epoch)) => Ok((pair, epoch)),
        (None, _) => Err("pair_id is not an id"),
        (_, None) => Err("fleet_epoch is not an id"),
    }
}

fn ttl_of(ms: u32) -> Duration {
    if ms == 0 {
        DEFAULT_TTL
    } else {
        Duration::from_millis(u64::from(ms))
    }
}

fn internal(e: &sqlx::Error) -> Status {
    Status::internal(format!("fleet pair lease: {e}"))
}

#[derive(sqlx::FromRow)]
struct Row {
    main_host: String,
    backup_host: String,
    holder_epoch: Option<Uuid>,
    holder_host: Option<String>,
    lease_ttl_ms: Option<i32>,
    generation: i64,
    standby_db: String,
    lease_db: String,
    lease_timeline: Option<i64>,
    settings_saved: bool,
    alone_host: Option<String>,
    both_drive: Option<i64>,
    main_sent: Option<serde_json::Value>,
    backup_sent: Option<serde_json::Value>,
}

async fn lock_pair(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    id: Uuid,
) -> Result<Option<PairLease>, Status> {
    let row: Option<Row> = sqlx::query_as(
        "SELECT main_host, backup_host, holder_epoch, holder_host, lease_ttl_ms, generation,
                standby_db, lease_db, lease_timeline, ha IS NOT NULL AS settings_saved,
                CASE alone_install_id WHEN main_install_id THEN main_host
                                      WHEN backup_install_id THEN backup_host END AS alone_host,
                (SELECT max(e.generation) FROM fleet_pair_events e
                  WHERE e.pair_id = $1 AND e.kind = 'both_drive' AND e.how = 'active')
                    AS both_drive,
                (SELECT fleet_pair_sent FROM sw_instances WHERE id = main_install_id)
                    AS main_sent,
                (SELECT fleet_pair_sent FROM sw_instances WHERE id = backup_install_id)
                    AS backup_sent
           FROM fleet_pairs WHERE id = $1 FOR UPDATE",
    )
    .bind(id)
    .fetch_optional(&mut **tx)
    .await
    .map_err(|e| internal(&e))?;
    Ok(row.map(|row| {
        let given = [
            Sent::read(row.main_sent.as_ref()),
            Sent::read(row.backup_sent.as_ref()),
        ];
        let set_from_here = row.settings_saved && given.iter().any(Option::is_some);
        let [main_waits, backup_waits] = given.map(|sent| {
            if set_from_here {
                Waits::of(sent.as_ref(), id)
            } else {
                Waits::Here
            }
        });
        PairLease {
            main_host: row.main_host,
            backup_host: row.backup_host,
            holder_epoch: row.holder_epoch,
            holder_host: row.holder_host,
            holder_ttl: row
                .lease_ttl_ms
                .and_then(|ms| u64::try_from(ms).ok())
                .map(Duration::from_millis),
            generation: row.generation,
            standby_db: StandbyDb::from_column(&row.standby_db),
            lease_db: LeaseDb::from_columns(&row.lease_db, row.lease_timeline),
            main_waits,
            backup_waits,
            alone_host: row.alone_host,
            both_drive: row.both_drive,
        }
    }))
}

/// Ends that a person had one fleet of `pair` go on without the other.
async fn forget_alone(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    pair: Uuid,
) -> Result<(), Status> {
    sqlx::query("UPDATE fleet_pairs SET alone_install_id = NULL, updated_at = now() WHERE id = $1")
        .bind(pair)
        .execute(&mut **tx)
        .await
        .map_err(|e| internal(&e))?;
    Ok(())
}

/// Records, while `holder` renews the lease of `pair`, whether the other host's fleet drives
/// beside it: one that does not wait for the lease and is reported to run. A person said that it
/// was stopped, and nothing else tells: each drives on a database of its own. See ADR-081.
///
/// It is over once the other one is heard to have stopped, or was set to wait for the lease. One
/// that is not heard any more may drive on. The alarm ends with the run that raised it, so it is
/// recorded anew under each generation.
///
/// It is recorded on the word of the other one's agent only, not while an action from here is at
/// that fleet, and not while it is not known whether its last install landed: one that runs after
/// it, stopped before, runs on what it was given.
async fn watch_the_other_drive(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    pair: Uuid,
    lease: &PairLease,
    holder: &str,
) -> Result<(), Status> {
    let without_it = lease.other_waits(holder) == Waits::Elsewhere;
    let recorded = lease.both_drive.is_some();
    if !without_it && !recorded {
        return Ok(());
    }
    let (install, other, runs, just_ran): (Uuid, String, bool, bool) = sqlx::query_as(
        "SELECT i.id,
                CASE WHEN i.id = p.main_install_id THEN p.main_host ELSE p.backup_host END,
                COALESCE(i.heard_running, false),
                COALESCE(i.heard_running AND (i.fleet_pair_sent->>'landed')::boolean
                         AND i.last_ran_at BETWEEN now() - interval '1 minute' AND now(), false)
           FROM fleet_pairs p
           JOIN sw_instances i ON i.id = CASE WHEN lower(p.main_host) = lower($2)
                                              THEN p.backup_install_id
                                              ELSE p.main_install_id END
          WHERE p.id = $1",
    )
    .bind(pair)
    .bind(holder)
    .fetch_one(&mut **tx)
    .await
    .map_err(|e| internal(&e))?;
    let drives = without_it
        && if recorded {
            runs
        } else {
            just_ran && !fleet_pair_guard::is_acted_on(install)
        };
    let told = !drives || lease.both_drive == Some(lease.generation);
    if drives == recorded && told {
        return Ok(());
    }
    // A notice is handed on once, so what follows another one has a number of its own.
    sqlx::query("DELETE FROM fleet_pair_events WHERE pair_id = $1 AND kind = 'both_drive'")
        .bind(pair)
        .execute(&mut **tx)
        .await
        .map_err(|e| internal(&e))?;
    record_event(
        tx,
        pair,
        lease.generation,
        &other,
        "both_drive",
        if drives { "active" } else { "over" },
        (None, None),
        holder,
    )
    .await?;
    if drives {
        tracing::error!(pair = %pair, holder, other, "fleet pair: both fleets drive the robots");
    } else {
        tracing::warn!(pair = %pair, holder, other, "fleet pair: only the lease holder drives again");
    }
    Ok(())
}

/// Records an event of `kind` for `host` under the lease's generation; `None` when one is
/// already recorded (one of each kind per host per generation). `finished` events are
/// ready for the active fleet to raise.
#[allow(clippy::too_many_arguments)]
async fn record_event(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    pair: Uuid,
    generation: i64,
    host: &str,
    kind: &str,
    how: &str,
    timelines: (Option<u32>, Option<u32>),
    detail: &str,
) -> Result<Option<i64>, Status> {
    sqlx::query_scalar(
        "INSERT INTO fleet_pair_events
            (pair_id, generation, host, kind, how, timeline_from, timeline_to, detail, finished_at)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, CASE WHEN $5 = 'running' THEN NULL ELSE now() END)
         ON CONFLICT (pair_id, generation, host, kind) DO NOTHING
         RETURNING id",
    )
    .bind(pair)
    .bind(generation)
    .bind(host)
    .bind(kind)
    .bind(how)
    .bind(timelines.0.map(i64::from))
    .bind(timelines.1.map(i64::from))
    .bind(detail)
    .fetch_optional(&mut **tx)
    .await
    .map_err(|e| internal(&e))
}

#[derive(sqlx::FromRow)]
struct EventNotice {
    id: i64,
    host: String,
    kind: String,
    how: String,
    discarded_bytes: Option<i64>,
    detail: String,
}

/// The finished events of `pair` the active fleet has not acknowledged, as alarms.
async fn notices(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    pair: Uuid,
) -> Result<Vec<pb::PairNotice>, Status> {
    let rows: Vec<EventNotice> = sqlx::query_as(
        "SELECT id, host, kind, how, discarded_bytes, detail FROM fleet_pair_events
          WHERE pair_id = $1 AND notified_at IS NULL AND finished_at IS NOT NULL AND how <> 'none'
          ORDER BY id",
    )
    .bind(pair)
    .fetch_all(&mut **tx)
    .await
    .map_err(|e| internal(&e))?;
    Ok(rows.into_iter().map(notice_of).collect())
}

/// The rejoins of `pair` still `running` that no task of this process carries out, and whose
/// host is not paused. See [`crate::fleet_rejoin::resume`].
async fn unfinished(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    pair: Uuid,
) -> Result<Vec<i64>, Status> {
    let rows: Vec<(i64, String)> = sqlx::query_as(
        "SELECT id, host FROM fleet_pair_events
          WHERE pair_id = $1 AND kind = 'rejoin' AND how = 'running'",
    )
    .bind(pair)
    .fetch_all(&mut **tx)
    .await
    .map_err(|e| internal(&e))?;
    Ok(rows
        .into_iter()
        .filter(|(id, host)| {
            !crate::fleet_rejoin::carried(*id) && !crate::fleet_rejoin::paused(pair, host)
        })
        .map(|(id, _)| id)
        .collect())
}

/// The alarm an event raises. The fleet raises it as given; the console words it from the
/// code and parameters.
fn notice_of(event: EventNotice) -> pb::PairNotice {
    if event.kind == "both_drive" {
        return both_drive_notice(event);
    }
    let bytes = event.discarded_bytes.unwrap_or(0);
    let message = match (event.kind.as_str(), event.how.as_str()) {
        ("rejoin", "failed") => format!(
            "The database on host {} could not rejoin the pair as a standby — the pair runs \
             unprotected until a person rejoins it: {}",
            event.host, event.detail
        ),
        ("rejoin", how) => format!(
            "The old primary database on host {} rejoined the pair as a standby ({how}); \
             {bytes} byte(s) of its WAL past the failover were dropped — only writes no one \
             was told were committed",
            event.host
        ),
        _ => format!(
            "The databases of the pair need a person on host {}: {}",
            event.host, event.detail
        ),
    };
    let mut params: std::collections::HashMap<String, String> = [
        ("host", event.host),
        ("how", event.how.clone()),
        ("bytes", bytes.to_string()),
        ("detail", event.detail),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_owned(), v))
    .collect();
    // The console words each case apart: a rejoin that failed, or a state only a person
    // can settle (the variant picks the console text).
    match (event.kind.as_str(), event.how.as_str()) {
        ("rejoin", "failed") => {
            params.insert("variant".to_owned(), "failed".to_owned());
        }
        ("rejoin", _) => {}
        _ => {
            params.insert("variant".to_owned(), "person".to_owned());
        }
    }
    pb::PairNotice {
        id: event.id,
        code: DB_REJOINED_CODE.to_owned(),
        params,
        message,
    }
}

/// The notice of a fleet that drives beside the lease holder (`detail`), or no longer does.
fn both_drive_notice(event: EventNotice) -> pb::PairNotice {
    let (host, other) = (event.detail, event.host);
    let message = format!(
        "The fleet on host {other}, which a person said was stopped, runs beside the one on host \
         {host}: both drive the robots — stop the fleet on {other}"
    );
    pb::PairNotice {
        id: event.id,
        code: BOTH_DRIVE_CODE.to_owned(),
        params: [("host", host), ("other_host", other), ("state", event.how)]
            .map(|(name, value)| (name.to_owned(), value))
            .into(),
        message,
    }
}

/// Alarm code of a fleet that drives without the lease beside the one that holds it. Its
/// `state` is `active`, or `over` once it does not any more.
pub const BOTH_DRIVE_CODE: &str = "fleet_pair_both_drive";

/// Alarm code of the pair's database events.
pub const DB_REJOINED_CODE: &str = "fleet_db_rejoined";

fn answer(granted: bool, lease: &PairLease, reason: &str) -> pb::LeaseAnswer {
    pb::LeaseAnswer {
        envelope: None,
        granted,
        generation: u64::try_from(lease.generation).unwrap_or(0),
        holder_host: if lease.holder_epoch.is_some() {
            lease.holder_host.clone().unwrap_or_default()
        } else {
            String::new()
        },
        reason: reason.to_owned(),
        notices: Vec::new(),
    }
}

fn unknown_pair() -> pb::LeaseAnswer {
    pb::LeaseAnswer {
        envelope: None,
        granted: false,
        generation: 0,
        holder_host: String::new(),
        reason: "unknown_pair".to_owned(),
        notices: Vec::new(),
    }
}

impl FleetWitness {
    /// Judges the report `own` of `host`, which does not hold the lease, and records what it
    /// comes to. The id of a rejoin to start once the transaction commits.
    async fn observe_other(
        &self,
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        memory: &mut Memory,
        pair: Uuid,
        lease: &PairLease,
        host: &str,
        own: Option<&pb::OwnDb>,
    ) -> Result<Option<i64>, Status> {
        // The holder's host writes the lease's primary; a run there that is not the holder
        // is a restart or a report that names the wrong host, never an old primary.
        if lease.held_last_by(host) {
            return Ok(None);
        }
        let judged = judge_other(lease.lease_db, own);
        let key = (pair, host.to_lowercase());
        let held = match memory.others.get(&key) {
            Some((last, count)) if *last == judged => count.saturating_add(1),
            _ => 1,
        };
        memory.others.insert(key, (judged, held));
        if held < CONFIRMATIONS {
            return Ok(None);
        }
        match judged {
            OtherDb::Fine => Ok(None),
            OtherDb::OldPrimary { from, to } => {
                if crate::fleet_rejoin::paused(pair, host) {
                    return Ok(None);
                }
                let started = record_event(
                    tx,
                    pair,
                    lease.generation,
                    host,
                    "rejoin",
                    "running",
                    (Some(from), Some(to)),
                    "",
                )
                .await?;
                if started.is_some() {
                    tracing::warn!(pair = %pair, host, from, to,
                                   "fleet pair: the host's database is the old primary — having its agent rejoin it");
                }
                Ok(started)
            }
            OtherDb::Diverged { timeline } => {
                let detail = match lease.lease_db {
                    LeaseDb::Unexplained { timeline: holder } => format!(
                        "its database is a primary on timeline {timeline} and the lease holder's \
                         on timeline {holder} was promoted by something other than the lease; a \
                         person decides which one keeps its writes"
                    ),
                    _ => format!(
                        "its database is a primary on timeline {timeline}, not behind the lease \
                         holder's; a person decides which one keeps its writes"
                    ),
                };
                if record_event(
                    tx,
                    pair,
                    lease.generation,
                    host,
                    "diverged",
                    "failed",
                    (
                        Some(timeline),
                        lease
                            .lease_db
                            .columns()
                            .1
                            .and_then(|t| u32::try_from(t).ok()),
                    ),
                    &detail,
                )
                .await?
                .is_some()
                {
                    tracing::error!(pair = %pair, host, "fleet pair: {detail}");
                }
                Ok(None)
            }
        }
    }
}

#[tonic::async_trait]
impl FleetWitnessService for FleetWitness {
    async fn claim_lease(
        &self,
        request: Request<pb::ClaimLeaseRequest>,
    ) -> Result<Response<pb::LeaseAnswer>, Status> {
        let req = request.into_inner();
        let (id, epoch) = ids(&req.pair_id, &req.fleet_epoch).map_err(Status::invalid_argument)?;
        let ttl = ttl_of(req.ttl_ms);
        let mut memory = self.memory.lock().await;
        let mut tx = self.pool.begin().await.map_err(|e| internal(&e))?;
        let Some(mut lease) = lock_pair(&mut tx, id).await? else {
            return Ok(Response::new(unknown_pair()));
        };
        let now = Instant::now();
        let first_claim = if lease.is_first() {
            *memory.first_claims.entry(id).or_insert(now)
        } else {
            now
        };
        let verdict = judge_claim(
            &lease,
            memory.seen.get(&id).copied(),
            self.started,
            now,
            epoch,
            &req.host,
            ttl,
            first_claim,
        );
        let verdict = judge_settings(&lease, &req.host, verdict);
        let verdict = judge_unconfirmed(&lease, &req.host, req.peer_unheard, verdict);
        let mut rejoin = None;
        let reason = match verdict {
            Verdict::Refused(reason) => {
                if reason != "not_a_member" && lease.holder_epoch.is_some() {
                    rejoin = self
                        .observe_other(
                            &mut tx,
                            &mut memory,
                            id,
                            &lease,
                            &req.host,
                            req.own_db.as_ref(),
                        )
                        .await?;
                }
                reason
            }
            Verdict::Granted { taken } => {
                if taken {
                    // Its one use is over, and a pair made again under this id waits for its
                    // main anew.
                    memory.first_claims.remove(&id);
                    lease.lease_db = LeaseDb::Pending {
                        retaken: retakes_a_trusted_lease(&lease, &req.host),
                    };
                    lease.generation += 1;
                    lease.holder_epoch = Some(epoch);
                    lease.holder_host = Some(req.host.clone());
                    lease.holder_ttl = Some(ttl);
                    lease.standby_db = StandbyDb::Unknown;
                    // A word that had the other host's fleet go on alone ends here.
                    let alone = lease.goes_on_alone(&req.host);
                    sqlx::query(
                        "UPDATE fleet_pairs SET holder_epoch = $2, holder_host = $3,
                                generation = $4, lease_ttl_ms = $5, standby_db = 'unknown',
                                lease_db = $6, lease_timeline = NULL,
                                alone_install_id = CASE WHEN $7 THEN alone_install_id END,
                                updated_at = now()
                          WHERE id = $1",
                    )
                    .bind(id)
                    .bind(epoch)
                    .bind(&req.host)
                    .bind(lease.generation)
                    .bind(i32::try_from(ttl.as_millis()).unwrap_or(i32::MAX))
                    .bind(lease.lease_db.columns().0)
                    .bind(alone)
                    .execute(&mut *tx)
                    .await
                    .map_err(|e| internal(&e))?;
                    tracing::warn!(pair = %id, host = %req.host, generation = lease.generation,
                                   "fleet pair lease taken");
                }
                memory.heard(id, epoch, now, ttl);
                ""
            }
        };
        tx.commit().await.map_err(|e| internal(&e))?;
        if let Some(event) = rejoin {
            crate::fleet_rejoin::spawn(self.pool.clone(), event);
        }
        Ok(Response::new(answer(reason.is_empty(), &lease, reason)))
    }

    async fn renew_lease(
        &self,
        request: Request<pb::RenewLeaseRequest>,
    ) -> Result<Response<pb::LeaseAnswer>, Status> {
        let req = request.into_inner();
        let (id, epoch) = ids(&req.pair_id, &req.fleet_epoch).map_err(Status::invalid_argument)?;
        let ttl = ttl_of(req.ttl_ms);
        let standby = StandbyDb::from_wire(req.standby_db);
        let mut memory = self.memory.lock().await;
        let mut tx = self.pool.begin().await.map_err(|e| internal(&e))?;
        let Some(mut lease) = lock_pair(&mut tx, id).await? else {
            return Ok(Response::new(unknown_pair()));
        };
        let reason = match judge_renewal(&lease, epoch, &req.host) {
            Verdict::Refused(reason) => reason,
            Verdict::Granted { .. } => {
                if lease.alone_host.is_some() && !lease.goes_on_alone(&req.host) {
                    // The fleet a person saw stopped runs: what was said does not have the
                    // other one take over from it later, when nobody is asked.
                    forget_alone(&mut tx, id).await?;
                    tracing::warn!(pair = %id, host = %req.host,
                                   "fleet pair: a fleet a person saw stopped renews the lease");
                }
                if lease.standby_db != standby {
                    sqlx::query(
                        "UPDATE fleet_pairs SET standby_db = $2, updated_at = now() WHERE id = $1",
                    )
                    .bind(id)
                    .bind(standby.as_str())
                    .execute(&mut *tx)
                    .await
                    .map_err(|e| internal(&e))?;
                    tracing::info!(pair = %id, standby = standby.as_str(), "fleet pair standby database");
                    lease.standby_db = standby;
                }
                let settled = settle_lease_db(lease.lease_db, req.own_db.as_ref());
                if settled != lease.lease_db {
                    let (value, timeline) = settled.columns();
                    sqlx::query(
                        "UPDATE fleet_pairs SET lease_db = $2, lease_timeline = $3, updated_at = now()
                          WHERE id = $1",
                    )
                    .bind(id)
                    .bind(value)
                    .bind(timeline)
                    .execute(&mut *tx)
                    .await
                    .map_err(|e| internal(&e))?;
                    if let LeaseDb::Unexplained { timeline } = settled {
                        let detail = format!(
                            "the lease holder's database was already a primary on timeline \
                             {timeline} when it took the lease — promoted by something other \
                             than the lease; no old primary is rewound onto it automatically"
                        );
                        tracing::error!(pair = %id, host = %req.host, "fleet pair: {detail}");
                        record_event(
                            &mut tx,
                            id,
                            lease.generation,
                            &req.host,
                            "unexplained",
                            "failed",
                            (None, Some(timeline)),
                            &detail,
                        )
                        .await?;
                    }
                    lease.lease_db = settled;
                }
                if !req.acked_notices.is_empty() {
                    sqlx::query(
                        "UPDATE fleet_pair_events SET notified_at = now()
                          WHERE pair_id = $1 AND id = ANY($2) AND notified_at IS NULL",
                    )
                    .bind(id)
                    .bind(&req.acked_notices)
                    .execute(&mut *tx)
                    .await
                    .map_err(|e| internal(&e))?;
                }
                watch_the_other_drive(&mut tx, id, &lease, &req.host).await?;
                memory.heard(id, epoch, Instant::now(), ttl);
                ""
            }
        };
        let (pending, unfinished) = if reason.is_empty() {
            (notices(&mut tx, id).await?, unfinished(&mut tx, id).await?)
        } else {
            (Vec::new(), Vec::new())
        };
        tx.commit().await.map_err(|e| internal(&e))?;
        for event in unfinished {
            crate::fleet_rejoin::resume(self.pool.clone(), event);
        }
        let mut answered = answer(reason.is_empty(), &lease, reason);
        answered.notices = pending;
        Ok(Response::new(answered))
    }

    async fn release_lease(
        &self,
        request: Request<pb::ReleaseLeaseRequest>,
    ) -> Result<Response<pb::LeaseAnswer>, Status> {
        let req = request.into_inner();
        let (id, epoch) = ids(&req.pair_id, &req.fleet_epoch).map_err(Status::invalid_argument)?;
        let mut memory = self.memory.lock().await;
        let mut tx = self.pool.begin().await.map_err(|e| internal(&e))?;
        let Some(mut lease) = lock_pair(&mut tx, id).await? else {
            return Ok(Response::new(unknown_pair()));
        };
        let held = lease.holder_epoch == Some(epoch);
        if held {
            // The holder's host and the standby's state stay: they decide who may
            // take it next.
            sqlx::query(
                "UPDATE fleet_pairs SET holder_epoch = NULL, updated_at = now() WHERE id = $1",
            )
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(|e| internal(&e))?;
            memory.seen.remove(&id);
            lease.holder_epoch = None;
        }
        tx.commit().await.map_err(|e| internal(&e))?;
        Ok(Response::new(answer(
            held,
            &lease,
            if held { "" } else { "not_holder" },
        )))
    }

    async fn report_database(
        &self,
        request: Request<pb::ReportDatabaseRequest>,
    ) -> Result<Response<pb::LeaseAnswer>, Status> {
        let req = request.into_inner();
        let (id, epoch) = ids(&req.pair_id, &req.fleet_epoch).map_err(Status::invalid_argument)?;
        let mut memory = self.memory.lock().await;
        let mut tx = self.pool.begin().await.map_err(|e| internal(&e))?;
        let Some(lease) = lock_pair(&mut tx, id).await? else {
            return Ok(Response::new(unknown_pair()));
        };
        if !lease.member(&req.host) {
            return Ok(Response::new(answer(false, &lease, "not_a_member")));
        }
        let rejoin = if lease.holder_epoch.is_some() && lease.holder_epoch != Some(epoch) {
            self.observe_other(
                &mut tx,
                &mut memory,
                id,
                &lease,
                &req.host,
                req.own_db.as_ref(),
            )
            .await?
        } else {
            None
        };
        tx.commit().await.map_err(|e| internal(&e))?;
        if let Some(event) = rejoin {
            crate::fleet_rejoin::spawn(self.pool.clone(), event);
        }
        Ok(Response::new(answer(false, &lease, "")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn event(kind: &str, how: &str) -> EventNotice {
        EventNotice {
            id: 1,
            host: "h".to_owned(),
            kind: kind.to_owned(),
            how: how.to_owned(),
            discarded_bytes: None,
            detail: "d".to_owned(),
        }
    }

    #[test]
    fn a_state_a_person_must_settle_is_not_worded_as_a_failed_rejoin() {
        let variant = |kind, how| notice_of(event(kind, how)).params.get("variant").cloned();
        assert_eq!(variant("rejoin", "rewind"), None);
        assert_eq!(variant("rejoin", "failed").as_deref(), Some("failed"));
        assert_eq!(variant("diverged", "failed").as_deref(), Some("person"));
        assert_eq!(variant("unexplained", "failed").as_deref(), Some("person"));
    }

    const TTL: Duration = Duration::from_secs(5);

    fn lease() -> PairLease {
        PairLease {
            main_host: "a".to_owned(),
            backup_host: "b".to_owned(),
            holder_epoch: None,
            holder_host: None,
            holder_ttl: None,
            generation: 0,
            standby_db: StandbyDb::Unknown,
            lease_db: LeaseDb::Pending { retaken: true },
            main_waits: Waits::Here,
            backup_waits: Waits::Here,
            alone_host: None,
            both_drive: None,
        }
    }

    fn held_by_a(epoch: Uuid, standby_db: StandbyDb) -> PairLease {
        PairLease {
            holder_epoch: Some(epoch),
            holder_host: Some("a".to_owned()),
            holder_ttl: Some(TTL),
            generation: 3,
            standby_db,
            ..lease()
        }
    }

    /// A lease that changed hands before goes to the other host only from a fleet
    /// that has heard the holder's beat since it started; the host that held it
    /// last, and a pair's first lease, are not held back.
    #[test]
    fn a_standby_started_again_takes_no_lease_before_it_hears_the_holder() {
        let granted = Verdict::Granted { taken: true };
        let held = held_by_a(Uuid::new_v4(), StandbyDb::Synchronous);
        assert_eq!(
            judge_unconfirmed(&held, "b", true, granted.clone()),
            Verdict::Refused("standby_unconfirmed")
        );
        assert_eq!(
            judge_unconfirmed(&held, "b", false, granted.clone()),
            granted
        );
        assert_eq!(
            judge_unconfirmed(&held, "a", true, granted.clone()),
            granted,
            "the host that held it last"
        );
        assert_eq!(
            judge_unconfirmed(&lease(), "b", true, granted.clone()),
            granted,
            "a pair's first lease"
        );
        assert_eq!(
            judge_unconfirmed(&held, "b", true, Verdict::Refused("held")),
            Verdict::Refused("held"),
            "a refusal stays the refusal it was"
        );
        assert_eq!(
            judge_unconfirmed(&held, "a", true, Verdict::Granted { taken: false }),
            Verdict::Granted { taken: false },
            "a renewal is no claim"
        );
    }

    /// A host whose other one does not wait here is given neither the pair's first lease nor
    /// the other one's, nor back the one it held last. What it holds stays its own.
    #[test]
    fn a_lease_does_not_pass_from_a_host_that_does_not_wait_here() {
        let granted = Verdict::Granted { taken: true };
        let kept = Verdict::Granted { taken: false };
        let refused = Verdict::Refused("other_host_set_differently");
        let main_elsewhere = |lease| PairLease {
            main_waits: Waits::Elsewhere,
            ..lease
        };
        let first = main_elsewhere(lease());
        let held = main_elsewhere(held_by_a(Uuid::new_v4(), StandbyDb::Synchronous));
        for lease in [&first, &held] {
            assert_eq!(judge_settings(lease, "B", granted.clone()), refused);
            assert_eq!(judge_settings(lease, "a", granted.clone()), granted);
            assert_eq!(judge_settings(lease, "b", kept.clone()), kept);
        }
        let backup_elsewhere = PairLease {
            backup_waits: Waits::Elsewhere,
            ..held.clone()
        };
        assert_eq!(
            judge_settings(&backup_elsewhere, "a", granted.clone()),
            refused,
            "the host that held it last"
        );
        let backup_unknown = PairLease {
            backup_waits: Waits::Unknown,
            ..held.clone()
        };
        assert_eq!(
            judge_settings(&backup_unknown, "a", granted.clone()),
            granted,
            "it held it beside that one before"
        );
        let first_beside_it = PairLease {
            backup_waits: Waits::Unknown,
            ..lease()
        };
        assert_eq!(
            judge_settings(&first_beside_it, "a", granted.clone()),
            refused
        );
        assert_eq!(
            judge_settings(&held, "b", Verdict::Refused("held")),
            Verdict::Refused("held")
        );
    }

    /// The host a person had go on alone takes the lease whatever the other one's state is, but
    /// not from a holder that has not lapsed. It says nothing of any other host.
    #[test]
    fn the_host_a_person_had_go_on_alone_waits_only_for_a_live_holder() {
        let a = Uuid::new_v4();
        let started = Instant::now();
        let judge = |lease: &PairLease, host: &str, at| {
            let claim = judge_claim(lease, None, started, at, Uuid::new_v4(), host, TTL, started);
            judge_unconfirmed(lease, host, true, judge_settings(lease, host, claim))
        };
        let held = |standby_db| held_by_a(a, standby_db);
        let free = |standby_db| PairLease {
            holder_epoch: None,
            ..held(standby_db)
        };
        let cases = [
            ("waiting_for_main", lease()),
            ("standby_behind", held(StandbyDb::Behind)),
            ("standby_behind", free(StandbyDb::Unknown)),
            ("standby_unconfirmed", free(StandbyDb::Synchronous)),
            (
                "lease_length_differs",
                PairLease {
                    holder_ttl: Some(TTL / 2),
                    ..held(StandbyDb::Synchronous)
                },
            ),
            (
                "other_host_set_differently",
                PairLease {
                    main_waits: Waits::Elsewhere,
                    ..held(StandbyDb::Synchronous)
                },
            ),
        ];
        let lapsed = started + TTL;
        for (reason, lease) in cases {
            assert_eq!(judge(&lease, "b", lapsed), Verdict::Refused(reason));
            let of_the_main = PairLease {
                alone_host: Some("a".to_owned()),
                ..lease.clone()
            };
            assert_eq!(judge(&of_the_main, "b", lapsed), Verdict::Refused(reason));
            let alone = PairLease {
                alone_host: Some("B".to_owned()),
                ..lease
            };
            assert_eq!(
                judge(&alone, "b", lapsed),
                Verdict::Granted { taken: true },
                "{reason}"
            );
            assert_eq!(judge(&alone, "c", lapsed), Verdict::Refused("not_a_member"));
            if alone.holder_epoch.is_some() {
                let live = lapsed - Duration::from_millis(1);
                assert_eq!(judge(&alone, "b", live), Verdict::Refused("held"));
            }
        }
    }

    #[test]
    fn a_fresh_pair_goes_to_the_first_member_that_asks() {
        let now = Instant::now();
        let claim = |host| judge_claim(&lease(), None, now, now, Uuid::new_v4(), host, TTL, now);
        assert_eq!(claim("a"), Verdict::Granted { taken: true });
        assert_eq!(claim("c"), Verdict::Refused("not_a_member"));
    }

    /// A host name is compared without case, as the console and the pair's table
    /// compare it: `A` is the pair's main `a`, and the holder `a` retaking as `A` is
    /// the same host.
    #[test]
    fn a_host_is_the_same_host_in_any_case() {
        let now = Instant::now();
        let claim = |lease: &PairLease, host| {
            judge_claim(lease, None, now, now, Uuid::new_v4(), host, TTL, now)
        };
        assert_eq!(claim(&lease(), "A"), Verdict::Granted { taken: true });
        let lapsed = PairLease {
            holder_epoch: None,
            ..held_by_a(Uuid::new_v4(), StandbyDb::Behind)
        };
        assert_eq!(
            claim(&lapsed, "A"),
            Verdict::Granted { taken: true },
            "the host that held it last takes it back whatever the standby's state"
        );
    }

    #[test]
    fn the_first_lease_waits_three_leases_for_the_main_before_the_backup_takes_it() {
        let first_claim = Instant::now();
        let started = first_claim - Duration::from_mins(1);
        let preferring = lease();
        let claim = |lease: &PairLease, host, at| {
            judge_claim(
                lease,
                None,
                started,
                at,
                Uuid::new_v4(),
                host,
                TTL,
                first_claim,
            )
        };
        assert_eq!(
            claim(
                &preferring,
                "b",
                first_claim + TTL * 3 - Duration::from_millis(1)
            ),
            Verdict::Refused("waiting_for_main")
        );
        assert_eq!(
            claim(&preferring, "a", first_claim),
            Verdict::Granted { taken: true },
            "the main takes it at once"
        );
        assert_eq!(
            claim(&preferring, "b", first_claim + TTL * 3),
            Verdict::Granted { taken: true },
            "a main silent for three leases is down"
        );
        let taken_before = PairLease {
            holder_host: Some("b".to_owned()),
            generation: 1,
            standby_db: StandbyDb::Synchronous,
            ..preferring.clone()
        };
        assert_eq!(
            claim(&taken_before, "b", first_claim),
            Verdict::Granted { taken: true },
            "only the first lease waits: after a failover the backup stays"
        );
    }

    #[test]
    fn a_renewing_holder_keeps_it_and_a_lapsed_one_loses_it_to_a_synchronous_standby() {
        let (a, b) = (Uuid::new_v4(), Uuid::new_v4());
        let started = Instant::now();
        let renewed = started + Duration::from_mins(1);
        let seen = Some(Seen {
            epoch: a,
            at: renewed,
            ttl: TTL,
        });
        let lease = held_by_a(a, StandbyDb::Synchronous);
        let claim = |at| judge_claim(&lease, seen, started, at, b, "b", TTL, started);
        assert_eq!(
            claim(renewed + Duration::from_millis(4_999)),
            Verdict::Refused("held")
        );
        assert_eq!(claim(renewed + TTL), Verdict::Granted { taken: true });
        assert_eq!(
            judge_claim(&lease, seen, started, renewed, a, "a", TTL, started),
            Verdict::Granted { taken: false },
            "the holder claiming again keeps it"
        );
    }

    #[test]
    fn a_standby_that_is_not_known_synchronous_is_not_promoted_but_the_last_holder_may_return() {
        let (a, b, a_again) = (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());
        let started = Instant::now();
        let seen = Some(Seen {
            epoch: a,
            at: started,
            ttl: TTL,
        });
        let lapsed = started + TTL;
        for standby in [StandbyDb::Behind, StandbyDb::Unknown] {
            let lease = held_by_a(a, standby);
            assert_eq!(
                judge_claim(&lease, seen, started, lapsed, b, "b", TTL, started),
                Verdict::Refused("standby_behind"),
                "{standby:?}"
            );
            assert_eq!(
                judge_claim(&lease, seen, started, lapsed, a_again, "a", TTL, started),
                Verdict::Granted { taken: true },
                "host a owns the primary database"
            );
        }
    }

    #[test]
    fn after_a_restart_the_holder_counts_from_the_witness_start() {
        let (a, b) = (Uuid::new_v4(), Uuid::new_v4());
        let started = Instant::now();
        let lease = held_by_a(a, StandbyDb::Synchronous);
        assert_eq!(
            judge_claim(
                &lease,
                None,
                started,
                started + Duration::from_secs(4),
                b,
                "b",
                TTL,
                started
            ),
            Verdict::Refused("held")
        );
        assert_eq!(
            judge_claim(&lease, None, started, started + TTL, b, "b", TTL, started),
            Verdict::Granted { taken: true }
        );
    }

    #[test]
    fn after_a_restart_the_holders_longer_lease_is_waited_whatever_the_claim_says() {
        let (a, b) = (Uuid::new_v4(), Uuid::new_v4());
        let started = Instant::now();
        let lease = PairLease {
            holder_ttl: Some(TTL * 4),
            ..held_by_a(a, StandbyDb::Synchronous)
        };
        let claim =
            |at, epoch, host| judge_claim(&lease, None, started, at, epoch, host, TTL, started);
        assert_eq!(
            claim(started + TTL * 2, b, "b"),
            Verdict::Refused("held"),
            "the claimant's shorter lease is not the holder's"
        );
        assert_eq!(
            claim(started + TTL * 4, b, "b"),
            Verdict::Refused("lease_length_differs"),
            "the other host counted its silence on a shorter lease"
        );
        assert_eq!(
            claim(started + TTL * 4, Uuid::new_v4(), "a"),
            Verdict::Granted { taken: true },
            "the holder's own host takes it back"
        );
    }

    #[test]
    fn a_lease_length_that_differs_does_not_block_a_released_lease() {
        let a = Uuid::new_v4();
        let now = Instant::now();
        let released = PairLease {
            holder_epoch: None,
            holder_ttl: Some(TTL * 4),
            ..held_by_a(a, StandbyDb::Synchronous)
        };
        assert_eq!(
            judge_claim(&released, None, now, now, Uuid::new_v4(), "b", TTL, now),
            Verdict::Granted { taken: true }
        );
    }

    #[test]
    fn a_released_lease_passes_at_once_with_the_same_rule_for_the_standby() {
        let (a, b) = (Uuid::new_v4(), Uuid::new_v4());
        let now = Instant::now();
        let released = |standby_db| PairLease {
            holder_epoch: None,
            ..held_by_a(a, standby_db)
        };
        assert_eq!(
            judge_claim(
                &released(StandbyDb::Synchronous),
                None,
                now,
                now,
                b,
                "b",
                TTL,
                now
            ),
            Verdict::Granted { taken: true }
        );
        assert_eq!(
            judge_claim(
                &released(StandbyDb::Behind),
                None,
                now,
                now,
                b,
                "b",
                TTL,
                now
            ),
            Verdict::Refused("standby_behind")
        );
    }

    #[test]
    fn only_the_holder_renews() {
        let (a, b) = (Uuid::new_v4(), Uuid::new_v4());
        let lease = held_by_a(a, StandbyDb::Synchronous);
        assert_eq!(
            judge_renewal(&lease, a, "a"),
            Verdict::Granted { taken: false }
        );
        assert_eq!(
            judge_renewal(&lease, b, "b"),
            Verdict::Refused("not_holder")
        );
        assert_eq!(
            judge_renewal(&lease, a, "c"),
            Verdict::Refused("not_a_member")
        );
    }

    fn own(role: pb::DbRole, timeline: u32, promoted: bool) -> pb::OwnDb {
        pb::OwnDb {
            role: role as i32,
            timeline,
            promoted,
        }
    }

    #[test]
    fn a_lease_is_explained_by_its_own_promotion_or_by_taking_back_its_own_primary() {
        let promoted = own(pb::DbRole::Primary, 2, true);
        let already = own(pb::DbRole::Primary, 2, false);
        let standby = own(pb::DbRole::Standby, 0, false);
        let fresh = LeaseDb::Pending { retaken: false };
        assert_eq!(
            settle_lease_db(fresh, Some(&promoted)),
            LeaseDb::Explained { timeline: 2 }
        );
        assert_eq!(
            settle_lease_db(LeaseDb::Pending { retaken: true }, Some(&already)),
            LeaseDb::Explained { timeline: 2 },
            "the host that held it last took back its own primary"
        );
        assert_eq!(
            settle_lease_db(fresh, Some(&already)),
            LeaseDb::Unexplained { timeline: 2 },
            "a primary it did not hold and did not promote"
        );
        assert_eq!(
            settle_lease_db(fresh, Some(&standby)),
            fresh,
            "not promoted yet"
        );
        assert_eq!(settle_lease_db(fresh, None), fresh);
        let settled = LeaseDb::Explained { timeline: 2 };
        assert_eq!(
            settle_lease_db(settled, Some(&already)),
            settled,
            "only a pending lease is settled"
        );
    }

    #[test]
    fn only_a_primary_behind_an_explained_lease_is_the_old_one() {
        let explained = LeaseDb::Explained { timeline: 2 };
        let behind = own(pb::DbRole::Primary, 1, false);
        assert_eq!(
            judge_other(explained, Some(&behind)),
            OtherDb::OldPrimary { from: 1, to: 2 }
        );
        assert_eq!(
            judge_other(explained, Some(&own(pb::DbRole::Primary, 2, false))),
            OtherDb::Diverged { timeline: 2 },
            "both primaries on one timeline"
        );
        assert_eq!(
            judge_other(LeaseDb::Unexplained { timeline: 2 }, Some(&behind)),
            OtherDb::Diverged { timeline: 1 },
            "never rewound onto a database promoted by something else"
        );
        assert_eq!(
            judge_other(LeaseDb::Pending { retaken: false }, Some(&behind)),
            OtherDb::Fine,
            "the holder has not said which timeline it writes on"
        );
        assert_eq!(
            judge_other(explained, Some(&own(pb::DbRole::Standby, 0, false))),
            OtherDb::Fine
        );
        assert_eq!(judge_other(explained, None), OtherDb::Fine);
    }
}
