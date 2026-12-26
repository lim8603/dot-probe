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
use probe_solution_server::sw_update_installer::{InstallWatch, install_signal};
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
    let model_id: Uuid =
        sqlx::query_scalar("INSERT INTO robot_models (name) VALUES ($1) RETURNING id")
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
            envelope: Some(ticket_envelope(Uuid::new_v4())),
            robot_id: instance_id.to_string(),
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
    // Neither an id no robot has nor a robot's serial names a robot.
    let release = name("rel-ghost");
    for ghost in [Uuid::new_v4().to_string(), serial] {
        let refused = client
            .robot_ready_for_update(RobotReadyForUpdateRequest {
                envelope: Some(ticket_envelope(Uuid::new_v4())),
                robot_id: ghost.clone(),
                release_id: release.clone(),
            })
            .await
            .expect("call succeeds")
            .into_inner();
        assert!(!refused.accepted, "{ghost} is refused");
        assert_eq!(refused.reason, "unknown_robot");
    }

    let phantom_rows: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM sw_update_signals WHERE release_id = $1")
            .bind(&release)
            .fetch_one(&pool)
            .await
            .expect("count phantom rows");
    assert_eq!(phantom_rows, 0, "a refused signal leaves no ledger row");
}

/// The fleet names a robot by its id; the ledger keeps the serial it goes by.
#[tokio::test]
async fn a_signal_names_its_robot_by_id() {
    let Some(fx) = fixture().await else {
        return; // TEST_DATABASE_URL unset — skip.
    };
    let pool = fx.pool.clone();
    let (robot, serial) = seed_robot(&pool).await;
    let corrected = format!("{serial}-b");
    sqlx::query("UPDATE robot_instances SET serial_number = $2 WHERE id = $1")
        .bind(robot)
        .bind(&corrected)
        .execute(&pool)
        .await
        .expect("correct the serial");
    let mut client = client(pool.clone()).await;

    signal_for(&mut client, robot, "rel-1", Uuid::new_v4()).await;

    let recorded: String = sqlx::query_scalar(
        "SELECT robot_serial FROM sw_update_signals WHERE robot_instance_id = $1",
    )
    .bind(robot)
    .fetch_one(&pool)
    .await
    .expect("one row");
    assert_eq!(recorded, corrected);
}

// --- one row per update however often the fleet repeats the signal ------------

/// Seeds a robot the fleet can name: `(instance_id, serial)`.
async fn seed_robot(pool: &PgPool) -> (Uuid, String) {
    let model_id: Uuid =
        sqlx::query_scalar("INSERT INTO robot_models (name) VALUES ($1) RETURNING id")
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
    let (robot, _) = seed_robot(&pool).await;
    let mut client = client(pool.clone()).await;
    let hold = Uuid::new_v4();

    signal_for(&mut client, robot, "rel-1", hold).await;
    signal_for(&mut client, robot, "rel-1", hold).await;
    let first = rows(&pool, robot).await;
    assert_eq!(first.len(), 1, "a repeat while pending is the same update");

    // Installing: still the same update.
    sqlx::query("UPDATE sw_update_signals SET status = 'installing' WHERE id = $1")
        .bind(first[0].0)
        .execute(&pool)
        .await
        .unwrap();
    signal_for(&mut client, robot, "rel-1", hold).await;
    assert_eq!(rows(&pool, robot).await.len(), 1);

    // Settled, the outcome still on its way to the fleet: still the same update.
    for status in ["failed", "installed", "cancelled"] {
        settle(&pool, first[0].0, status, false).await;
        signal_for(&mut client, robot, "rel-1", hold).await;
        let now = rows(&pool, robot).await;
        assert_eq!(now.len(), 1, "{status}, owed: {now:?}");
        assert_eq!(now[0].1, status, "the repeat leaves the row alone");
    }

    // A different release is a different update.
    signal_for(&mut client, robot, "rel-2", Uuid::new_v4()).await;
    assert_eq!(rows(&pool, robot).await.len(), 2);
}

#[tokio::test]
async fn concurrent_signals_for_a_new_update_make_one_row() {
    let Some(fx) = fixture().await else {
        return; // TEST_DATABASE_URL unset — skip.
    };
    let pool = fx.pool.clone();
    let (robot, _) = seed_robot(&pool).await;
    let client = client(pool.clone()).await;
    let hold = Uuid::new_v4();

    let sends = (0..8).map(|_| {
        let mut client = client.clone();
        tokio::spawn(async move { signal_for(&mut client, robot, "rel-race", hold).await })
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
    let (robot, _) = seed_robot(&pool).await;
    let mut client = client(pool.clone()).await;
    let hold = Uuid::new_v4();

    signal_for(&mut client, robot, "rel-1", hold).await;
    let id = rows(&pool, robot).await[0].0;
    settle(&pool, id, "failed", true).await;

    // The fleet restarted and signals again: it no longer knows of the failure.
    signal_for(&mut client, robot, "rel-1", hold).await;
    let now = rows(&pool, robot).await;
    assert_eq!(now.len(), 1, "no second install without a person: {now:?}");
    assert_eq!(now[0].1, "failed");
    assert!(!now[0].2, "the failure is owed to the fleet again");
}

/// An envelope naming the hold `ticket`.
fn ticket_envelope(ticket: Uuid) -> MessageEnvelope {
    MessageEnvelope {
        message_id: Uuid::new_v4().to_string(),
        correlation_id: ticket.to_string(),
        ..MessageEnvelope::default()
    }
}

/// Sends one readiness signal for the hold `ticket` and asserts it was taken in.
async fn signal_for(
    client: &mut FleetSignalServiceClient<Channel>,
    robot: Uuid,
    release: &str,
    ticket: Uuid,
) {
    let answer = client
        .robot_ready_for_update(RobotReadyForUpdateRequest {
            envelope: Some(ticket_envelope(ticket)),
            robot_id: robot.to_string(),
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
    let (robot, _) = seed_robot(&pool).await;
    let mut client = client(pool.clone()).await;

    for (n, status) in ["cancelled", "installed"].into_iter().enumerate() {
        let hold = Uuid::new_v4();
        signal_for(&mut client, robot, "rel-1", hold).await;
        let row = rows(&pool, robot).await[n].0;
        assert_eq!(ticket_of(&pool, row).await, Some(hold));
        settle(&pool, row, status, true).await;

        signal_for(&mut client, robot, "rel-1", hold).await;
        let now = rows(&pool, robot).await;
        assert_eq!(
            now.len(),
            n + 1,
            "a late repeat after {status} is no new update: {now:?}"
        );
        assert_eq!(now[n].1, status, "the settled row stands");
        assert!(
            !install_signal(&pool, row, &mut InstallWatch::default()).await,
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
    let (robot, _) = seed_robot(&pool).await;
    let mut client = client(pool.clone()).await;

    let first = Uuid::new_v4();
    signal_for(&mut client, robot, "rel-1", first).await;
    signal_for(&mut client, robot, "rel-1", first).await;
    assert_eq!(
        rows(&pool, robot).await.len(),
        1,
        "a repeat is the same update"
    );
    settle(&pool, rows(&pool, robot).await[0].0, "cancelled", true).await;

    let next = Uuid::new_v4();
    signal_for(&mut client, robot, "rel-1", next).await;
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
    let (robot, _) = seed_robot(&pool).await;
    let mut client = client(pool.clone()).await;

    let hold = Uuid::new_v4();
    signal_for(&mut client, robot, "rel-1", hold).await;
    let row = rows(&pool, robot).await[0].0;
    for status in ["installed", "cancelled", "failed"] {
        settle(&pool, row, status, true).await;
        signal_for(&mut client, robot, "rel-1", hold).await;
        let now = rows(&pool, robot).await;
        assert_eq!(now.len(), 1, "{status}: {now:?}");
        assert_eq!(now[0].1, status);
        assert!(!now[0].2, "{status} is owed to the fleet again");
    }
}

/// A readiness signal with no hold ticket, or one that is not a UUID, is refused
/// and records nothing.
#[tokio::test]
async fn a_signal_without_a_ticket_is_refused() {
    let Some(fx) = fixture().await else {
        return; // TEST_DATABASE_URL unset — skip.
    };
    let pool = fx.pool.clone();
    let (robot, _) = seed_robot(&pool).await;
    let mut client = client(pool.clone()).await;

    for envelope in [
        None,
        Some(MessageEnvelope::default()),
        Some(MessageEnvelope {
            correlation_id: "hold-1".to_owned(),
            ..MessageEnvelope::default()
        }),
    ] {
        let refused = client
            .robot_ready_for_update(RobotReadyForUpdateRequest {
                envelope,
                robot_id: robot.to_string(),
                release_id: "rel-1".to_owned(),
            })
            .await
            .expect_err("a signal needs its hold ticket");
        assert_eq!(refused.code(), tonic::Code::InvalidArgument);
    }
    assert!(rows(&pool, robot).await.is_empty(), "nothing was recorded");
}
