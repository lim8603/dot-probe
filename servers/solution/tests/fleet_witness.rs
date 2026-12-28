//! The witness of a redundant fleet pair end to end. See ADR-081 D9.
//!
//! **A real service on a free port, called by a real client**, over a pair made
//! through the REST API. The lease passes between the two hosts only as the
//! rules say: never while the holder renews, never to a standby the holder did
//! not report synchronous, back to the host that held it last whatever the
//! standby's state, and at once when the holder lets it go.
//!
//! ```bash
//! export TEST_DATABASE_URL=postgresql://probe:probe@localhost:5432/probe_solution_test
//! cargo test -p probe-solution-server --test fleet_witness
//! ```
// Integration-test binary: `clippy.toml`'s allow-*-in-tests reaches `#[test]`
// functions but not the fixture helpers they call, and a panic in setup *is*
// this suite failing.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::time::Duration;

use axum::http::StatusCode;
use probe_proto::fleetsignal::fleet_witness_service_client::FleetWitnessServiceClient;
use probe_proto::fleetsignal::fleet_witness_service_server::FleetWitnessServiceServer;
use probe_proto::fleetsignal::{
    ClaimLeaseRequest, LeaseAnswer, ReleaseLeaseRequest, RenewLeaseRequest, StandbyDb,
};
use probe_solution_server::fleet_witness::FleetWitness;
use serde_json::json;
use sqlx::PgPool;
use tonic::transport::Channel;
use uuid::Uuid;

mod common;
use common::{fixture, name, send};

/// Short, so a lapse takes a moment.
const TTL: Duration = Duration::from_millis(400);

async fn spawn_witness(pool: PgPool) -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind witness");
    let addr = listener.local_addr().expect("addr");
    tokio::spawn(async move {
        let _ = tonic::transport::Server::builder()
            .add_service(FleetWitnessServiceServer::new(FleetWitness::new(pool)))
            .serve_with_incoming(tokio_stream::wrappers::TcpListenerStream::new(listener))
            .await;
    });
    format!("http://{addr}")
}

struct Pair {
    client: FleetWitnessServiceClient<Channel>,
    id: String,
}

impl Pair {
    async fn claim(&mut self, epoch: Uuid, host: &str) -> LeaseAnswer {
        self.claim_for(epoch, host, TTL).await
    }

    async fn claim_for(&mut self, epoch: Uuid, host: &str, ttl: Duration) -> LeaseAnswer {
        self.claim_as(epoch, host, ttl, false).await
    }

    /// A claim from a fleet that has heard the other one's beat since it started,
    /// or (`peer_unheard`) not.
    async fn claim_as(
        &mut self,
        epoch: Uuid,
        host: &str,
        ttl: Duration,
        peer_unheard: bool,
    ) -> LeaseAnswer {
        self.client
            .claim_lease(ClaimLeaseRequest {
                envelope: None,
                pair_id: self.id.clone(),
                fleet_epoch: epoch.to_string(),
                host: host.to_owned(),
                ttl_ms: u32::try_from(ttl.as_millis()).unwrap(),
                own_db: None,
                peer_unheard,
            })
            .await
            .expect("claim")
            .into_inner()
    }

    async fn renew(&mut self, epoch: Uuid, host: &str, standby: StandbyDb) -> LeaseAnswer {
        self.client
            .renew_lease(RenewLeaseRequest {
                envelope: None,
                pair_id: self.id.clone(),
                fleet_epoch: epoch.to_string(),
                host: host.to_owned(),
                ttl_ms: u32::try_from(TTL.as_millis()).unwrap(),
                standby_db: standby as i32,
                own_db: None,
                acked_notices: Vec::new(),
            })
            .await
            .expect("renew")
            .into_inner()
    }

    async fn release(&mut self, epoch: Uuid) -> LeaseAnswer {
        self.client
            .release_lease(ReleaseLeaseRequest {
                envelope: None,
                pair_id: self.id.clone(),
                fleet_epoch: epoch.to_string(),
            })
            .await
            .expect("release")
            .into_inner()
    }
}

fn refused(answer: &LeaseAnswer) -> &str {
    assert!(!answer.granted, "expected a refusal, got {answer:?}");
    &answer.reason
}

#[tokio::test]
async fn the_lease_passes_only_as_the_rules_say() {
    let Some(fx) = fixture().await else {
        return; // TEST_DATABASE_URL unset — skip.
    };
    let (main_host, backup_host) = (name("host-a"), name("host-b"));
    let (status, pair) = send(
        &fx.app,
        "POST",
        "/api/v1/fleet-pairs",
        Some(json!({ "name": name("pair"), "main_host": main_host, "backup_host": backup_host })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{pair}");
    let id = pair["id"].as_str().unwrap().to_owned();
    let client = FleetWitnessServiceClient::connect(spawn_witness(fx.pool.clone()).await)
        .await
        .expect("connect to the witness");
    let mut pair = Pair {
        client,
        id: id.clone(),
    };
    let (a, b) = (Uuid::new_v4(), Uuid::new_v4());

    // The first member to ask takes a fresh pair; the other waits.
    let first = pair.claim(a, &main_host).await;
    assert!(first.granted, "{first:?}");
    assert_eq!(first.generation, 1);
    assert_eq!(refused(&pair.claim(b, &backup_host).await), "held");
    assert_eq!(refused(&pair.claim(b, "stranger").await), "not_a_member");

    // A reports its standby behind, then falls silent: B may not take over.
    assert!(pair.renew(a, &main_host, StandbyDb::Behind).await.granted);
    tokio::time::sleep(TTL * 2).await;
    assert_eq!(
        refused(&pair.claim(b, &backup_host).await),
        "standby_behind"
    );

    // Renewing, A keeps it; once it reports B synchronous and lapses, B takes it.
    assert!(
        pair.renew(a, &main_host, StandbyDb::Synchronous)
            .await
            .granted
    );
    assert_eq!(refused(&pair.claim(b, &backup_host).await), "held");
    tokio::time::sleep(TTL * 2).await;
    // A standby started again that has not heard A since takes nothing on its own.
    assert_eq!(
        refused(&pair.claim_as(b, &backup_host, TTL, true).await),
        "standby_unconfirmed"
    );
    let taken = pair.claim(b, &backup_host).await;
    assert!(taken.granted, "{taken:?}");
    assert_eq!(taken.generation, 2);
    assert_eq!(taken.holder_host, backup_host);
    assert_eq!(
        refused(&pair.renew(a, &main_host, StandbyDb::Synchronous).await),
        "not_holder"
    );

    // Held, the pair cannot be removed.
    let (status, _) = send(
        &fx.app,
        "DELETE",
        &format!("/api/v1/fleet-pairs/{id}"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);

    // B lets it go without having reported A's database: A may not take it,
    // B's host may, at once.
    assert!(pair.release(b).await.granted);
    assert_eq!(
        refused(&pair.claim(Uuid::new_v4(), &main_host).await),
        "standby_behind"
    );
    let back = pair.claim(Uuid::new_v4(), &backup_host).await;
    assert!(back.granted, "{back:?}");
    assert_eq!(back.generation, 3);

    // A restarted witness remembers the holder and counts its lease from its start.
    let restarted = FleetWitnessServiceClient::connect(spawn_witness(fx.pool.clone()).await)
        .await
        .expect("connect to the restarted witness");
    let mut again = Pair {
        client: restarted,
        id: id.clone(),
    };
    sqlx::query("UPDATE fleet_pairs SET standby_db = 'synchronous' WHERE id = $1::uuid")
        .bind(&id)
        .execute(&fx.pool)
        .await
        .unwrap();
    assert_eq!(
        refused(&again.claim(Uuid::new_v4(), &main_host).await),
        "held"
    );
    tokio::time::sleep(TTL * 2).await;
    assert!(again.claim(Uuid::new_v4(), &main_host).await.granted);

    let (status, pairs) = send(&fx.app, "GET", "/api/v1/fleet-pairs", None).await;
    assert_eq!(status, StatusCode::OK);
    let row = pairs
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["id"] == id.as_str())
        .expect("the pair is listed");
    assert_eq!(row["held"], true);
    assert_eq!(row["holder_host"], main_host.as_str());
    assert_eq!(row["generation"], 4);
}

/// A restarted witness has only the claimant's word for the lease length. The
/// holder's is kept on the pair: a shorter claim waits it out, and the other
/// host, which counted the holder's silence on its own shorter lease, is not
/// given it at all.
#[tokio::test]
async fn a_restarted_witness_waits_out_the_holders_lease_length() {
    let Some(fx) = fixture().await else {
        return;
    };
    let (main_host, backup_host) = (name("host-a"), name("host-b"));
    let (status, pair) = send(
        &fx.app,
        "POST",
        "/api/v1/fleet-pairs",
        Some(json!({ "name": name("pair"), "main_host": main_host, "backup_host": backup_host })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{pair}");
    let id = pair["id"].as_str().unwrap().to_owned();
    let long = TTL * 5;
    let mut before = Pair {
        client: FleetWitnessServiceClient::connect(spawn_witness(fx.pool.clone()).await)
            .await
            .expect("connect to the witness"),
        id: id.clone(),
    };
    let a = Uuid::new_v4();
    assert!(before.claim_for(a, &main_host, long).await.granted);
    assert!(
        before
            .renew(a, &main_host, StandbyDb::Synchronous)
            .await
            .granted
    );

    let mut after = Pair {
        client: FleetWitnessServiceClient::connect(spawn_witness(fx.pool.clone()).await)
            .await
            .expect("connect to the restarted witness"),
        id,
    };
    tokio::time::sleep(TTL * 2).await;
    assert_eq!(
        refused(&after.claim(Uuid::new_v4(), &backup_host).await),
        "held",
        "the holder's lease has not run out since the restart"
    );
    tokio::time::sleep(long).await;
    assert_eq!(
        refused(&after.claim(Uuid::new_v4(), &backup_host).await),
        "lease_length_differs"
    );
    let back = after.claim(Uuid::new_v4(), &main_host).await;
    assert!(back.granted, "the holder's host takes it back: {back:?}");
}

#[tokio::test]
async fn a_pair_needs_two_different_hosts() {
    let Some(fx) = fixture().await else {
        return;
    };
    let host = name("host");
    let (status, body) = send(
        &fx.app,
        "POST",
        "/api/v1/fleet-pairs",
        Some(json!({ "name": name("pair"), "main_host": host, "backup_host": host })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
}
