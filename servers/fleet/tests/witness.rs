//! A replicated pair's lease at Solution, from the fleet's side (ADR-081
//! D9): a fleet claims only while it can read the ledger, waits out
//! refusals, reports its standby database with every renewal, hears a refused
//! renewal as the lease taken and gives the lease up in time when the witness
//! stops answering — unless the other fleet of the pair still gives it its vote
//! over the pair's beat (`FleetPairService`, served here for real).
//!
//! The witness here is a stand-in that answers as told; Solution's own suite
//! proves the rules. The ledger is real, gated like `ledger_schema.rs`:
//! `TEST_FLEET_DATABASE_URL` (a `_test` database) or skip, and `PROBE_REQUIRE_DB`
//! turns a skip into a failure. That database has no standby, so it reports
//! `behind`.

#![allow(clippy::expect_used, clippy::unwrap_used)]
#![cfg(feature = "serve")]

use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use probe_fleet_server::lease::{LeaseLost, LeaseTerms, LoopBeat};
use probe_fleet_server::ledger::Ledger;
use probe_fleet_server::pair::{PairService, PairVotes, Peers, Standing};
use probe_fleet_server::witness::{self, Witness};
use probe_proto::fleetsignal as pb;
use probe_proto::fleetsignal::fleet_pair_service_server::FleetPairServiceServer;
use probe_proto::fleetsignal::fleet_witness_service_server::{
    FleetWitnessService, FleetWitnessServiceServer,
};
use tokio::time::Instant;
use tonic::{Request, Response, Status};
use uuid::Uuid;

fn database_url() -> Option<String> {
    let Ok(url) = std::env::var("TEST_FLEET_DATABASE_URL") else {
        assert!(
            std::env::var("PROBE_REQUIRE_DB").is_err(),
            "PROBE_REQUIRE_DB is set but TEST_FLEET_DATABASE_URL is not — this test would \
             have skipped and reported green"
        );
        eprintln!("skipping: TEST_FLEET_DATABASE_URL is not set");
        return None;
    };
    assert!(url.split('?').next().unwrap_or_default().ends_with("_test"));
    Some(url)
}

/// What the stand-in answers and what it heard.
#[derive(Default)]
struct Script {
    grant_claims: bool,
    grant_renewals: bool,
    claims: usize,
    standby_reports: Vec<i32>,
    /// The holder's own database, as each renewal reported it.
    own_reports: Vec<Option<pb::OwnDb>>,
    /// Own-database reports a standby sent while it did not claim.
    database_reports: usize,
}

#[derive(Clone, Default)]
struct StandIn(Arc<Mutex<Script>>);

fn answer(granted: bool, reason: &str) -> Response<pb::LeaseAnswer> {
    Response::new(pb::LeaseAnswer {
        envelope: None,
        granted,
        generation: 7,
        holder_host: "other".to_owned(),
        reason: if granted {
            String::new()
        } else {
            reason.to_owned()
        },
        notices: Vec::new(),
    })
}

#[tonic::async_trait]
impl FleetWitnessService for StandIn {
    async fn claim_lease(
        &self,
        _: Request<pb::ClaimLeaseRequest>,
    ) -> Result<Response<pb::LeaseAnswer>, Status> {
        let mut script = self.0.lock().unwrap();
        script.claims += 1;
        Ok(answer(script.grant_claims, "held"))
    }

    async fn renew_lease(
        &self,
        request: Request<pb::RenewLeaseRequest>,
    ) -> Result<Response<pb::LeaseAnswer>, Status> {
        let request = request.into_inner();
        let mut script = self.0.lock().unwrap();
        script.standby_reports.push(request.standby_db);
        script.own_reports.push(request.own_db);
        Ok(answer(script.grant_renewals, "not_holder"))
    }

    async fn release_lease(
        &self,
        _: Request<pb::ReleaseLeaseRequest>,
    ) -> Result<Response<pb::LeaseAnswer>, Status> {
        Ok(answer(true, ""))
    }

    async fn report_database(
        &self,
        _: Request<pb::ReportDatabaseRequest>,
    ) -> Result<Response<pb::LeaseAnswer>, Status> {
        self.0.lock().unwrap().database_reports += 1;
        Ok(answer(false, ""))
    }
}

fn free_addr() -> String {
    let port = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    format!("127.0.0.1:{port}")
}

/// Serves `stand_in` on a free port; the handle stops it.
async fn serve(stand_in: StandIn) -> (String, tokio::task::JoinHandle<()>) {
    let addr = free_addr();
    let socket = addr.parse().unwrap();
    let server = tokio::spawn(async move {
        let _ = tonic::transport::Server::builder()
            .add_service(FleetWitnessServiceServer::new(stand_in))
            .serve(socket)
            .await;
    });
    wait_until_open(&addr).await;
    (addr, server)
}

/// Serves the other fleet's beat over `votes` on a free port; the handle stops it.
async fn serve_pair(votes: PairVotes) -> (String, tokio::task::JoinHandle<()>) {
    let addr = free_addr();
    let socket = addr.parse().unwrap();
    let server = tokio::spawn(async move {
        let _ = tonic::transport::Server::builder()
            .add_service(FleetPairServiceServer::new(PairService(votes)))
            .serve(socket)
            .await;
    });
    wait_until_open(&addr).await;
    (addr, server)
}

async fn wait_until_open(addr: &str) {
    for _ in 0..50 {
        if tokio::net::TcpStream::connect(addr).await.is_ok() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

fn terms() -> LeaseTerms {
    LeaseTerms::for_ttl(Duration::from_secs(1))
}

#[tokio::test]
async fn a_fleet_claims_only_when_ready_and_waits_out_refusals() {
    let stand_in = StandIn::default();
    let (addr, _server) = serve(stand_in.clone()).await;
    let witness = Witness::new(addr, Uuid::new_v4(), "this".to_owned(), terms().ttl);
    let ready = Arc::new(Mutex::new(false));
    let heard = Arc::new(Mutex::new(Vec::<String>::new()));

    let waiting = {
        let (witness, ready, heard) = (witness.clone(), ready.clone(), heard.clone());
        tokio::spawn(async move {
            witness::wait_for_witness_lease(
                &witness,
                Uuid::new_v4(),
                terms(),
                move || {
                    let ready = *ready.lock().unwrap();
                    async move { ready }
                },
                || async { None },
                || false,
                move |reason, _| heard.lock().unwrap().push(reason.to_owned()),
            )
            .await
        })
    };
    tokio::time::sleep(Duration::from_millis(700)).await;
    assert_eq!(stand_in.0.lock().unwrap().claims, 0, "not ready: no claim");
    assert!(
        stand_in.0.lock().unwrap().database_reports > 0,
        "not ready, it reports its own database instead"
    );

    *ready.lock().unwrap() = true;
    tokio::time::sleep(Duration::from_millis(700)).await;
    assert!(!waiting.is_finished(), "refused, it waits");
    assert!(
        stand_in.0.lock().unwrap().claims >= 2,
        "asks every renewal period"
    );
    assert_eq!(*heard.lock().unwrap(), ["held"], "each reason heard once");

    stand_in.0.lock().unwrap().grant_claims = true;
    let held = tokio::time::timeout(Duration::from_secs(2), waiting)
        .await
        .expect("granted within a renewal period")
        .unwrap();
    assert_eq!(held.generation, 7);
}

#[tokio::test]
async fn the_holder_reports_its_standby_and_loses_the_lease_when_refused_or_unheard() {
    let Some(url) = database_url() else {
        return;
    };
    let ledger = Ledger::connect(&url).await.expect("ledger");
    let stand_in = StandIn(Arc::new(Mutex::new(Script {
        grant_renewals: true,
        ..Script::default()
    })));
    let (addr, server) = serve(stand_in.clone()).await;
    let witness = Witness::new(addr, Uuid::new_v4(), "this".to_owned(), terms().ttl);
    let held = || probe_fleet_server::lease::HeldLease {
        generation: 7,
        valid_until: terms().valid_until(Instant::now()),
    };

    // Renewing: it keeps the lease, reporting a database with no standby as behind.
    let keeper = {
        let (witness, ledger, lease) = (witness.clone(), ledger.clone(), held());
        tokio::spawn(async move {
            witness::keep_witness_lease(
                witness::PairKeeping {
                    witness: &witness,
                    peers: None,
                    guard: None,
                    promoted: &OnceLock::from(false),
                    notices: None,
                },
                &ledger,
                Uuid::new_v4(),
                lease,
                terms(),
                &LoopBeat::default(),
            )
            .await
        })
    };
    tokio::time::sleep(Duration::from_secs(2)).await;
    assert!(!keeper.is_finished(), "renewing, it keeps the lease");
    let reports = stand_in.0.lock().unwrap().standby_reports.clone();
    assert!(reports.len() >= 5, "{reports:?}");
    assert!(
        reports.iter().all(|r| *r == pb::StandbyDb::Behind as i32),
        "{reports:?}"
    );

    // Refused: the lease is another run's.
    stand_in.0.lock().unwrap().grant_renewals = false;
    let lost = tokio::time::timeout(Duration::from_secs(1), keeper)
        .await
        .expect("heard within a renewal")
        .unwrap();
    assert_eq!(lost, LeaseLost::Taken);

    // Unheard: it gives up before the lease could lapse.
    stand_in.0.lock().unwrap().grant_renewals = true;
    let keeper = {
        let (witness, ledger, lease) = (witness.clone(), ledger.clone(), held());
        tokio::spawn(async move {
            witness::keep_witness_lease(
                witness::PairKeeping {
                    witness: &witness,
                    peers: None,
                    guard: None,
                    promoted: &OnceLock::from(false),
                    notices: None,
                },
                &ledger,
                Uuid::new_v4(),
                lease,
                terms(),
                &LoopBeat::default(),
            )
            .await
        })
    };
    tokio::time::sleep(Duration::from_millis(500)).await;
    server.abort();
    let cut = Instant::now();
    let lost = tokio::time::timeout(Duration::from_secs(2), keeper)
        .await
        .expect("gives up within the guard")
        .unwrap();
    assert_eq!(lost, LeaseLost::Unconfirmed);
    assert!(
        cut.elapsed() < terms().ttl,
        "gave up {:?} after the cut",
        cut.elapsed()
    );
}

#[tokio::test]
async fn a_lease_kept_before_the_promotion_is_settled_reports_nothing_of_the_database() {
    let Some(url) = database_url() else {
        return;
    };
    let ledger = Ledger::connect(&url).await.expect("ledger");
    let stand_in = StandIn(Arc::new(Mutex::new(Script {
        grant_renewals: true,
        ..Script::default()
    })));
    let (addr, _server) = serve(stand_in.clone()).await;
    let witness = Witness::new(addr, Uuid::new_v4(), "this".to_owned(), terms().ttl);
    let promoted: &'static OnceLock<bool> = Box::leak(Box::new(OnceLock::new()));
    let keeper = {
        let (witness, ledger) = (witness.clone(), ledger.clone());
        tokio::spawn(async move {
            witness::keep_witness_lease(
                witness::PairKeeping {
                    witness: &witness,
                    peers: None,
                    guard: None,
                    promoted,
                    notices: None,
                },
                &ledger,
                Uuid::new_v4(),
                probe_fleet_server::lease::HeldLease {
                    generation: 7,
                    valid_until: terms().valid_until(Instant::now()),
                },
                terms(),
                &LoopBeat::default(),
            )
            .await
        })
    };

    // Promoting: the lease is kept, and no renewal says what the database is.
    tokio::time::sleep(Duration::from_millis(1200)).await;
    assert!(!keeper.is_finished(), "kept through the promotion");
    let (standby, own) = {
        let mut script = stand_in.0.lock().unwrap();
        (
            std::mem::take(&mut script.standby_reports),
            std::mem::take(&mut script.own_reports),
        )
    };
    assert!(standby.len() >= 3, "{standby:?}");
    assert!(
        standby.iter().all(|r| *r == pb::StandbyDb::Unknown as i32),
        "{standby:?}"
    );
    assert!(own.iter().all(Option::is_none), "{own:?}");

    // Settled: every renewal from then on carries the database.
    promoted.set(true).unwrap();
    tokio::time::sleep(Duration::from_millis(600)).await;
    assert!(!keeper.is_finished());
    let after = stand_in.0.lock().unwrap().own_reports.clone();
    assert!(!after.is_empty());
    assert!(
        after
            .iter()
            .all(|own| own.as_ref().is_some_and(|o| o.promoted)),
        "{after:?}"
    );
}

/// The active fleet of a replicated pair and the other fleet's votes: the
/// active beats the other fleet with every renewal.
struct Pair {
    witness: Witness,
    peers: Peers,
    votes: PairVotes,
    other: tokio::task::JoinHandle<()>,
}

async fn a_pair(witness_addr: String) -> Pair {
    let pair_id = Uuid::new_v4();
    let votes = PairVotes::new(pair_id, "other".to_owned());
    let (addr, other) = serve_pair(votes.clone()).await;
    Pair {
        witness: Witness::new(witness_addr, pair_id, "this".to_owned(), terms().ttl),
        // Two networks to the same fleet: one of them is down.
        peers: Peers::new(
            vec![free_addr(), addr],
            pair_id,
            "this".to_owned(),
            terms().ttl,
        ),
        votes,
        other,
    }
}

fn keep(pair: &Pair, ledger: &Ledger) -> tokio::task::JoinHandle<LeaseLost> {
    let (witness, peers, ledger) = (pair.witness.clone(), pair.peers.clone(), ledger.clone());
    tokio::spawn(async move {
        witness::keep_witness_lease(
            witness::PairKeeping {
                witness: &witness,
                peers: Some(&peers),
                guard: None,
                promoted: &OnceLock::from(false),
                notices: None,
            },
            &ledger,
            Uuid::new_v4(),
            probe_fleet_server::lease::HeldLease {
                generation: 7,
                valid_until: terms().valid_until(Instant::now()),
            },
            terms(),
            &LoopBeat::default(),
        )
        .await
    })
}

#[tokio::test]
async fn the_other_fleets_vote_keeps_the_lease_while_the_witness_is_down() {
    let Some(url) = database_url() else {
        return;
    };
    let ledger = Ledger::connect(&url).await.expect("ledger");
    // Nobody listens where the witness should be.
    let pair = a_pair(free_addr()).await;
    let keeper = keep(&pair, &ledger);

    tokio::time::sleep(terms().ttl * 3).await;
    assert!(!keeper.is_finished(), "kept on the other fleet's vote");
    assert_eq!(
        pair.votes.standing(Instant::now(), terms().ttl),
        Standing::HearsActive {
            host: "this".to_owned()
        },
        "the other fleet hears the beat, so it does not claim"
    );

    // The other fleet goes too: neither vote, so it stops within the guard.
    pair.other.abort();
    let cut = Instant::now();
    let lost = tokio::time::timeout(terms().ttl * 2, keeper)
        .await
        .expect("gives up within the guard")
        .unwrap();
    assert_eq!(lost, LeaseLost::Unconfirmed);
    assert!(
        cut.elapsed() < terms().ttl,
        "gave up {:?} after the cut",
        cut.elapsed()
    );

    // The last beat called the other host's database behind (this test
    // database has no standby): once silent, the other fleet still does not claim.
    tokio::time::sleep(terms().ttl).await;
    assert_eq!(
        pair.votes.standing(Instant::now(), terms().ttl),
        Standing::Behind {
            host: "this".to_owned()
        }
    );
}

#[tokio::test]
async fn a_fleet_that_holds_the_lease_or_a_refusing_witness_stops_the_active() {
    let Some(url) = database_url() else {
        return;
    };
    let ledger = Ledger::connect(&url).await.expect("ledger");

    // The witness is down and the other fleet holds the lease itself.
    let pair = a_pair(free_addr()).await;
    pair.votes.set_active();
    let lost = tokio::time::timeout(terms().ttl, keep(&pair, &ledger))
        .await
        .expect("heard within a renewal")
        .unwrap();
    assert_eq!(lost, LeaseLost::Taken);

    // The witness refuses: its answer decides, whatever the other fleet votes.
    let stand_in = StandIn::default();
    let (witness_addr, _server) = serve(stand_in).await;
    let pair = a_pair(witness_addr).await;
    let lost = tokio::time::timeout(terms().ttl, keep(&pair, &ledger))
        .await
        .expect("heard within a renewal")
        .unwrap();
    assert_eq!(lost, LeaseLost::Taken);
}

/// A database that takes connections and never answers.
async fn silent_database() -> Ledger {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        let mut held = Vec::new();
        while let Ok((socket, _)) = listener.accept().await {
            held.push(socket);
        }
    });
    let pool = sqlx::postgres::PgPoolOptions::new()
        .acquire_timeout(Duration::from_secs(30))
        .connect_lazy(&format!("postgresql://probe:probe@127.0.0.1:{port}/silent"))
        .unwrap();
    Ledger::from_pool(pool)
}

#[tokio::test]
async fn a_slow_database_does_not_cost_the_lease() {
    let stand_in = StandIn(Arc::new(Mutex::new(Script {
        grant_renewals: true,
        ..Script::default()
    })));
    let (addr, _server) = serve(stand_in.clone()).await;
    let witness = Witness::new(addr, Uuid::new_v4(), "this".to_owned(), terms().ttl);
    let ledger = silent_database().await;
    let guard = probe_fleet_server::replication::SyncGuard::from_env_value(None);
    let keeper = tokio::spawn(async move {
        witness::keep_witness_lease(
            witness::PairKeeping {
                witness: &witness,
                peers: None,
                guard: Some(&guard),
                promoted: &OnceLock::from(false),
                notices: None,
            },
            &ledger,
            Uuid::new_v4(),
            probe_fleet_server::lease::HeldLease {
                generation: 7,
                valid_until: terms().valid_until(Instant::now()),
            },
            terms(),
            &LoopBeat::default(),
        )
        .await
    });
    tokio::time::sleep(terms().ttl * 3).await;
    assert!(
        !keeper.is_finished(),
        "the witness granted every renewal: {:?}",
        keeper.await
    );
    let reports = stand_in.0.lock().unwrap().standby_reports.clone();
    assert!(
        reports.iter().all(|r| *r == pb::StandbyDb::Unknown as i32),
        "an unread standby is unknown: {reports:?}"
    );
}
