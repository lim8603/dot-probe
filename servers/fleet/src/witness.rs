//! The active lease of a pair that keeps two databases, held at Solution.
//! See ADR-081 D9.
//!
//! With `FLEET_HA_DB=replicated` each fleet writes its own ledger database, the
//! primary streaming synchronously to the other host's. A lease row in either
//! database would be two leases, so Solution holds it as the third vote
//! (`FleetWitnessService`). The holder keeps it with the same guard and loop beat
//! as the ledger lease ([`crate::lease::hold_lease`]) and reports with each
//! renewal whether the other host's database is a synchronous standby — Solution
//! promotes a standby on its own only when it was.
//!
//! Each fleet also reports its own database: the holder whether it promoted it with the
//! lease, a standby that does not claim every renewal period. From these the witness
//! judges an old primary and has its host's agent rejoin it; what it records comes back
//! with the holder's renewals as notices the fleet raises as alarms and acknowledges
//! ([`NoticeDesk`]). See ADR-083.

use std::collections::HashSet;
use std::sync::{Mutex, OnceLock};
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

    /// How long reaching the witness, and then its answer, may each take: an
    /// answer later than a renewal period is as good as none.
    fn wait(&self) -> Duration {
        self.ttl / 5
    }

    /// One call to the witness whole within twice [`Self::wait`]: the channel's
    /// timeout ends at the response headers, and a witness that stalls after
    /// them would hold the lease loop.
    async fn within<T>(
        &self,
        call: impl std::future::Future<Output = Result<T, String>>,
    ) -> Result<T, String> {
        let bound = self.wait() * 2;
        tokio::time::timeout(bound, call)
            .await
            .map_err(|_| format!("witness at {} did not answer within {bound:?}", self.addr))?
    }

    async fn client(&self) -> Result<FleetWitnessServiceClient<tonic::transport::Channel>, String> {
        let wait = self.wait();
        let endpoint = probe_tls::grpc::endpoint_for(&self.addr)
            .map_err(|e| format!("{e:#}"))?
            .connect_timeout(wait)
            .timeout(wait);
        let channel = probe_tls::grpc::connect(&endpoint)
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
    pub async fn claim(
        &self,
        epoch: Uuid,
        own_db: Option<pb::OwnDb>,
        peer_unheard: bool,
    ) -> Result<pb::LeaseAnswer, String> {
        self.within(async {
            self.client()
                .await?
                .claim_lease(pb::ClaimLeaseRequest {
                    envelope: None,
                    pair_id: self.pair_id.to_string(),
                    fleet_epoch: epoch.to_string(),
                    host: self.host.clone(),
                    ttl_ms: self.ttl_ms(),
                    own_db,
                    peer_unheard,
                })
                .await
                .map(tonic::Response::into_inner)
                .map_err(|e| e.message().to_owned())
        })
        .await
    }

    /// Renew run `epoch`'s lease, reporting the other host's database and its own, and
    /// acknowledging the notices raised since the last renewal.
    ///
    /// # Errors
    ///
    /// The witness did not answer.
    pub async fn renew(
        &self,
        epoch: Uuid,
        standby: pb::StandbyDb,
        own_db: Option<pb::OwnDb>,
        acked_notices: Vec<i64>,
    ) -> Result<pb::LeaseAnswer, String> {
        self.within(async {
            self.client()
                .await?
                .renew_lease(pb::RenewLeaseRequest {
                    envelope: None,
                    pair_id: self.pair_id.to_string(),
                    fleet_epoch: epoch.to_string(),
                    host: self.host.clone(),
                    ttl_ms: self.ttl_ms(),
                    standby_db: standby.into(),
                    own_db,
                    acked_notices,
                })
                .await
                .map(tonic::Response::into_inner)
                .map_err(|e| e.message().to_owned())
        })
        .await
    }

    /// Report this host's database while standing by without claiming.
    ///
    /// # Errors
    ///
    /// The witness did not answer.
    pub async fn report(&self, epoch: Uuid, own_db: Option<pb::OwnDb>) -> Result<(), String> {
        self.within(async {
            self.client()
                .await?
                .report_database(pb::ReportDatabaseRequest {
                    envelope: None,
                    pair_id: self.pair_id.to_string(),
                    fleet_epoch: epoch.to_string(),
                    host: self.host.clone(),
                    own_db,
                })
                .await
                .map(drop)
                .map_err(|e| e.message().to_owned())
        })
        .await
    }

    /// Let run `epoch`'s lease go on a clean stop.
    ///
    /// # Errors
    ///
    /// The witness did not answer.
    pub async fn release(&self, epoch: Uuid) -> Result<bool, String> {
        self.within(async {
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
        })
        .await
    }
}

/// Wait until the witness grants run `epoch` the lease, asking only while
/// `ready` says this fleet can take over (it reads the ledger it would run on).
/// `on_refusal` hears each new reason it is refused for, and `unreachable` while
/// the witness does not answer, with the holder or the error. Every period this
/// fleet's own database (`own_db`) goes with the claim, or, while not ready, in a
/// report: that is how the witness learns this host holds an old primary.
pub async fn wait_for_witness_lease<Ready, Own>(
    witness: &Witness,
    epoch: Uuid,
    terms: LeaseTerms,
    mut ready: impl FnMut() -> Ready,
    mut own_db: impl FnMut() -> Own,
    mut peer_unheard: impl FnMut() -> bool,
    mut on_refusal: impl FnMut(&str, &str),
) -> HeldLease
where
    Ready: Future<Output = bool>,
    Own: Future<Output = Option<pb::OwnDb>>,
{
    let mut said = String::new();
    loop {
        let asked = Instant::now();
        if !ready().await {
            if let Err(e) = witness.report(epoch, own_db().await).await {
                tracing::debug!("standby: could not report this host's database: {e}");
            }
            tokio::time::sleep_until(asked + terms.renew_every).await;
            continue;
        }
        let unheard = peer_unheard();
        let (reason, detail) = match witness.claim(epoch, own_db().await, unheard).await {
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
/// other fleet's vote when one is named, and the replication guard; whether this
/// run promoted its database when it took the lease; and where the witness's
/// notices go.
#[derive(Clone, Copy, Debug)]
pub struct PairKeeping<'a> {
    pub witness: &'a Witness,
    pub peers: Option<&'a Peers>,
    pub guard: Option<&'a SyncGuard>,
    /// Set once this run has promoted its database, or found it primary
    /// already. The lease is kept from the moment it is taken, through the
    /// promotion and the migration; until this is set a renewal carries none of
    /// the database's facts and leaves its replication alone, since a primary
    /// read while the promotion completes would report as one this run did not
    /// promote, and the witness would hold the old primary for a person.
    pub promoted: &'a OnceLock<bool>,
    pub notices: Option<&'a NoticeDesk>,
}

/// The witness's notices on their way to the fleet loop and back as acknowledgements.
///
/// A notice is handed on once, and acknowledged only after the loop raised its alarm
/// and a renewal carrying the acknowledgement was answered. A fleet that dies in
/// between leaves the notice to the witness, which sends it to the next holder.
#[derive(Debug)]
pub struct NoticeDesk {
    sender: tokio::sync::mpsc::UnboundedSender<pb::PairNotice>,
    receiver: Mutex<Option<tokio::sync::mpsc::UnboundedReceiver<pb::PairNotice>>>,
    handed_on: Mutex<HashSet<i64>>,
    raised: Mutex<Vec<i64>>,
}

impl Default for NoticeDesk {
    fn default() -> Self {
        let (sender, receiver) = tokio::sync::mpsc::unbounded_channel();
        Self {
            sender,
            receiver: Mutex::new(Some(receiver)),
            handed_on: Mutex::new(HashSet::new()),
            raised: Mutex::new(Vec::new()),
        }
    }
}

impl NoticeDesk {
    /// The notices handed on, for the one task that raises them.
    pub fn take_receiver(&self) -> Option<tokio::sync::mpsc::UnboundedReceiver<pb::PairNotice>> {
        self.receiver
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take()
    }

    /// Hands on each notice not handed on yet.
    pub fn hand_on(&self, notices: Vec<pb::PairNotice>) {
        let mut handed_on = self
            .handed_on
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        for notice in notices {
            if handed_on.insert(notice.id) {
                let _ = self.sender.send(notice);
            }
        }
    }

    /// Notice `id` was raised.
    pub fn raised(&self, id: i64) {
        self.raised
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push(id);
    }

    /// The raised notices a renewal acknowledges.
    #[must_use]
    pub fn to_acknowledge(&self) -> Vec<i64> {
        self.raised
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    /// The witness heard `acked`: forget them.
    pub fn acknowledged(&self, acked: &[i64]) {
        self.raised
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .retain(|id| !acked.contains(id));
        let mut handed_on = self
            .handed_on
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        for id in acked {
            handed_on.remove(id);
        }
    }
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
        promoted,
        notices,
    } = pair;
    let generation = lease.generation;
    // The database only informs a renewal: a slow one reports the standby unknown
    // and leaves the replication for the next renewal, rather than letting the
    // renewal outlast the guard while the witness grants it.
    let budget = terms.renew_every / 2;
    crate::lease::hold_lease(
        || async move {
            let promoted = promoted.get().copied();
            let (standby, own) = match promoted {
                Some(promoted) => tokio::time::timeout(budget, async {
                    tokio::join!(standby_db(ledger), own_db(ledger, promoted))
                })
                .await
                .unwrap_or((pb::StandbyDb::Unknown, None)),
                None => (pb::StandbyDb::Unknown, None),
            };
            let renewed = async {
                let acked = notices.map(NoticeDesk::to_acknowledge).unwrap_or_default();
                let answer = witness.renew(epoch, standby, own, acked.clone()).await?;
                if !answer.granted {
                    tracing::error!(reason = %answer.reason, "active lease: the witness refused the renewal");
                }
                // Only a granted renewal was heard as the holder's acknowledgement.
                if let Some(desk) = notices
                    && answer.granted
                {
                    desk.acknowledged(&acked);
                    desk.hand_on(answer.notices);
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
            if let (Some(guard), Ok(true), Some(_)) = (guard, &voted, promoted)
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

/// This fleet's own database: primary or standby and, on a primary, the timeline it
/// writes on. `None` when the database did not say.
pub async fn own_db(ledger: &Ledger, promoted: bool) -> Option<pb::OwnDb> {
    let read: Result<(bool, Option<String>), sqlx::Error> = sqlx::query_as(
        "SELECT pg_is_in_recovery(),
                CASE WHEN pg_is_in_recovery() THEN NULL
                     ELSE pg_walfile_name(pg_current_wal_lsn()) END",
    )
    .fetch_one(ledger.pool())
    .await;
    match read {
        Ok((true, _)) => Some(pb::OwnDb {
            role: pb::DbRole::Standby.into(),
            timeline: 0,
            promoted: false,
        }),
        Ok((false, walfile)) => Some(pb::OwnDb {
            role: pb::DbRole::Primary.into(),
            timeline: walfile
                .as_deref()
                .and_then(crate::rejoin::timeline_of_walfile)
                .unwrap_or(0),
            promoted,
        }),
        Err(e) => {
            tracing::debug!("could not read this host's database role: {e}");
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn notice(id: i64) -> pb::PairNotice {
        pb::PairNotice {
            id,
            code: "fleet_db_rejoined".to_owned(),
            ..pb::PairNotice::default()
        }
    }

    #[test]
    fn a_notice_is_handed_on_once_and_acknowledged_only_once_raised() {
        let desk = NoticeDesk::default();
        let mut receiver = desk.take_receiver().unwrap();
        assert!(desk.take_receiver().is_none(), "one raising task");
        desk.hand_on(vec![notice(1), notice(2)]);
        desk.hand_on(vec![notice(1), notice(2)]);
        assert_eq!(receiver.try_recv().unwrap().id, 1);
        assert_eq!(receiver.try_recv().unwrap().id, 2);
        assert!(
            receiver.try_recv().is_err(),
            "sent again, not handed on again"
        );
        assert!(desk.to_acknowledge().is_empty(), "not raised yet");
        desk.raised(1);
        assert_eq!(desk.to_acknowledge(), [1]);
        desk.acknowledged(&[1]);
        assert!(desk.to_acknowledge().is_empty());
    }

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
