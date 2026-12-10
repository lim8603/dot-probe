//! Each robot's lifetime counters (ADR-091): read from a fleet, checked against
//! the robot's chain, kept, and served at `GET /robot-instances/{id}/counters`.
//!
//! The fleet is a stand-in that holds the rows a robot would have sent; the
//! rows are built the way the robot builds them, a counters body and its
//! SHA-256.
//!
//! ```bash
//! export TEST_DATABASE_URL=postgresql://probe:probe@localhost:5432/probe_solution_test
//! cargo test -p probe-solution-server --test robot_counters
//! ```
// Integration-test binary: a panic in a fixture helper *is* this suite failing.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use axum::http::StatusCode;
use probe_proto::fleet as pb;
use probe_solution_server::robot_counters::{fill_gap, pull_fleet, refuse_forked_chains};
use prost::Message as _;
use serde_json::{Value, json};
use sha2::{Digest as _, Sha256};
use uuid::Uuid;

mod common;
use common::{Fixture, Opts, fixture, name, request, role_token, send};

/// One robot instance of a fresh model; returns its id and serial.
async fn seed_robot(fx: &Fixture) -> (Uuid, String) {
    let model: Uuid = sqlx::query_scalar(
        "INSERT INTO robot_models (name, robot_type) VALUES ($1, 'amr') RETURNING id",
    )
    .bind(name("model"))
    .fetch_one(&fx.pool)
    .await
    .expect("seed robot model");
    let serial = name("amr");
    let id = sqlx::query_scalar(
        "INSERT INTO robot_instances (model_id, serial_number) VALUES ($1, $2) RETURNING id",
    )
    .bind(model)
    .bind(&serial)
    .fetch_one(&fx.pool)
    .await
    .expect("seed robot instance");
    (id, serial)
}

/// A chain row for `robot` the way the robot builds it, with an odometer of
/// `odometer` metres and a lift of `strokes`.
fn chain_row(
    robot: Uuid,
    seq: u64,
    prev_hash: &[u8],
    odometer: f64,
    strokes: f64,
) -> pb::RobotCountersRow {
    let value = |item: &str, value: f64, unit: &str| pb::CounterValue {
        item: item.to_owned(),
        value,
        unit: unit.to_owned(),
        source: "robot".to_owned(),
    };
    let body = pb::CountersBody {
        seq,
        prev_hash: prev_hash.to_vec(),
        robot_id: robot.to_string(),
        taken_ms: 1_765_000_000_000,
        robot: vec![value("odometer", odometer, "m")],
        parts: vec![pb::PartCounters {
            name: "lift".to_owned(),
            serial: None,
            values: vec![value("strokes", strokes, "count")],
        }],
    }
    .encode_to_vec();
    pb::RobotCountersRow {
        robot_id: robot.to_string(),
        seq,
        kind: "report".to_owned(),
        hash: Sha256::digest(&body).to_vec(),
        body,
        fleet_received_at_ms: 1_765_000_000_500,
    }
}

async fn counters_of(fx: &Fixture, robot: Uuid) -> Value {
    let (status, body) = send(
        &fx.app,
        "GET",
        &format!("/api/v1/robot-instances/{robot}/counters"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body = {body}");
    body
}

async fn rows_kept(fx: &Fixture, robot: Uuid) -> Vec<(i64, String, Option<String>)> {
    sqlx::query_as(
        "SELECT seq, verdict, reason FROM robot_counter_rows
          WHERE robot_instance_id = $1 ORDER BY id",
    )
    .bind(robot)
    .fetch_all(&fx.pool)
    .await
    .expect("rows kept")
}

#[tokio::test]
async fn a_robot_that_never_reported_has_no_counters_not_zero() {
    let Some(fx) = fixture().await else {
        return;
    };
    let (robot, serial) = seed_robot(&fx).await;
    let body = counters_of(&fx, robot).await;
    assert_eq!(
        body,
        json!({
            "robot_instance_id": robot,
            "serial_number": serial,
            "reported": false,
            "chain": null,
            "mismatch_reason": null,
            "robot": [],
            "parts": [],
        })
    );

    // Every signed-in role reads it; an unknown robot is not found.
    let operator = role_token(&fx, "counters-operator", "Operator").await;
    let reply = request(
        &fx.app,
        "GET",
        &format!("/api/v1/robot-instances/{robot}/counters"),
        None,
        Opts {
            token: Some(&operator),
            ..Opts::default()
        },
    )
    .await;
    assert_eq!(reply.status, StatusCode::OK);
    let (status, _) = send(
        &fx.app,
        "GET",
        &format!("/api/v1/robot-instances/{}/counters", Uuid::new_v4()),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn rows_pulled_from_the_fleet_are_checked_and_kept() {
    let Some(fx) = fixture().await else {
        return;
    };
    let (robot, _) = seed_robot(&fx).await;
    let (fleet, url) = common::stand_in_fleet::spawn_fleet().await;

    // The chain's first row: verified, and its values are the robot's.
    let first = chain_row(robot, 1, &[0; 32], 120.5, 7.0);
    fleet.hold_counters(vec![first.clone()]);
    assert_eq!(pull_fleet(&fx.pool, &url, &[robot]).await, Ok(1));
    let body = counters_of(&fx, robot).await;
    assert_eq!(body["chain"], "verified");
    assert_eq!(body["mismatch_reason"], Value::Null);
    assert_eq!(body["reported"]["seq"], 1);
    assert_eq!(body["reported"]["kind"], "report");
    assert_eq!(body["reported"]["taken_ms"], 1_765_000_000_000_i64);
    assert_eq!(
        body["reported"]["fleet_received_at"],
        "2025-12-06T05:46:40.500Z"
    );
    assert!(body["reported"]["received_at"].is_string());
    assert_eq!(
        body["robot"],
        json!([{ "item": "odometer", "unit": "m", "source": "robot", "value": 120.5 }])
    );
    assert_eq!(
        body["parts"],
        json!([{ "name": "lift", "serial": null,
                 "values": [{ "item": "strokes", "unit": "count", "source": "robot", "value": 7.0 }] }])
    );

    // The fleet still holds the same row: nothing changes.
    assert_eq!(pull_fleet(&fx.pool, &url, &[robot]).await, Ok(0));

    // Rows 2 and 3 went past while nobody read the fleet: row 4 is taken in,
    // and the chain is no longer verified.
    let fourth = chain_row(robot, 4, &[4; 32], 130.0, 9.0);
    fleet.hold_counters(vec![fourth.clone()]);
    assert_eq!(pull_fleet(&fx.pool, &url, &[robot]).await, Ok(1));
    let body = counters_of(&fx, robot).await;
    assert_eq!(
        (body["chain"].clone(), body["reported"]["seq"].clone()),
        (json!("unverified"), json!(4))
    );
    assert_eq!(body["robot"][0]["value"], 130.0);

    // A row whose hash is not its body's is refused: the values stay.
    let mut tampered = chain_row(robot, 5, &fourth.hash, 999.0, 9.0);
    tampered.hash[0] ^= 1;
    fleet.hold_counters(vec![tampered]);
    assert_eq!(pull_fleet(&fx.pool, &url, &[robot]).await, Ok(1));
    let body = counters_of(&fx, robot).await;
    assert_eq!(body["chain"], "mismatch");
    assert_eq!(body["mismatch_reason"], "hash");
    assert_eq!(body["reported"]["seq"], 4);
    assert_eq!(body["robot"][0]["value"], 130.0);

    // A good row after it is taken in, but the mismatch stays for a person.
    let fifth = chain_row(robot, 5, &fourth.hash, 131.0, 9.0);
    fleet.hold_counters(vec![fifth]);
    assert_eq!(pull_fleet(&fx.pool, &url, &[robot]).await, Ok(1));
    let body = counters_of(&fx, robot).await;
    assert_eq!(
        (body["chain"].clone(), body["mismatch_reason"].clone()),
        (json!("mismatch"), json!("hash"))
    );
    assert_eq!(body["reported"]["seq"], 5);

    assert_eq!(
        rows_kept(&fx, robot).await,
        vec![
            (1, "verified".to_owned(), None),
            (4, "unverified".to_owned(), None),
            (5, "mismatch".to_owned(), Some("hash".to_owned())),
            (5, "verified".to_owned(), None),
        ]
    );
}

/// A chain left unverified by rows not seen is filled from the robot, through
/// its fleet, and is verified again once every row is in and follows the one
/// before it. A robot not heard leaves the gap for the next round.
#[tokio::test]
async fn a_gap_in_the_chain_is_filled_from_the_robot() {
    let Some(fx) = fixture().await else {
        return;
    };
    let (robot, _) = seed_robot(&fx).await;
    let (fleet, url) = common::stand_in_fleet::spawn_fleet().await;
    let first = chain_row(robot, 1, &[0; 32], 100.0, 1.0);
    let second = chain_row(robot, 2, &first.hash, 101.0, 1.0);
    let third = chain_row(robot, 3, &second.hash, 102.0, 2.0);
    let fourth = chain_row(robot, 4, &third.hash, 103.0, 2.0);
    fleet.hold_counters(vec![first.clone()]);
    assert_eq!(pull_fleet(&fx.pool, &url, &[robot]).await, Ok(1));
    fleet.hold_counters(vec![fourth.clone()]);
    assert_eq!(pull_fleet(&fx.pool, &url, &[robot]).await, Ok(1));
    assert_eq!(counters_of(&fx, robot).await["chain"], "unverified");

    assert!(fill_gap(&fx.pool, &url, robot).await.is_err(), "not heard");
    assert_eq!(counters_of(&fx, robot).await["chain"], "unverified");

    fleet.hold_chain(robot, vec![first, second, third, fourth]);
    assert_eq!(fill_gap(&fx.pool, &url, robot).await, Ok(2));
    let body = counters_of(&fx, robot).await;
    assert_eq!(body["chain"], "verified");
    assert_eq!(body["reported"]["seq"], 4, "the newest row stays the head");
    assert_eq!(
        rows_kept(&fx, robot).await,
        vec![
            (1, "verified".to_owned(), None),
            (4, "verified".to_owned(), None),
            (2, "verified".to_owned(), None),
            (3, "verified".to_owned(), None),
        ]
    );
    assert_eq!(
        fill_gap(&fx.pool, &url, robot).await,
        Ok(0),
        "nothing missing"
    );
}

/// A filled row that does not follow the one before it makes the chain a
/// mismatch, for a person.
#[tokio::test]
async fn a_filled_row_that_does_not_follow_makes_the_chain_a_mismatch() {
    let Some(fx) = fixture().await else {
        return;
    };
    let (robot, _) = seed_robot(&fx).await;
    let (fleet, url) = common::stand_in_fleet::spawn_fleet().await;
    let first = chain_row(robot, 1, &[0; 32], 100.0, 1.0);
    let forked = chain_row(robot, 2, &[9; 32], 101.0, 1.0);
    let third = chain_row(robot, 3, &forked.hash, 102.0, 2.0);
    fleet.hold_counters(vec![first.clone()]);
    assert_eq!(pull_fleet(&fx.pool, &url, &[robot]).await, Ok(1));
    fleet.hold_counters(vec![third.clone()]);
    assert_eq!(pull_fleet(&fx.pool, &url, &[robot]).await, Ok(1));

    fleet.hold_chain(robot, vec![first, forked, third]);
    assert_eq!(fill_gap(&fx.pool, &url, robot).await, Ok(1));
    let body = counters_of(&fx, robot).await;
    assert_eq!(body["chain"], "mismatch");
    assert_eq!(body["mismatch_reason"], "prev_hash");
}

#[tokio::test]
async fn a_fleet_older_than_the_call_keeps_nothing() {
    let Some(fx) = fixture().await else {
        return;
    };
    let (robot, _) = seed_robot(&fx).await;
    let (_fleet, url) = common::stand_in_fleet::spawn_fleet().await;
    let refused = pull_fleet(&fx.pool, &url, &[robot])
        .await
        .expect_err("unimplemented");
    assert!(refused.contains("Unimplemented"), "{refused}");
    assert_eq!(counters_of(&fx, robot).await["reported"], false);
}

/// A filled row numbered like one already held but with another hash is a fork
/// of the chain: the chain is a mismatch for a person, not verified on the
/// first of the two.
#[tokio::test]
async fn a_filled_row_with_the_number_of_one_held_but_another_hash_makes_the_chain_a_mismatch() {
    let Some(fx) = fixture().await else {
        return;
    };
    let (robot, _) = seed_robot(&fx).await;
    let (fleet, url) = common::stand_in_fleet::spawn_fleet().await;
    let first = chain_row(robot, 1, &[0; 32], 100.0, 1.0);
    let second = chain_row(robot, 2, &first.hash, 101.0, 1.0);
    let third = chain_row(robot, 3, &second.hash, 102.0, 2.0);
    let other_third = chain_row(robot, 3, &second.hash, 102.5, 2.0);
    fleet.hold_counters(vec![first.clone()]);
    assert_eq!(pull_fleet(&fx.pool, &url, &[robot]).await, Ok(1));
    fleet.hold_counters(vec![third]);
    assert_eq!(pull_fleet(&fx.pool, &url, &[robot]).await, Ok(1));

    fleet.hold_chain(robot, vec![first, second, other_third]);
    assert_eq!(fill_gap(&fx.pool, &url, robot).await, Ok(2));
    let body = counters_of(&fx, robot).await;
    assert_eq!(body["chain"], "mismatch");
    assert_eq!(body["mismatch_reason"], "chain_restarted");
    assert_eq!(
        rows_kept(&fx, robot).await.last(),
        Some(&(3, "mismatch".to_owned(), Some("chain_restarted".to_owned()))),
        "the other row is kept, refused"
    );
}

/// A row held past a gap that turns out not to follow the row filled before
/// it makes the chain a mismatch: every number is held, so nothing more would
/// ever come to settle it.
#[tokio::test]
async fn a_held_row_that_does_not_follow_the_filled_one_makes_the_chain_a_mismatch() {
    let Some(fx) = fixture().await else {
        return;
    };
    let (robot, _) = seed_robot(&fx).await;
    let (fleet, url) = common::stand_in_fleet::spawn_fleet().await;
    let first = chain_row(robot, 1, &[0; 32], 100.0, 1.0);
    let second = chain_row(robot, 2, &first.hash, 101.0, 1.0);
    let stray_third = chain_row(robot, 3, &[7; 32], 102.0, 2.0);
    fleet.hold_counters(vec![first.clone()]);
    assert_eq!(pull_fleet(&fx.pool, &url, &[robot]).await, Ok(1));
    fleet.hold_counters(vec![stray_third]);
    assert_eq!(pull_fleet(&fx.pool, &url, &[robot]).await, Ok(1));

    fleet.hold_chain(robot, vec![first, second]);
    assert_eq!(fill_gap(&fx.pool, &url, robot).await, Ok(1));
    let body = counters_of(&fx, robot).await;
    assert_eq!(body["chain"], "mismatch");
    assert_eq!(body["mismatch_reason"], "prev_hash");
    assert_eq!(
        rows_kept(&fx, robot).await,
        vec![
            (1, "verified".to_owned(), None),
            (3, "mismatch".to_owned(), Some("prev_hash".to_owned())),
            (2, "verified".to_owned(), None),
        ]
    );
}

/// A fill that brings rows newer than the head moves the head to the newest:
/// the next pull relaying the same row changes nothing and the copy is not
/// left a row behind.
#[tokio::test]
async fn a_fill_that_brings_rows_past_the_head_moves_the_head() {
    let Some(fx) = fixture().await else {
        return;
    };
    let (robot, _) = seed_robot(&fx).await;
    let (fleet, url) = common::stand_in_fleet::spawn_fleet().await;
    let first = chain_row(robot, 1, &[0; 32], 100.0, 1.0);
    let second = chain_row(robot, 2, &first.hash, 101.0, 1.0);
    let third = chain_row(robot, 3, &second.hash, 102.0, 2.0);
    let fourth = chain_row(robot, 4, &third.hash, 103.0, 2.0);
    fleet.hold_counters(vec![first.clone()]);
    assert_eq!(pull_fleet(&fx.pool, &url, &[robot]).await, Ok(1));
    fleet.hold_counters(vec![third.clone()]);
    assert_eq!(pull_fleet(&fx.pool, &url, &[robot]).await, Ok(1));

    fleet.hold_chain(robot, vec![first, second, third, fourth.clone()]);
    assert_eq!(fill_gap(&fx.pool, &url, robot).await, Ok(2));
    let body = counters_of(&fx, robot).await;
    assert_eq!(body["chain"], "verified");
    assert_eq!(body["reported"]["seq"], 4);

    fleet.hold_counters(vec![fourth]);
    assert_eq!(pull_fleet(&fx.pool, &url, &[robot]).await, Ok(0));
    assert_eq!(counters_of(&fx, robot).await["reported"]["seq"], 4);
    assert_eq!(rows_kept(&fx, robot).await.len(), 4, "no row kept twice");
}

/// Whether some connection waits on `robot`'s lock, the one rows are taken in
/// under.
async fn waits_on_lock(fx: &Fixture, robot: Uuid) -> bool {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM pg_locks
                         WHERE locktype = 'advisory' AND NOT granted AND objsubid = 1
                           AND ((classid::bigint << 32) | objid::bigint)
                               = hashtextextended($1::text, 0))",
    )
    .bind(robot)
    .fetch_one(&fx.pool)
    .await
    .expect("read the locks")
}

/// A pull that moves the head while a fill is taking a row in does not make
/// the filled row a stale head: which of the two a filled row is, is decided
/// under the robot's lock. The pull here is played by the test holding that
/// lock and taking row 5 in as a pull would, while the fill waits for it with
/// row 4.
#[tokio::test]
async fn a_pull_that_moves_the_head_during_a_fill_leaves_the_filled_row_good() {
    let Some(fx) = fixture().await else {
        return;
    };
    let (robot, _) = seed_robot(&fx).await;
    let (fleet, url) = common::stand_in_fleet::spawn_fleet().await;
    let first = chain_row(robot, 1, &[0; 32], 100.0, 1.0);
    let second = chain_row(robot, 2, &first.hash, 101.0, 1.0);
    let third = chain_row(robot, 3, &second.hash, 102.0, 2.0);
    let fourth = chain_row(robot, 4, &third.hash, 103.0, 2.0);
    let fifth = chain_row(robot, 5, &fourth.hash, 104.0, 2.0);
    fleet.hold_counters(vec![first.clone()]);
    assert_eq!(pull_fleet(&fx.pool, &url, &[robot]).await, Ok(1));
    fleet.hold_counters(vec![third.clone()]);
    assert_eq!(pull_fleet(&fx.pool, &url, &[robot]).await, Ok(1));
    // The robot's answer starts at row 4, so the first row the fill takes in
    // is the one a moving head would make stale.
    fleet.hold_chain(robot, vec![first, fourth, fifth.clone()]);

    let mut pull = fx.pool.begin().await.expect("begin");
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1::text, 0))")
        .bind(robot)
        .execute(&mut *pull)
        .await
        .expect("take the robot's lock");
    let fill = tokio::spawn({
        let (pool, url) = (fx.pool.clone(), url.clone());
        async move { fill_gap(&pool, &url, robot).await }
    });
    let mut waiting = false;
    for _ in 0..200 {
        if waits_on_lock(&fx, robot).await {
            waiting = true;
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    assert!(waiting, "the fill never reached the robot's lock");
    sqlx::query(
        "INSERT INTO robot_counter_rows
                (robot_instance_id, seq, kind, body, hash, fleet_received_at, verdict)
         VALUES ($1, 5, 'report', $2, $3, now(), 'unverified')",
    )
    .bind(robot)
    .bind(&fifth.body)
    .bind(&fifth.hash)
    .execute(&mut *pull)
    .await
    .expect("keep row 5");
    sqlx::query(
        "UPDATE robot_counters SET seq = 5, hash = $2, updated_at = now()
          WHERE robot_instance_id = $1",
    )
    .bind(robot)
    .bind(&fifth.hash)
    .execute(&mut *pull)
    .await
    .expect("move the head");
    pull.commit().await.expect("commit");

    assert!(fill.await.expect("the fill ran").is_ok());
    let body = counters_of(&fx, robot).await;
    assert_eq!(body["reported"]["seq"], 5);
    assert_eq!(body["chain"], "unverified", "row 2 is still missing");
    assert!(
        rows_kept(&fx, robot)
            .await
            .iter()
            .all(|(_, verdict, _)| verdict != "mismatch"),
        "{:?}",
        rows_kept(&fx, robot).await
    );
}

/// A chain verified while it held two rows of one number is made a mismatch
/// when the worker starts, with both rows kept; a chain holding each number
/// once is left as it is.
#[tokio::test]
async fn a_chain_verified_with_two_rows_of_one_number_is_refused_at_start() {
    let Some(fx) = fixture().await else {
        return;
    };
    let (robot, _) = seed_robot(&fx).await;
    let (sound, _) = seed_robot(&fx).await;
    let (fleet, url) = common::stand_in_fleet::spawn_fleet().await;
    let first = chain_row(robot, 1, &[0; 32], 100.0, 1.0);
    let second = chain_row(robot, 2, &first.hash, 101.0, 1.0);
    let other_second = chain_row(robot, 2, &first.hash, 101.5, 1.0);
    fleet.hold_counters(vec![first, second]);
    assert_eq!(pull_fleet(&fx.pool, &url, &[robot]).await, Ok(2));
    let sound_first = chain_row(sound, 1, &[0; 32], 100.0, 1.0);
    fleet.hold_counters(vec![sound_first]);
    assert_eq!(pull_fleet(&fx.pool, &url, &[sound]).await, Ok(1));
    // What a fill before forks were refused could leave: the other row 2,
    // kept as good, and the chain verified.
    sqlx::query(
        "INSERT INTO robot_counter_rows
                (robot_instance_id, seq, kind, body, hash, fleet_received_at, verdict)
         VALUES ($1, 2, 'report', $2, $3, now(), 'verified')",
    )
    .bind(robot)
    .bind(&other_second.body)
    .bind(&other_second.hash)
    .execute(&fx.pool)
    .await
    .expect("keep the other row 2");
    assert_eq!(counters_of(&fx, robot).await["chain"], "verified");

    let refused = refuse_forked_chains(&fx.pool).await.expect("refuse forks");
    assert!(refused.contains(&robot), "{refused:?}");
    assert!(!refused.contains(&sound), "{refused:?}");
    let body = counters_of(&fx, robot).await;
    assert_eq!(body["chain"], "mismatch");
    assert_eq!(body["mismatch_reason"], "chain_restarted");
    assert_eq!(rows_kept(&fx, robot).await.len(), 3, "both rows 2 kept");
    assert_eq!(counters_of(&fx, sound).await["chain"], "verified");
}
