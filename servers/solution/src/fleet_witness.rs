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
//! lease waits a while for the main before the backup may take it. See ADR-082.
//!
//! The two fleets of a pair must run one lease length. The active keeps running
//! on the standby's vote for its own length, and the standby counts the active's
//! silence on its own: a standby with a shorter length could claim while the
//! active still runs. A lapse is therefore waited for the longest length known,
//! and a lapsed holder's lease is not given to the other host when their lengths
//! differ.

use std::collections::HashMap;
use std::time::Duration;

use probe_proto::fleetsignal as pb;
use probe_proto::fleetsignal::fleet_witness_service_server::FleetWitnessService;
use sqlx::PgPool;
use tokio::sync::Mutex;
use tokio::time::Instant;
use tonic::{Request, Response, Status};
use uuid::Uuid;

/// Lease length assumed when a request names none.
const DEFAULT_TTL: Duration = Duration::from_secs(10);

/// How many lease lengths a new pair's first lease waits for its main host.
const MAIN_WAIT_LEASES: u32 = 3;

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
}

impl PairLease {
    fn member(&self, host: &str) -> bool {
        host == self.main_host || host == self.backup_host
    }
}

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
/// has stayed silent for [`MAIN_WAIT_LEASES`] lease lengths since then (the main
/// down when the pair first starts). After a restart of this server the wait
/// starts over, which only delays the backup. See ADR-082.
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
        let other_host = lease.holder_host.as_deref() != Some(host);
        if other_host && lease.holder_ttl.is_some_and(|held| held != ttl) {
            return Verdict::Refused("lease_length_differs");
        }
    }
    // Free or lapsed. The host that held it last owns the primary database; the
    // other host may take it only from a standby the holder reported synchronous.
    let first = lease.generation == 0;
    if first
        && host != lease.main_host
        && now.saturating_duration_since(first_claim) < ttl * MAIN_WAIT_LEASES
    {
        return Verdict::Refused("waiting_for_main");
    }
    let same_host = lease.holder_host.as_deref() == Some(host);
    if first || same_host || lease.standby_db == StandbyDb::Synchronous {
        Verdict::Granted { taken: true }
    } else {
        Verdict::Refused("standby_behind")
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
}

impl FleetWitness {
    #[must_use]
    pub fn new(pool: PgPool) -> Self {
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

type Row = (
    String,
    String,
    Option<Uuid>,
    Option<String>,
    Option<i32>,
    i64,
    String,
);

async fn lock_pair(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    id: Uuid,
) -> Result<Option<PairLease>, Status> {
    let row: Option<Row> = sqlx::query_as(
        "SELECT main_host, backup_host, holder_epoch, holder_host, lease_ttl_ms, generation, standby_db
           FROM fleet_pairs WHERE id = $1 FOR UPDATE",
    )
    .bind(id)
    .fetch_optional(&mut **tx)
    .await
    .map_err(|e| internal(&e))?;
    Ok(row.map(
        |(main_host, backup_host, holder_epoch, holder_host, ttl_ms, generation, standby_db)| {
            PairLease {
                main_host,
                backup_host,
                holder_epoch,
                holder_host,
                holder_ttl: ttl_ms
                    .and_then(|ms| u64::try_from(ms).ok())
                    .map(Duration::from_millis),
                generation,
                standby_db: StandbyDb::from_column(&standby_db),
            }
        },
    ))
}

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
    }
}

fn unknown_pair() -> pb::LeaseAnswer {
    pb::LeaseAnswer {
        envelope: None,
        granted: false,
        generation: 0,
        holder_host: String::new(),
        reason: "unknown_pair".to_owned(),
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
        let first_claim = *memory.first_claims.entry(id).or_insert(now);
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
        let reason = match verdict {
            Verdict::Refused(reason) => reason,
            Verdict::Granted { taken } => {
                if taken {
                    lease.generation += 1;
                    lease.holder_epoch = Some(epoch);
                    lease.holder_host = Some(req.host.clone());
                    lease.holder_ttl = Some(ttl);
                    lease.standby_db = StandbyDb::Unknown;
                    sqlx::query(
                        "UPDATE fleet_pairs SET holder_epoch = $2, holder_host = $3,
                                generation = $4, lease_ttl_ms = $5, standby_db = 'unknown',
                                updated_at = now()
                          WHERE id = $1",
                    )
                    .bind(id)
                    .bind(epoch)
                    .bind(&req.host)
                    .bind(lease.generation)
                    .bind(i32::try_from(ttl.as_millis()).unwrap_or(i32::MAX))
                    .execute(&mut *tx)
                    .await
                    .map_err(|e| internal(&e))?;
                    tracing::warn!(pair = %id, host = %req.host, generation = lease.generation,
                                   "fleet pair lease taken");
                }
                memory.seen.insert(
                    id,
                    Seen {
                        epoch,
                        at: now,
                        ttl,
                    },
                );
                ""
            }
        };
        tx.commit().await.map_err(|e| internal(&e))?;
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
                memory.seen.insert(
                    id,
                    Seen {
                        epoch,
                        at: Instant::now(),
                        ttl,
                    },
                );
                ""
            }
        };
        tx.commit().await.map_err(|e| internal(&e))?;
        Ok(Response::new(answer(reason.is_empty(), &lease, reason)))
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
}

#[cfg(test)]
mod tests {
    use super::*;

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

    #[test]
    fn a_fresh_pair_goes_to_the_first_member_that_asks() {
        let now = Instant::now();
        let claim = |host| judge_claim(&lease(), None, now, now, Uuid::new_v4(), host, TTL, now);
        assert_eq!(claim("a"), Verdict::Granted { taken: true });
        assert_eq!(claim("c"), Verdict::Refused("not_a_member"));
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
}
