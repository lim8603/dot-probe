//! The Fleet-to-Solution signal end to end.
//!
//! **A real service on a free port, called by a real client**: checks that the
//! Fleet-to-Solution direction actually arrives, and that the receiving side
//! records it on the ledger.
//!
//! And **the positive control is the core.** Seeing a known robot's signal land
//! proves nothing on its own: a phantom robot's signal must actually be refused
//! (leaving nothing on the ledger), and a known robot's signal must be recorded
//! with exactly its release.
//!
//! ```bash
//! export TEST_DATABASE_URL=postgresql://probe:probe@localhost:5432/probe_solution_test
//! cargo test -p probe-solution-server --test fleet_signal
//! ```
// Integration-test binary: `clippy.toml`'s allow-*-in-tests reaches `#[test]`
// functions but not the fixture helpers they call, and a panic in setup *is*
// this suite failing.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use probe_proto::fleetsignal::RobotReadyForUpdateRequest;
use probe_proto::fleetsignal::fleet_signal_service_client::FleetSignalServiceClient;
use probe_proto::fleetsignal::fleet_signal_service_server::FleetSignalServiceServer;
use probe_solution_server::fleet_signal::FleetSignal;
use sqlx::PgPool;
use uuid::Uuid;

mod common;
use common::{fixture, name};

/// Serves the real signal surface on a free port. Plaintext because this suite
/// checks **the direction and the verdicts**; `probe-tls` proves TLS in its own
/// suite.
async fn spawn_signal(pool: PgPool) -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind signal surface");
    let addr = listener.local_addr().expect("addr");
    tokio::spawn(async move {
        let _ = tonic::transport::Server::builder()
            .add_service(FleetSignalServiceServer::new(FleetSignal::new(pool)))
            .serve_with_incoming(tokio_stream::wrappers::TcpListenerStream::new(listener))
            .await;
    });
    format!("http://{addr}")
}

#[tokio::test]
async fn a_known_robot_is_recorded_and_a_phantom_is_refused() {
    let Some(fx) = fixture().await else {
        return; // TEST_DATABASE_URL unset — skip.
    };
    let pool = fx.pool.clone();

    // Seed a robot the fleet can name.
    let model_id: Uuid = sqlx::query_scalar(
        "INSERT INTO robot_models (name, robot_type) VALUES ($1, 'amr') RETURNING id",
    )
    .bind(name("model"))
    .fetch_one(&pool)
    .await
    .expect("seed robot model");
    let serial = name("amr");
    let instance_id: Uuid = sqlx::query_scalar(
        "INSERT INTO robot_instances (model_id, serial_number) VALUES ($1, $2) RETURNING id",
    )
    .bind(model_id)
    .bind(&serial)
    .fetch_one(&pool)
    .await
    .expect("seed robot instance");

    let addr = spawn_signal(pool.clone()).await;
    let mut client = FleetSignalServiceClient::connect(addr)
        .await
        .expect("connect to the fleet-signal surface");

    // A known robot's readiness is taken in and stands in the ledger.
    let accepted = client
        .robot_ready_for_update(RobotReadyForUpdateRequest {
            envelope: None,
            robot_serial: serial.clone(),
            release_id: "rel-42".to_owned(),
        })
        .await
        .expect("call succeeds")
        .into_inner();
    assert!(accepted.accepted, "a known robot's readiness is taken in");

    let (release_id, recorded_instance): (String, Uuid) = sqlx::query_as(
        "SELECT release_id, robot_instance_id FROM sw_update_signals WHERE robot_instance_id = $1",
    )
    .bind(instance_id)
    .fetch_one(&pool)
    .await
    .expect("exactly one signal row for the robot");
    assert_eq!(release_id, "rel-42", "the signal recorded its release");
    assert_eq!(
        recorded_instance, instance_id,
        "linked to the resolved robot"
    );

    // A phantom robot is refused, and nothing is recorded about it.
    let ghost = name("ghost");
    let refused = client
        .robot_ready_for_update(RobotReadyForUpdateRequest {
            envelope: None,
            robot_serial: ghost.clone(),
            release_id: "rel-42".to_owned(),
        })
        .await
        .expect("call succeeds")
        .into_inner();
    assert!(
        !refused.accepted,
        "a serial Solution does not know is refused"
    );
    assert_eq!(refused.reason, "unknown_robot");

    let phantom_rows: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM sw_update_signals WHERE robot_serial = $1")
            .bind(&ghost)
            .fetch_one(&pool)
            .await
            .expect("count phantom rows");
    assert_eq!(phantom_rows, 0, "a refused signal leaves no ledger row");
}
