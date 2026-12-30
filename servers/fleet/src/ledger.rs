//! The fleet's order ledger: the `ledger` schema of its own `TimescaleDB`.
//!
//! An order is accepted only once it is written here, and it is the only copy
//! of every order the fleet took. The Solution database is never used for it,
//! so a stopped Solution does not stop order intake. See ADR-077.

use std::borrow::Cow;
use std::collections::HashMap;
use std::str::FromStr as _;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use probe_host_interface::{HostOrder, HostWithdrawal};
use sqlx::PgPool;
use sqlx::migrate::{MigrateError, Migrator};
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use uuid::Uuid;

use crate::order_retention_config::OrderRetentionConfig;
use crate::replication::LeaselessList;
use crate::robot_counters::{
    CountersBacklog, CountersKept, KeptCounters, ROW_CAP, backlog_from_counts,
};

/// Embedded ledger migrations (`migrations/`).
///
/// `sqlx::migrate!` validates the directory at compile time, so a malformed
/// migration is a build error rather than a boot failure. Its bookkeeping table
/// `_sqlx_migrations` lands in the connection's default schema, not `ledger`.
///
/// Migrations this build does not have are ignored: a fleet one version back
/// runs on a ledger a newer one migrated (ADR-077 Amendment 1). Whether it can
/// read that ledger is [`Ledger::compat`]'s question.
pub static MIGRATOR: Migrator = {
    let mut migrator = sqlx::migrate!("./migrations");
    migrator.ignore_missing = true;
    migrator
};

/// The newest migration this build has: what it can read up to.
#[must_use]
pub fn reads_up_to() -> i64 {
    MIGRATOR.iter().map(|m| m.version).max().unwrap_or(0)
}

/// Whether `error` is the database saying a column or table this build asks for
/// is not there: the ledger was migrated by a build older than this one needs.
#[must_use]
pub fn schema_too_old(error: &sqlx::Error) -> bool {
    const UNDEFINED_COLUMN: &str = "42703";
    const UNDEFINED_TABLE: &str = "42P01";
    error
        .as_database_error()
        .and_then(sqlx::error::DatabaseError::code)
        .is_some_and(|code| code == UNDEFINED_COLUMN || code == UNDEFINED_TABLE)
}

/// Whether `error` is the database refusing a write because it takes none: a hot
/// standby, or a database set read-only.
#[must_use]
pub fn read_only(error: &sqlx::Error) -> bool {
    const READ_ONLY_TRANSACTION: &str = "25006";
    error
        .as_database_error()
        .and_then(sqlx::error::DatabaseError::code)
        .is_some_and(|code| code == READ_ONLY_TRANSACTION)
}

/// Whether this build can read a ledger.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Compat {
    /// It can.
    Readable,
    /// The ledger needs a build that has migration `needs`; this one reads up to `reads`.
    TooOld {
        /// The migration a reader must have.
        needs: i64,
        /// The newest migration this build has.
        reads: i64,
    },
}

/// Upper bound on ledger connections.
const MAX_CONNECTIONS: u32 = 5;

/// How long a caller waits for a connection, the first one at boot included.
/// Kept short: a fleet whose ledger is down must say so promptly, not hang.
const ACQUIRE_TIMEOUT: Duration = Duration::from_secs(5);

/// First retry delay when the ledger could not be reached.
const RECONNECT_MIN: Duration = Duration::from_secs(1);
/// Retry delay ceiling.
const RECONNECT_MAX: Duration = Duration::from_secs(30);

/// How long a finished order stays in the ledger, in days, unless the site
/// sets its own. See [`OrderRetentionConfig`].
pub const DEFAULT_RETENTION_DAYS: u32 = crate::order_retention_config::DEFAULT_DAYS;

/// Keep connecting to `url` in the background until it succeeds. The returned
/// receiver holds the ledger from then on; feed it to [`Intake::Connecting`].
///
/// Failed attempts log at debug level only: the caller has already announced
/// the ledger as unavailable, and a connection is the next thing worth saying.
/// Must be called inside a Tokio runtime.
#[must_use]
pub fn connect_in_background(url: String) -> tokio::sync::watch::Receiver<Option<Ledger>> {
    connect_in_background_retaining(url, Arc::default(), None)
}

/// [`connect_in_background`] for a ledger keeping finished orders as `retention`
/// says, with `list` settled first as [`Ledger::connect_in_step`] does.
#[must_use]
pub fn connect_in_background_retaining(
    url: String,
    retention: Arc<OrderRetentionConfig>,
    list: Option<LeaselessList<'static>>,
) -> tokio::sync::watch::Receiver<Option<Ledger>> {
    let (tx, rx) = tokio::sync::watch::channel(None);
    tokio::spawn(async move {
        let mut delay = RECONNECT_MIN;
        loop {
            tokio::time::sleep(delay).await;
            if tx.is_closed() {
                return;
            }
            match Ledger::connect_in_step(&url, list).await {
                Ok(ledger) => {
                    let ledger = ledger.with_retention(Arc::clone(&retention));
                    tracing::info!("order ledger: connected at {}", describe_url(&url));
                    let _ = tx.send(Some(ledger));
                    return;
                }
                Err(e) => {
                    tracing::debug!("order ledger: still unreachable: {e}");
                    delay = (delay * 2).min(RECONNECT_MAX);
                }
            }
        }
    });
    rx
}

/// Why the ledger could not be opened.
#[derive(Debug, thiserror::Error)]
pub enum LedgerError {
    /// The URL does not parse or the database cannot be reached.
    #[error("connect: {0}")]
    Connect(#[from] sqlx::Error),
    /// A migration failed to apply.
    #[error("migrate: {0}")]
    Migrate(#[from] MigrateError),
    /// The database's synchronous list could not be settled.
    #[error("synchronous standby list: {0}")]
    SyncList(String),
}

/// A connected, migrated order ledger.
#[derive(Debug, Clone)]
pub struct Ledger {
    pool: PgPool,
    /// How long a finished order is kept and answered for, shared by every clone.
    retention: Arc<OrderRetentionConfig>,
    /// Whether it takes writes now, shared by every clone.
    health: Arc<LedgerHealth>,
    /// The run whose lease an order or a withdrawal is written under, for a
    /// pair that shares this ledger. See [`Ledger::fenced_by`].
    fence: Option<Uuid>,
}

/// Why a fenced write was refused: the lease is no longer this run's. Stable:
/// the order is answered unavailable and the upstream sends it to the other fleet.
pub const NOT_THE_HOLDER: &str = "this run no longer holds the active lease";

/// The condition of a single statement that is to do nothing under another run's lease, given
/// the number of the parameter that carries [`Ledger::fence`].
macro_rules! under_lease {
    ($fence:literal) => {
        concat!(
            "($",
            $fence,
            "::uuid IS NULL OR EXISTS (SELECT 1 FROM ledger.fleet_lease \
              WHERE id = 1 AND holder = $",
            $fence,
            " AND NOT released))"
        )
    };
}
pub(crate) use under_lease;

/// Whether `error` is a fenced write refused as the lease is no longer this run's, not a
/// ledger that failed: trying it again never works.
#[must_use]
pub fn not_the_holder(error: &sqlx::Error) -> bool {
    matches!(error, sqlx::Error::Protocol(why) if why == NOT_THE_HOLDER)
}

/// How long the database waits for the next word of a fenced write before it ends the
/// write's transaction, as `idle_in_transaction_session_timeout` takes it.
///
/// A run that freezes in the middle of one would otherwise keep every row it touched, the
/// lease row among them, until its connection is found dead, and the new holder would wait
/// for them that long. Shorter than the shortest lease, so they are free by the time the
/// lease passes on. A live run says its next word at once.
const FENCED_IDLE: &str = "2s";

/// How often [`Ledger::spawn_check`] asks the database whether it answers.
pub const HEALTH_CHECK: Duration = Duration::from_secs(5);

/// The options every ledger pool is built with.
///
/// A connection goes back to the pool only once it answers within
/// [`HEALTH_CHECK`]; one that does not is closed instead. A query cut off by
/// its deadline drops a connection still waiting on the database, and the
/// pool's own test on return waits with no deadline, which would hold that
/// connection's place in the pool for as long as the database stays silent.
///
/// One round trip stays unbounded: after this check answers, the pool pings
/// once more on its own, and no option bounds that ping. A database, or a path
/// to it, that goes silent in that instant keeps the connection's place until
/// it answers again or the OS gives up retransmitting (about 15 minutes with
/// Linux defaults, `net.ipv4.tcp_retries2`). The other connections carry the
/// ledger meanwhile; with every place held, writes fail and intake refuses.
#[must_use]
pub fn pool_options() -> PgPoolOptions {
    PgPoolOptions::new()
        .max_connections(MAX_CONNECTIONS)
        .acquire_timeout(ACQUIRE_TIMEOUT)
        .after_release(|conn, _| {
            Box::pin(async move {
                use sqlx::Connection as _;
                match tokio::time::timeout(HEALTH_CHECK, conn.ping()).await {
                    Ok(answer) => answer.map(|()| true),
                    Err(_) => Err(sqlx::Error::Io(std::io::Error::new(
                        std::io::ErrorKind::TimedOut,
                        format!("no answer on return to the pool within {HEALTH_CHECK:?}"),
                    ))),
                }
            })
        })
}

/// Whether the ledger takes writes right now, shared by every clone of a
/// [`Ledger`]: intake reads it to refuse at once rather than wait out the
/// acquire timeout on every order, and the tick raises the alarm from it.
///
/// Down = the order writer's last write failed, or the last check found the
/// database not answering. Each source clears its own flag once it gets through.
#[derive(Debug, Default)]
pub struct LedgerHealth {
    writer_failing: AtomicBool,
    check_failing: AtomicBool,
}

impl LedgerHealth {
    /// Whether the ledger is not taking writes.
    #[must_use]
    pub fn is_down(&self) -> bool {
        self.writer_failing.load(Ordering::Relaxed) || self.check_failing.load(Ordering::Relaxed)
    }

    /// The order writer failed a write (`true`) or wrote again (`false`).
    pub fn writer_failing(&self, failing: bool) {
        self.writer_failing.store(failing, Ordering::Relaxed);
    }

    /// The last check found the database not answering (`true`) or answering.
    pub fn check_failing(&self, failing: bool) {
        self.check_failing.store(failing, Ordering::Relaxed);
    }
}

impl Ledger {
    /// Connects to `url` and applies pending migrations.
    ///
    /// # Errors
    ///
    /// [`LedgerError::Connect`] when the database is unreachable within the
    /// acquire timeout, [`LedgerError::Migrate`] when a migration fails.
    pub async fn connect(url: &str) -> Result<Self, LedgerError> {
        let pool = pool_options().connect(url).await?;
        MIGRATOR.run(&pool).await?;
        Ok(Self::from_pool(pool))
    }

    /// [`Ledger::connect`] for a fleet that holds no lease: its database's synchronous
    /// list, when it has one to settle, is settled between reaching the database and the
    /// first migration. A list naming a standby that is gone holds every commit with no
    /// deadline, the migration's and the run record's included, and the fleet has opened
    /// none of its surfaces yet.
    ///
    /// # Errors
    ///
    /// Those of [`Ledger::connect`], and [`LedgerError::SyncList`] when the list could not
    /// be settled: nothing was committed, and the caller tries again as for a database it
    /// could not reach.
    pub async fn connect_in_step(
        url: &str,
        list: Option<LeaselessList<'_>>,
    ) -> Result<Self, LedgerError> {
        let Some(list) = list else {
            return Self::connect(url).await;
        };
        let ledger = Self::reach(url).await?;
        list.before_first_commit(&ledger)
            .await
            .map_err(LedgerError::SyncList)?;
        ledger.migrate().await?;
        Ok(ledger)
    }

    /// Reaches `url` without migrating: a standby must not change the schema
    /// under the active fleet. See [`Ledger::migrate`].
    ///
    /// # Errors
    ///
    /// The database is unreachable within the acquire timeout.
    pub async fn reach(url: &str) -> Result<Self, sqlx::Error> {
        let pool = pool_options().connect(url).await?;
        Ok(Self::from_pool(pool))
    }

    /// Applies pending migrations: done by the fleet that holds the lease, or
    /// on a ledger nobody has migrated yet.
    ///
    /// # Errors
    ///
    /// A migration failed to apply.
    pub async fn migrate(&self) -> Result<(), MigrateError> {
        MIGRATOR.run(&self.pool).await
    }

    /// Whether no fleet has migrated this ledger yet: it has no lease table.
    ///
    /// # Errors
    ///
    /// Any database error.
    pub async fn is_blank(&self) -> Result<bool, sqlx::Error> {
        sqlx::query_scalar("SELECT to_regclass('ledger.fleet_lease') IS NULL")
            .fetch_one(&self.pool)
            .await
    }

    /// Promote this database when it is a standby: the fleet of a replicated pair
    /// that took the lease writes its own database (ADR-081 D9). `true`
    /// when it was promoted.
    ///
    /// # Errors
    ///
    /// Any database error, or a promotion that did not finish within 60 s.
    pub async fn promote_if_standby(&self) -> Result<bool, sqlx::Error> {
        let standby: bool = sqlx::query_scalar("SELECT pg_is_in_recovery()")
            .fetch_one(self.pool())
            .await?;
        if !standby {
            return Ok(false);
        }
        let promoted: bool = sqlx::query_scalar("SELECT pg_promote(true, 60)")
            .fetch_one(self.pool())
            .await?;
        if promoted {
            Ok(true)
        } else {
            Err(sqlx::Error::Protocol(
                "pg_promote did not finish within 60 s".to_owned(),
            ))
        }
    }

    /// Record that the upstream asked to withdraw its order `external_id` from
    /// `host_system`, before the request is acknowledged: one answered before a
    /// restart still stands after it (see [`Self::pending_withdrawals`]).
    ///
    /// `message_id` is the request's envelope id. A request whose id this order
    /// already has a withdrawal under is the same request sent again after its
    /// answer was lost: it is [`Withdrawal::Repeated`] and adds nothing, so it
    /// cannot end a hold the first one put on the order. An empty id cannot be
    /// told from a new request and is always recorded.
    ///
    /// # Errors
    ///
    /// Any database error, or [`NOT_THE_HOLDER`] on a fenced ledger whose lease
    /// is another run's; the caller answers "unavailable".
    pub async fn record_withdrawal(
        &self,
        host_system: &str,
        external_id: &str,
        message_id: &str,
    ) -> Result<Withdrawal, sqlx::Error> {
        let mut tx = self.begin_fenced().await?;
        // Locked so two copies of one request arriving together are judged one
        // after the other.
        let open: Option<(Uuid,)> = sqlx::query_as(
            "SELECT order_id FROM ledger.orders \
              WHERE host_system = $1 AND external_id = $2 \
                AND finished_at IS NULL AND state <> 'rejected' \
              FOR UPDATE",
        )
        .bind(host_system)
        .bind(external_id)
        .fetch_optional(&mut *tx)
        .await?;
        let Some((order_id,)) = open else {
            self.commit_fenced(tx).await?;
            return Ok(Withdrawal::NothingOpen);
        };
        if !message_id.is_empty() {
            let first: Option<(bool,)> = sqlx::query_as(&format!(
                "SELECT NOT ({ANSWERED}) \
                   FROM ledger.order_events c JOIN ledger.orders o ON o.order_id = c.order_id \
                  WHERE c.order_id = $4 AND c.kind = $5 AND c.body->>'message_id' = $3 \
                  ORDER BY c.seq LIMIT 1",
            ))
            .bind(EVENT_ORDER_STATUS)
            .bind(HELD_FOR_WITHDRAWAL)
            .bind(message_id)
            .bind(order_id)
            .bind(EVENT_CANCEL_REQUESTED)
            .fetch_optional(&mut *tx)
            .await?;
            if let Some((pending,)) = first {
                self.commit_fenced(tx).await?;
                return Ok(Withdrawal::Repeated { pending });
            }
        }
        sqlx::query(
            "INSERT INTO ledger.order_events (order_id, kind, body, upstream_sent_at) \
             VALUES ($1, $2, \
                     jsonb_strip_nulls(jsonb_build_object('external_id', $3::text, \
                                                          'message_id', NULLIF($4, ''))), \
                     now())",
        )
        .bind(order_id)
        .bind(EVENT_CANCEL_REQUESTED)
        .bind(external_id)
        .bind(message_id)
        .execute(&mut *tx)
        .await?;
        self.commit_fenced(tx).await?;
        Ok(Withdrawal::Recorded)
    }

    /// Whether the order `key` names is unfinished, taken in by a tick or not;
    /// `None` for one the ledger does not hold. An upstream's order is looked for
    /// among those of `host_system`, an unfinished one before those that ended.
    ///
    /// # Errors
    ///
    /// Any database error.
    pub async fn order_is_open(
        &self,
        host_system: &str,
        key: &crate::fleet_core::OrderKey,
    ) -> Result<Option<bool>, sqlx::Error> {
        let (id, external_id) = match key {
            crate::fleet_core::OrderKey::Id(id) => (Some(id), None),
            crate::fleet_core::OrderKey::External { external_id, .. } => (None, Some(external_id)),
        };
        sqlx::query_scalar(
            "SELECT finished_at IS NULL FROM ledger.orders \
              WHERE order_id = $1 OR (host_system = $2 AND external_id = $3) \
              ORDER BY finished_at IS NULL DESC LIMIT 1",
        )
        .bind(id)
        .bind(host_system)
        .bind(external_id)
        .fetch_optional(&self.pool)
        .await
    }

    /// The upstream's requests to withdraw `host_system`'s unfinished orders
    /// that no tick has judged, oldest first: none of those carried out, and
    /// none of those refused (see `ANSWERED`). A restore hands them to the
    /// tick. One carried out is not asked again, as for an order it put on hold
    /// that would end the hold a person is to settle; nor is one refused, as by
    /// now the robot may have put the payload down, and the order would end
    /// though the upstream was told that it goes on.
    ///
    /// # Errors
    ///
    /// Any database error.
    pub async fn pending_withdrawals(
        &self,
        host_system: &str,
    ) -> Result<Vec<HostWithdrawal>, sqlx::Error> {
        let rows: Vec<(String, Option<String>)> = sqlx::query_as(&format!(
            "SELECT o.external_id, c.body->>'message_id' FROM ledger.orders o \
               JOIN ledger.order_events c ON c.order_id = o.order_id AND c.kind = $4 \
              WHERE o.host_system = $3 AND o.finished_at IS NULL AND NOT ({ANSWERED}) \
              ORDER BY c.seq",
        ))
        .bind(EVENT_ORDER_STATUS)
        .bind(HELD_FOR_WITHDRAWAL)
        .bind(host_system)
        .bind(EVENT_CANCEL_REQUESTED)
        .fetch_all(&self.pool)
        .await?;
        let request = |(order, message): (_, Option<String>)| {
            HostWithdrawal::new(order, message.unwrap_or_default())
        };
        Ok(rows.into_iter().map(request).collect())
    }

    /// The robots whose last robot payload row leaves them carrying a payload.
    /// See ADR-035 Amendment 2.
    ///
    /// # Errors
    ///
    /// Any database error.
    pub async fn laden_robots(&self) -> Result<Vec<Uuid>, sqlx::Error> {
        sqlx::query_scalar(
            "SELECT robot_id FROM (SELECT DISTINCT ON (robot_id) robot_id, aboard                                     FROM ledger.robot_payload                                    ORDER BY robot_id, id DESC) latest               WHERE aboard ORDER BY robot_id",
        )
        .fetch_all(&self.pool)
        .await
    }

    /// Every row of what the fleet decided about its robots that no robot
    /// report brings back, by robot and kind. See ADR-051.
    ///
    /// # Errors
    ///
    /// Any database error.
    pub async fn fleet_state(&self) -> Result<Vec<crate::persist::FleetStateRow>, sqlx::Error> {
        let rows: Vec<(Uuid, String, serde_json::Value)> = sqlx::query_as(
            "SELECT robot_id, kind, body FROM ledger.fleet_state ORDER BY robot_id, kind",
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|(robot_id, kind, body)| crate::persist::FleetStateRow {
                robot_id,
                kind,
                body,
            })
            .collect())
    }

    /// The robots whose last robot payload row is a person saying nothing is
    /// aboard. See ADR-099.
    ///
    /// # Errors
    ///
    /// Any database error.
    pub async fn confirmed_empty_robots(&self) -> Result<Vec<Uuid>, sqlx::Error> {
        sqlx::query_scalar(
            "SELECT robot_id FROM (SELECT DISTINCT ON (robot_id) robot_id, aboard, actor_sub \
                                     FROM ledger.robot_payload \
                                    ORDER BY robot_id, id DESC) latest \
              WHERE NOT aboard AND actor_sub IS NOT NULL ORDER BY robot_id",
        )
        .fetch_all(&self.pool)
        .await
    }

    /// The tasks of orders that finished within `within`, newest first, at most
    /// `limit`: work a robot may still be on after a restart, to be told to
    /// stop rather than taken for a stranger. A task that took another's place brings that
    /// one's id too: a robot out of reach may never have heard that it was replaced.
    ///
    /// # Errors
    ///
    /// Any database error.
    pub async fn recently_ended_tasks(
        &self,
        within: std::time::Duration,
        limit: i64,
    ) -> Result<Vec<Uuid>, sqlx::Error> {
        let ids: Vec<String> = sqlx::query_scalar(
            "SELECT named.id FROM ledger.orders o \
                    CROSS JOIN LATERAL jsonb_array_elements(o.missions) m \
                    CROSS JOIN LATERAL jsonb_array_elements(m->'dag'->'tasks') t \
                    CROSS JOIN LATERAL ( \
                        SELECT t->>'id' UNION ALL \
                        SELECT jsonb_array_elements_text(t->'instead_of')) named(id) \
              WHERE o.finished_at > now() - make_interval(secs => $1) \
              ORDER BY o.finished_at DESC \
              LIMIT $2",
        )
        .bind(within.as_secs_f64())
        .bind(limit)
        .fetch_all(&self.pool)
        .await?;
        Ok(ids.iter().filter_map(|id| id.parse().ok()).collect())
    }

    /// Whether this build can read the ledger.
    ///
    /// # Errors
    ///
    /// Any database error.
    pub async fn compat(&self) -> Result<Compat, sqlx::Error> {
        let needs: i64 = sqlx::query_scalar("SELECT min_reader FROM ledger.compat WHERE id = 1")
            .fetch_one(&self.pool)
            .await?;
        let reads = reads_up_to();
        Ok(if needs > reads {
            Compat::TooOld { needs, reads }
        } else {
            Compat::Readable
        })
    }

    /// A ledger over a pool whose database is already migrated.
    #[must_use]
    pub fn from_pool(pool: PgPool) -> Self {
        Self {
            pool,
            retention: Arc::default(),
            health: Arc::default(),
            fence: None,
        }
    }

    /// Whether it takes writes now.
    #[must_use]
    pub fn health(&self) -> &LedgerHealth {
        &self.health
    }

    /// Ask the database every [`HEALTH_CHECK`] whether it answers, so a fleet
    /// with nothing to write still learns it is gone.
    ///
    /// Each check, borrowing a connection and the query both, must finish within
    /// [`HEALTH_CHECK`]: the acquire timeout bounds only the borrowing, and a
    /// database that keeps the connection open but stops answering would
    /// otherwise hold the check, and the healthy reading, for good.
    ///
    /// Must be called inside a Tokio runtime; runs for as long as the process.
    pub fn spawn_check(&self) {
        let ledger = self.clone();
        tokio::spawn(async move {
            loop {
                let answer = match tokio::time::timeout(
                    HEALTH_CHECK,
                    sqlx::query("SELECT 1").execute(&ledger.pool),
                )
                .await
                {
                    Ok(answer) => answer.map(drop).map_err(|e| e.to_string()),
                    Err(_) => Err(format!("no answer within {HEALTH_CHECK:?}")),
                };
                let failing = answer.is_err();
                if failing != ledger.health.check_failing.load(Ordering::Relaxed) {
                    if let Err(e) = &answer {
                        tracing::warn!("order ledger: the database does not answer: {e}");
                    } else {
                        tracing::info!("order ledger: the database answers again");
                    }
                }
                ledger.health.check_failing(failing);
                tokio::time::sleep(HEALTH_CHECK).await;
            }
        });
    }

    /// Keep finished orders for `days` (at least 1) instead of the default.
    #[must_use]
    pub fn with_retention_days(self, days: u32) -> Self {
        let retention = OrderRetentionConfig::default();
        retention.set_host_days(days);
        self.with_retention(Arc::new(retention))
    }

    /// Keep finished orders for as long as `retention` says, now and as it
    /// changes.
    #[must_use]
    pub fn with_retention(mut self, retention: Arc<OrderRetentionConfig>) -> Self {
        self.retention = retention;
        self
    }

    /// How long finished orders are kept.
    #[must_use]
    pub fn retention(&self) -> &OrderRetentionConfig {
        &self.retention
    }

    /// Write what a restart reads back under `holder`'s lease: the write's
    /// transaction takes the lease row with a shared lock and is refused with
    /// [`NOT_THE_HOLDER`] when the lease is another run's.
    ///
    /// For a pair that shares this ledger, whose lease is a row in it. A run
    /// that stopped past its lease — its process frozen, its host paused or
    /// asleep, its monotonic clock with it — believes it holds the lease until
    /// its next renewal is refused. An order it acknowledged meanwhile would
    /// sit in a ledger the new active fleet has already restored, run by no one,
    /// and what it still held to write would put older rows over the new fleet's.
    /// The shared lock makes the new holder's taking of the row wait for that
    /// commit, so its restore sees every order acknowledged before it. A pair
    /// with a database each is fenced by synchronous replication instead: the
    /// old primary's commit waits on a standby that was promoted. See ADR-081.
    #[must_use]
    pub fn fenced_by(mut self, holder: Uuid) -> Self {
        self.fence = Some(holder);
        self
    }

    /// The run whose lease this ledger's writes are under, for [`under_lease`].
    pub(crate) fn fence(&self) -> Option<Uuid> {
        self.fence
    }

    /// In `tx`, hold the lease row until the transaction ends, or refuse when
    /// the ledger is fenced and the lease is not the fence's.
    async fn hold_fence(&self, tx: &mut sqlx::PgConnection) -> Result<(), sqlx::Error> {
        self.ask_fence(
            tx,
            "SELECT set_config('idle_in_transaction_session_timeout', $2, true) \
               FROM ledger.fleet_lease \
              WHERE id = 1 AND holder = $1 AND NOT released \
                FOR SHARE",
        )
        .await
    }

    /// Runs `statement`, which bounds `tx` by [`FENCED_IDLE`] on the lease row of the
    /// fence's run, and refuses when it finds none.
    async fn ask_fence(
        &self,
        tx: &mut sqlx::PgConnection,
        statement: &'static str,
    ) -> Result<(), sqlx::Error> {
        let Some(holder) = self.fence else {
            return Ok(());
        };
        let held: Option<(String,)> = sqlx::query_as(statement)
            .bind(holder)
            .bind(FENCED_IDLE)
            .fetch_optional(&mut *tx)
            .await?;
        held.map(drop)
            .ok_or_else(|| sqlx::Error::Protocol(NOT_THE_HOLDER.to_owned()))
    }

    /// Begin a write of what a restart reads back, to be ended with
    /// [`commit_fenced`](Self::commit_fenced). On a fenced ledger whose lease is another
    /// run's it is refused here, before it takes a row the new holder may be writing.
    pub(crate) async fn begin_fenced(
        &self,
    ) -> Result<sqlx::Transaction<'static, sqlx::Postgres>, sqlx::Error> {
        let mut tx = self.pool.begin().await?;
        self.ask_fence(
            &mut tx,
            "SELECT set_config('idle_in_transaction_session_timeout', $2, true) \
               FROM ledger.fleet_lease \
              WHERE id = 1 AND holder = $1 AND NOT released",
        )
        .await?;
        Ok(tx)
    }

    /// Commit `tx` if the lease is still the fence's, and nothing of it otherwise.
    ///
    /// The lease row is held from here to the commit alone: held for the whole of a long
    /// batch, it would keep the lease's own renewal waiting until the lease ran out.
    pub(crate) async fn commit_fenced(
        &self,
        mut tx: sqlx::Transaction<'static, sqlx::Postgres>,
    ) -> Result<(), sqlx::Error> {
        self.hold_fence(&mut tx).await?;
        tx.commit().await
    }

    /// Marks the events `seqs` as sent to the upstream, so no restart sends them again.
    /// On a fenced ledger whose lease is another run's it marks none: which of them the
    /// upstream is still owed is the new holder's to say.
    pub(crate) async fn mark_sent(&self, seqs: &[i64]) -> Result<(), sqlx::Error> {
        sqlx::query(concat!(
            "UPDATE ledger.order_events SET upstream_sent_at = now() \
              WHERE seq = ANY($1) AND ",
            under_lease!(2)
        ))
        .bind(seqs)
        .bind(self.fence)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// Days a finished order is kept and answered for.
    #[must_use]
    pub fn retention_days(&self) -> u32 {
        self.retention.days()
    }

    /// The retention period as the `make_interval` days argument.
    #[must_use]
    pub(crate) fn retention_arg(&self) -> i32 {
        i32::try_from(self.retention_days()).unwrap_or(i32::MAX)
    }

    /// The connection pool.
    #[must_use]
    pub fn pool(&self) -> &PgPool {
        &self.pool
    }
}

/// How order intake stands with the ledger.
///
/// Every intake path is handed one of these, so an intake without a ledger is
/// a choice someone spelled out, never a default someone forgot.
#[derive(Debug, Clone)]
pub enum Intake {
    /// Write the order, then accept it (ADR-077).
    Ledger(Ledger),
    /// Accept without writing: the order lives in memory only. Development and
    /// tests (`FLEET_LEDGER=off`), never a production default.
    Volatile,
    /// No ledger: refuse every order so the upstream keeps it and resends.
    Unavailable,
    /// A ledger is configured but not reached yet: refuse like
    /// [`Intake::Unavailable`] until the receiver holds one, then write like
    /// [`Intake::Ledger`] (ADR-077 ⑦).
    Connecting(tokio::sync::watch::Receiver<Option<Ledger>>),
}

impl Intake {
    /// Where intake stands right now: `Connecting` resolves to `Ledger` once
    /// connected and to `Unavailable` until then.
    #[must_use]
    pub fn current(&self) -> Self {
        match self {
            Self::Connecting(ledger) => ledger
                .borrow()
                .clone()
                .map_or(Self::Unavailable, Self::Ledger),
            other => other.clone(),
        }
    }
}

/// What recording an order came to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Admission {
    /// Written now under this id; the caller hands the order to the tick.
    Recorded(Uuid),
    /// The same order is already held under this id: answer as the first time.
    ///
    /// An order not finished yet is handed on again: the first hand-on may not
    /// have happened, when the call that wrote it ended between the commit and
    /// the hand-on, and the tick takes a ledger id it holds only once. A
    /// finished one is never handed on again: it would run twice.
    Resubmitted {
        /// The id the order is held under.
        order_id: Uuid,
        /// The order has not reached a final state.
        open: bool,
    },
    /// The external id already names an order with different content, held in
    /// any state but `rejected` until retention frees the id. Only this
    /// submission is refused; the held order is untouched.
    Conflict,
}

/// What [`Ledger::record_withdrawal`] made of a withdrawal request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Withdrawal {
    /// Written now; the caller hands the withdrawal to the tick.
    Recorded,
    /// The same request is already written: answer as the first time.
    Repeated {
        /// No tick has carried it out yet, so it may not have reached one: the
        /// call that wrote it can have ended before handing it on. The caller
        /// hands it on again, once per request within a run.
        pending: bool,
    },
    /// No unfinished order has that id: there is nothing to withdraw.
    NothingOpen,
}

/// Orders that ended alike: one cell of [`Ledger::ending_tally`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EndingCount {
    /// Final state (`completed`, `failed`, `cancelled`, …).
    pub state: String,
    /// Why it ended; `None` for a plain completion.
    pub end_reason: Option<String>,
    /// Before or after assignment, for a cancelled order.
    pub cancel_kind: Option<String>,
    /// Where the payload was: the `kind` of its location.
    pub payload: Option<String>,
    /// How many orders.
    pub orders: i64,
}

/// People's acts on held orders alike: one cell of [`Ledger::ending_tally`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActCount {
    /// The event kind ([`EVENT_PAYLOAD_RESUMED`], …).
    pub kind: String,
    /// What held the order.
    pub cause: Option<String>,
    /// How many acts.
    pub acts: i64,
}

/// Who placed an order through an authenticated surface (the console's JWT).
#[derive(Debug, Clone)]
pub struct Actor {
    /// Token subject.
    pub sub: String,
    /// Token role.
    pub role: String,
}

/// `OrderStatus` event kind: one report to the upstream, the outbox row.
pub const EVENT_ORDER_STATUS: &str = "OrderStatus";
/// `OrderReceived` event kind: the order as submitted.
pub const EVENT_ORDER_RECEIVED: &str = "OrderReceived";

/// `CancelRequested` event kind: the upstream asked to withdraw the order.
/// Written before the request is acknowledged, as delivered: it is not a
/// status for the upstream.
pub const EVENT_CANCEL_REQUESTED: &str = "CancelRequested";

/// Matches an order's bindings when one of its missions is held because the
/// upstream withdrew it, or was so held and has gone on since, sent to another
/// place by a person (the redirect keeps the hold it left) or by the upstream
/// (`winding_up` does): the withdrawal was carried out either way.
///
/// A hold that ends the order as withdrawn counts too, whatever stopped the
/// mission: a redirect stopped again on its way is held anew for the failed
/// task, its redirect gone, and keeps the outcome of the withdrawal that first
/// held it. Read by its cause alone, that withdrawal would be asked again
/// after a restart and end the new hold without a person.
///
/// A hold for the upstream's cancel that ends the order as failed, or as that of a
/// payload not its own, is that of a withdrawal refused
/// ([`crate::payload_hold::Hold::waits_for_place`]), and so is one sent on from it. It
/// answers no request: the refusal's own status does, and one made since is
/// still to be judged.
const HELD_FOR_WITHDRAWAL: &str = r#"$ ? (exists (@.holds.* ? (@.cause == "upstream_cancel" && @.outcome.kind != "mission_failed" && @.outcome.kind != "payload_mismatch" || @.outcome.kind == "cancelled")) || exists (@.redirects.*.hold ? (@.cause == "upstream_cancel" && @.outcome.kind != "mission_failed" && @.outcome.kind != "payload_mismatch" || @.outcome.kind == "cancelled")) || exists (@.winding_up.* ? (@.cause == "upstream_cancel" && @.outcome.kind != "payload_mismatch" || @.withdrawn == true || @.outcome.kind == "cancelled")))"#;

/// SQL: whether a tick has judged the withdrawal request `c`, a
/// [`EVENT_CANCEL_REQUESTED`] event of the order `o`. `$1` is
/// [`EVENT_ORDER_STATUS`], `$2` is [`HELD_FOR_WITHDRAWAL`].
///
/// It was carried out when a status after it ends the order as the upstream's
/// cancel, or a mission is held for one, or was and has been sent on by a person
/// since. The hold says so by itself, as a site may keep holds from the upstream
/// (`ExceptionReport::Silent`) and then no status is written; a status that only
/// tells of a hold does not, as a refused withdrawal may hold the order too. A
/// second request taken in after the hold, and not carried out before a restart,
/// counts as carried out: the hold stays for a person, the safe side.
///
/// It was refused when a status after it answers it with a refusal, which names
/// the request. One with no message id is answered by any refusal of such a
/// request after it: they cannot be told apart.
const ANSWERED: &str = "EXISTS (SELECT 1 FROM ledger.order_events s \
     WHERE s.order_id = c.order_id AND s.kind = $1 AND s.seq > c.seq \
       AND (s.body->>'end_reason' = 'UpstreamCancel' AND s.body->>'state' IS DISTINCT FROM 'Exception' \
            OR s.body ? 'cancel_refusal' \
               AND s.body->'cancel_refusal'->>'message_id' \
                   IS NOT DISTINCT FROM c.body->>'message_id')) \
     OR COALESCE(o.bindings @? $2::jsonpath, false)";

/// A person had work with its payload aboard held: the event carries who.
pub const EVENT_PAYLOAD_HELD: &str = "PayloadHeld";

/// A person resumed a held order (TASK-169): the event carries who.
pub const EVENT_PAYLOAD_RESUMED: &str = "PayloadResumed";

/// A person said which payload a robot has, where reading it failed: the event
/// carries who and which.
pub const EVENT_PAYLOAD_ID_ENTERED: &str = "PayloadIdEntered";

/// A person settled a held order (TASK-169): the event carries who and how.
pub const EVENT_PAYLOAD_SETTLED: &str = "PayloadSettled";

/// A person sent a held order on to another place (TASK-169): the event
/// carries who and where.
pub const EVENT_PAYLOAD_REDIRECTED: &str = "PayloadRedirected";

/// The fleet sent a payload that is not its order's on to the site's put-away port, as the
/// site has it: the event carries where, and names no person.
pub const EVENT_PAYLOAD_PUT_AWAY: &str = "PayloadPutAway";

/// A waiting order's priority changed: the event carries the levels from and to
/// and who set it (`by`), beside the person when one did.
pub const EVENT_PRIORITY_CHANGED: &str = "PriorityChanged";

/// The upstream changed where an order takes its payload: the event carries where from and
/// to, and the robot that was held with the payload and went on by it, if one was. What the
/// order was submitted with stays in its [`EVENT_ORDER_RECEIVED`].
pub const EVENT_DESTINATION_CHANGED: &str = "DestinationChanged";

/// `PascalCase` enum names as the ledger's `snake_case` column values, so a state
/// the fleet adds later is stored under its own name rather than a fallback.
#[must_use]
pub fn snake_name(value: &impl std::fmt::Debug) -> String {
    let pascal = format!("{value:?}");
    let mut out = String::with_capacity(pascal.len() + 4);
    for (i, c) in pascal.chars().enumerate() {
        if c.is_ascii_uppercase() {
            if i > 0 {
                out.push('_');
            }
            out.push(c.to_ascii_lowercase());
        } else {
            out.push(c);
        }
    }
    out
}

/// The order as submitted, minus the id the intake minted: what a resubmission
/// is compared on.
fn submitted_json(order: &HostOrder) -> serde_json::Value {
    let mut submitted = order.clone();
    submitted.order_id = None;
    serde_json::to_value(submitted).unwrap_or_default()
}

/// Whether `held`, an order as the ledger has it, was submitted as `body` is. Its payload is
/// named as every door takes it now, whichever build wrote it down.
fn is_submitted_as(held: &serde_json::Value, body: &serde_json::Value) -> bool {
    let mut held = held.clone();
    if let Some(fields) = held.as_object_mut()
        && let Some(serde_json::Value::String(kept)) = fields.remove("payload_id")
        && let Some(id) = crate::persist::payload_id_kept(kept)
    {
        fields.insert("payload_id".to_owned(), id.into());
    }
    held == *body
}

/// `text` without a NUL, which `PostgreSQL` keeps in no text and refuses the row for.
///
/// People and robots put words of their own into the rows (where a payload is, why a robot
/// refuses work, what it calls its slots), and a refused row does more than wait: the order
/// writer pauses after each failure, and every robot's next command waits for the ledger.
/// So whatever is not the ledger's own word goes through here, or [`without_nul`], as it is
/// written.
pub(crate) fn text_without_nul(text: &str) -> Cow<'_, str> {
    if text.contains('\0') {
        Cow::Owned(text.replace('\0', ""))
    } else {
        Cow::Borrowed(text)
    }
}

/// Takes every NUL out of the text in `json`, the names of its fields among it; see
/// [`text_without_nul`].
pub(crate) fn without_nul(json: &mut serde_json::Value) {
    match json {
        serde_json::Value::String(text) if text.contains('\0') => text.retain(|c| c != '\0'),
        serde_json::Value::Array(items) => items.iter_mut().for_each(without_nul),
        serde_json::Value::Object(fields) => {
            if fields.keys().any(|name| name.contains('\0')) {
                let named = std::mem::take(fields).into_iter();
                fields.extend(named.map(|(name, of)| (name.replace('\0', ""), of)));
            }
            fields.values_mut().for_each(without_nul);
        }
        _ => {}
    }
}

/// Whether a NUL stands in the text in `json`, the names of its fields among it: the ledger
/// could not hold it as it was given.
pub(crate) fn holds_nul(json: &serde_json::Value) -> bool {
    match json {
        serde_json::Value::String(text) => text.contains('\0'),
        serde_json::Value::Array(items) => items.iter().any(holds_nul),
        serde_json::Value::Object(fields) => fields
            .iter()
            .any(|(name, of)| name.contains('\0') || holds_nul(of)),
        _ => false,
    }
}

/// Writes an act on an order, a person's when `actor` is given; see
/// [`Ledger::record_act`].
pub(crate) async fn insert_act(
    conn: &mut sqlx::PgConnection,
    order_id: Uuid,
    kind: &str,
    body: &serde_json::Value,
    actor: Option<&Actor>,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO ledger.order_events \
             (order_id, kind, body, actor_sub, actor_role, upstream_sent_at) \
         VALUES ($1, $2, $3, $4, $5, now())",
    )
    .bind(order_id)
    .bind(kind)
    .bind(body)
    .bind(actor.map(|a| a.sub.as_str()))
    .bind(actor.map(|a| a.role.as_str()))
    .execute(conn)
    .await?;
    Ok(())
}

impl Ledger {
    /// Records a person's act on an order — resuming or settling a held one —
    /// with who did it. Not a status for the upstream, so it is written as
    /// delivered.
    ///
    /// # Errors
    ///
    /// Any database error.
    pub async fn record_act(
        &self,
        order_id: Uuid,
        kind: &str,
        body: &serde_json::Value,
        actor: &Actor,
    ) -> Result<(), sqlx::Error> {
        let mut conn = self.pool.acquire().await?;
        insert_act(&mut conn, order_id, kind, body, Some(actor)).await
    }

    /// Keeps `row` among the rows of its robot the Solution has not taken.
    /// Returns [`CountersKept::Same`] when the ledger held it already (MQTT
    /// delivers at least once, and a robot sends its newest row again on
    /// connecting). See ADR-091.
    ///
    /// A row numbered below the highest the ledger holds for the robot is kept
    /// and logged: a robot whose store started over counts from the start
    /// again, and judging that is the Solution's, which checks the chain. A
    /// robot holding more than [`ROW_CAP`] rows loses its oldest, with an error
    /// logged.
    ///
    /// # Errors
    ///
    /// Any database error, a ledger not yet migrated to hold counters among them.
    pub async fn record_robot_counters(
        &self,
        row: &probe_fleet_interface::RobotCounters,
    ) -> Result<CountersKept, sqlx::Error> {
        let seq = i64::try_from(row.seq).unwrap_or(i64::MAX);
        let mut tx = self.pool.begin().await?;
        let highest: Option<i64> = sqlx::query_scalar(
            "SELECT max(seq) FROM ledger.robot_counter_rows WHERE robot_id = $1",
        )
        .bind(row.robot_id)
        .fetch_one(&mut *tx)
        .await?;
        let inserted = sqlx::query(
            "INSERT INTO ledger.robot_counter_rows (robot_id, seq, kind, body, hash) \
             VALUES ($1, $2, $3, $4, $5) ON CONFLICT DO NOTHING",
        )
        .bind(row.robot_id)
        .bind(seq)
        .bind(row.kind.as_str().as_ref())
        .bind(&row.body)
        .bind(&row.hash)
        .execute(&mut *tx)
        .await?
        .rows_affected();
        if inserted == 0 {
            tx.commit().await?;
            return Ok(CountersKept::Same);
        }
        let cap = i64::try_from(ROW_CAP).unwrap_or(i64::MAX);
        let dropped: (Option<i64>, Option<i64>, i64) = sqlx::query_as(
            "WITH gone AS ( \
               DELETE FROM ledger.robot_counter_rows \
                WHERE (robot_id, seq, hash) IN ( \
                      SELECT robot_id, seq, hash FROM ledger.robot_counter_rows \
                       WHERE robot_id = $1 \
                       ORDER BY arrival DESC OFFSET $2) \
                RETURNING seq) \
             SELECT min(seq), max(seq), count(*) FROM gone",
        )
        .bind(row.robot_id)
        .bind(cap)
        .fetch_one(&mut *tx)
        .await?;
        tx.commit().await?;
        if let Some(highest) = highest
            && seq < highest
        {
            tracing::warn!(
                robot = %row.robot_id, seq = row.seq, highest,
                "a robot's counters went back in its chain",
            );
        }
        if let (Some(first), Some(last)) = (dropped.0, dropped.1) {
            tracing::error!(
                robot = %row.robot_id, first_seq = first, last_seq = last, rows = dropped.2,
                "a robot's untaken counters rows passed the cap; the oldest were deleted",
            );
        }
        Ok(CountersKept::New)
    }

    /// Deletes the rows the Solution `taken` (ones not held are ignored), then
    /// lists the rows it has not taken of `robots`, or of every robot when
    /// `robots` is empty: oldest arrival first across all of them, so one robot
    /// holding many rows cannot keep the others off the page, at most `limit`
    /// rows. The flag says rows remain beyond those listed. One
    /// transaction, so a row is never gone without its taking having been
    /// answered. See ADR-091.
    ///
    /// # Errors
    ///
    /// Any database error.
    pub async fn take_and_list_robot_counters(
        &self,
        taken: &[(Uuid, i64, Vec<u8>)],
        robots: &[Uuid],
        limit: usize,
    ) -> Result<(Vec<(Uuid, KeptCounters)>, bool), sqlx::Error> {
        type Row = (
            Uuid,
            i64,
            String,
            Vec<u8>,
            Vec<u8>,
            chrono::DateTime<chrono::Utc>,
        );
        let mut tx = self.pool.begin().await?;
        if !taken.is_empty() {
            let ids: Vec<Uuid> = taken.iter().map(|t| t.0).collect();
            let seqs: Vec<i64> = taken.iter().map(|t| t.1).collect();
            let hashes: Vec<Vec<u8>> = taken.iter().map(|t| t.2.clone()).collect();
            sqlx::query(
                "DELETE FROM ledger.robot_counter_rows r \
                  USING unnest($1::uuid[], $2::bigint[], $3::bytea[]) AS x(robot_id, seq, hash) \
                  WHERE r.robot_id = x.robot_id AND r.seq = x.seq AND r.hash = x.hash",
            )
            .bind(ids)
            .bind(seqs)
            .bind(hashes)
            .execute(&mut *tx)
            .await?;
        }
        let ask = i64::try_from(limit).unwrap_or(i64::MAX).saturating_add(1);
        let mut rows: Vec<Row> = if robots.is_empty() {
            sqlx::query_as(
                "SELECT robot_id, seq, kind, body, hash, received_at \
                   FROM ledger.robot_counter_rows ORDER BY arrival LIMIT $1",
            )
            .bind(ask)
            .fetch_all(&mut *tx)
            .await?
        } else {
            sqlx::query_as(
                "SELECT robot_id, seq, kind, body, hash, received_at \
                   FROM ledger.robot_counter_rows WHERE robot_id = ANY($1) \
                  ORDER BY arrival LIMIT $2",
            )
            .bind(robots)
            .bind(ask)
            .fetch_all(&mut *tx)
            .await?
        };
        tx.commit().await?;
        let more = rows.len() > limit;
        rows.truncate(limit);
        let rows = rows
            .into_iter()
            .map(|(robot, seq, kind, body, hash, received_at)| {
                (
                    robot,
                    KeptCounters {
                        seq: u64::try_from(seq).unwrap_or(0),
                        kind,
                        body,
                        hash,
                        received_at,
                    },
                )
            })
            .collect();
        Ok((rows, more))
    }

    /// How many untaken rows each robot holds. Robots holding none are absent.
    ///
    /// # Errors
    ///
    /// Any database error.
    pub async fn counters_by_robot(&self) -> Result<HashMap<Uuid, usize>, sqlx::Error> {
        let held: Vec<(Uuid, i64)> = sqlx::query_as(
            "SELECT robot_id, count(*) FROM ledger.robot_counter_rows GROUP BY robot_id",
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(held
            .into_iter()
            .map(|(robot, n)| (robot, usize::try_from(n).unwrap_or(0)))
            .collect())
    }

    /// How many untaken rows robots hold, as far as the alarm is concerned.
    ///
    /// # Errors
    ///
    /// Any database error.
    pub async fn counters_backlog(&self) -> Result<CountersBacklog, sqlx::Error> {
        Ok(backlog_from_counts(
            self.counters_by_robot().await?.into_values(),
        ))
    }

    /// Records a gap in a robot's reports. See ADR-110.
    ///
    /// # Errors
    ///
    /// Any database error.
    pub async fn record_link_drop(
        &self,
        drop: &crate::link_drops::LinkDrop,
    ) -> Result<(), sqlx::Error> {
        let started_at =
            chrono::DateTime::from_timestamp_millis(drop.started_wall_ms).unwrap_or_default();
        let duration_ms = i64::try_from(drop.duration.as_millis()).unwrap_or(i64::MAX);
        let link = drop.link_before.as_ref();
        let medium = link.map(|l| crate::signal_map::SignalMedium::of(Some(l)).as_str());
        sqlx::query(
            "INSERT INTO ledger.link_drops \
             (robot_id, started_at, duration_ms, from_x, from_y, to_x, to_y, \
              medium, signal_dbm, quality_db, attach_id, map_id, rebooted) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13)",
        )
        .bind(drop.robot_id)
        .bind(started_at)
        .bind(duration_ms)
        .bind(drop.from.0)
        .bind(drop.from.1)
        .bind(drop.to.0)
        .bind(drop.to.1)
        .bind(medium)
        .bind(link.and_then(|l| l.signal_dbm))
        .bind(link.and_then(|l| l.quality_db))
        .bind(link.and_then(|l| l.attach_id.as_deref().map(text_without_nul)))
        .bind(drop.map.as_deref().map(text_without_nul))
        .bind(drop.rebooted)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// Records that a person released `robot`, which had `failures` failures in a row,
    /// from what held it (`held_for`, see [`Released`](crate::runtime::Released)), with who
    /// did it: the robot is offered work again on that person's word.
    ///
    /// # Errors
    ///
    /// Any database error.
    pub async fn record_breaker_release(
        &self,
        robot: Uuid,
        failures: u32,
        held_for: &[&str],
        actor: &Actor,
    ) -> Result<(), sqlx::Error> {
        sqlx::query(
            "INSERT INTO ledger.breaker_releases \
             (robot_id, failures, held_for, actor_sub, actor_role) VALUES ($1, $2, $3, $4, $5)",
        )
        .bind(robot)
        .bind(i64::from(failures))
        .bind(held_for)
        .bind(&actor.sub)
        .bind(&actor.role)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// Records that a person saw `door` closed on site, clearing the alarm a
    /// robot raised by leaving it open, with who did it. See ADR-102.
    ///
    /// # Errors
    ///
    /// Any database error.
    pub async fn record_door_closure(&self, door: &str, actor: &Actor) -> Result<(), sqlx::Error> {
        sqlx::query(
            "INSERT INTO ledger.door_closures (door_id, actor_sub, actor_role) VALUES ($1, $2, $3)",
        )
        .bind(text_without_nul(door))
        .bind(&actor.sub)
        .bind(&actor.role)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// Writes a newly submitted order (`orders` row in `received` plus its
    /// `OrderReceived` event, one transaction) under the id `order` carries, or
    /// a fresh one when it carries none.
    ///
    /// An order held under the same `(host_system, external_id)`, in any state
    /// but `rejected`, makes this a
    /// resubmission: identical content answers with the held id, different
    /// content is a [`Admission::Conflict`]. Nothing is written in either case.
    ///
    /// # Errors
    ///
    /// Any database error, or [`NOT_THE_HOLDER`] on a fenced ledger whose lease
    /// is another run's; the caller answers "unavailable" and hands nothing on.
    pub async fn record_order(
        &self,
        order: &HostOrder,
        host_system: &str,
        source: &str,
        actor: Option<&Actor>,
    ) -> Result<Admission, sqlx::Error> {
        let order_id = order.order_id.unwrap_or_else(Uuid::new_v4);
        let body = submitted_json(order);
        // A held row can turn `rejected` between the failed insert and the
        // read, which frees the id: one more round settles it.
        for _ in 0..2 {
            let mut tx = self.begin_fenced().await?;
            let inserted: Option<(Uuid,)> = sqlx::query_as(
                "INSERT INTO ledger.orders \
                     (order_id, host_system, external_id, source, state, record) \
                 VALUES ($1, $2, $3, $4, 'received', $5) \
                 ON CONFLICT (host_system, external_id) WHERE state <> 'rejected' DO NOTHING \
                 RETURNING order_id",
            )
            .bind(order_id)
            .bind(host_system)
            .bind(&order.external_id)
            .bind(source)
            .bind(&body)
            .fetch_optional(&mut *tx)
            .await?;
            if inserted.is_some() {
                // The receipt goes out right after this commit and a lost one is
                // answered again by the idempotent resubmission, so the event is
                // delivered as it is written.
                sqlx::query(
                    "INSERT INTO ledger.order_events \
                         (order_id, kind, body, actor_sub, actor_role, upstream_sent_at) \
                     VALUES ($1, $2, $3, $4, $5, now())",
                )
                .bind(order_id)
                .bind(EVENT_ORDER_RECEIVED)
                .bind(&body)
                .bind(actor.map(|a| a.sub.as_str()))
                .bind(actor.map(|a| a.role.as_str()))
                .execute(&mut *tx)
                .await?;
                self.commit_fenced(tx).await?;
                return Ok(Admission::Recorded(order_id));
            }

            let held: Option<(Uuid, Option<serde_json::Value>, bool)> = sqlx::query_as(
                "SELECT o.order_id, \
                        (SELECT e.body FROM ledger.order_events e \
                          WHERE e.order_id = o.order_id AND e.kind = $3 \
                          ORDER BY e.seq LIMIT 1), \
                        o.finished_at IS NULL \
                   FROM ledger.orders o \
                  WHERE o.host_system = $1 AND o.external_id = $2 AND o.state <> 'rejected'",
            )
            .bind(host_system)
            .bind(&order.external_id)
            .bind(EVENT_ORDER_RECEIVED)
            .fetch_optional(&mut *tx)
            .await?;
            // Nothing is written, but the insert may have waited for the row while the lease
            // went to another run: whose the order is, is then that run's to say.
            self.commit_fenced(tx).await?;
            match held {
                Some((held_id, Some(held_body), open)) if is_submitted_as(&held_body, &body) => {
                    return Ok(Admission::Resubmitted {
                        order_id: held_id,
                        open,
                    });
                }
                Some(_) => return Ok(Admission::Conflict),
                None => {}
            }
        }
        Ok(Admission::Conflict)
    }
}

/// A finished order the retention sweep removed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrunedOrder {
    /// Who the order came from, as stored.
    pub host_system: String,
    /// The upstream's identifier, now free for a new order.
    pub external_id: String,
    /// Probe order id.
    pub order_id: Uuid,
}

impl Ledger {
    /// How the orders that ended in the last `days` ended — final state × end
    /// reason × cancel stage × where the payload was — and how many held
    /// orders people resumed, settled or sent on, by what held them (TASK-169).
    /// Read from the ledger because it keeps every ending within its retention;
    /// the history stream drops entries under load.
    ///
    /// # Errors
    ///
    /// Any database error.
    pub async fn ending_tally(
        &self,
        days: u32,
    ) -> Result<(Vec<EndingCount>, Vec<ActCount>), sqlx::Error> {
        type EndingRow = (String, Option<String>, Option<String>, Option<String>, i64);
        let days = i32::try_from(days).unwrap_or(i32::MAX);
        let endings: Vec<EndingRow> = sqlx::query_as(
            "SELECT state, end_reason, cancel_kind, payload_location->>'kind', count(*) \
                 FROM ledger.orders \
                 WHERE finished_at >= now() - make_interval(days => $1) \
                 GROUP BY 1, 2, 3, 4 \
                 ORDER BY 5 DESC, 1, 2, 3, 4",
        )
        .bind(days)
        .fetch_all(&self.pool)
        .await?;
        let acts: Vec<(String, Option<String>, i64)> = sqlx::query_as(
            "SELECT kind, body->>'cause', count(*) \
             FROM ledger.order_events \
             WHERE at >= now() - make_interval(days => $1) AND kind = ANY($2) \
             GROUP BY 1, 2 \
             ORDER BY 3 DESC, 1, 2",
        )
        .bind(days)
        .bind([
            EVENT_PAYLOAD_HELD,
            EVENT_PAYLOAD_RESUMED,
            EVENT_PAYLOAD_SETTLED,
            EVENT_PAYLOAD_REDIRECTED,
        ])
        .fetch_all(&self.pool)
        .await?;
        Ok((
            endings
                .into_iter()
                .map(
                    |(state, end_reason, cancel_kind, payload, orders)| EndingCount {
                        state,
                        end_reason,
                        cancel_kind,
                        payload,
                        orders,
                    },
                )
                .collect(),
            acts.into_iter()
                .map(|(kind, cause, acts)| ActCount { kind, cause, acts })
                .collect(),
        ))
    }

    /// The instant from which every order that ended is still in the ledger,
    /// in ms since the Unix epoch. A tally reaching further back counts orders
    /// it cannot see as none, so a reader must not take it for a whole window.
    ///
    /// # Errors
    ///
    /// Any database error.
    pub async fn held_since_ms(&self) -> Result<i64, sqlx::Error> {
        let (now_ms, earliest_ms, pruned_ms): (i64, Option<i64>, Option<i64>) = sqlx::query_as(
            "SELECT (extract(epoch FROM now()) * 1000)::bigint, \
                    (extract(epoch FROM min(received_at)) * 1000)::bigint, \
                    (SELECT (extract(epoch FROM finished_at) * 1000)::bigint \
                       FROM ledger.pruned_through) \
               FROM ledger.orders",
        )
        .fetch_one(&self.pool)
        .await?;
        Ok(held_since(
            now_ms,
            self.retention_days(),
            earliest_ms,
            pruned_ms,
        ))
    }

    /// Delete up to `limit` orders that finished more than the retention period
    /// ago, their events with them. An unfinished order is never touched, and
    /// neither is one with a status event the upstream was never sent: it has
    /// not heard how that order ended.
    ///
    /// The latest end it deletes raises `ledger.pruned_through` in the same
    /// statement, so [`held_since_ms`](Self::held_since_ms) never claims an
    /// order a sweep took, whatever retention period that sweep ran under.
    ///
    /// # Errors
    ///
    /// Any database error, or [`NOT_THE_HOLDER`] on a fenced ledger whose lease is another
    /// run's; nothing is deleted then.
    pub async fn prune_finished(&self, limit: i64) -> Result<Vec<PrunedOrder>, sqlx::Error> {
        let mut tx = self.begin_fenced().await?;
        let rows: Vec<(String, String, Uuid)> = sqlx::query_as(
            "WITH gone AS ( \
                 DELETE FROM ledger.orders WHERE order_id IN ( \
                     SELECT o.order_id FROM ledger.orders o \
                      WHERE o.finished_at IS NOT NULL \
                        AND o.finished_at < now() - make_interval(days => $1) \
                        AND NOT EXISTS (SELECT 1 FROM ledger.order_events e \
                                         WHERE e.order_id = o.order_id AND e.kind = $2 \
                                           AND e.upstream_sent_at IS NULL) \
                      ORDER BY o.finished_at LIMIT $3) \
                 RETURNING host_system, external_id, order_id, finished_at), \
             mark AS ( \
                 INSERT INTO ledger.pruned_through (only_row, finished_at) \
                 SELECT true, max(finished_at) FROM gone HAVING count(*) > 0 \
                 ON CONFLICT (only_row) DO UPDATE \
                    SET finished_at = greatest(ledger.pruned_through.finished_at, \
                                               excluded.finished_at)) \
             SELECT host_system, external_id, order_id FROM gone",
        )
        .bind(self.retention_arg())
        .bind(EVENT_ORDER_STATUS)
        .bind(limit)
        .fetch_all(&mut *tx)
        .await?;
        self.commit_fenced(tx).await?;
        Ok(rows
            .into_iter()
            .map(|(host_system, external_id, order_id)| PrunedOrder {
                host_system,
                external_id,
                order_id,
            })
            .collect())
    }
}

/// The run before this one, as the ledger holds it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreviousRun {
    /// Its epoch.
    pub epoch: Uuid,
    /// The host it ran on.
    pub host: String,
    /// When it started, as the database wrote it.
    pub started_at: String,
    /// Whether its shutdown sequence finished.
    pub clean: bool,
    /// The solution it served when it last noted its service.
    pub serving_solution: Option<String>,
    /// The fleet version it ran.
    pub version: String,
    /// How long no run was alive before this one began, in milliseconds: from
    /// its stop, else its last beat, else its start — the database clock both
    /// ends.
    pub idle_ms: i64,
}

/// Another run on this ledger, as its record has it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OtherRun {
    /// Its epoch.
    pub epoch: Uuid,
    /// The host it runs on.
    pub host: String,
    /// When it last noted that it is alive, as the database wrote it.
    pub last_seen_at: String,
}

/// What a run notes about its service as it changes: the next boot
/// asks for its handover by it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ServiceNote {
    /// The solution served.
    pub serving_solution: Option<String>,
    /// `draining` or `released` while a stop stands.
    pub stop_state: Option<String>,
    /// The world pack it runs on.
    pub world_hash: Option<String>,
    /// The policy text its last hand-over brought, as it came.
    pub applied_policy: Option<String>,
}

/// [`PreviousRun`] as `begin_run` selects it.
type PreviousRunRow = (Uuid, String, String, bool, Option<String>, String, i64);

impl Ledger {
    /// Record the start of run `epoch` on `host` and return the run before it. Recorded
    /// already, as after an answer that got lost, it stays as it is.
    ///
    /// # Errors
    ///
    /// Any database error, or [`NOT_THE_HOLDER`] on a fenced ledger whose lease is another
    /// run's: begun after that one, it would be read as the run before the next.
    pub async fn begin_run(
        &self,
        epoch: Uuid,
        host: &str,
        version: &str,
    ) -> Result<Option<PreviousRun>, sqlx::Error> {
        let mut tx = self.begin_fenced().await?;
        let previous: Option<PreviousRunRow> = sqlx::query_as(
            "SELECT epoch, host, started_at::text, stopped_at IS NOT NULL AND clean, \
                    serving_solution, version, \
                    (extract(epoch FROM now() - coalesce(stopped_at, last_seen_at, started_at)) \
                        * 1000)::bigint \
               FROM ledger.fleet_runs WHERE epoch <> $1 ORDER BY started_at DESC LIMIT 1",
        )
        .bind(epoch)
        .fetch_optional(&mut *tx)
        .await?;
        sqlx::query(
            "INSERT INTO ledger.fleet_runs (epoch, host, version) VALUES ($1, $2, $3) \
             ON CONFLICT (epoch) DO NOTHING",
        )
        .bind(epoch)
        .bind(host)
        .bind(version)
        .execute(&mut *tx)
        .await?;
        self.commit_fenced(tx).await?;
        Ok(previous.map(
            |(epoch, host, started_at, clean, serving_solution, version, idle_ms)| PreviousRun {
                epoch,
                host,
                started_at,
                clean,
                serving_solution,
                version,
                idle_ms,
            },
        ))
    }

    /// Note run `epoch`'s service. Returns whether its record was there to note
    /// it on (a run recorded late is not, until the ledger answers).
    ///
    /// # Errors
    ///
    /// Any database error, or [`NOT_THE_HOLDER`] on a fenced ledger whose lease is another
    /// run's.
    pub async fn note_service(&self, epoch: Uuid, note: &ServiceNote) -> Result<bool, sqlx::Error> {
        let mut tx = self.begin_fenced().await?;
        let noted = sqlx::query(
            "UPDATE ledger.fleet_runs \
                SET serving_solution = $2, stop_state = $3, world_hash = $4, \
                    applied_policy = coalesce($5, applied_policy) \
              WHERE epoch = $1",
        )
        .bind(epoch)
        .bind(&note.serving_solution)
        .bind(&note.stop_state)
        .bind(&note.world_hash)
        .bind(&note.applied_policy)
        .execute(&mut *tx)
        .await?
        .rows_affected();
        self.commit_fenced(tx).await?;
        Ok(noted > 0)
    }

    /// The policy text the latest run that took a hand-over noted, as it came;
    /// `None` when no run has.
    ///
    /// # Errors
    ///
    /// Any database error.
    pub async fn last_applied_policy(&self) -> Result<Option<String>, sqlx::Error> {
        sqlx::query_scalar(
            "SELECT applied_policy FROM ledger.fleet_runs \
              WHERE applied_policy IS NOT NULL ORDER BY started_at DESC LIMIT 1",
        )
        .fetch_optional(&self.pool)
        .await
    }

    /// Whether this boot quarantines what the runs before it kept dying with,
    /// by the policy the last hand-over brought (see
    /// [`restart_quarantine_on`]). A record that cannot be read goes by the
    /// rule for none.
    pub async fn quarantines_at_boot(&self) -> bool {
        self.boot_quarantine().await.on
    }

    /// [`Self::quarantines_at_boot`] with what decided it (see
    /// [`restart_quarantine`]).
    pub async fn boot_quarantine(&self) -> crate::wire::BootQuarantineBody {
        let last = self.last_applied_policy().await.unwrap_or_else(|e| {
            tracing::warn!("order ledger: the last applied policy was not read: {e}");
            None
        });
        restart_quarantine(last.as_deref())
    }

    /// Note on run `epoch`'s record that it is alive now. Returns whether there was a record;
    /// on a fenced ledger whose lease is another run's there is none to note it on.
    ///
    /// # Errors
    ///
    /// Any database error.
    pub async fn beat(&self, epoch: Uuid) -> Result<bool, sqlx::Error> {
        let noted = sqlx::query(concat!(
            "UPDATE ledger.fleet_runs SET last_seen_at = now() WHERE epoch = $1 AND ",
            under_lease!(2)
        ))
        .bind(epoch)
        .bind(self.fence)
        .execute(&self.pool)
        .await?;
        Ok(noted.rows_affected() > 0)
    }

    /// Of the runs beside `epoch` that did not end, the one that noted itself last.
    ///
    /// # Errors
    ///
    /// Any database error.
    pub async fn latest_other_run(&self, epoch: Uuid) -> Result<Option<OtherRun>, sqlx::Error> {
        let row: Option<(Uuid, String, String)> = sqlx::query_as(
            "SELECT epoch, host, last_seen_at::text FROM ledger.fleet_runs \
              WHERE epoch <> $1 AND stopped_at IS NULL AND last_seen_at IS NOT NULL \
              ORDER BY last_seen_at DESC LIMIT 1",
        )
        .bind(epoch)
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map(|(epoch, host, last_seen_at)| OtherRun {
            epoch,
            host,
            last_seen_at,
        }))
    }

    /// Note every [`RUN_BEAT`] that run `epoch` is alive, for as long as the process lives. A
    /// run with no record gets one: another fleet on this ledger knows of this one by it alone.
    ///
    /// Must be called inside a Tokio runtime.
    pub fn spawn_beat(&self, epoch: Uuid) {
        let ledger = self.clone();
        let host = host_name();
        tokio::spawn(async move {
            loop {
                let noted = match ledger.beat(epoch).await {
                    Ok(false) => {
                        let begun = ledger.begin_run(epoch, &host, env!("CARGO_PKG_VERSION"));
                        match begun.await {
                            Ok(_) => ledger.beat(epoch).await.map(drop),
                            Err(e) => Err(e),
                        }
                    }
                    noted => noted.map(drop),
                };
                if let Err(e) = noted {
                    tracing::debug!("order ledger: the run's beat was not noted: {e}");
                }
                tokio::time::sleep(RUN_BEAT).await;
            }
        });
    }

    /// When the two runs before `epoch` both ended unclean within
    /// [`SHORT_RUN_SECS`] of their start, the unfinished orders that moved in the
    /// last [`LAST_MOMENTS_SECS`] of both — an empty list when they share none.
    /// `None` when the runs before did not die young twice.
    ///
    /// How long an unclean run lived is read from its last beat, not from the
    /// next start: the wait before a restart is not part of the run. A run that
    /// died before its first beat lived no time.
    ///
    /// # Errors
    ///
    /// Any database error.
    pub async fn crash_loop_suspects(&self, epoch: Uuid) -> Result<Option<Vec<Uuid>>, sqlx::Error> {
        let runs: Vec<(Uuid, bool, Option<bool>)> = sqlx::query_as(
            "SELECT epoch, clean,
                    coalesce(last_seen_at, started_at) - started_at
                        <= make_interval(secs => $1) AS young
               FROM ledger.fleet_runs
              ORDER BY started_at DESC
              LIMIT 3",
        )
        .bind(SHORT_RUN_SECS)
        .fetch_all(&self.pool)
        .await?;
        let [(current, ..), first, second] = runs.as_slice() else {
            return Ok(None);
        };
        let died_young =
            |(_, clean, young): &(Uuid, bool, Option<bool>)| !clean && *young == Some(true);
        if *current != epoch || !died_young(first) || !died_young(second) {
            return Ok(None);
        }
        let mut suspects = self.last_moments(first.0).await?;
        let also = self.last_moments(second.0).await?;
        suspects.retain(|order| also.contains(order));
        Ok(Some(suspects))
    }

    /// Unfinished orders with an event in the last moments of run `epoch`.
    async fn last_moments(&self, epoch: Uuid) -> Result<Vec<Uuid>, sqlx::Error> {
        sqlx::query_scalar(
            "WITH runs AS (
                 SELECT epoch, started_at, lead(started_at) OVER (ORDER BY started_at) AS next_start
                   FROM ledger.fleet_runs),
             r AS (SELECT started_at, next_start FROM runs WHERE epoch = $1),
             last AS (
                 SELECT max(e.at) AS at FROM ledger.order_events e, r
                  WHERE e.at >= r.started_at AND e.at < r.next_start)
             SELECT DISTINCT e.order_id
               FROM ledger.order_events e
               JOIN ledger.orders o ON o.order_id = e.order_id, r, last
              WHERE e.at >= r.started_at
                AND e.at <= last.at
                AND e.at >= last.at - make_interval(secs => $2)
                AND o.finished_at IS NULL",
        )
        .bind(epoch)
        .bind(LAST_MOMENTS_SECS)
        .fetch_all(&self.pool)
        .await
    }

    /// Write the current snapshot of orders a boot changed before its loop runs
    /// (the holds a crash-loop check put on them), so a boot that dies before
    /// its first tick does not lose them. The lines their work made are left to the loop,
    /// which offers every order it holds.
    ///
    /// # Errors
    ///
    /// Any database error, or [`NOT_THE_HOLDER`] on a fenced ledger whose lease
    /// is another run's; nothing is written then.
    pub async fn save_snapshots(
        &self,
        rows: &[crate::fleet_core::OrderLedgerRow],
    ) -> Result<(), sqlx::Error> {
        let mut tx = self.begin_fenced().await?;
        for row in rows {
            sqlx::query(
                "UPDATE ledger.orders
                    SET record = $2, missions = $3, bindings = $4, updated_at = now()
                  WHERE order_id = $1",
            )
            .bind(row.order_id)
            .bind(&row.record)
            .bind(&row.missions)
            .bind(&row.bindings)
            .execute(&mut *tx)
            .await?;
        }
        self.commit_fenced(tx).await
    }

    /// Record that run `epoch` finished its shutdown sequence.
    ///
    /// # Errors
    ///
    /// Any database error, or [`NOT_THE_HOLDER`] on a fenced ledger whose lease is another
    /// run's: what the run still held to write was refused, and its end was not a clean one.
    pub async fn end_run(&self, epoch: Uuid) -> Result<(), sqlx::Error> {
        let mut tx = self.begin_fenced().await?;
        sqlx::query(
            "UPDATE ledger.fleet_runs SET stopped_at = now(), clean = true WHERE epoch = $1",
        )
        .bind(epoch)
        .execute(&mut *tx)
        .await?;
        self.commit_fenced(tx).await
    }
}

/// The alarm a boot raises when the run before it ended without its shutdown
/// sequence: `(code, message)`. `None` for a first boot or a clean stop.
#[must_use]
pub fn unclean_stop_alarm(previous: Option<&PreviousRun>) -> Option<FleetAlarmText> {
    let previous = previous.filter(|p| !p.clean)?;
    Some((
        UNCLEAN_STOP_CODE,
        format!(
            "The fleet did not stop cleanly — the run before (host {}, started {}) ended without its shutdown sequence",
            previous.host, previous.started_at
        ),
        crate::fleet_core::alarm_params([
            ("host", previous.host.clone()),
            ("started_at", previous.started_at.clone()),
        ]),
    ))
}

/// Every alarm a boot on `host` running `version` raises about the run before it.
#[must_use]
pub fn boot_alarms(
    previous: Option<&PreviousRun>,
    host: &str,
    version: &str,
) -> Vec<FleetAlarmText> {
    [
        unclean_stop_alarm(previous),
        host_switch_alarm(previous, host),
        version_switch_alarm(previous, version),
    ]
    .into_iter()
    .flatten()
    .collect()
}

/// The alarm a boot raises when the run before it ran on another host — the
/// other fleet of a redundant pair took over: `(code, message)`. `None` for a
/// first boot or the same host.
#[must_use]
pub fn host_switch_alarm(previous: Option<&PreviousRun>, host: &str) -> Option<FleetAlarmText> {
    let previous = previous.filter(|p| p.host != host)?;
    Some((
        HOST_SWITCH_CODE,
        format!(
            "The fleet moved from host {} to host {host} — the run before started {}",
            previous.host, previous.started_at
        ),
        crate::fleet_core::alarm_params([
            ("from", previous.host.clone()),
            ("to", host.to_owned()),
            ("started_at", previous.started_at.clone()),
        ]),
    ))
}

/// The alarm a boot raises when the run before it ran another version — an
/// update, a rollback, or the other fleet of a pair on another version took
/// over. `None` for a first boot or the same version.
#[must_use]
pub fn version_switch_alarm(
    previous: Option<&PreviousRun>,
    version: &str,
) -> Option<FleetAlarmText> {
    let previous = previous.filter(|p| p.version != version)?;
    Some((
        VERSION_SWITCH_CODE,
        format!(
            "The fleet runs version {version} — the run before ran version {}",
            previous.version
        ),
        crate::fleet_core::alarm_params([
            ("from", previous.version.clone()),
            ("to", version.to_owned()),
        ]),
    ))
}

pub use crate::fleet_core::{FleetAlarmText, UNREADABLE_ORDERS_CODE, unreadable_orders_alarm};

/// Alarm code of a run that ended without its shutdown sequence.
pub const UNCLEAN_STOP_CODE: &str = "fleet_unclean_stop";

/// Alarm code of a boot on another host than the run before it.
pub const HOST_SWITCH_CODE: &str = "fleet_host_switched";

/// Alarm code of a boot on another version than the run before it.
pub const VERSION_SWITCH_CODE: &str = "fleet_version_switched";

/// Alarm code of a redundant pair's active role changing hands.
pub const FAILOVER_CODE: &str = "fleet_failover";

/// A run of a redundant pair that took the active role from the run before it:
/// raised as [`FAILOVER_CODE`] once the robots' reclaim is over, when it is
/// known which orders went on and which did not. The same host taking it again
/// is a failover too.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Failover {
    /// The host the run before ran on.
    pub from: String,
    /// This run's host.
    pub to: String,
    /// See [`PreviousRun::idle_ms`]. After a run that died it counts from its
    /// last beat, so it reads up to one [`RUN_BEAT`] long.
    pub idle_ms: i64,
    /// Unfinished orders this run took over from the ledger.
    pub taken_over: usize,
}

impl Failover {
    /// `None` for a pair's first run.
    #[must_use]
    pub fn after(previous: Option<&PreviousRun>, host: &str, taken_over: usize) -> Option<Self> {
        previous.map(|p| Self {
            from: p.host.clone(),
            to: host.to_owned(),
            idle_ms: p.idle_ms,
            taken_over,
        })
    }

    /// The alarm, with the orders that went to exception wait (`held`) and
    /// those that failed because no robot reclaimed them.
    #[must_use]
    pub fn alarm(&self, held: usize, failed: usize) -> FleetAlarmText {
        #[allow(clippy::cast_precision_loss)] // milliseconds shown to a tenth of a second
        let idle_secs = format!("{:.1}", self.idle_ms.max(0) as f64 / 1000.0);
        (
            FAILOVER_CODE,
            format!(
                "The active fleet moved from host {} to host {} after about {idle_secs} s \
                 without one —{} order(s) taken over, {held} to exception wait, {failed} failed \
                 unclaimed",
                self.from, self.to, self.taken_over
            ),
            crate::fleet_core::alarm_params([
                ("from", self.from.clone()),
                ("to", self.to.clone()),
                ("idle_secs", idle_secs),
                ("taken_over", self.taken_over.to_string()),
                ("held", held.to_string()),
                ("failed", failed.to_string()),
            ]),
        )
    }
}

/// Alarm code of a boot that found the two runs before it dying young.
pub const CRASH_LOOP_CODE: &str = "fleet_crash_loop";

/// A run that ended unclean within this many seconds of its start died young.
pub const SHORT_RUN_SECS: f64 = 120.0;

/// How far back from a run's last order event its death is looked for, in seconds.
pub const LAST_MOMENTS_SECS: f64 = 10.0;

/// How often a run notes on its record that it is alive.
pub const RUN_BEAT: Duration = Duration::from_secs(5);

/// Whether a boot quarantines what the runs before it kept dying with, by
/// `restart.quarantine` of the policy the last hand-over brought (`last`, the
/// text as it came). A policy that does not set it, or none recorded, leaves it
/// on.
#[must_use]
pub fn restart_quarantine_on(last: Option<&str>) -> bool {
    restart_quarantine(last).on
}

/// [`restart_quarantine_on`] with what decided it.
#[must_use]
pub fn restart_quarantine(last: Option<&str>) -> crate::wire::BootQuarantineBody {
    use crate::wire::{BootQuarantineBody, QuarantineFrom};
    use probe_fleet_interface::policy::{PolicyDocument, Quarantine};

    if let Some(raw) = last.filter(|raw| crate::site_policy::sets(raw, "/restart/quarantine"))
        && let Ok((doc, _)) = PolicyDocument::parse_lenient(raw)
    {
        return BootQuarantineBody {
            on: doc.restart.quarantine == Quarantine::On,
            from: QuarantineFrom::Policy,
        };
    }
    BootQuarantineBody {
        on: true,
        from: QuarantineFrom::Default,
    }
}

/// The alarm a boot raises when the runs before it kept dying.
#[must_use]
pub fn crash_loop_alarm(quarantined: usize) -> FleetAlarmText {
    if quarantined == 0 {
        (
            CRASH_LOOP_CODE,
            "The fleet died young twice in a row — no order was under way both times".to_owned(),
            crate::fleet_core::alarm_params([
                ("count", "0".to_owned()),
                ("variant", "none_held".to_owned()),
            ]),
        )
    } else {
        (
            CRASH_LOOP_CODE,
            format!(
                "The fleet died young twice in a row — {quarantined} order(s) both runs moved are held"
            ),
            crate::fleet_core::alarm_params([("count", quarantined.to_string())]),
        )
    }
}

/// This host's name for the run record: `COMPUTERNAME` on Windows, `HOSTNAME`
/// elsewhere, or `unknown`.
#[must_use]
pub fn host_name() -> String {
    std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .unwrap_or_else(|_| "unknown".to_owned())
}

/// `host:port/database` for a banner or log line. The password never appears;
/// an unparseable URL is described as such rather than echoed.
#[must_use]
pub fn describe_url(url: &str) -> String {
    match PgConnectOptions::from_str(url) {
        Ok(options) => format!(
            "{}:{}/{}",
            options.get_host(),
            options.get_port(),
            options.get_database().unwrap_or("<default>")
        ),
        Err(_) => "<unparseable URL>".to_owned(),
    }
}

/// See [`Ledger::held_since_ms`]: the latest of three bounds. Orders that
/// ended before the retention period may have been swept. Orders that ended up
/// to the latest end a sweep deleted (`pruned_through_ms`) may be gone, under
/// whatever period that sweep ran: the period may have been raised since.
/// Before the earliest order the ledger holds it may not have been recording:
/// every order is written before it is accepted (ADR-077), so none after that
/// one is missing. A ledger with no order vouches for nothing before now.
fn held_since(
    now_ms: i64,
    retention_days: u32,
    earliest_received_ms: Option<i64>,
    pruned_through_ms: Option<i64>,
) -> i64 {
    const DAY_MS: i64 = 86_400_000;
    let swept_before = now_ms.saturating_sub(i64::from(retention_days).saturating_mul(DAY_MS));
    let held = earliest_received_ms.map_or(now_ms, |earliest| earliest.max(swept_before));
    pruned_through_ms.map_or(held, |pruned| held.max(pruned.saturating_add(1)))
}

#[cfg(test)]
mod tests {
    use super::{HOST_SWITCH_CODE, PreviousRun, boot_alarms, describe_url, held_since, snake_name};

    /// A ledger running longer than its retention holds back to where the
    /// sweep reaches; a younger one only back to its earliest order.
    #[test]
    fn a_ledger_holds_back_to_its_sweep_or_its_first_order() {
        const DAY_MS: i64 = 86_400_000;
        let now = 100 * DAY_MS;
        assert_eq!(held_since(now, 7, Some(10 * DAY_MS), None), 93 * DAY_MS);
        assert_eq!(held_since(now, 7, Some(97 * DAY_MS), None), 97 * DAY_MS);
        assert_eq!(
            held_since(now, 7, None, None),
            now,
            "no order vouches for nothing"
        );
    }

    /// A sweep under a shorter period than today's took orders the period
    /// would keep: the ledger holds back only past the latest it took.
    #[test]
    fn a_ledger_holds_back_only_past_what_a_sweep_took() {
        const DAY_MS: i64 = 86_400_000;
        let now = 100 * DAY_MS;
        assert_eq!(
            held_since(now, 30, Some(85 * DAY_MS), Some(92 * DAY_MS)),
            92 * DAY_MS + 1
        );
        assert_eq!(
            held_since(now, 30, Some(85 * DAY_MS), Some(60 * DAY_MS)),
            85 * DAY_MS,
            "a sweep before its first order"
        );
    }

    const V: &str = "1.0.0";

    fn previous(host: &str, clean: bool) -> PreviousRun {
        PreviousRun {
            epoch: uuid::Uuid::nil(),
            host: host.to_owned(),
            started_at: "2026-09-26 23:00:00+00".to_owned(),
            clean,
            serving_solution: None,
            version: V.to_owned(),
            idle_ms: 4_520,
        }
    }

    #[test]
    fn a_failover_says_both_hosts_the_gap_and_what_became_of_the_orders() {
        assert!(
            super::Failover::after(None, "host-b", 3).is_none(),
            "first run"
        );
        let failover =
            super::Failover::after(Some(&previous("host-a", false)), "host-b", 3).expect("raised");
        let (code, message, params) = failover.alarm(1, 2);
        assert_eq!(code, super::FAILOVER_CODE);
        assert!(
            message.contains("host-a") && message.contains("host-b") && message.contains("4.5 s"),
            "{message}"
        );
        for (key, value) in [
            ("from", "host-a"),
            ("to", "host-b"),
            ("idle_secs", "4.5"),
            ("taken_over", "3"),
            ("held", "1"),
            ("failed", "2"),
        ] {
            assert_eq!(params.get(key).map(String::as_str), Some(value), "{key}");
        }
        let same_host = super::Failover::after(Some(&previous("host-b", true)), "host-b", 0);
        assert!(
            same_host.is_some(),
            "the same host taking it again is a failover too"
        );
    }

    #[test]
    fn a_boot_on_another_host_says_the_fleet_moved() {
        assert!(boot_alarms(None, "host-b", V).is_empty(), "first boot");
        assert!(boot_alarms(Some(&previous("host-b", true)), "host-b", V).is_empty());

        let alarms = boot_alarms(Some(&previous("host-a", true)), "host-b", V);
        let [(code, message, params)] = alarms.as_slice() else {
            panic!("one alarm for a clean stop on another host: {alarms:?}");
        };
        assert_eq!(*code, HOST_SWITCH_CODE);
        assert!(
            message.contains("host-a") && message.contains("host-b"),
            "{message}"
        );
        assert_eq!(params.get("from").map(String::as_str), Some("host-a"));
        assert_eq!(params.get("to").map(String::as_str), Some("host-b"));

        // A takeover after the active host died says both.
        let codes: Vec<_> = boot_alarms(Some(&previous("host-a", false)), "host-b", V)
            .into_iter()
            .map(|(code, _, _)| code)
            .collect();
        assert_eq!(codes, [super::UNCLEAN_STOP_CODE, HOST_SWITCH_CODE]);
    }

    #[test]
    fn a_boot_on_another_version_says_so() {
        let alarms = boot_alarms(Some(&previous("host-a", true)), "host-a", "1.1.0");
        let [(code, message, params)] = alarms.as_slice() else {
            panic!("one alarm for a clean stop of another version: {alarms:?}");
        };
        assert_eq!(*code, super::VERSION_SWITCH_CODE);
        assert!(
            message.contains("1.0.0") && message.contains("1.1.0"),
            "{message}"
        );
        assert_eq!(params.get("from").map(String::as_str), Some("1.0.0"));
        assert_eq!(params.get("to").map(String::as_str), Some("1.1.0"));
    }

    #[test]
    fn unreadable_orders_are_raised_with_their_count() {
        assert!(super::unreadable_orders_alarm(&[]).is_none());
        let ids: Vec<uuid::Uuid> = (0..7).map(|_| uuid::Uuid::new_v4()).collect();
        let (code, message, params) = super::unreadable_orders_alarm(&ids).expect("raised");
        assert_eq!(code, super::UNREADABLE_ORDERS_CODE);
        assert!(message.contains(&ids[0].to_string()), "{message}");
        assert_eq!(params.get("count").map(String::as_str), Some("7"));
    }

    #[test]
    fn enum_names_are_stored_in_snake_case() {
        use probe_host_interface::HostOrderState;
        assert_eq!(snake_name(&HostOrderState::Completed), "completed");
        assert_eq!(
            snake_name(&HostOrderState::PartiallyCompleted),
            "partially_completed"
        );
        // The unique index frees an id on exactly this value.
        assert_eq!(snake_name(&HostOrderState::Rejected), "rejected");
        assert_eq!(
            snake_name(&crate::order::OrderState::DeadlineExceeded),
            "deadline_exceeded"
        );
        assert_eq!(
            snake_name(&crate::order::OrderSource::OrderSimulator),
            "order_simulator"
        );
    }

    #[test]
    fn describe_url_omits_the_password() {
        let described = describe_url("postgresql://probe:s3cret@db.local:5433/probe_fleet");
        assert_eq!(described, "db.local:5433/probe_fleet");
        assert!(!described.contains("s3cret"));
    }

    #[test]
    fn describe_url_does_not_echo_an_unparseable_url() {
        assert_eq!(describe_url("not a url s3cret"), "<unparseable URL>");
    }

    #[test]
    fn migrations_are_forward_only() {
        assert!(super::MIGRATOR.iter().count() >= 1);
        assert!(
            super::MIGRATOR
                .iter()
                .all(|m| !m.migration_type.is_reversible())
        );
    }
}
