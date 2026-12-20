//! The active lease of a redundant pair. See ADR-081 D7.
//!
//! Two fleets that share one ledger never drive robots at once: only the one
//! holding the lease runs, and the other waits in standby. No wall clock
//! decides: each side measures on its own monotonic clock. The holder stops when
//! it has not renewed within the lease's length less a margin since its last
//! renewal began. The standby takes the lease only after the ledger's renewal
//! count has stood still for a whole lease length since it first read it, and
//! only if the count is still the one it read — so it never overlaps a holder
//! that is still renewing, whatever the database's clock does.
//!
//! Off in a single fleet (`FLEET_HA` unset or `off`): there the fleet keeps
//! driving robots without its ledger (ADR-077).
//!
//! The holder renews only while its fleet loop beats ([`LoopBeat`]): a fleet
//! whose loop hangs would otherwise keep the lease alive and hold the pair on a
//! fleet that drives nothing.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use tokio::time::Instant;
use uuid::Uuid;

use crate::ledger::{self, Compat, Ledger};

/// `FLEET_HA`: whether this fleet is one of a redundant pair.
pub const ENV_HA: &str = "FLEET_HA";

/// `FLEET_LEASE_TTL_SECS`: how long a lease lasts after each renewal.
pub const ENV_LEASE_TTL: &str = "FLEET_LEASE_TTL_SECS";

/// Lease length unless `FLEET_LEASE_TTL_SECS` sets one.
pub const DEFAULT_TTL: Duration = Duration::from_secs(10);

/// Shortest lease accepted: renewal and margin are fifths of it.
pub const MIN_TTL: Duration = Duration::from_secs(5);

/// How a fleet stands in a redundant pair.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HaMode {
    /// A single fleet: no lease, and it drives robots without its ledger.
    Off,
    /// One of a pair started and stopped by the site's own failover (a
    /// commercial cluster or a person). It holds the lease while it runs.
    External,
    /// One of a pair with no failover of the site's: both run, the lease picks
    /// the active one, and clients hold both addresses and reach whichever
    /// answers. Inside the fleet it behaves as [`HaMode::External`].
    Builtin,
}

impl HaMode {
    /// Reads `FLEET_HA`: unset or `off` is [`HaMode::Off`], `external` is
    /// [`HaMode::External`], `builtin` is [`HaMode::Builtin`].
    ///
    /// # Errors
    ///
    /// Any other value.
    pub fn from_env_value(raw: Option<&str>) -> Result<Self, String> {
        match raw.map(str::trim) {
            None | Some("") => Ok(Self::Off),
            Some(v) if v.eq_ignore_ascii_case("off") => Ok(Self::Off),
            Some(v) if v.eq_ignore_ascii_case("external") => Ok(Self::External),
            Some(v) if v.eq_ignore_ascii_case("builtin") => Ok(Self::Builtin),
            Some(v) => Err(format!(
                "{ENV_HA}=`{v}`: expected `off`, `external` or `builtin`"
            )),
        }
    }

    /// The value as `FLEET_HA` spells it.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::External => "external",
            Self::Builtin => "builtin",
        }
    }
}

/// The fleet loop's sign of life, read by the lease holder.
///
/// The loop beats once per pass, saying how long it will now be quiet (its
/// sleep); the loop is stalled once that quiet has run out by more than a
/// limit. Not watched until the first beat — the boot before the loop starts
/// has deadlines of its own — nor after [`LoopBeat::retire`], when the loop
/// closed on purpose and the stop sequence runs without it.
#[derive(Clone, Debug)]
pub struct LoopBeat(Arc<BeatState>);

#[derive(Debug)]
struct BeatState {
    origin: Instant,
    /// Nanoseconds after `origin` by which the next beat is due, plus one;
    /// `UNARMED` before the first beat, `RETIRED` after the loop closed.
    due: AtomicU64,
}

const UNARMED: u64 = 0;
const RETIRED: u64 = u64::MAX;

impl Default for LoopBeat {
    fn default() -> Self {
        Self(Arc::new(BeatState {
            origin: Instant::now(),
            due: AtomicU64::new(UNARMED),
        }))
    }
}

impl LoopBeat {
    /// The loop is alive and is going to be quiet for up to `quiet`.
    pub fn beat(&self, quiet: Duration) {
        let due = (Instant::now() + quiet).saturating_duration_since(self.0.origin);
        let nanos = u64::try_from(due.as_nanos())
            .unwrap_or(RETIRED - 1)
            .saturating_add(1)
            .min(RETIRED - 1);
        // A retired beat stays retired: the closing loop's last pass must not
        // arm the watch again.
        let _ = self
            .0
            .due
            .fetch_update(Ordering::AcqRel, Ordering::Acquire, |current| {
                (current != RETIRED).then_some(nanos)
            });
    }

    /// The loop closed on purpose: stop watching it.
    pub fn retire(&self) {
        self.0.due.store(RETIRED, Ordering::Release);
    }

    /// How long past its due beat the loop is at `now`, once that exceeds
    /// `limit`; `None` while it keeps time, before it first beats and after it
    /// retired.
    #[must_use]
    pub fn stalled(&self, now: Instant, limit: Duration) -> Option<Duration> {
        let due = self.0.due.load(Ordering::Acquire);
        if due == UNARMED || due == RETIRED {
            return None;
        }
        let due = self.0.origin + Duration::from_nanos(due - 1);
        let late = now.saturating_duration_since(due);
        (late > limit).then_some(late)
    }
}

/// How long a lease lasts and how its holder keeps it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LeaseTerms {
    /// Length of the lease from each renewal: how long a standby waits on a
    /// renewal count that stands still.
    pub ttl: Duration,
    /// How often the holder renews, and how often the standby asks.
    pub renew_every: Duration,
    /// How much sooner than `ttl` the holder stops when it could not renew.
    pub margin: Duration,
}

impl LeaseTerms {
    /// Terms for a lease of `ttl`: renewed and asked for every fifth of it, and
    /// given up a fifth of it early.
    #[must_use]
    pub fn for_ttl(ttl: Duration) -> Self {
        Self {
            ttl,
            renew_every: ttl / 5,
            margin: ttl / 5,
        }
    }

    /// Reads `FLEET_LEASE_TTL_SECS` (whole seconds, at least [`MIN_TTL`]).
    ///
    /// # Errors
    ///
    /// A value that is not a whole number of seconds, or is shorter than [`MIN_TTL`].
    pub fn from_env_value(raw: Option<&str>) -> Result<Self, String> {
        let Some(raw) = raw else {
            return Ok(Self::for_ttl(DEFAULT_TTL));
        };
        match raw.trim().parse::<u64>() {
            Ok(secs) if Duration::from_secs(secs) >= MIN_TTL => {
                Ok(Self::for_ttl(Duration::from_secs(secs)))
            }
            _ => Err(format!(
                "{ENV_LEASE_TTL} must be a whole number of seconds, at least {}, got `{raw}`",
                MIN_TTL.as_secs()
            )),
        }
    }

    /// Until when a holder whose renewal (or acquisition) began at `began` may run.
    #[must_use]
    pub fn valid_until(&self, began: Instant) -> Instant {
        began + self.ttl.saturating_sub(self.margin)
    }
}

/// Who holds the lease, as the ledger has it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LeaseHolder {
    /// The holding run's epoch.
    pub holder: Uuid,
    /// The host it runs on.
    pub host: String,
    /// How many holders the lease has passed to.
    pub generation: i64,
    /// How many times the lease has been taken or renewed.
    pub renewals: i64,
    /// Whether its holder let it go, so it passes at once.
    pub released: bool,
    /// The lease length the holder guards by; `None` when a build that did not record it
    /// wrote the row.
    pub ttl: Option<Duration>,
}

/// A lease this run holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HeldLease {
    /// How many holders the lease has passed to, this one included.
    pub generation: i64,
    /// Until when this run may drive robots unless it renews.
    pub valid_until: Instant,
}

/// What a standby hears while it waits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StandbyEvent<'a> {
    /// Who holds the lease now; `None` when no run ever took it.
    Holder(Option<&'a LeaseHolder>),
    /// Whether this build can read the ledger, each time that changes and once
    /// more when a ledger too old to read becomes readable again. A standby
    /// that cannot read it does not take the lease.
    Compat(Compat),
    /// The ledger's schema is too old for this build to take the lease: the
    /// lease statements failed on a missing column or table. Said once until a
    /// read works again; the standby keeps asking.
    LedgerTooOld,
}

/// Why a holder gave its lease up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LeaseLost {
    /// The ledger says the lease is no longer this run's.
    Taken,
    /// The ledger did not confirm a renewal before the guard ran out.
    Unconfirmed,
    /// The fleet loop stopped beating, so the holder stopped renewing: a fault
    /// of this fleet, not of the ledger.
    LoopStalled,
}

impl Ledger {
    /// Take the lease for run `holder` on `host`. With `seen = None` only when
    /// no run ever took it; with `seen = Some(n)` only when its renewal count is
    /// still `n`, so a renewal since then keeps it with its holder. Returns the
    /// generation, or `None` when it was not taken.
    ///
    /// A standby runs this before it migrates the ledger, so these statements
    /// must run on the previous build's lease schema too: a column added to the
    /// lease table needs this build's tests re-run against the schema before it.
    ///
    /// # Errors
    ///
    /// Any database error.
    pub async fn try_take_lease(
        &self,
        holder: Uuid,
        host: &str,
        ttl: Duration,
        seen: Option<i64>,
    ) -> Result<Option<i64>, sqlx::Error> {
        let Some(seen) = seen else {
            let statement = "INSERT INTO ledger.fleet_lease \
                 (id, holder, host, generation, expires_at, ttl_ms) \
                 VALUES (1, $1, $2, 1, now() + $3 * interval '1 second', round($3 * 1000)) \
                 ON CONFLICT (id) DO NOTHING \
                 RETURNING generation";
            return sqlx::query_scalar(statement)
                .bind(holder)
                .bind(host)
                .bind(ttl.as_secs_f64())
                .fetch_optional(self.pool())
                .await;
        };
        // Two contenders that read the same count: the second waits on the row
        // lock and re-reads the count the first moved on, so it updates nothing.
        let statement = "UPDATE ledger.fleet_lease \
                SET generation = generation + (holder <> $1)::int, \
                    acquired_at = CASE WHEN holder = $1 THEN acquired_at ELSE now() END, \
                    holder = $1, \
                    host = $2, \
                    renewals = renewals + 1, \
                    released = false, \
                    expires_at = now() + $3 * interval '1 second', \
                    ttl_ms = round($3 * 1000) \
              WHERE id = 1 AND renewals = $4 \
             RETURNING generation";
        sqlx::query_scalar(statement)
            .bind(holder)
            .bind(host)
            .bind(ttl.as_secs_f64())
            .bind(seen)
            .fetch_optional(self.pool())
            .await
    }

    /// Renew `holder`'s lease. `false` when the lease is not `holder`'s or it
    /// let the lease go.
    ///
    /// # Errors
    ///
    /// Any database error.
    pub async fn renew_lease(&self, holder: Uuid, ttl: Duration) -> Result<bool, sqlx::Error> {
        let statement = "UPDATE ledger.fleet_lease \
                SET expires_at = now() + $2 * interval '1 second', \
                    renewals = renewals + 1, \
                    ttl_ms = round($2 * 1000) \
              WHERE id = 1 AND holder = $1 AND NOT released";
        let renewed = sqlx::query(statement)
            .bind(holder)
            .bind(ttl.as_secs_f64())
            .execute(self.pool())
            .await?
            .rows_affected();
        Ok(renewed > 0)
    }

    /// Let `holder`'s lease go, so the standby need not wait out its length.
    /// Nothing when the lease is not `holder`'s.
    ///
    /// # Errors
    ///
    /// Any database error.
    pub async fn release_lease(&self, holder: Uuid) -> Result<(), sqlx::Error> {
        sqlx::query(
            "UPDATE ledger.fleet_lease \
                SET expires_at = now(), renewals = renewals + 1, released = true \
              WHERE id = 1 AND holder = $1",
        )
        .bind(holder)
        .execute(self.pool())
        .await?;
        Ok(())
    }

    /// Who holds the lease, or `None` when no run ever took it.
    ///
    /// # Errors
    ///
    /// Any database error.
    pub async fn lease_holder(&self) -> Result<Option<LeaseHolder>, sqlx::Error> {
        let statement = "SELECT holder, host, generation, renewals, released, ttl_ms \
               FROM ledger.fleet_lease WHERE id = 1";
        let row: Option<(Uuid, String, i64, i64, bool, Option<i64>)> = sqlx::query_as(statement)
            .fetch_optional(self.pool())
            .await?;
        Ok(row.map(
            |(holder, host, generation, renewals, released, ttl_ms)| LeaseHolder {
                holder,
                host,
                generation,
                renewals,
                released,
                ttl: ttl_ms
                    .and_then(|ms| u64::try_from(ms).ok())
                    .map(Duration::from_millis),
            },
        ))
    }
}

/// Wait in standby until run `holder` on `host` takes the lease, asking every
/// `terms.renew_every`. `on_event` hears who holds it and whether this build
/// can read the ledger, each time either changes. A build too old for the
/// ledger never takes the lease (ADR-077).
///
/// It takes a lease no run ever took, one let go, or one whose renewal count
/// has stood still since this run first read it for the longer of `terms.ttl`
/// and the length the holder recorded: first read after the renewal that wrote
/// it, so the holder's guard, which ran from that renewal's start, has run out
/// by then even when the pair's two runs were configured differently.
pub async fn wait_for_lease(
    ledger: &Ledger,
    holder: Uuid,
    host: &str,
    terms: LeaseTerms,
    mut on_event: impl FnMut(StandbyEvent<'_>),
) -> HeldLease {
    let mut last_seen: Option<Option<(Uuid, bool)>> = None;
    let mut last_compat: Option<Compat> = None;
    let mut still: Option<(i64, Instant)> = None;
    let mut told_too_old = false;
    loop {
        let mut holder_read = false;
        let began = Instant::now();
        let compat = ledger.compat().await;
        let mut too_old = matches!(&compat, Err(e) if ledger::schema_too_old(e));
        if let Ok(compat) = compat
            && last_compat != Some(compat)
        {
            on_event(StandbyEvent::Compat(compat));
            last_compat = Some(compat);
        }
        let readable = matches!(compat, Ok(Compat::Readable));
        match ledger.lease_holder().await {
            Ok(current) => {
                holder_read = true;
                let read = Instant::now();
                let due = match &current {
                    None => true,
                    Some(h) if h.released || h.holder == holder => true,
                    Some(h) => match still {
                        Some((n, since)) if n == h.renewals => {
                            read >= since + terms.ttl.max(h.ttl.unwrap_or_default())
                        }
                        _ => {
                            still = Some((h.renewals, read));
                            false
                        }
                    },
                };
                if due && readable {
                    let asked = Instant::now();
                    let seen = current.as_ref().map(|h| h.renewals);
                    match ledger.try_take_lease(holder, host, terms.ttl, seen).await {
                        Ok(Some(generation)) => {
                            return HeldLease {
                                generation,
                                valid_until: terms.valid_until(asked),
                            };
                        }
                        Ok(None) => still = None,
                        Err(e) => {
                            too_old |= ledger::schema_too_old(&e);
                            tracing::debug!("active lease: the ledger did not answer: {e}");
                        }
                    }
                }
                let key = current.as_ref().map(|h| (h.holder, h.released));
                if last_seen != Some(key) {
                    on_event(StandbyEvent::Holder(current.as_ref()));
                    last_seen = Some(key);
                }
            }
            Err(e) => {
                too_old |= ledger::schema_too_old(&e);
                tracing::debug!("active lease: the ledger did not answer: {e}");
            }
        }
        if too_old && !told_too_old {
            on_event(StandbyEvent::LedgerTooOld);
            told_too_old = true;
        } else if !too_old && holder_read {
            // The phase `LedgerTooOld` set holds until the lease row reads again
            // (a poll that fails for another reason proves nothing), and only
            // then is the standby told it is a plain one.
            if told_too_old {
                if readable {
                    on_event(StandbyEvent::Compat(Compat::Readable));
                    last_compat = Some(Compat::Readable);
                } else {
                    last_compat = None;
                }
            }
            told_too_old = false;
        }
        tokio::time::sleep_until(began + terms.renew_every).await;
    }
}

/// Keep `lease` for run `holder` in the ledger: see [`hold_lease`].
pub async fn keep_lease(
    ledger: &Ledger,
    holder: Uuid,
    lease: HeldLease,
    terms: LeaseTerms,
    beat: &LoopBeat,
) -> LeaseLost {
    hold_lease(
        || async move {
            ledger
                .renew_lease(holder, terms.ttl)
                .await
                .map_err(|e| e.to_string())
        },
        lease,
        terms,
        beat,
    )
    .await
}

/// Keep `lease` through `renew` — `Ok(true)` renewed, `Ok(false)` the lease is
/// another run's, `Err` not confirmed — every `terms.renew_every`, and return
/// once it is lost. Returns [`LeaseLost::Unconfirmed`] as soon as the guard runs
/// out without a confirmed renewal, whatever the other side is doing, and
/// [`LeaseLost::LoopStalled`] once `beat` is late by half the lease.
pub async fn hold_lease<Renew>(
    mut renew: impl FnMut() -> Renew,
    lease: HeldLease,
    terms: LeaseTerms,
    beat: &LoopBeat,
) -> LeaseLost
where
    Renew: Future<Output = Result<bool, String>>,
{
    let mut valid_until = lease.valid_until;
    let mut next = Instant::now() + terms.renew_every;
    loop {
        if Instant::now() >= valid_until {
            return LeaseLost::Unconfirmed;
        }
        tokio::time::sleep_until(next.min(valid_until)).await;
        if Instant::now() >= valid_until {
            return LeaseLost::Unconfirmed;
        }
        let began = Instant::now();
        if let Some(late) = beat.stalled(began, terms.ttl / 2) {
            tracing::error!(
                "active lease: the fleet loop is {} ms past its beat — not renewing",
                late.as_millis()
            );
            return LeaseLost::LoopStalled;
        }
        let asked = tokio::time::timeout_at(valid_until, renew()).await;
        match asked {
            Ok(Ok(true)) => valid_until = terms.valid_until(began),
            Ok(Ok(false)) => return LeaseLost::Taken,
            Ok(Err(e)) => tracing::warn!("active lease: renewal failed: {e}"),
            Err(_) => return LeaseLost::Unconfirmed,
        }
        next = began + terms.renew_every;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ha_is_off_unless_asked() {
        assert_eq!(HaMode::from_env_value(None), Ok(HaMode::Off));
        assert_eq!(HaMode::from_env_value(Some("OFF")), Ok(HaMode::Off));
        assert_eq!(
            HaMode::from_env_value(Some(" external ")),
            Ok(HaMode::External)
        );
        assert_eq!(HaMode::from_env_value(Some("Builtin")), Ok(HaMode::Builtin));
        assert!(HaMode::from_env_value(Some("on")).is_err());
    }

    #[test]
    fn a_loop_is_stalled_once_its_quiet_runs_out_by_the_limit() {
        let beat = LoopBeat::default();
        let limit = Duration::from_secs(5);
        let at = |secs: u64| Instant::now() + Duration::from_secs(secs);
        assert_eq!(beat.stalled(at(60), limit), None, "unarmed");

        beat.beat(Duration::from_secs(20));
        assert_eq!(
            beat.stalled(at(24), limit),
            None,
            "a long sleep is not a stall"
        );
        let late = beat.stalled(at(27), limit).expect("stalled");
        assert!(
            late >= Duration::from_secs(7) && late < Duration::from_secs(8),
            "{late:?}"
        );

        beat.beat(Duration::from_millis(200));
        assert_eq!(beat.stalled(at(1), limit), None, "beating again");

        beat.retire();
        beat.beat(Duration::ZERO);
        assert_eq!(beat.stalled(at(60), limit), None, "retired stays retired");
    }

    #[test]
    fn lease_terms_are_fifths_of_the_ttl() {
        let terms = LeaseTerms::from_env_value(None).expect("default");
        assert_eq!(terms.ttl, DEFAULT_TTL);
        assert_eq!(terms.renew_every, Duration::from_secs(2));
        assert_eq!(terms.margin, Duration::from_secs(2));
        let terms = LeaseTerms::from_env_value(Some("20")).expect("20 s");
        assert_eq!(terms.renew_every, Duration::from_secs(4));
        assert!(LeaseTerms::from_env_value(Some("4")).is_err());
        assert!(LeaseTerms::from_env_value(Some("ten")).is_err());
    }

    #[test]
    fn a_holder_stops_a_margin_before_the_lease_lapses() {
        let terms = LeaseTerms::for_ttl(Duration::from_secs(10));
        let began = Instant::now();
        assert_eq!(terms.valid_until(began), began + Duration::from_secs(8));
    }
}
