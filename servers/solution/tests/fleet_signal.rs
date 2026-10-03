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

use probe_proto::common::MessageEnvelope;
use probe_proto::fleetsignal::RobotReadyForUpdateRequest;
use probe_proto::fleetsignal::fleet_signal_service_client::FleetSignalServiceClient;
use probe_proto::fleetsignal::fleet_signal_service_server::FleetSignalServiceServer;
use probe_solution_server::fleet_signal::FleetSignal;
use probe_solution_server::sw_update_installer::install_signal;
use sqlx::PgPool;
use tonic::transport::Channel;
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

// --- one row per update however often the fleet repeats the signal ------------

/// Seeds a robot the fleet can name: `(instance_id, serial)`.
async fn seed_robot(pool: &PgPool) -> (Uuid, String) {
    let model_id: Uuid = sqlx::query_scalar(
        "INSERT INTO robot_models (name, robot_type) VALUES ($1, 'amr') RETURNING id",
    )
    .bind(name("model"))
    .fetch_one(pool)
    .await
    .expect("seed robot model");
    let serial = name("amr");
    let instance_id: Uuid = sqlx::query_scalar(
        "INSERT INTO robot_instances (model_id, serial_number) VALUES ($1, $2) RETURNING id",
    )
    .bind(model_id)
    .bind(&serial)
    .fetch_one(pool)
    .await
    .expect("seed robot instance");
    (instance_id, serial)
}

/// Sends one readiness signal and asserts it was taken in.
async fn signal(client: &mut FleetSignalServiceClient<Channel>, serial: &str, release: &str) {
    let answer = client
        .robot_ready_for_update(RobotReadyForUpdateRequest {
            envelope: None,
            robot_serial: serial.to_owned(),
            release_id: release.to_owned(),
        })
        .await
        .expect("call succeeds")
        .into_inner();
    assert!(answer.accepted, "a known robot's repeat is still taken in");
}

/// The robot's rows, oldest first: `(id, status, fleet answered)`.
async fn rows(pool: &PgPool, robot: Uuid) -> Vec<(Uuid, String, bool)> {
    sqlx::query_as(
        "SELECT id, status, fleet_reported_at IS NOT NULL
           FROM sw_update_signals WHERE robot_instance_id = $1
          ORDER BY signaled_at, id",
    )
    .bind(robot)
    .fetch_all(pool)
    .await
    .expect("read the robot's signals")
}

/// Settles a row as `status`, answered for by the fleet when `reported`.
async fn settle(pool: &PgPool, id: Uuid, status: &str, reported: bool) {
    sqlx::query(
        "UPDATE sw_update_signals
            SET status = $2, completed_at = now(),
                fleet_reported_at = CASE WHEN $3 THEN now() END
          WHERE id = $1",
    )
    .bind(id)
    .bind(status)
    .bind(reported)
    .execute(pool)
    .await
    .expect("settle the signal");
}

async fn client(pool: PgPool) -> FleetSignalServiceClient<Channel> {
    FleetSignalServiceClient::connect(spawn_signal(pool).await)
        .await
        .expect("connect to the fleet-signal surface")
}

#[tokio::test]
async fn a_repeated_signal_keeps_one_row_while_the_update_is_in_hand() {
    let Some(fx) = fixture().await else {
        return; // TEST_DATABASE_URL unset — skip.
    };
    let pool = fx.pool.clone();
    let (robot, serial) = seed_robot(&pool).await;
    let mut client = client(pool.clone()).await;

    signal(&mut client, &serial, "rel-1").await;
    signal(&mut client, &serial, "rel-1").await;
    let first = rows(&pool, robot).await;
    assert_eq!(first.len(), 1, "a repeat while pending is the same update");

    // Installing: still the same update.
    sqlx::query("UPDATE sw_update_signals SET status = 'installing' WHERE id = $1")
        .bind(first[0].0)
        .execute(&pool)
        .await
        .unwrap();
    signal(&mut client, &serial, "rel-1").await;
    assert_eq!(rows(&pool, robot).await.len(), 1);

    // Settled, the outcome still on its way to the fleet: still the same update.
    for status in ["failed", "installed", "cancelled"] {
        settle(&pool, first[0].0, status, false).await;
        signal(&mut client, &serial, "rel-1").await;
        let now = rows(&pool, robot).await;
        assert_eq!(now.len(), 1, "{status}, owed: {now:?}");
        assert_eq!(now[0].1, status, "the repeat leaves the row alone");
    }

    // A different release is a different update.
    signal(&mut client, &serial, "rel-2").await;
    assert_eq!(rows(&pool, robot).await.len(), 2);
}

#[tokio::test]
async fn concurrent_signals_for_a_new_update_make_one_row() {
    let Some(fx) = fixture().await else {
        return; // TEST_DATABASE_URL unset — skip.
    };
    let pool = fx.pool.clone();
    let (robot, serial) = seed_robot(&pool).await;
    let client = client(pool.clone()).await;

    let sends = (0..8).map(|_| {
        let mut client = client.clone();
        let serial = serial.clone();
        tokio::spawn(async move { signal(&mut client, &serial, "rel-race").await })
    });
    for send in sends.collect::<Vec<_>>() {
        send.await.expect("signal task");
    }
    assert_eq!(
        rows(&pool, robot).await.len(),
        1,
        "eight at once are one update"
    );
}

#[tokio::test]
async fn a_failure_the_fleet_forgot_is_owed_again() {
    let Some(fx) = fixture().await else {
        return; // TEST_DATABASE_URL unset — skip.
    };
    let pool = fx.pool.clone();
    let (robot, serial) = seed_robot(&pool).await;
    let mut client = client(pool.clone()).await;

    signal(&mut client, &serial, "rel-1").await;
    let id = rows(&pool, robot).await[0].0;
    settle(&pool, id, "failed", true).await;

    // The fleet restarted and signals again: it no longer knows of the failure.
    signal(&mut client, &serial, "rel-1").await;
    let now = rows(&pool, robot).await;
    assert_eq!(now.len(), 1, "no second install without a person: {now:?}");
    assert_eq!(now[0].1, "failed");
    assert!(!now[0].2, "the failure is owed to the fleet again");
}

/// Sends one readiness signal for the hold `ticket` and asserts it was taken in.
async fn signal_for(
    client: &mut FleetSignalServiceClient<Channel>,
    serial: &str,
    release: &str,
    ticket: Uuid,
) {
    let answer = client
        .robot_ready_for_update(RobotReadyForUpdateRequest {
            envelope: Some(MessageEnvelope {
                message_id: Uuid::new_v4().to_string(),
                correlation_id: ticket.to_string(),
                ..MessageEnvelope::default()
            }),
            robot_serial: serial.to_owned(),
            release_id: release.to_owned(),
        })
        .await
        .expect("call succeeds")
        .into_inner();
    assert!(answer.accepted, "a known robot's signal is taken in");
}

/// The hold ticket a row was recorded with.
async fn ticket_of(pool: &PgPool, id: Uuid) -> Option<Uuid> {
    sqlx::query_scalar("SELECT hold_ticket FROM sw_update_signals WHERE id = $1")
        .bind(id)
        .fetch_one(pool)
        .await
        .expect("read the row's ticket")
}

/// A repeat the fleet sent before the outcome reached it can land after the
/// hold ended. It names the same hold, so it starts no install, after an
/// install or a cancellation alike.
#[tokio::test]
async fn a_late_repeat_for_a_settled_hold_starts_no_install() {
    let Some(fx) = fixture().await else {
        return; // TEST_DATABASE_URL unset — skip.
    };
    let pool = fx.pool.clone();
    let (robot, serial) = seed_robot(&pool).await;
    let mut client = client(pool.clone()).await;

    for (n, status) in ["cancelled", "installed"].into_iter().enumerate() {
        let hold = Uuid::new_v4();
        signal_for(&mut client, &serial, "rel-1", hold).await;
        let row = rows(&pool, robot).await[n].0;
        assert_eq!(ticket_of(&pool, row).await, Some(hold));
        settle(&pool, row, status, true).await;

        signal_for(&mut client, &serial, "rel-1", hold).await;
        let now = rows(&pool, robot).await;
        assert_eq!(
            now.len(),
            n + 1,
            "a late repeat after {status} is no new update: {now:?}"
        );
        assert_eq!(now[n].1, status, "the settled row stands");
        assert!(
            !install_signal(&pool, row).await,
            "nothing to install after {status}"
        );
    }
}

/// The next order for the same release comes with a new hold, so a new ticket
/// is a new update.
#[tokio::test]
async fn a_new_ticket_for_the_same_release_is_a_new_update() {
    let Some(fx) = fixture().await else {
        return; // TEST_DATABASE_URL unset — skip.
    };
    let pool = fx.pool.clone();
    let (robot, serial) = seed_robot(&pool).await;
    let mut client = client(pool.clone()).await;

    let first = Uuid::new_v4();
    signal_for(&mut client, &serial, "rel-1", first).await;
    signal_for(&mut client, &serial, "rel-1", first).await;
    assert_eq!(
        rows(&pool, robot).await.len(),
        1,
        "a repeat is the same update"
    );
    settle(&pool, rows(&pool, robot).await[0].0, "cancelled", true).await;

    let next = Uuid::new_v4();
    signal_for(&mut client, &serial, "rel-1", next).await;
    let now = rows(&pool, robot).await;
    assert_eq!(now.len(), 2, "a new hold is a new update: {now:?}");
    assert_eq!(now[1].1, "pending");
    assert_eq!(ticket_of(&pool, now[1].0).await, Some(next));
}

/// A fleet that restarted with the hold signals it again with the same ticket,
/// having forgotten the outcome: whatever it was, it is owed again rather than
/// installed again.
#[tokio::test]
async fn a_settled_hold_signalled_again_owes_its_outcome_again() {
    let Some(fx) = fixture().await else {
        return; // TEST_DATABASE_URL unset — skip.
    };
    let pool = fx.pool.clone();
    let (robot, serial) = seed_robot(&pool).await;
    let mut client = client(pool.clone()).await;

    let hold = Uuid::new_v4();
    signal_for(&mut client, &serial, "rel-1", hold).await;
    let row = rows(&pool, robot).await[0].0;
    for status in ["installed", "cancelled", "failed"] {
        settle(&pool, row, status, true).await;
        signal_for(&mut client, &serial, "rel-1", hold).await;
        let now = rows(&pool, robot).await;
        assert_eq!(now.len(), 1, "{status}: {now:?}");
        assert_eq!(now[0].1, status);
        assert!(!now[0].2, "{status} is owed to the fleet again");
    }
}

/// A signal without a ticket comes from a fleet older than tickets and keeps the
/// robot-and-release rule: an install or cancellation the fleet answered for is over,
/// so the next signal is a new update.
#[tokio::test]
async fn a_signal_without_a_ticket_keeps_the_robot_and_release_rule() {
    let Some(fx) = fixture().await else {
        return; // TEST_DATABASE_URL unset — skip.
    };
    let pool = fx.pool.clone();
    let (robot, serial) = seed_robot(&pool).await;
    let mut client = client(pool.clone()).await;

    signal(&mut client, &serial, "rel-1").await;
    let installed = rows(&pool, robot).await[0].0;
    assert_eq!(ticket_of(&pool, installed).await, None);
    settle(&pool, installed, "installed", true).await;
    signal(&mut client, &serial, "rel-1").await;
    let now = rows(&pool, robot).await;
    assert_eq!(now.len(), 2, "an update the fleet closed is over: {now:?}");
    assert_eq!(now[1].1, "pending");

    settle(&pool, now[1].0, "cancelled", true).await;
    signal(&mut client, &serial, "rel-1").await;
    let now = rows(&pool, robot).await;
    assert_eq!(now.len(), 3, "a cancelled update is over too: {now:?}");
    assert_eq!(now[2].1, "pending");
}

/// A fleet that starts carrying tickets mid-update names an update Solution
/// recorded without one: the row in hand takes the ticket, and no second
/// install starts.
#[tokio::test]
async fn a_ticket_takes_over_the_ticketless_update_in_hand() {
    let Some(fx) = fixture().await else {
        return; // TEST_DATABASE_URL unset — skip.
    };
    let pool = fx.pool.clone();
    let (robot, serial) = seed_robot(&pool).await;
    let mut client = client(pool.clone()).await;

    signal(&mut client, &serial, "rel-1").await;
    let row = rows(&pool, robot).await[0].0;
    let hold = Uuid::new_v4();
    signal_for(&mut client, &serial, "rel-1", hold).await;
    assert_eq!(rows(&pool, robot).await.len(), 1, "the same update");
    assert_eq!(ticket_of(&pool, row).await, Some(hold));

    // An update that was over is not taken over: the ticket is a new update.
    settle(&pool, row, "installed", true).await;
    signal(&mut client, &serial, "rel-2").await;
    let legacy = rows(&pool, robot).await[1].0;
    settle(&pool, legacy, "installed", true).await;
    signal_for(&mut client, &serial, "rel-2", Uuid::new_v4()).await;
    let now = rows(&pool, robot).await;
    assert_eq!(now.len(), 3, "{now:?}");
    assert_eq!(ticket_of(&pool, legacy).await, None);
}
