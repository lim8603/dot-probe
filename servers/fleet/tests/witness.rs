//! A replicated pair's lease at Solution, from the fleet's side (TASK-193 R10b ·
//! ADR-081 D9): a fleet claims only while it can read the ledger, waits out
//! refusals, reports its standby database with every renewal, hears a refused
//! renewal as the lease taken and gives the lease up in time when the witness
//! stops answering.
//!
//! The witness here is a stand-in that answers as told; Solution's own suite
//! proves the rules. The ledger is real, gated like `ledger_schema.rs`:
//! `TEST_FLEET_DATABASE_URL` (a `_test` database) or skip, and `PROBE_REQUIRE_DB`
//! turns a skip into a failure. That database has no standby, so it reports
//! `behind`.

#![allow(clippy::expect_used, clippy::unwrap_used)]
#![cfg(feature = "serve")]

use std::sync::{Arc, Mutex};
use std::time::Duration;

use probe_fleet_server::lease::{LeaseLost, LeaseTerms, LoopBeat};
use probe_fleet_server::ledger::Ledger;
use probe_fleet_server::witness::{self, Witness};
use probe_proto::fleetsignal as pb;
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
        let mut script = self.0.lock().unwrap();
        script.standby_reports.push(request.into_inner().standby_db);
        Ok(answer(script.grant_renewals, "not_holder"))
    }

    async fn release_lease(
        &self,
        _: Request<pb::ReleaseLeaseRequest>,
    ) -> Result<Response<pb::LeaseAnswer>, Status> {
        Ok(answer(true, ""))
    }
}

/// Serves `stand_in` on a free port; the handle stops it.
async fn serve(stand_in: StandIn) -> (String, tokio::task::JoinHandle<()>) {
    let port = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let addr = format!("127.0.0.1:{port}");
    let socket = addr.parse().unwrap();
    let server = tokio::spawn(async move {
        let _ = tonic::transport::Server::builder()
            .add_service(FleetWitnessServiceServer::new(stand_in))
            .serve(socket)
            .await;
    });
    for _ in 0..50 {
        if tokio::net::TcpStream::connect(&addr).await.is_ok() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    (addr, server)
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
                move |reason, _| heard.lock().unwrap().push(reason.to_owned()),
            )
            .await
        })
    };
    tokio::time::sleep(Duration::from_millis(700)).await;
    assert_eq!(stand_in.0.lock().unwrap().claims, 0, "not ready: no claim");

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
                &witness,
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
                &witness,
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
