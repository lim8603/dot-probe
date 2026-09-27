//! The active lease of a redundant pair (TASK-193 R7).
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

use std::time::Duration;

use tokio::time::Instant;
use uuid::Uuid;

use crate::ledger::{Compat, Ledger};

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
}

impl HaMode {
    /// Reads `FLEET_HA`: unset or `off` is [`HaMode::Off`], `external` is
    /// [`HaMode::External`].
    ///
    /// # Errors
    ///
    /// Any other value, `builtin` included until the fleet's own failover exists.
    pub fn from_env_value(raw: Option<&str>) -> Result<Self, String> {
        match raw.map(str::trim) {
            None | Some("") => Ok(Self::Off),
            Some(v) if v.eq_ignore_ascii_case("off") => Ok(Self::Off),
            Some(v) if v.eq_ignore_ascii_case("external") => Ok(Self::External),
            Some(v) if v.eq_ignore_ascii_case("builtin") => Err(format!(
                "{ENV_HA}=`{v}`: the fleet's own failover is not built yet — use `external` \
                 with the site's failover, or `off`"
            )),
            Some(v) => Err(format!("{ENV_HA}=`{v}`: expected `off` or `external`")),
        }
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
    /// Whether this build can read the ledger, each time that changes. A
    /// standby that cannot does not take the lease.
    Compat(Compat),
}

/// Why a holder gave its lease up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LeaseLost {
    /// The ledger says the lease is no longer this run's.
    Taken,
    /// The ledger did not confirm a renewal before the guard ran out.
    Unconfirmed,
}

impl Ledger {
    /// Take the lease for run `holder` on `host`. With `seen = None` only when
    /// no run ever took it; with `seen = Some(n)` only when its renewal count is
    /// still `n`, so a renewal since then keeps it with its holder. Returns the
    /// generation, or `None` when it was not taken.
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
            return sqlx::query_scalar(
                "INSERT INTO ledger.fleet_lease (id, holder, host, generation, expires_at) \
                 VALUES (1, $1, $2, 1, now() + $3 * interval '1 second') \
                 ON CONFLICT (id) DO NOTHING \
                 RETURNING generation",
            )
            .bind(holder)
            .bind(host)
            .bind(ttl.as_secs_f64())
            .fetch_optional(self.pool())
            .await;
        };
        // Two contenders that read the same count: the second waits on the row
        // lock and re-reads the count the first moved on, so it updates nothing.
        sqlx::query_scalar(
            "UPDATE ledger.fleet_lease \
                SET generation = generation + (holder <> $1)::int, \
                    acquired_at = CASE WHEN holder = $1 THEN acquired_at ELSE now() END, \
                    holder = $1, \
                    host = $2, \
                    renewals = renewals + 1, \
                    released = false, \
                    expires_at = now() + $3 * interval '1 second' \
              WHERE id = 1 AND renewals = $4 \
             RETURNING generation",
        )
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
        let renewed = sqlx::query(
            "UPDATE ledger.fleet_lease \
                SET expires_at = now() + $2 * interval '1 second', \
                    renewals = renewals + 1 \
              WHERE id = 1 AND holder = $1 AND NOT released",
        )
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
        let row: Option<(Uuid, String, i64, i64, bool)> = sqlx::query_as(
            "SELECT holder, host, generation, renewals, released \
               FROM ledger.fleet_lease WHERE id = 1",
        )
        .fetch_optional(self.pool())
        .await?;
        Ok(row.map(
            |(holder, host, generation, renewals, released)| LeaseHolder {
                holder,
                host,
                generation,
                renewals,
                released,
            },
        ))
    }
}

/// Wait in standby until run `holder` on `host` takes the lease, asking every
/// `terms.renew_every`. `on_event` hears who holds it and whether this build
/// can read the ledger, each time either changes. A build too old for the
/// ledger never takes the lease (ADR-077 Amendment 1).
///
/// It takes a lease no run ever took, one let go, or one whose renewal count
/// has stood still for `terms.ttl` since this run first read it: first read
/// after the renewal that wrote it, so the holder's guard, which ran from that
/// renewal's start, has run out by then.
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
    loop {
        let began = Instant::now();
        let compat = ledger.compat().await;
        if let Ok(compat) = compat
            && last_compat != Some(compat)
        {
            on_event(StandbyEvent::Compat(compat));
            last_compat = Some(compat);
        }
        let readable = matches!(compat, Ok(Compat::Readable));
        match ledger.lease_holder().await {
            Ok(current) => {
                let read = Instant::now();
                let due = match &current {
                    None => true,
                    Some(h) if h.released || h.holder == holder => true,
                    Some(h) => match still {
                        Some((n, since)) if n == h.renewals => read >= since + terms.ttl,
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
                        Err(e) => tracing::debug!("active lease: the ledger did not answer: {e}"),
                    }
                }
                let key = current.as_ref().map(|h| (h.holder, h.released));
                if last_seen != Some(key) {
                    on_event(StandbyEvent::Holder(current.as_ref()));
                    last_seen = Some(key);
                }
            }
            Err(e) => tracing::debug!("active lease: the ledger did not answer: {e}"),
        }
        tokio::time::sleep_until(began + terms.renew_every).await;
    }
}

/// Keep `lease` for run `holder`: renew it every `terms.renew_every` and
/// return once it is lost. Returns [`LeaseLost::Unconfirmed`] as soon as the
/// guard runs out without a confirmed renewal, whatever the ledger is doing.
pub async fn keep_lease(
    ledger: &Ledger,
    holder: Uuid,
    lease: HeldLease,
    terms: LeaseTerms,
) -> LeaseLost {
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
        let asked =
            tokio::time::timeout_at(valid_until, ledger.renew_lease(holder, terms.ttl)).await;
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
        let builtin = HaMode::from_env_value(Some("builtin")).expect_err("not built yet");
        assert!(builtin.contains("not built yet"), "{builtin}");
        assert!(HaMode::from_env_value(Some("on")).is_err());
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
