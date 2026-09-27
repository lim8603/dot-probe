//! The active lease of a pair that keeps two databases, held at Solution
//! (TASK-193 R10b · ADR-081 D9).
//!
//! With `FLEET_HA_DB=replicated` each fleet writes its own ledger database, the
//! primary streaming synchronously to the other host's. A lease row in either
//! database would be two leases, so Solution holds it as the third vote
//! (`FleetWitnessService`). The holder keeps it with the same guard and loop beat
//! as the ledger lease ([`crate::lease::hold_lease`]) and reports with each
//! renewal whether the other host's database is a synchronous standby — Solution
//! promotes a standby on its own only when it was.

use std::time::Duration;

use probe_proto::fleetsignal as pb;
use probe_proto::fleetsignal::fleet_witness_service_client::FleetWitnessServiceClient;
use tokio::time::Instant;
use uuid::Uuid;

use crate::lease::{HeldLease, LeaseLost, LeaseTerms, LoopBeat};
use crate::ledger::Ledger;
use crate::pair::Peers;
use crate::replication::SyncGuard;

/// `FLEET_HA_DB`: whether the pair shares one ledger database or keeps two.
pub const ENV_HA_DB: &str = "FLEET_HA_DB";

/// `FLEET_PAIR_ID`: the pair as Solution knows it (`/fleet-pairs`).
pub const ENV_PAIR_ID: &str = "FLEET_PAIR_ID";

/// Where a pair keeps its ledger.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HaDb {
    /// One database both fleets reach: the lease is a row in it (ADR-081 D7).
    Shared,
    /// A database per host, replicated synchronously: the lease is at Solution.
    Replicated,
}

impl HaDb {
    /// Reads `FLEET_HA_DB`: unset or `shared` is [`HaDb::Shared`].
    ///
    /// # Errors
    ///
    /// Any other value than `shared` or `replicated`.
    pub fn from_env_value(raw: Option<&str>) -> Result<Self, String> {
        match raw.map(str::trim) {
            None | Some("") => Ok(Self::Shared),
            Some(v) if v.eq_ignore_ascii_case("shared") => Ok(Self::Shared),
            Some(v) if v.eq_ignore_ascii_case("replicated") => Ok(Self::Replicated),
            Some(v) => Err(format!(
                "{ENV_HA_DB}=`{v}`: expected `shared` or `replicated`"
            )),
        }
    }
}

/// Solution's witness for one pair, as this fleet reaches it.
#[derive(Clone, Debug)]
pub struct Witness {
    addr: String,
    pair_id: Uuid,
    host: String,
    ttl: Duration,
}

impl Witness {
    /// The witness at `addr` (`host:port`, the fleet-signal surface) for pair
    /// `pair_id`, asked by this `host` on leases of `ttl`.
    #[must_use]
    pub fn new(addr: String, pair_id: Uuid, host: String, ttl: Duration) -> Self {
        Self {
            addr,
            pair_id,
            host,
            ttl,
        }
    }

    async fn client(&self) -> Result<FleetWitnessServiceClient<tonic::transport::Channel>, String> {
        // An answer later than a renewal period is as good as none.
        let wait = self.ttl / 5;
        let channel = probe_tls::grpc::endpoint_for(&self.addr)
            .map_err(|e| format!("{e:#}"))?
            .connect_timeout(wait)
            .timeout(wait)
            .connect()
            .await
            .map_err(|e| format!("witness at {} is unreachable: {e}", self.addr))?;
        Ok(FleetWitnessServiceClient::new(channel))
    }

    /// The pair this witness holds the lease of.
    #[must_use]
    pub fn pair_id(&self) -> Uuid {
        self.pair_id
    }

    fn ttl_ms(&self) -> u32 {
        u32::try_from(self.ttl.as_millis()).unwrap_or(u32::MAX)
    }

    /// Ask for the lease for run `epoch`.
    ///
    /// # Errors
    ///
    /// The witness did not answer.
    pub async fn claim(&self, epoch: Uuid) -> Result<pb::LeaseAnswer, String> {
        self.client()
            .await?
            .claim_lease(pb::ClaimLeaseRequest {
                envelope: None,
                pair_id: self.pair_id.to_string(),
                fleet_epoch: epoch.to_string(),
                host: self.host.clone(),
                ttl_ms: self.ttl_ms(),
            })
            .await
            .map(tonic::Response::into_inner)
            .map_err(|e| e.message().to_owned())
    }

    /// Renew run `epoch`'s lease, reporting the other host's database.
    ///
    /// # Errors
    ///
    /// The witness did not answer.
    pub async fn renew(
        &self,
        epoch: Uuid,
        standby: pb::StandbyDb,
    ) -> Result<pb::LeaseAnswer, String> {
        self.client()
            .await?
            .renew_lease(pb::RenewLeaseRequest {
                envelope: None,
                pair_id: self.pair_id.to_string(),
                fleet_epoch: epoch.to_string(),
                host: self.host.clone(),
                ttl_ms: self.ttl_ms(),
                standby_db: standby.into(),
            })
            .await
            .map(tonic::Response::into_inner)
            .map_err(|e| e.message().to_owned())
    }

    /// Let run `epoch`'s lease go on a clean stop.
    ///
    /// # Errors
    ///
    /// The witness did not answer.
    pub async fn release(&self, epoch: Uuid) -> Result<bool, String> {
        self.client()
            .await?
            .release_lease(pb::ReleaseLeaseRequest {
                envelope: None,
                pair_id: self.pair_id.to_string(),
                fleet_epoch: epoch.to_string(),
            })
            .await
            .map(|answer| answer.into_inner().granted)
            .map_err(|e| e.message().to_owned())
    }
}

/// Wait until the witness grants run `epoch` the lease, asking only while
/// `ready` says this fleet can take over (it reads the ledger it would run on).
/// `on_refusal` hears each new reason it is refused for, and `unreachable` while
/// the witness does not answer, with the holder or the error.
pub async fn wait_for_witness_lease<Ready>(
    witness: &Witness,
    epoch: Uuid,
    terms: LeaseTerms,
    mut ready: impl FnMut() -> Ready,
    mut on_refusal: impl FnMut(&str, &str),
) -> HeldLease
where
    Ready: Future<Output = bool>,
{
    let mut said = String::new();
    loop {
        let asked = Instant::now();
        if !ready().await {
            tokio::time::sleep_until(asked + terms.renew_every).await;
            continue;
        }
        let (reason, detail) = match witness.claim(epoch).await {
            Ok(answer) if answer.granted => {
                return HeldLease {
                    generation: i64::try_from(answer.generation).unwrap_or(i64::MAX),
                    valid_until: terms.valid_until(asked),
                };
            }
            Ok(answer) => (answer.reason, answer.holder_host),
            Err(e) => ("unreachable".to_owned(), e),
        };
        if reason != said {
            on_refusal(&reason, &detail);
            said = reason;
        }
        tokio::time::sleep_until(asked + terms.renew_every).await;
    }
}

/// What keeps a replicated pair's lease with the active fleet: the witness, the
/// other fleet's vote when one is named, and the replication guard.
#[derive(Clone, Copy, Debug)]
pub struct PairKeeping<'a> {
    pub witness: &'a Witness,
    pub peers: Option<&'a Peers>,
    pub guard: Option<&'a SyncGuard>,
}

/// Keep run `epoch`'s lease at the witness, reporting how `ledger`'s synchronous
/// standby stands with every renewal, and beat `peers` — the other fleet — with
/// the same report at the same time: while the witness does not answer, the
/// other fleet's vote keeps the lease ([`crate::pair::vote`]). Once a vote heard
/// the report, `guard` brings the database's replication in step with it. See
/// [`crate::lease::hold_lease`].
pub async fn keep_witness_lease(
    pair: PairKeeping<'_>,
    ledger: &Ledger,
    epoch: Uuid,
    lease: HeldLease,
    terms: LeaseTerms,
    beat: &LoopBeat,
) -> LeaseLost {
    let PairKeeping {
        witness,
        peers,
        guard,
    } = pair;
    let generation = lease.generation;
    // The database only informs a renewal: a slow one reports the standby unknown
    // and leaves the replication for the next renewal, rather than letting the
    // renewal outlast the guard while the witness grants it.
    let budget = terms.renew_every / 2;
    crate::lease::hold_lease(
        || async move {
            let standby = tokio::time::timeout(budget, standby_db(ledger))
                .await
                .unwrap_or(pb::StandbyDb::Unknown);
            let renewed = async {
                let answer = witness.renew(epoch, standby).await?;
                if !answer.granted {
                    tracing::error!(reason = %answer.reason, "active lease: the witness refused the renewal");
                }
                Ok(answer.granted)
            };
            let (renewed, beaten) = match peers {
                Some(peers) => {
                    let (renewed, beaten) =
                        tokio::join!(renewed, peers.beat(epoch, generation, standby));
                    (renewed, Some(beaten))
                }
                None => (renewed.await, None),
            };
            if let (Err(e), Some(Ok(true))) = (&renewed, &beaten) {
                tracing::warn!("active lease: the witness did not answer ({e}); kept on the other fleet's vote");
            }
            if let (Err(_), Some(Ok(false))) = (&renewed, &beaten) {
                tracing::error!("active lease: the other fleet holds the lease");
            }
            let voted = crate::pair::vote(renewed, beaten);
            if let (Some(guard), Ok(true)) = (guard, &voted)
                && tokio::time::timeout(budget, guard.reconcile(ledger, standby))
                    .await
                    .is_err()
            {
                tracing::warn!("replication: the database did not answer in time; next renewal");
            }
            voted
        },
        lease,
        terms,
        beat,
    )
    .await
}

/// How this database's synchronous standby stands: [`pb::StandbyDb::Synchronous`]
/// while one confirms commits, [`pb::StandbyDb::Behind`] when none does (missing,
/// or catching up), [`pb::StandbyDb::Unknown`] when the database did not say.
/// A role without `pg_read_all_stats` sees no states and reports behind — the
/// cautious answer, since only a synchronous standby is promoted on its own.
pub async fn standby_db(ledger: &Ledger) -> pb::StandbyDb {
    let synchronous: Result<bool, sqlx::Error> = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM pg_stat_replication WHERE sync_state = 'sync')",
    )
    .fetch_one(ledger.pool())
    .await;
    match synchronous {
        Ok(true) => pb::StandbyDb::Synchronous,
        Ok(false) => pb::StandbyDb::Behind,
        Err(e) => {
            tracing::debug!("active lease: could not read the standby's state: {e}");
            pb::StandbyDb::Unknown
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pair_shares_its_ledger_unless_asked() {
        assert_eq!(HaDb::from_env_value(None), Ok(HaDb::Shared));
        assert_eq!(
            HaDb::from_env_value(Some(" Replicated ")),
            Ok(HaDb::Replicated)
        );
        assert!(HaDb::from_env_value(Some("two")).is_err());
    }
}
