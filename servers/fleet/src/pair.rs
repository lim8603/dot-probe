//! The beat between the two fleets of a replicated pair: the second of the
//! three votes. See ADR-081.
//!
//! The active fleet beats the other one with every renewal of its lease at the
//! witness, over each network the pair shares. A standby that hears the beat
//! gives the active its vote and does not claim the lease; it claims only once
//! the beat has been silent for a lease length, and never when the last beat
//! said its database was not a synchronous standby. The active runs on that
//! vote for its own lease length, which the beat carries: the silence waited
//! for is the longer of the two lengths. The active keeps running on
//! the standby's vote while the witness does not answer, and stops when neither
//! answers — the witness's answer, when it comes, decides.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use futures_util::stream::{FuturesUnordered, StreamExt};
use probe_proto::fleetsignal as pb;
use probe_proto::fleetsignal::fleet_pair_service_client::FleetPairServiceClient;
use probe_proto::fleetsignal::fleet_pair_service_server::FleetPairService;
use tokio::time::Instant;
use tonic::{Request, Response, Status};
use uuid::Uuid;

use crate::wire::BootPhase;

/// `FLEET_PAIR_ADDR`: where this fleet hears the other one's beat.
pub const ENV_PAIR_ADDR: &str = "FLEET_PAIR_ADDR";

/// `FLEET_PAIR_PEERS`: the other fleet's beat addresses, one per network.
pub const ENV_PAIR_PEERS: &str = "FLEET_PAIR_PEERS";

/// Beat address unless `FLEET_PAIR_ADDR` sets one.
pub const DEFAULT_PAIR_ADDR: &str = "0.0.0.0:21063";

/// The last beat heard from the other fleet, on this fleet's clock.
#[derive(Clone, Debug)]
struct Heard {
    at: Instant,
    host: String,
    ttl: Duration,
    standby_db: pb::StandbyDb,
}

/// Whether a standby may claim the lease, as far as the other fleet goes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Standing {
    /// Nothing heard yet, and not for a lease length since it began listening.
    Listening,
    /// The active beats: this fleet gives it its vote.
    HearsActive {
        host: String,
        /// It holds its lease for another length than this fleet would: the witness gives
        /// the lapsed lease of one to a fleet of its own length only, so this fleet would
        /// not take over.
        lease_differs: bool,
    },
    /// Silent for a lease length, but the last beat said this host's database
    /// was not a synchronous standby: a failover could lose commits.
    Behind { host: String },
    /// Silent for a lease length: it may claim.
    Quiet,
}

#[derive(Debug)]
struct State {
    since: Instant,
    heard: Option<Heard>,
    active: bool,
    /// Between judging the other fleet silent and the witness's answer: its beat
    /// is heard but given no vote.
    claiming: bool,
}

impl State {
    fn standing(&self, now: Instant, ttl: Duration) -> Standing {
        let recent = |at: Instant, ttl: Duration| now.saturating_duration_since(at) < ttl;
        match &self.heard {
            Some(h) if recent(h.at, ttl.max(h.ttl)) => Standing::HearsActive {
                host: h.host.clone(),
                lease_differs: h.ttl != ttl,
            },
            None if recent(self.since, ttl) => Standing::Listening,
            Some(h) if h.standby_db != pb::StandbyDb::Synchronous => Standing::Behind {
                host: h.host.clone(),
            },
            _ => Standing::Quiet,
        }
    }
}

/// What this fleet heard from the other one, shared by its beat service and
/// its wait for the lease.
#[derive(Clone, Debug)]
pub struct PairVotes {
    pair_id: Uuid,
    host: String,
    state: Arc<Mutex<State>>,
}

impl PairVotes {
    /// Votes of pair `pair_id` on `host`, listening from now.
    #[must_use]
    pub fn new(pair_id: Uuid, host: String) -> Self {
        Self {
            pair_id,
            host,
            state: Arc::new(Mutex::new(State {
                since: Instant::now(),
                heard: None,
                active: false,
                claiming: false,
            })),
        }
    }

    /// Votes listening from `since`, for a test on its own clock.
    #[cfg(test)]
    #[must_use]
    pub fn new_at(pair_id: Uuid, host: String, since: Instant) -> Self {
        let votes = Self::new(pair_id, host);
        votes.state().since = since;
        votes
    }

    fn state(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// How this fleet stands at `now` on leases of `ttl`. A beat counts for the
    /// longer of `ttl` and the lease the active beat with.
    #[must_use]
    pub fn standing(&self, now: Instant, ttl: Duration) -> Standing {
        self.state().standing(now, ttl)
    }

    /// [`standing`](Self::standing), and when it is [`Standing::Quiet`] the start
    /// of a claim: from that moment the other fleet's beat is heard but given no
    /// vote, until the next judgement or [`set_active`](Self::set_active). A vote
    /// given after the silence was judged would keep the other fleet running
    /// past the moment this one takes the lease. Judged and marked under one lock,
    /// so no beat slips in between.
    #[must_use]
    pub fn begin_claim(&self, now: Instant, ttl: Duration) -> Standing {
        let mut state = self.state();
        let standing = state.standing(now, ttl);
        state.claiming = standing == Standing::Quiet;
        standing
    }

    /// Whether no beat of the other fleet has been heard since this one started.
    #[must_use]
    pub fn unheard(&self) -> bool {
        self.state().heard.is_none()
    }

    /// The claim begun with [`begin_claim`](Self::begin_claim) is not made: the
    /// other fleet's beat gets its vote again.
    pub fn end_claim(&self) {
        self.state().claiming = false;
    }

    /// This fleet holds the lease: it refuses the other one's beat from now on.
    pub fn set_active(&self) {
        self.state().active = true;
    }

    /// Answer `beat` heard at `now`, remembering it when the vote is given.
    #[must_use]
    pub fn answer(&self, beat: &pb::BeatRequest, now: Instant) -> pb::BeatAnswer {
        let refused = |reason: &str| pb::BeatAnswer {
            envelope: None,
            granted: false,
            host: self.host.clone(),
            reason: reason.to_owned(),
        };
        if Uuid::parse_str(beat.pair_id.trim()).ok() != Some(self.pair_id) {
            return refused("unknown_pair");
        }
        let mut state = self.state();
        if state.active {
            return refused("active");
        }
        // Heard while claiming too, so a claim the witness refuses leaves this
        // fleet hearing the active one and voting for it again.
        state.heard = Some(Heard {
            at: now,
            host: beat.host.clone(),
            ttl: Duration::from_millis(u64::from(beat.ttl_ms)),
            standby_db: pb::StandbyDb::try_from(beat.standby_db).unwrap_or_default(),
        });
        if state.claiming {
            return refused("claiming");
        }
        pb::BeatAnswer {
            envelope: None,
            granted: true,
            host: self.host.clone(),
            reason: String::new(),
        }
    }
}

/// `FleetPairService` over [`PairVotes`].
#[derive(Clone, Debug)]
pub struct PairService(pub PairVotes);

#[tonic::async_trait]
impl FleetPairService for PairService {
    async fn beat(
        &self,
        request: Request<pb::BeatRequest>,
    ) -> Result<Response<pb::BeatAnswer>, Status> {
        Ok(Response::new(
            self.0.answer(request.get_ref(), Instant::now()),
        ))
    }
}

/// The other fleet of a pair, as this one beats it.
#[derive(Clone, Debug)]
pub struct Peers {
    addrs: Vec<String>,
    pair_id: Uuid,
    host: String,
    ttl: Duration,
    wait: Duration,
}

impl Peers {
    /// The other fleet at `addrs` (`host:port`, one per network) for pair
    /// `pair_id`, beaten by this `host` on leases of `ttl`.
    #[must_use]
    pub fn new(addrs: Vec<String>, pair_id: Uuid, host: String, ttl: Duration) -> Self {
        Self {
            addrs,
            pair_id,
            host,
            ttl,
            // An answer later than a renewal period is as good as none.
            wait: ttl / 5,
        }
    }

    /// Reads `FLEET_PAIR_PEERS`: comma-separated addresses, blanks dropped.
    #[must_use]
    pub fn addrs_from_env_value(raw: Option<&str>) -> Vec<String> {
        raw.unwrap_or_default()
            .split(',')
            .map(str::trim)
            .filter(|a| !a.is_empty())
            .map(str::to_owned)
            .collect()
    }

    /// One beat to `addr`, the connecting and the whole call each bounded by
    /// the wait: the channel's timeout ends at the response headers, and a host
    /// that stalls after them would hold the beat, and every beat after it.
    async fn beat_one(&self, addr: &str, beat: pb::BeatRequest) -> Result<pb::BeatAnswer, String> {
        let call = async {
            let endpoint = probe_tls::grpc::endpoint_for(addr)
                .map_err(|e| format!("{e:#}"))?
                .connect_timeout(self.wait)
                .timeout(self.wait);
            let channel = probe_tls::grpc::connect(&endpoint)
                .await
                .map_err(|e| format!("{addr} is unreachable: {e}"))?;
            FleetPairServiceClient::new(channel)
                .beat(beat)
                .await
                .map(tonic::Response::into_inner)
                .map_err(|e| format!("{addr}: {}", e.message()))
        };
        let bound = self.wait * 2;
        tokio::time::timeout(bound, call)
            .await
            .map_err(|_| format!("{addr} did not answer within {bound:?}"))?
    }

    /// Beat the other fleet on every network at once, as run `epoch` holding
    /// the lease at `generation`: `Ok(true)` once any address gives its vote,
    /// `Ok(false)` when it holds the lease itself, `Err` when none answered.
    ///
    /// # Errors
    ///
    /// No address gave a vote or said it holds the lease.
    pub async fn beat(
        &self,
        epoch: Uuid,
        generation: i64,
        standby: pb::StandbyDb,
    ) -> Result<bool, String> {
        let beat = pb::BeatRequest {
            envelope: None,
            pair_id: self.pair_id.to_string(),
            fleet_epoch: epoch.to_string(),
            host: self.host.clone(),
            generation: u64::try_from(generation).unwrap_or_default(),
            standby_db: standby.into(),
            ttl_ms: u32::try_from(self.ttl.as_millis()).unwrap_or(u32::MAX),
        };
        let mut asked: FuturesUnordered<_> = self
            .addrs
            .iter()
            .map(|addr| self.beat_one(addr, beat.clone()))
            .collect();
        let mut active = false;
        let mut failures = Vec::new();
        while let Some(answer) = asked.next().await {
            match answer {
                Ok(a) if a.granted => return Ok(true),
                Ok(a) if a.reason == "active" => active = true,
                Ok(a) => failures.push(format!("{} refused ({})", a.host, a.reason)),
                Err(e) => failures.push(e),
            }
        }
        if active {
            Ok(false)
        } else if failures.is_empty() {
            Err("no address to beat".to_owned())
        } else {
            Err(failures.join("; "))
        }
    }
}

/// The active fleet's verdict from the witness's answer and the other fleet's:
/// the witness decides when it answers; without it the other fleet's vote does.
///
/// # Errors
///
/// Neither answered.
pub fn vote(
    witness: Result<bool, String>,
    peer: Option<Result<bool, String>>,
) -> Result<bool, String> {
    match (witness, peer) {
        (Ok(granted), _) | (Err(_), Some(Ok(granted))) => Ok(granted),
        (Err(w), Some(Err(p))) => Err(format!("witness: {w}; other fleet: {p}")),
        (Err(w), None) => Err(w),
    }
}

/// The witness's refusals that a person settles, by promoting this standby where a failover
/// could lose commits, or by giving both fleets the settings of the pair they are: the
/// standby does not take the lease on its own.
pub const PERSON_PROMOTES: [&str; 5] = [
    "standby_behind",
    "standby_unconfirmed",
    "lease_length_differs",
    "other_host_set_differently",
    "unknown_pair",
];

/// Whether a standby that reads the ledger may take the lease on its own, as
/// the phase its `/status` shows.
///
/// It may not while the other fleet is silent and its last beat called this
/// host's database behind, nor while the active fleet holds its lease for another length
/// than this one would, nor once the witness refused a claim for a reason
/// in [`PERSON_PROMOTES`] — until the other fleet is heard again or the witness
/// refuses for another reason. A witness that does not answer says nothing
/// either way. Shared by the wait's judgement and its refusal handler, hence
/// the atomic. See ADR-081.
#[derive(Debug, Default)]
pub struct StandbyWatch {
    left_to_a_person: AtomicBool,
}

impl StandbyWatch {
    /// The phase while this fleet stands at `standing`; `None` when the pair has
    /// no beat surface and the witness alone decides.
    #[must_use]
    pub fn phase(&self, standing: Option<&Standing>) -> BootPhase {
        match standing {
            Some(Standing::Behind { .. }) => BootPhase::StandbyManual,
            Some(Standing::HearsActive { lease_differs, .. }) => {
                // Once the other one is gone it is refused for that, if the witness answers.
                self.left_to_a_person
                    .store(*lease_differs, Ordering::Relaxed);
                self.after_claim()
            }
            Some(Standing::Listening) => {
                self.left_to_a_person.store(false, Ordering::Relaxed);
                BootPhase::Standby
            }
            Some(Standing::Quiet) | None => self.after_claim(),
        }
    }

    /// The witness refused a claim for `reason`: the phase to show now, or
    /// `None` when the witness was not reached.
    #[must_use]
    pub fn refused(&self, reason: &str) -> Option<BootPhase> {
        if reason == "unreachable" {
            return None;
        }
        self.left_to_a_person
            .store(PERSON_PROMOTES.contains(&reason), Ordering::Relaxed);
        Some(self.after_claim())
    }

    fn after_claim(&self) -> BootPhase {
        if self.left_to_a_person.load(Ordering::Relaxed) {
            BootPhase::StandbyManual
        } else {
            BootPhase::Standby
        }
    }
}

#[cfg(test)]
mod pair_props;

#[cfg(test)]
mod tests {
    use super::*;

    const TTL: Duration = Duration::from_secs(10);

    fn beat(pair: Uuid, standby: pb::StandbyDb) -> pb::BeatRequest {
        pb::BeatRequest {
            envelope: None,
            pair_id: pair.to_string(),
            fleet_epoch: Uuid::new_v4().to_string(),
            host: "host-a".to_owned(),
            generation: 3,
            standby_db: standby.into(),
            ttl_ms: u32::try_from(TTL.as_millis()).unwrap(),
        }
    }

    #[test]
    fn a_standby_claims_only_after_a_lease_length_of_silence() {
        let pair = Uuid::new_v4();
        let votes = PairVotes::new(pair, "host-b".to_owned());
        let t0 = Instant::now();
        let at = |secs: u64| t0 + Duration::from_secs(secs);
        assert_eq!(votes.standing(at(5), TTL), Standing::Listening);
        assert_eq!(votes.standing(at(11), TTL), Standing::Quiet, "nobody beat");

        assert!(
            votes
                .answer(&beat(pair, pb::StandbyDb::Synchronous), at(12))
                .granted
        );
        let hears = Standing::HearsActive {
            host: "host-a".to_owned(),
            lease_differs: false,
        };
        assert_eq!(votes.standing(at(21), TTL), hears);
        assert_eq!(votes.standing(at(22), TTL), Standing::Quiet);
    }

    #[test]
    fn a_standby_waits_out_the_actives_longer_lease() {
        let pair = Uuid::new_v4();
        let votes = PairVotes::new(pair, "host-b".to_owned());
        let t0 = Instant::now();
        let long = pb::BeatRequest {
            ttl_ms: u32::try_from((TTL * 4).as_millis()).unwrap(),
            ..beat(pair, pb::StandbyDb::Synchronous)
        };
        assert!(votes.answer(&long, t0).granted);
        let hears = Standing::HearsActive {
            host: "host-a".to_owned(),
            lease_differs: true,
        };
        assert_eq!(
            votes.standing(t0 + TTL * 2, TTL),
            hears,
            "the active still runs on this vote"
        );
        assert_eq!(votes.standing(t0 + TTL * 4, TTL), Standing::Quiet);
    }

    #[test]
    fn a_standby_told_it_fell_behind_does_not_claim() {
        let pair = Uuid::new_v4();
        let votes = PairVotes::new(pair, "host-b".to_owned());
        let t0 = Instant::now();
        let _ = votes.answer(&beat(pair, pb::StandbyDb::Behind), t0);
        let behind = Standing::Behind {
            host: "host-a".to_owned(),
        };
        assert_eq!(votes.standing(t0 + TTL, TTL), behind);
        let _ = votes.answer(&beat(pair, pb::StandbyDb::Unknown), t0 + TTL);
        assert_eq!(
            votes.standing(t0 + TTL * 2, TTL),
            behind,
            "unknown is not synchronous"
        );
        let _ = votes.answer(&beat(pair, pb::StandbyDb::Synchronous), t0 + TTL * 2);
        assert_eq!(votes.standing(t0 + TTL * 3, TTL), Standing::Quiet);
    }

    #[test]
    fn an_active_fleet_or_another_pair_gets_no_vote() {
        let pair = Uuid::new_v4();
        let votes = PairVotes::new(pair, "host-b".to_owned());
        let now = Instant::now();
        let other = votes.answer(&beat(Uuid::new_v4(), pb::StandbyDb::Synchronous), now);
        assert_eq!(
            (other.granted, other.reason.as_str()),
            (false, "unknown_pair")
        );
        assert_eq!(votes.standing(now, TTL), Standing::Listening, "not heard");

        votes.set_active();
        let refused = votes.answer(&beat(pair, pb::StandbyDb::Synchronous), now);
        assert_eq!(
            (refused.granted, refused.reason.as_str()),
            (false, "active")
        );
    }

    /// A beat heard once the silence was judged and the lease is being claimed
    /// gets no vote; a claim not made lets the next judgement hear the active
    /// fleet and vote for it again.
    #[test]
    fn a_standby_claiming_the_lease_gives_no_vote() {
        let pair = Uuid::new_v4();
        let votes = PairVotes::new(pair, "host-b".to_owned());
        let t0 = Instant::now();
        let at = |secs: u64| t0 + Duration::from_secs(secs);
        assert_eq!(votes.begin_claim(at(11), TTL), Standing::Quiet);
        let late = votes.answer(&beat(pair, pb::StandbyDb::Synchronous), at(12));
        assert_eq!((late.granted, late.reason.as_str()), (false, "claiming"));

        let hears = Standing::HearsActive {
            host: "host-a".to_owned(),
            lease_differs: false,
        };
        assert_eq!(votes.begin_claim(at(13), TTL), hears, "the beat was heard");
        assert!(
            votes
                .answer(&beat(pair, pb::StandbyDb::Synchronous), at(14))
                .granted
        );
        assert_eq!(votes.begin_claim(at(25), TTL), Standing::Quiet);
        votes.end_claim();
        assert!(
            votes
                .answer(&beat(pair, pb::StandbyDb::Synchronous), at(26))
                .granted,
            "a claim not made"
        );
    }

    #[test]
    fn the_witness_decides_when_it_answers() {
        let down = || Err("down".to_owned());
        assert_eq!(vote(Ok(true), Some(down())), Ok(true));
        assert_eq!(
            vote(Ok(false), Some(Ok(true))),
            Ok(false),
            "refused stays refused"
        );
        assert_eq!(
            vote(down(), Some(Ok(true))),
            Ok(true),
            "the other fleet's vote"
        );
        assert_eq!(
            vote(down(), Some(Ok(false))),
            Ok(false),
            "it holds the lease"
        );
        assert!(vote(down(), Some(down())).is_err());
        assert!(vote(down(), None).is_err(), "no other fleet named");
    }

    #[test]
    fn peers_are_a_comma_list() {
        assert_eq!(
            Peers::addrs_from_env_value(Some(" a:21063, ,b:21063 ")),
            ["a:21063", "b:21063"]
        );
        assert!(Peers::addrs_from_env_value(None).is_empty());
    }

    #[test]
    fn a_standby_called_behind_by_a_silent_active_shows_a_person_promotes_it() {
        let watch = StandbyWatch::default();
        let behind = Standing::Behind {
            host: "a".to_owned(),
        };
        assert_eq!(watch.phase(Some(&behind)), BootPhase::StandbyManual);
        assert_eq!(watch.phase(Some(&Standing::Quiet)), BootPhase::Standby);
        assert_eq!(watch.phase(None), BootPhase::Standby);
    }

    #[test]
    fn a_refusal_a_person_settles_holds_until_the_other_fleet_is_heard() {
        let watch = StandbyWatch::default();
        let hears = Standing::HearsActive {
            host: "a".to_owned(),
            lease_differs: false,
        };
        for reason in PERSON_PROMOTES {
            assert_eq!(watch.refused(reason), Some(BootPhase::StandbyManual));
            assert_eq!(
                watch.phase(Some(&Standing::Quiet)),
                BootPhase::StandbyManual,
                "{reason} holds through the next judgement"
            );
            assert_eq!(watch.refused("unreachable"), None);
            assert_eq!(
                watch.phase(Some(&Standing::Quiet)),
                BootPhase::StandbyManual,
                "an unreached witness says nothing"
            );
            assert_eq!(watch.phase(Some(&hears)), BootPhase::Standby);
            assert_eq!(
                watch.phase(Some(&Standing::Quiet)),
                BootPhase::Standby,
                "heard again, the next claim is judged anew"
            );
        }
    }

    /// Both fleets of a pair Solution no longer knows stand by, and nothing but a person giving
    /// them the pair they are now ends it: neither shows itself ready to take over.
    #[test]
    fn a_standby_of_a_pair_nobody_knows_is_left_to_a_person() {
        let watch = StandbyWatch::default();
        assert_eq!(
            watch.refused("unknown_pair"),
            Some(BootPhase::StandbyManual)
        );
    }

    /// Two fleets on two lease lengths do not fail over, and the standby shows it while the
    /// other one still runs — not first when it is needed.
    #[test]
    fn a_standby_on_another_lease_length_shows_it_would_not_take_over() {
        let pair = Uuid::new_v4();
        let votes = PairVotes::new(pair, "host-b".to_owned());
        let watch = StandbyWatch::default();
        let now = Instant::now();
        assert!(
            votes
                .answer(&beat(pair, pb::StandbyDb::Synchronous), now)
                .granted
        );
        let same = votes.standing(now, TTL);
        assert_eq!(watch.phase(Some(&same)), BootPhase::Standby);
        let other = votes.standing(now, TTL * 2);
        assert_eq!(watch.phase(Some(&other)), BootPhase::StandbyManual);
        assert_eq!(
            watch.phase(Some(&Standing::Quiet)),
            BootPhase::StandbyManual,
            "nor once that one is gone, whether the witness answers or not"
        );
        assert_eq!(
            watch.refused("lease_length_differs"),
            Some(BootPhase::StandbyManual),
            "the witness said so"
        );
    }

    #[test]
    fn a_refusal_for_another_reason_clears_it_without_a_beat_surface() {
        let watch = StandbyWatch::default();
        assert_eq!(
            watch.refused("standby_behind"),
            Some(BootPhase::StandbyManual)
        );
        assert_eq!(watch.phase(None), BootPhase::StandbyManual);
        assert_eq!(watch.refused("held"), Some(BootPhase::Standby));
        assert_eq!(watch.phase(None), BootPhase::Standby);
    }
}
