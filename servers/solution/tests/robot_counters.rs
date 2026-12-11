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
        request_id: String::new(),
        chain_id: String::new(),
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
            "restorable": false,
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

/// A running solution holding `robot`, its fleet the stand-in at `url`.
async fn running_solution_holding(fx: &Fixture, robot: Uuid, url: &str) {
    let map_id: Uuid = sqlx::query_scalar("INSERT INTO maps (name) VALUES ($1) RETURNING id")
        .bind(name("map"))
        .fetch_one(&fx.pool)
        .await
        .expect("seed map");
    let install = common::seed_sw_instance(&fx.pool, "fleet").await;
    sqlx::query("UPDATE sw_instances SET service_url = $2 WHERE id = $1")
        .bind(install)
        .bind(url)
        .execute(&fx.pool)
        .await
        .expect("fleet install");
    sqlx::query(
        "INSERT INTO solutions (name, map_id, robot_assignments, state, fleet_sw_instance_id)
         VALUES ($1, $2, $3, 'Running(Live)', $4)",
    )
    .bind(name("sol"))
    .bind(map_id)
    .bind(json!([{ "instances": [robot.to_string()] }]))
    .bind(install)
    .execute(&fx.pool)
    .await
    .expect("running solution");
}

async fn post_as(fx: &Fixture, token: &str, uri: &str, body: Value) -> common::Reply {
    request(
        &fx.app,
        "POST",
        uri,
        Some(body),
        Opts {
            token: Some(token),
            ..Opts::default()
        },
    )
    .await
}

fn write_answer(
    outcome: pb::RobotCountersOutcome,
    rows: Vec<pb::RobotCountersRow>,
) -> pb::RobotCountersWriteResponse {
    pb::RobotCountersWriteResponse {
        outcome: outcome.into(),
        reason: format!("{outcome:?}"),
        rows,
        ..Default::default()
    }
}

/// A Manager records a part replaced: the robot is asked under the console's
/// request id, the rows it made are taken in at once and checked, the record
/// is audited, and a retry under the same id writes nothing twice. A role
/// below Manager may not; the robot's refusal is a validation error and a
/// robot not heard a refusal with its code.
#[tokio::test]
async fn a_manager_records_a_part_replaced_and_its_rows_are_taken_in_at_once() {
    let Some(fx) = fixture().await else {
        return;
    };
    let (robot, _) = seed_robot(&fx).await;
    let (fleet, url) = common::stand_in_fleet::spawn_fleet().await;
    running_solution_holding(&fx, robot, &url).await;
    let first = chain_row(robot, 1, &[0; 32], 100.0, 7.0);
    let before = chain_row(robot, 2, &first.hash, 101.0, 9.0);
    let request_id = Uuid::new_v4();
    let replaced = made_row(
        robot,
        3,
        &before.hash,
        "part_replaced",
        Some("L-2"),
        request_id,
    );
    fleet.hold_counters(vec![first]);
    assert_eq!(pull_fleet(&fx.pool, &url, &[robot]).await, Ok(1));
    let uri = format!("/api/v1/robot-instances/{robot}/counters/part-replacements");
    let body = json!({ "part": "lift", "serial": "L-2", "request_id": request_id });

    let operator = role_token(&fx, "counters-write-operator", "Operator").await;
    assert_eq!(
        post_as(&fx, &operator, &uri, body.clone()).await.status,
        StatusCode::FORBIDDEN
    );
    assert!(fleet.writes().is_empty(), "the robot is not asked");

    let manager = role_token(&fx, "counters-write-manager", "Manager").await;
    fleet.hold_write_answer(write_answer(
        pb::RobotCountersOutcome::Done,
        vec![before, replaced],
    ));
    let reply = post_as(&fx, &manager, &uri, body.clone()).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert_eq!(reply.body["reported"]["seq"], 3);
    assert_eq!(reply.body["reported"]["kind"], "part_replaced");
    assert_eq!(reply.body["chain"], "verified");
    let asked = fleet.writes();
    assert_eq!(asked.len(), 1);
    assert_eq!(asked[0].request_id, request_id.to_string());
    assert_eq!(asked[0].part.as_deref(), Some("lift"));
    assert_eq!(asked[0].serial.as_deref(), Some("L-2"));
    let audited: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_log
          WHERE action = 'robot_counters.replace_part' AND target_id = $1
            AND detail ->> 'request_id' = $2",
    )
    .bind(robot)
    .bind(request_id.to_string())
    .fetch_one(&fx.pool)
    .await
    .expect("audit");
    assert_eq!(audited, 1);

    let again = post_as(&fx, &manager, &uri, body.clone()).await;
    assert_eq!(again.status, StatusCode::OK, "{}", again.body);
    assert_eq!(
        fleet.writes()[1].request_id,
        request_id.to_string(),
        "the same id"
    );
    assert_eq!(rows_kept(&fx, robot).await.len(), 3, "no row kept twice");

    fleet.hold_write_answer(write_answer(pb::RobotCountersOutcome::Refused, Vec::new()));
    let refused = post_as(&fx, &manager, &uri, json!({ "part": "wheel" })).await;
    assert_eq!(
        refused.status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "{}",
        refused.body
    );
    fleet.hold_write_answer(write_answer(
        pb::RobotCountersOutcome::NotConnected,
        Vec::new(),
    ));
    let unheard = post_as(&fx, &manager, &uri, json!({ "part": "lift" })).await;
    assert_eq!(unheard.status, StatusCode::CONFLICT, "{}", unheard.body);
    assert_eq!(unheard.body["reason_code"], "robot_counters_not_connected");
    assert_eq!(
        post_as(&fx, &manager, &uri, json!({ "part": " " }))
            .await
            .status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "a part is required"
    );
}

/// Only a Developer sets a robot's factory baseline; the baseline row the
/// robot made is taken in at once.
#[tokio::test]
async fn only_a_developer_sets_a_robots_factory_baseline() {
    let Some(fx) = fixture().await else {
        return;
    };
    let (robot, _) = seed_robot(&fx).await;
    let (fleet, url) = common::stand_in_fleet::spawn_fleet().await;
    running_solution_holding(&fx, robot, &url).await;
    let first = chain_row(robot, 1, &[0; 32], 100.0, 7.0);
    let request_id = Uuid::new_v4();
    let baseline = made_row(robot, 2, &first.hash, "baseline", None, request_id);
    fleet.hold_counters(vec![first]);
    assert_eq!(pull_fleet(&fx.pool, &url, &[robot]).await, Ok(1));
    let uri = format!("/api/v1/robot-instances/{robot}/counters/baseline");

    let manager = role_token(&fx, "counters-baseline-manager", "Manager").await;
    assert_eq!(
        post_as(&fx, &manager, &uri, json!({})).await.status,
        StatusCode::FORBIDDEN
    );

    let developer = role_token(&fx, "counters-baseline-developer", "Developer").await;
    fleet.hold_write_answer(write_answer(pb::RobotCountersOutcome::Done, vec![baseline]));
    let reply = post_as(&fx, &developer, &uri, json!({ "request_id": request_id })).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert_eq!(reply.body["reported"]["kind"], "baseline");
    assert_eq!(reply.body["chain"], "verified");
    let asked = fleet.writes();
    assert_eq!(asked.len(), 1);
    assert_eq!(asked[0].part, None);
    assert_eq!(asked[0].request_id, request_id.to_string());
}

/// A row the robot made for a write, the way it builds one: the robot's values
/// then, the lift at zero for a replacement, under the asker's request.
fn made_row(
    robot: Uuid,
    seq: u64,
    prev_hash: &[u8],
    kind: &str,
    serial: Option<&str>,
    request_id: Uuid,
) -> pb::RobotCountersRow {
    let mut row = chain_row(robot, seq, prev_hash, 101.0, 9.0);
    let mut body = pb::CountersBody::decode(row.body.as_slice()).unwrap();
    if kind == "part_replaced" {
        body.parts[0].serial = serial.map(str::to_owned);
        body.parts[0].values[0].value = 0.0;
    }
    body.request_id = request_id.to_string();
    row.body = body.encode_to_vec();
    row.hash = Sha256::digest(&row.body).to_vec();
    kind.clone_into(&mut row.kind);
    row
}

async fn audits_of(fx: &Fixture, request_id: Uuid) -> Vec<Uuid> {
    sqlx::query_scalar(
        "SELECT user_id FROM audit_log
          WHERE action LIKE 'robot_counters.%' AND detail ->> 'request_id' = $1",
    )
    .bind(request_id.to_string())
    .fetch_all(&fx.pool)
    .await
    .expect("audits")
}

async fn user_id_of(fx: &Fixture, token: &str) -> Uuid {
    let reply = request(
        &fx.app,
        "GET",
        "/api/v1/auth/me",
        None,
        Opts {
            token: Some(token),
            ..Opts::default()
        },
    )
    .await;
    Uuid::parse_str(reply.body["user_id"].as_str().expect("an id")).expect("a UUID")
}

/// A replacement answer that comes after a pull took its newest row in still
/// leaves the chain good: the row before it is taken in as a fill's would be,
/// not as a stale head.
#[tokio::test]
async fn a_replacement_answered_after_a_pull_took_its_newest_row_leaves_the_chain_good() {
    let Some(fx) = fixture().await else {
        return;
    };
    let (robot, _) = seed_robot(&fx).await;
    let (fleet, url) = common::stand_in_fleet::spawn_fleet().await;
    running_solution_holding(&fx, robot, &url).await;
    let request_id = Uuid::new_v4();
    let first = chain_row(robot, 1, &[0; 32], 100.0, 7.0);
    let before = chain_row(robot, 2, &first.hash, 101.0, 9.0);
    let replaced = made_row(robot, 3, &before.hash, "part_replaced", None, request_id);
    fleet.hold_counters(vec![first]);
    assert_eq!(pull_fleet(&fx.pool, &url, &[robot]).await, Ok(1));
    fleet.hold_counters(vec![replaced.clone()]);
    assert_eq!(pull_fleet(&fx.pool, &url, &[robot]).await, Ok(1));

    let manager = role_token(&fx, "counters-late-manager", "Manager").await;
    fleet.hold_write_answer(write_answer(
        pb::RobotCountersOutcome::Done,
        vec![before, replaced],
    ));
    let uri = format!("/api/v1/robot-instances/{robot}/counters/part-replacements");
    let reply = post_as(
        &fx,
        &manager,
        &uri,
        json!({ "part": "lift", "request_id": request_id }),
    )
    .await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert_eq!(reply.body["reported"]["seq"], 3);
    assert_eq!(reply.body["chain"], "verified");
    assert!(
        rows_kept(&fx, robot)
            .await
            .iter()
            .all(|(_, verdict, _)| verdict == "verified"),
        "{:?}",
        rows_kept(&fx, robot).await
    );
}

/// Who asked is recorded before the robot is asked, once per request: a robot
/// whose answer is lost still leads back to that person, and a retry adds no
/// record. An id first used for another write is refused before the robot is
/// asked, and an answer done for another write is not taken as this one.
#[tokio::test]
async fn who_asked_for_a_counters_write_is_recorded_once_before_the_robot_is_asked() {
    let Some(fx) = fixture().await else {
        return;
    };
    let (robot, _) = seed_robot(&fx).await;
    let (fleet, url) = common::stand_in_fleet::spawn_fleet().await;
    running_solution_holding(&fx, robot, &url).await;
    let first = chain_row(robot, 1, &[0; 32], 100.0, 7.0);
    fleet.hold_counters(vec![first.clone()]);
    assert_eq!(pull_fleet(&fx.pool, &url, &[robot]).await, Ok(1));
    let uri = format!("/api/v1/robot-instances/{robot}/counters/part-replacements");
    let manager = role_token(&fx, "counters-audit-manager", "Manager").await;
    let asker = user_id_of(&fx, &manager).await;
    let request_id = Uuid::new_v4();
    let body = json!({ "part": "lift", "request_id": request_id });

    fleet.hold_write_answer(write_answer(
        pb::RobotCountersOutcome::NotConnected,
        Vec::new(),
    ));
    assert_eq!(
        post_as(&fx, &manager, &uri, body.clone()).await.status,
        StatusCode::CONFLICT
    );
    assert_eq!(
        audits_of(&fx, request_id).await,
        vec![asker],
        "recorded before asking"
    );
    assert_eq!(
        post_as(&fx, &manager, &uri, body.clone()).await.status,
        StatusCode::CONFLICT
    );
    assert_eq!(
        audits_of(&fx, request_id).await.len(),
        1,
        "a retry adds none"
    );

    let other_part = json!({ "part": "brake", "request_id": request_id });
    let writes_before = fleet.writes().len();
    assert_eq!(
        post_as(&fx, &manager, &uri, other_part).await.status,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    assert_eq!(
        fleet.writes().len(),
        writes_before,
        "the robot is not asked"
    );

    let other_request = made_row(robot, 2, &first.hash, "part_replaced", None, Uuid::new_v4());
    let mut baseline_row = made_row(robot, 2, &first.hash, "baseline", None, request_id);
    baseline_row.kind = "baseline".to_owned();
    for (rows, what) in [
        (vec![other_request], "another request's row"),
        (vec![baseline_row], "another kind's row"),
        (Vec::new(), "no rows"),
    ] {
        fleet.hold_write_answer(write_answer(pb::RobotCountersOutcome::Done, rows));
        let reply = post_as(&fx, &manager, &uri, body.clone()).await;
        assert_eq!(reply.status, StatusCode::CONFLICT, "{what}: {}", reply.body);
        assert_eq!(
            reply.body["reason_code"], "robot_counters_answer_mismatch",
            "{what}"
        );
    }
    assert_eq!(
        rows_kept(&fx, robot).await.len(),
        1,
        "nothing taken from those answers"
    );
}

/// A robot whose new controller began its own chain reads as a mismatch a
/// restore is waiting for. A Manager restores it from the newest row held and
/// that chain's first row's hash; the restored row goes on from that row, the
/// chain checks out again and nothing is left to restore. A role below
/// Manager may not, and a robot with nothing held has nothing to restore from.
#[tokio::test]
async fn a_replaced_controller_is_restored_from_the_newest_row_held() {
    let Some(fx) = fixture().await else {
        return;
    };
    let (robot, _) = seed_robot(&fx).await;
    let (fleet, url) = common::stand_in_fleet::spawn_fleet().await;
    running_solution_holding(&fx, robot, &url).await;
    let first = chain_row(robot, 1, &[0; 32], 100.0, 7.0);
    let second = chain_row(robot, 2, &first.hash, 100.5, 8.0);
    let third = chain_row(robot, 3, &second.hash, 101.0, 9.0);
    fleet.hold_counters(vec![first.clone(), second, third.clone()]);
    assert_eq!(pull_fleet(&fx.pool, &url, &[robot]).await, Ok(3));
    let new_controller = chain_row(robot, 1, &[0; 32], 0.5, 0.0);
    fleet.hold_counters(vec![new_controller]);
    pull_fleet(&fx.pool, &url, &[robot]).await.expect("pulled");
    let before = counters_of(&fx, robot).await;
    assert_eq!(before["chain"], "mismatch");
    assert_eq!(before["mismatch_reason"], "chain_restarted");
    assert_eq!(before["restorable"], true);

    let uri = format!("/api/v1/robot-instances/{robot}/counters/restore");
    let operator = role_token(&fx, "counters-restore-operator", "Operator").await;
    assert_eq!(
        post_as(&fx, &operator, &uri, json!({})).await.status,
        StatusCode::FORBIDDEN
    );

    let manager = role_token(&fx, "counters-restore-manager", "Manager").await;
    let request_id = Uuid::new_v4();
    let restored = made_row(robot, 4, &third.hash, "restored", None, request_id);
    fleet.hold_write_answer(write_answer(pb::RobotCountersOutcome::Done, vec![restored]));
    let reply = post_as(&fx, &manager, &uri, json!({ "request_id": request_id })).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert_eq!(reply.body["reported"]["seq"], 4);
    assert_eq!(reply.body["reported"]["kind"], "restored");
    assert_eq!(reply.body["chain"], "verified");
    assert_eq!(reply.body["restorable"], false);
    let asked = fleet.writes();
    assert_eq!(
        asked.last().and_then(|w| w.restore_from.clone()),
        Some((3, third.hash.clone(), Some(first.hash.clone()))),
        "the newest row held and the chain's first"
    );

    let (bare, _) = seed_robot(&fx).await;
    running_solution_holding(&fx, bare, &url).await;
    let none = post_as(
        &fx,
        &manager,
        &format!("/api/v1/robot-instances/{bare}/counters/restore"),
        json!({}),
    )
    .await;
    assert_eq!(none.status, StatusCode::CONFLICT, "{}", none.body);
    assert_eq!(none.body["reason_code"], "robot_counters_no_copy");
}

/// A robot whose chain held rows 1 to 3 and whose new controller's own row 1
/// was refused as a restart.
async fn restarted_robot(
    fx: &Fixture,
) -> (
    Uuid,
    common::stand_in_fleet::StandIn,
    String,
    [pb::RobotCountersRow; 3],
) {
    let (robot, _) = seed_robot(fx).await;
    let (fleet, url) = common::stand_in_fleet::spawn_fleet().await;
    running_solution_holding(fx, robot, &url).await;
    let first = chain_row(robot, 1, &[0; 32], 100.0, 7.0);
    let second = chain_row(robot, 2, &first.hash, 100.5, 8.0);
    let third = chain_row(robot, 3, &second.hash, 101.0, 9.0);
    fleet.hold_counters(vec![first.clone(), second.clone(), third.clone()]);
    assert_eq!(pull_fleet(&fx.pool, &url, &[robot]).await, Ok(3));
    fleet.hold_counters(vec![chain_row(robot, 1, &[0; 32], 0.5, 0.0)]);
    pull_fleet(&fx.pool, &url, &[robot]).await.expect("pulled");
    assert_eq!(counters_of(fx, robot).await["restorable"], true);
    (robot, fleet, url, [first, second, third])
}

/// Rows of the new controller's chain that come after its restart, whether
/// past a gap or right after the row held, are its own chain's, not the one
/// held: they leave the held head where it was, so a restore still goes on
/// from the chain before.
#[tokio::test]
async fn rows_after_a_restart_leave_the_head_on_the_chain_before() {
    let Some(fx) = fixture().await else {
        return;
    };
    let (robot, fleet, url, [first, _, third]) = restarted_robot(&fx).await;
    let new_first = chain_row(robot, 1, &[0; 32], 0.5, 0.0);
    let new_second = chain_row(robot, 2, &new_first.hash, 0.6, 0.0);
    let new_third = chain_row(robot, 3, &new_second.hash, 0.7, 0.0);
    let new_fourth = chain_row(robot, 4, &new_third.hash, 0.8, 0.0);
    let new_fifth = chain_row(robot, 5, &new_fourth.hash, 0.9, 0.0);
    fleet.hold_counters(vec![new_fifth]);
    pull_fleet(&fx.pool, &url, &[robot]).await.expect("pulled");
    fleet.hold_counters(vec![new_fourth]);
    pull_fleet(&fx.pool, &url, &[robot]).await.expect("pulled");
    let body = counters_of(&fx, robot).await;
    assert_eq!(body["reported"]["seq"], 3, "{body}");
    assert_eq!(body["mismatch_reason"], "chain_restarted");
    assert_eq!(body["restorable"], true);

    let manager = role_token(&fx, "counters-restart-head-manager", "Manager").await;
    let request_id = Uuid::new_v4();
    let restored = made_row(robot, 4, &third.hash, "restored", None, request_id);
    fleet.hold_write_answer(write_answer(pb::RobotCountersOutcome::Done, vec![restored]));
    let reply = post_as(
        &fx,
        &manager,
        &format!("/api/v1/robot-instances/{robot}/counters/restore"),
        json!({ "request_id": request_id }),
    )
    .await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert_eq!(
        fleet.writes().last().and_then(|w| w.restore_from.clone()),
        Some((3, third.hash.clone(), Some(first.hash.clone()))),
        "the copy is the chain before's newest row"
    );
    assert_eq!(reply.body["chain"], "verified", "{}", reply.body);
}

/// Without the held chain's first row, a robot cannot tell a copy from a row
/// of its own cloned disk: no restore is asked and none is offered.
#[tokio::test]
async fn no_restore_is_asked_without_the_chain_s_first_row() {
    let Some(fx) = fixture().await else {
        return;
    };
    let (robot, _) = seed_robot(&fx).await;
    let (fleet, url) = common::stand_in_fleet::spawn_fleet().await;
    running_solution_holding(&fx, robot, &url).await;
    let first = chain_row(robot, 1, &[0; 32], 100.0, 7.0);
    let second = chain_row(robot, 2, &first.hash, 100.5, 8.0);
    let third = chain_row(robot, 3, &second.hash, 101.0, 9.0);
    fleet.hold_counters(vec![third]);
    pull_fleet(&fx.pool, &url, &[robot]).await.expect("pulled");
    fleet.hold_counters(vec![chain_row(robot, 1, &[0; 32], 0.5, 0.0)]);
    pull_fleet(&fx.pool, &url, &[robot]).await.expect("pulled");
    let body = counters_of(&fx, robot).await;
    assert_eq!(body["mismatch_reason"], "chain_restarted", "{body}");
    assert_eq!(body["restorable"], false, "{body}");

    let manager = role_token(&fx, "counters-no-first-manager", "Manager").await;
    let writes_before = fleet.writes().len();
    let reply = post_as(
        &fx,
        &manager,
        &format!("/api/v1/robot-instances/{robot}/counters/restore"),
        json!({}),
    )
    .await;
    assert_eq!(reply.status, StatusCode::CONFLICT, "{}", reply.body);
    assert_eq!(reply.body["reason_code"], "robot_counters_no_first_row");
    assert_eq!(
        fleet.writes().len(),
        writes_before,
        "the robot is not asked"
    );
}

/// A restore joins the new controller to the chain before, which clears the
/// restart, but not a mismatch of another kind found after it: that one
/// stays, and is what the chain now reads as.
#[tokio::test]
async fn a_restore_leaves_another_mismatch_found_after_the_restart() {
    let Some(fx) = fixture().await else {
        return;
    };
    let (robot, fleet, url, [_, _, third]) = restarted_robot(&fx).await;
    // A late row of the chain before: it follows row 3 but counts less.
    let decreased = chain_row(robot, 4, &third.hash, 90.0, 9.0);
    fleet.hold_counters(vec![decreased]);
    pull_fleet(&fx.pool, &url, &[robot]).await.expect("pulled");

    let manager = role_token(&fx, "counters-other-mismatch-manager", "Manager").await;
    let request_id = Uuid::new_v4();
    let restored = made_row(robot, 4, &third.hash, "restored", None, request_id);
    fleet.hold_write_answer(write_answer(pb::RobotCountersOutcome::Done, vec![restored]));
    let reply = post_as(
        &fx,
        &manager,
        &format!("/api/v1/robot-instances/{robot}/counters/restore"),
        json!({ "request_id": request_id }),
    )
    .await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert_eq!(reply.body["chain"], "mismatch", "{}", reply.body);
    assert_eq!(reply.body["mismatch_reason"], "decreased");
    assert_eq!(reply.body["restorable"], false);
    assert!(
        rows_kept(&fx, robot)
            .await
            .iter()
            .any(|(_, _, reason)| reason.as_deref() == Some("decreased")),
        "the evidence stays"
    );
}

/// A restore answer is trusted only when its row goes on from the copy sent:
/// one of the right request and kind that does not leaves the chain as it was.
#[tokio::test]
async fn a_restore_answer_that_does_not_go_on_from_the_copy_is_refused() {
    let Some(fx) = fixture().await else {
        return;
    };
    let (robot, fleet, _, [_, second, _]) = restarted_robot(&fx).await;
    let manager = role_token(&fx, "counters-restore-answer-manager", "Manager").await;
    let request_id = Uuid::new_v4();
    let elsewhere = made_row(robot, 6, &second.hash, "restored", None, request_id);
    fleet.hold_write_answer(write_answer(
        pb::RobotCountersOutcome::Done,
        vec![elsewhere],
    ));
    let reply = post_as(
        &fx,
        &manager,
        &format!("/api/v1/robot-instances/{robot}/counters/restore"),
        json!({ "request_id": request_id }),
    )
    .await;
    assert_eq!(reply.status, StatusCode::CONFLICT, "{}", reply.body);
    assert_eq!(reply.body["reason_code"], "robot_counters_answer_mismatch");
    let body = counters_of(&fx, robot).await;
    assert_eq!(body["chain"], "mismatch");
    assert_eq!(body["mismatch_reason"], "chain_restarted");
    assert_eq!(body["reported"]["seq"], 3);
}

/// A restore whose answer was lost, its row taken in by a pull first, is
/// settled by that pull, and a retry under the same id sends the same copy
/// again and is answered as done, recorded once.
#[tokio::test]
async fn a_restore_retried_after_a_pull_took_its_row_is_done_once() {
    let Some(fx) = fixture().await else {
        return;
    };
    let (robot, fleet, url, [first, _, third]) = restarted_robot(&fx).await;
    let manager = role_token(&fx, "counters-restore-retry-manager", "Manager").await;
    let uri = format!("/api/v1/robot-instances/{robot}/counters/restore");
    let request_id = Uuid::new_v4();
    fleet.hold_write_answer(write_answer(pb::RobotCountersOutcome::Failed, Vec::new()));
    let lost = post_as(&fx, &manager, &uri, json!({ "request_id": request_id })).await;
    assert_eq!(lost.status, StatusCode::CONFLICT, "{}", lost.body);

    // The robot did restore; a pull takes the row in before the retry.
    let restored = made_row(robot, 4, &third.hash, "restored", None, request_id);
    fleet.hold_counters(vec![restored.clone()]);
    pull_fleet(&fx.pool, &url, &[robot]).await.expect("pulled");
    fill_gap(&fx.pool, &url, robot).await.expect("settled");
    let pulled = counters_of(&fx, robot).await;
    assert_eq!(pulled["chain"], "verified", "{pulled}");
    assert_eq!(pulled["restorable"], false);

    fleet.hold_write_answer(write_answer(pb::RobotCountersOutcome::Done, vec![restored]));
    let retry = post_as(&fx, &manager, &uri, json!({ "request_id": request_id })).await;
    assert_eq!(retry.status, StatusCode::OK, "{}", retry.body);
    assert_eq!(retry.body["chain"], "verified");
    assert_eq!(
        fleet.writes().last().and_then(|w| w.restore_from.clone()),
        Some((3, third.hash.clone(), Some(first.hash.clone()))),
        "the copy first sent"
    );
    assert_eq!(audits_of(&fx, request_id).await.len(), 1);
}

/// A write recorded by an earlier version, whose record also kept the rows the
/// robot answered with, is still the same write when retried under its id; an
/// id used for another part is still refused.
#[tokio::test]
async fn a_write_recorded_by_an_earlier_version_is_the_same_write_when_retried() {
    let Some(fx) = fixture().await else {
        return;
    };
    let (robot, _) = seed_robot(&fx).await;
    let (fleet, url) = common::stand_in_fleet::spawn_fleet().await;
    running_solution_holding(&fx, robot, &url).await;
    let first = chain_row(robot, 1, &[0; 32], 100.0, 7.0);
    fleet.hold_counters(vec![first.clone()]);
    assert_eq!(pull_fleet(&fx.pool, &url, &[robot]).await, Ok(1));
    let manager = role_token(&fx, "counters-earlier-manager", "Manager").await;
    let asker = user_id_of(&fx, &manager).await;
    let request_id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO audit_log (user_id, action, target_type, target_id, detail)
         VALUES ($1, 'robot_counters.replace_part', 'robot_instance', $2, $3)",
    )
    .bind(asker)
    .bind(robot)
    .bind(json!({
        "part": "lift", "serial": null, "request_id": request_id.to_string(), "rows": [2]
    }))
    .execute(&fx.pool)
    .await
    .expect("an earlier version's record");

    let uri = format!("/api/v1/robot-instances/{robot}/counters/part-replacements");
    let replaced = made_row(robot, 2, &first.hash, "part_replaced", None, request_id);
    fleet.hold_write_answer(write_answer(pb::RobotCountersOutcome::Done, vec![replaced]));
    let reply = post_as(
        &fx,
        &manager,
        &uri,
        json!({ "part": "lift", "request_id": request_id }),
    )
    .await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert_eq!(audits_of(&fx, request_id).await.len(), 1);
    let other = post_as(
        &fx,
        &manager,
        &uri,
        json!({ "part": "brake", "request_id": request_id }),
    )
    .await;
    assert_eq!(
        other.status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "{}",
        other.body
    );
}

/// `row` as a robot that knows its chain's identity sends it: its body carries
/// `chain`, and its hash is taken again.
fn in_chain(mut row: pb::RobotCountersRow, chain: Uuid) -> pb::RobotCountersRow {
    let mut body = pb::CountersBody::decode(row.body.as_slice()).unwrap();
    body.chain_id = chain.to_string();
    row.body = body.encode_to_vec();
    row.hash = Sha256::digest(&row.body).to_vec();
    row
}

/// A report row of chain `chain` that follows `prev_hash`.
fn chained(
    robot: Uuid,
    seq: u64,
    prev_hash: &[u8],
    odometer: f64,
    chain: Uuid,
) -> pb::RobotCountersRow {
    in_chain(chain_row(robot, seq, prev_hash, odometer, 9.0), chain)
}

/// A robot whose held chain learned its identity: row 1 from before the robot
/// knew identities, rows 2 and 3 of chain `x`. Returns the robot, its fleet,
/// the fleet's url, the three rows and `x`.
async fn identified_robot(
    fx: &Fixture,
) -> (
    Uuid,
    common::stand_in_fleet::StandIn,
    String,
    [pb::RobotCountersRow; 3],
    Uuid,
) {
    let (robot, _) = seed_robot(fx).await;
    let (fleet, url) = common::stand_in_fleet::spawn_fleet().await;
    running_solution_holding(fx, robot, &url).await;
    let x = Uuid::new_v4();
    let first = chain_row(robot, 1, &[0; 32], 100.0, 9.0);
    let second = chained(robot, 2, &first.hash, 100.5, x);
    let third = chained(robot, 3, &second.hash, 101.0, x);
    fleet.hold_counters(vec![first.clone(), second.clone(), third.clone()]);
    assert_eq!(pull_fleet(&fx.pool, &url, &[robot]).await, Ok(3));
    assert_eq!(counters_of(fx, robot).await["chain"], "verified");
    (robot, fleet, url, [first, second, third], x)
}

/// The restored row `made_row` builds, carried on in chain `chain`.
fn restored_in(
    robot: Uuid,
    seq: u64,
    prev_hash: &[u8],
    request_id: Uuid,
    chain: Uuid,
) -> pb::RobotCountersRow {
    in_chain(
        made_row(robot, seq, prev_hash, "restored", None, request_id),
        chain,
    )
}

async fn verdict_of(
    fx: &Fixture,
    robot: Uuid,
    row: &pb::RobotCountersRow,
) -> (String, Option<String>) {
    sqlx::query_as(
        "SELECT verdict, reason FROM robot_counter_rows
          WHERE robot_instance_id = $1 AND seq = $2 AND hash = $3",
    )
    .bind(robot)
    .bind(i64::try_from(row.seq).unwrap())
    .bind(&row.hash)
    .fetch_one(&fx.pool)
    .await
    .expect("the row is kept")
}

/// Asks a restore of `robot` under `request_id` whose answer is lost: the copy
/// is recorded, and the robot may have carried it out.
async fn restore_lost(
    fx: &Fixture,
    fleet: &common::stand_in_fleet::StandIn,
    manager: &str,
    robot: Uuid,
    request_id: Uuid,
) {
    fleet.hold_write_answer(write_answer(pb::RobotCountersOutcome::Failed, Vec::new()));
    let lost = post_as(
        fx,
        manager,
        &format!("/api/v1/robot-instances/{robot}/counters/restore"),
        json!({ "request_id": request_id }),
    )
    .await;
    assert_eq!(lost.status, StatusCode::CONFLICT, "{}", lost.body);
}

/// A row of another chain's identity is another controller's, whatever its
/// number: even one past the head held does not move it, so the copy a
/// restore sends is still the chain before's newest row, and the restore
/// names that chain's identity for the restored row to carry on.
#[tokio::test]
async fn a_row_of_another_chain_never_moves_the_head() {
    let Some(fx) = fixture().await else {
        return;
    };
    let (robot, fleet, url, [first, _, third], x) = identified_robot(&fx).await;
    // The new controller's rows 1 to 4 were missed; its row 5 is past the head.
    let y = Uuid::new_v4();
    let mut prev = vec![0; 32];
    let mut new_rows = Vec::new();
    for (seq, odometer) in (1..=5).zip([0.1, 0.2, 0.3, 0.4, 0.5]) {
        let row = chained(robot, seq, &prev, odometer, y);
        prev.clone_from(&row.hash);
        new_rows.push(row);
    }
    fleet.hold_counters(vec![new_rows[4].clone()]);
    pull_fleet(&fx.pool, &url, &[robot]).await.expect("pulled");
    let body = counters_of(&fx, robot).await;
    assert_eq!(body["reported"]["seq"], 3, "{body}");
    assert_eq!(body["mismatch_reason"], "chain_restarted");
    assert_eq!(body["restorable"], true);
    assert_eq!(
        verdict_of(&fx, robot, &new_rows[4]).await,
        ("mismatch".to_owned(), Some("chain_restarted".to_owned()))
    );

    let manager = role_token(&fx, "counters-identity-head-manager", "Manager").await;
    let request_id = Uuid::new_v4();
    let restored = restored_in(robot, 4, &third.hash, request_id, x);
    fleet.hold_write_answer(write_answer(pb::RobotCountersOutcome::Done, vec![restored]));
    let reply = post_as(
        &fx,
        &manager,
        &format!("/api/v1/robot-instances/{robot}/counters/restore"),
        json!({ "request_id": request_id }),
    )
    .await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    let asked = fleet.writes().last().cloned().expect("asked");
    assert_eq!(
        asked.restore_from,
        Some((3, third.hash.clone(), Some(first.hash.clone())))
    );
    assert_eq!(asked.restore_chain_id, x.to_string());
    assert_eq!(reply.body["chain"], "verified", "{}", reply.body);
}

/// A row of the held chain's identity is that chain's even while a restart is
/// waiting: a report the robot made after its restore, taken in before the
/// restored row, is held past a gap, and filling the gap brings the restored
/// row in, which ends the restart.
#[tokio::test]
async fn a_row_of_the_held_chain_taken_before_its_restore_is_kept() {
    let Some(fx) = fixture().await else {
        return;
    };
    let (robot, fleet, url, [_, _, third], x) = identified_robot(&fx).await;
    fleet.hold_counters(vec![chained(robot, 1, &[0; 32], 0.5, Uuid::new_v4())]);
    pull_fleet(&fx.pool, &url, &[robot]).await.expect("pulled");
    let manager = role_token(&fx, "counters-identity-early-manager", "Manager").await;
    let request_id = Uuid::new_v4();
    restore_lost(&fx, &fleet, &manager, robot, request_id).await;

    // The robot did restore and then reported; the report comes first.
    let restored = restored_in(robot, 4, &third.hash, request_id, x);
    let after = chained(robot, 5, &restored.hash, 101.5, x);
    fleet.hold_counters(vec![after.clone()]);
    pull_fleet(&fx.pool, &url, &[robot]).await.expect("pulled");
    assert_eq!(verdict_of(&fx, robot, &after).await.0, "unverified");
    assert!(
        probe_solution_server::robot_counters::robots_to_fill(&fx.pool, &[robot])
            .await
            .expect("listed")
            .contains(&robot),
        "a restart waiting on a restore asked is filled"
    );

    fleet.hold_chain(robot, vec![restored, after]);
    fill_gap(&fx.pool, &url, robot).await.expect("filled");
    let body = counters_of(&fx, robot).await;
    assert_eq!(body["chain"], "verified", "{body}");
    assert_eq!(body["reported"]["seq"], 5);
    assert_eq!(body["restorable"], false);
}

/// A restore whose copy a late row of the held chain went past is stale: the
/// robot went on from the copy, but the chain held has a row of that number
/// already. The write is not answered as done, and the chain says why rather
/// than offering a restore the robot would refuse.
#[tokio::test]
async fn a_restore_from_a_copy_the_chain_went_past_is_not_done() {
    let Some(fx) = fixture().await else {
        return;
    };
    let (robot, fleet, url, [first, _, third], x) = identified_robot(&fx).await;
    fleet.hold_counters(vec![chained(robot, 1, &[0; 32], 0.5, Uuid::new_v4())]);
    pull_fleet(&fx.pool, &url, &[robot]).await.expect("pulled");
    let manager = role_token(&fx, "counters-identity-stale-manager", "Manager").await;
    let request_id = Uuid::new_v4();
    restore_lost(&fx, &fleet, &manager, robot, request_id).await;

    // A late row of the old controller, sent before it was taken out.
    fleet.hold_counters(vec![chained(robot, 4, &third.hash, 101.2, x)]);
    pull_fleet(&fx.pool, &url, &[robot]).await.expect("pulled");

    let uri = format!("/api/v1/robot-instances/{robot}/counters/restore");
    let restored = restored_in(robot, 4, &third.hash, request_id, x);
    for attempt in ["the retry", "a second retry"] {
        fleet.hold_write_answer(write_answer(
            pb::RobotCountersOutcome::Done,
            vec![restored.clone()],
        ));
        let reply = post_as(&fx, &manager, &uri, json!({ "request_id": request_id })).await;
        assert_eq!(
            reply.status,
            StatusCode::CONFLICT,
            "{attempt}: {}",
            reply.body
        );
        assert_eq!(
            reply.body["reason_code"], "robot_counters_copy_stale",
            "{attempt}"
        );
        assert_eq!(
            fleet.writes().last().and_then(|w| w.restore_from.clone()),
            Some((3, third.hash.clone(), Some(first.hash.clone()))),
            "{attempt}: the copy first sent"
        );
    }
    let body = counters_of(&fx, robot).await;
    assert_eq!(body["chain"], "mismatch");
    assert_eq!(body["mismatch_reason"], "copy_stale");
    assert_eq!(body["restorable"], false);
}

/// Only the restored row that goes on from the copy recorded for its request
/// ends a restart, whichever way it arrives: one of that request going on from
/// another row does not.
#[tokio::test]
async fn a_restored_row_not_from_the_recorded_copy_does_not_end_a_restart() {
    let Some(fx) = fixture().await else {
        return;
    };
    let (robot, fleet, url, [_, _, third], x) = identified_robot(&fx).await;
    fleet.hold_counters(vec![chained(robot, 1, &[0; 32], 0.5, Uuid::new_v4())]);
    pull_fleet(&fx.pool, &url, &[robot]).await.expect("pulled");
    let manager = role_token(&fx, "counters-identity-copy-manager", "Manager").await;
    let request_id = Uuid::new_v4();
    restore_lost(&fx, &fleet, &manager, robot, request_id).await;
    let late = chained(robot, 4, &third.hash, 101.0, x);
    let elsewhere = restored_in(robot, 5, &late.hash, request_id, x);
    for row in [late, elsewhere.clone()] {
        fleet.hold_counters(vec![row]);
        pull_fleet(&fx.pool, &url, &[robot]).await.expect("pulled");
    }
    assert_eq!(
        verdict_of(&fx, robot, &elsewhere).await.0,
        "verified",
        "taken into the held chain, yet no end to the restart"
    );
    let body = counters_of(&fx, robot).await;
    assert_eq!(body["chain"], "mismatch", "{body}");
    assert_eq!(body["mismatch_reason"], "chain_restarted");
}

/// A robot whose new controller's own first row carries an identity tells the
/// copy from its own rows by identity: a restore is offered and asked without
/// the held chain's first row, as long as the held chain's identity is known.
#[tokio::test]
async fn a_restore_needs_no_first_row_once_both_chains_are_identified() {
    let Some(fx) = fixture().await else {
        return;
    };
    let (robot, _) = seed_robot(&fx).await;
    let (fleet, url) = common::stand_in_fleet::spawn_fleet().await;
    running_solution_holding(&fx, robot, &url).await;
    let x = Uuid::new_v4();
    let third = chained(robot, 3, &[7; 32], 101.0, x);
    fleet.hold_counters(vec![third.clone()]);
    pull_fleet(&fx.pool, &url, &[robot]).await.expect("pulled");
    fleet.hold_counters(vec![chained(robot, 1, &[0; 32], 0.5, Uuid::new_v4())]);
    pull_fleet(&fx.pool, &url, &[robot]).await.expect("pulled");
    let body = counters_of(&fx, robot).await;
    assert_eq!(body["mismatch_reason"], "chain_restarted", "{body}");
    assert_eq!(body["restorable"], true, "{body}");

    let manager = role_token(&fx, "counters-identity-first-manager", "Manager").await;
    let request_id = Uuid::new_v4();
    let restored = restored_in(robot, 4, &third.hash, request_id, x);
    fleet.hold_write_answer(write_answer(pb::RobotCountersOutcome::Done, vec![restored]));
    let reply = post_as(
        &fx,
        &manager,
        &format!("/api/v1/robot-instances/{robot}/counters/restore"),
        json!({ "request_id": request_id }),
    )
    .await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    let asked = fleet.writes().last().cloned().expect("asked");
    assert_eq!(asked.restore_from, Some((3, third.hash.clone(), None)));
    assert_eq!(asked.restore_chain_id, x.to_string());
    assert!(reply.body["mismatch_reason"].is_null(), "{}", reply.body);
}

/// Rows of the held chain's own identity that clash with rows held are a fork,
/// as a disk cloned from the controller makes, not a new controller: no
/// restore is offered, even with another controller's refused rows still on
/// record from an earlier restore.
#[tokio::test]
async fn a_fork_of_the_held_chain_offers_no_restore() {
    let Some(fx) = fixture().await else {
        return;
    };
    let (robot, fleet, url, [_, second, third], x) = identified_robot(&fx).await;
    fleet.hold_counters(vec![chained(robot, 1, &[0; 32], 0.5, Uuid::new_v4())]);
    pull_fleet(&fx.pool, &url, &[robot]).await.expect("pulled");
    let manager = role_token(&fx, "counters-identity-fork-manager", "Manager").await;
    let request_id = Uuid::new_v4();
    let restored = restored_in(robot, 4, &third.hash, request_id, x);
    fleet.hold_write_answer(write_answer(pb::RobotCountersOutcome::Done, vec![restored]));
    let reply = post_as(
        &fx,
        &manager,
        &format!("/api/v1/robot-instances/{robot}/counters/restore"),
        json!({ "request_id": request_id }),
    )
    .await;
    assert_eq!(reply.body["chain"], "verified", "{}", reply.body);

    let clone = chained(robot, 3, &second.hash, 101.7, x);
    fleet.hold_counters(vec![clone.clone()]);
    pull_fleet(&fx.pool, &url, &[robot]).await.expect("pulled");
    let body = counters_of(&fx, robot).await;
    assert_eq!(body["chain"], "mismatch", "{body}");
    assert_eq!(body["mismatch_reason"], "forked");
    assert_eq!(body["restorable"], false);
    assert_eq!(
        verdict_of(&fx, robot, &clone).await,
        ("mismatch".to_owned(), Some("forked".to_owned()))
    );
}

/// A row whose values are those of the row before, to the last digit, follows
/// it: the head held between pulls reads back the very values it was taken
/// with, so an unchanged count is never read as one gone down.
#[tokio::test]
async fn a_row_with_the_values_of_the_head_held_follows_it() {
    let Some(fx) = fixture().await else {
        return;
    };
    let (robot, _) = seed_robot(&fx).await;
    let (fleet, url) = common::stand_in_fleet::spawn_fleet().await;
    // A value whose shortest decimal reads back wrong unless parsed exactly.
    let first = chain_row(robot, 1, &[0; 32], 445.205_974_699_999_73, 9.0);
    let second = chain_row(robot, 2, &first.hash, 445.205_974_699_999_73, 9.0);
    for row in [first, second] {
        fleet.hold_counters(vec![row]);
        assert_eq!(pull_fleet(&fx.pool, &url, &[robot]).await, Ok(1));
    }
    let body = counters_of(&fx, robot).await;
    assert_eq!(body["chain"], "verified", "{body}");
}

/// The held chain's identity as stored.
async fn held_identity(fx: &Fixture, robot: Uuid) -> Option<String> {
    sqlx::query_scalar("SELECT chain_id FROM robot_counters WHERE robot_instance_id = $1")
        .bind(robot)
        .fetch_one(&fx.pool)
        .await
        .expect("a head")
}

async fn copy_of(fx: &Fixture, robot: Uuid) -> probe_solution_server::robot_counters::RestoreCopy {
    probe_solution_server::robot_counters::restore_copy(&fx.pool, robot, None)
        .await
        .expect("read")
        .expect("a copy")
}

/// A fill while a restore is awaited, of a chain whose identity is not known,
/// takes no row of the new controller's past a gap: it learns no identity from
/// one, and the head stays the copy.
#[tokio::test]
async fn a_fill_awaiting_a_restore_takes_no_new_controller_row_past_a_gap() {
    let Some(fx) = fixture().await else {
        return;
    };
    let (robot, _) = seed_robot(&fx).await;
    let (fleet, url) = common::stand_in_fleet::spawn_fleet().await;
    running_solution_holding(&fx, robot, &url).await;
    let x1 = chain_row(robot, 1, &[0; 32], 100.0, 9.0);
    let x4 = chain_row(robot, 4, &[4; 32], 101.0, 9.0);
    fleet.hold_counters(vec![x1, x4.clone()]);
    pull_fleet(&fx.pool, &url, &[robot]).await.expect("pulled");
    let y = Uuid::new_v4();
    let y1 = chained(robot, 1, &[0; 32], 0.1, y);
    let y2 = chained(robot, 2, &y1.hash, 0.2, y);
    let y3 = chained(robot, 3, &y2.hash, 0.3, y);
    let y4 = chained(robot, 4, &y3.hash, 0.4, y);
    let y5 = chained(robot, 5, &y4.hash, 0.5, y);
    let y6 = chained(robot, 6, &y5.hash, 0.6, y);
    fleet.hold_counters(vec![y1]);
    pull_fleet(&fx.pool, &url, &[robot]).await.expect("pulled");
    let manager = role_token(&fx, "counters-review-r1-manager", "Manager").await;
    restore_lost(&fx, &fleet, &manager, robot, Uuid::new_v4()).await;
    fleet.hold_chain(robot, vec![y2, y3]);
    fill_gap(&fx.pool, &url, robot).await.expect("filled");
    fleet.hold_counters(vec![y6]);
    pull_fleet(&fx.pool, &url, &[robot]).await.expect("pulled");
    assert_ne!(held_identity(&fx, robot).await, Some(y.to_string()));
    let body = counters_of(&fx, robot).await;
    assert_eq!(body["reported"]["seq"], 4, "{body}");
    assert_eq!(copy_of(&fx, robot).await.head.hash, x4.hash);
}

/// A restored row that comes by a pull into a number the held chain left
/// empty, after a later row of the held chain, fills that number: it is not a
/// stale copy, and the restart ends.
#[tokio::test]
async fn a_restored_row_pulled_into_an_empty_number_is_taken() {
    let Some(fx) = fixture().await else {
        return;
    };
    let (robot, fleet, url, [_, _, third], x) = identified_robot(&fx).await;
    fleet.hold_counters(vec![chained(robot, 1, &[0; 32], 0.5, Uuid::new_v4())]);
    pull_fleet(&fx.pool, &url, &[robot]).await.expect("pulled");
    let manager = role_token(&fx, "counters-review-r2-manager", "Manager").await;
    let request_id = Uuid::new_v4();
    restore_lost(&fx, &fleet, &manager, robot, request_id).await;
    let restored = restored_in(robot, 4, &third.hash, request_id, x);
    let after = chained(robot, 5, &restored.hash, 101.5, x);
    for row in [after.clone(), restored.clone()] {
        fleet.hold_counters(vec![row]);
        pull_fleet(&fx.pool, &url, &[robot]).await.expect("pulled");
    }
    assert_eq!(
        verdict_of(&fx, robot, &restored).await,
        ("verified".to_owned(), None)
    );
    fleet.hold_chain(robot, vec![restored, after]);
    fill_gap(&fx.pool, &url, robot).await.expect("filled");
    assert_eq!(counters_of(&fx, robot).await["chain"], "verified");
}

/// Rows kept before the identity columns were there still tell the held
/// chain's identity: the head's own body carries it.
#[tokio::test]
async fn the_identity_of_rows_kept_before_it_was_stored_is_read_from_the_head() {
    let Some(fx) = fixture().await else {
        return;
    };
    let (robot, fleet, url, [_, _, third], x) = identified_robot(&fx).await;
    as_before_identities(&fx, robot).await;
    fleet.hold_counters(vec![third.clone()]);
    pull_fleet(&fx.pool, &url, &[robot]).await.expect("pulled");
    let y = Uuid::new_v4();
    fleet.hold_counters(vec![chained(robot, 5, &[5; 32], 0.5, y)]);
    pull_fleet(&fx.pool, &url, &[robot]).await.expect("pulled");
    let copy = copy_of(&fx, robot).await;
    assert_eq!(copy.chain_id, Some(x.to_string()));
    assert_eq!(copy.head.hash, third.hash);
}

/// A restore sent before the held chain's identity was known, whose copy a
/// late row then went past, is a stale copy even though the robot gave the
/// restored row an identity of its own.
#[tokio::test]
async fn a_stale_copy_sent_without_an_identity_is_not_done() {
    let Some(fx) = fixture().await else {
        return;
    };
    let (robot, _) = seed_robot(&fx).await;
    let (fleet, url) = common::stand_in_fleet::spawn_fleet().await;
    running_solution_holding(&fx, robot, &url).await;
    let x1 = chain_row(robot, 1, &[0; 32], 100.0, 9.0);
    fleet.hold_counters(vec![x1.clone()]);
    pull_fleet(&fx.pool, &url, &[robot]).await.expect("pulled");
    fleet.hold_counters(vec![chained(robot, 1, &[0; 32], 0.5, Uuid::new_v4())]);
    pull_fleet(&fx.pool, &url, &[robot]).await.expect("pulled");
    let manager = role_token(&fx, "counters-review-r4-manager", "Manager").await;
    let request_id = Uuid::new_v4();
    restore_lost(&fx, &fleet, &manager, robot, request_id).await;
    assert_eq!(fleet.writes().last().expect("asked").restore_chain_id, "");

    let x = Uuid::new_v4();
    let x2 = chained(robot, 2, &x1.hash, 100.5, x);
    fleet.hold_counters(vec![x2.clone()]);
    pull_fleet(&fx.pool, &url, &[robot]).await.expect("pulled");
    let restored = restored_in(robot, 2, &x1.hash, request_id, Uuid::new_v4());
    fleet.hold_write_answer(write_answer(pb::RobotCountersOutcome::Done, vec![restored]));
    let reply = post_as(
        &fx,
        &manager,
        &format!("/api/v1/robot-instances/{robot}/counters/restore"),
        json!({ "request_id": request_id }),
    )
    .await;
    assert_eq!(reply.status, StatusCode::CONFLICT, "{}", reply.body);
    assert_eq!(reply.body["reason_code"], "robot_counters_copy_stale");
    assert_eq!(copy_of(&fx, robot).await.head.hash, x2.hash);
}

/// A fill awaiting a restore asks the robot from the copy recorded, so a
/// restored row neither the write's answer nor a pull brought is still found,
/// even with every number up to it held.
#[tokio::test]
async fn a_fill_awaiting_a_restore_asks_from_the_copy() {
    let Some(fx) = fixture().await else {
        return;
    };
    let (robot, fleet, url, [_, _, third], x) = identified_robot(&fx).await;
    fleet.hold_counters(vec![chained(robot, 1, &[0; 32], 0.5, Uuid::new_v4())]);
    pull_fleet(&fx.pool, &url, &[robot]).await.expect("pulled");
    let manager = role_token(&fx, "counters-review-r5-manager", "Manager").await;
    let request_id = Uuid::new_v4();
    restore_lost(&fx, &fleet, &manager, robot, request_id).await;
    fleet.hold_counters(vec![chained(robot, 4, &third.hash, 101.2, x)]);
    pull_fleet(&fx.pool, &url, &[robot]).await.expect("pulled");
    let restored = restored_in(robot, 4, &third.hash, request_id, x);
    let after = chained(robot, 5, &restored.hash, 101.5, x);
    fleet.hold_counters(vec![after.clone()]);
    pull_fleet(&fx.pool, &url, &[robot]).await.expect("pulled");
    fleet.hold_chain(robot, vec![restored, after]);
    fill_gap(&fx.pool, &url, robot).await.expect("filled");
    let body = counters_of(&fx, robot).await;
    assert_eq!(body["mismatch_reason"], "copy_stale", "{body}");
    assert_eq!(body["restorable"], false);
}

/// After a restore without the held chain's first row, the rows before the
/// copy are not the new controller's to give: no fill asks it for them, round
/// after round.
#[tokio::test]
async fn rows_before_a_restore_without_the_first_row_are_not_asked_for() {
    let Some(fx) = fixture().await else {
        return;
    };
    let (robot, _) = seed_robot(&fx).await;
    let (fleet, url) = common::stand_in_fleet::spawn_fleet().await;
    running_solution_holding(&fx, robot, &url).await;
    let x = Uuid::new_v4();
    let third = chained(robot, 3, &[7; 32], 101.0, x);
    fleet.hold_counters(vec![third.clone()]);
    pull_fleet(&fx.pool, &url, &[robot]).await.expect("pulled");
    fleet.hold_counters(vec![chained(robot, 1, &[0; 32], 0.5, Uuid::new_v4())]);
    pull_fleet(&fx.pool, &url, &[robot]).await.expect("pulled");
    let manager = role_token(&fx, "counters-review-r6-manager", "Manager").await;
    let request_id = Uuid::new_v4();
    let restored = restored_in(robot, 4, &third.hash, request_id, x);
    fleet.hold_write_answer(write_answer(
        pb::RobotCountersOutcome::Done,
        vec![restored.clone()],
    ));
    let reply = post_as(
        &fx,
        &manager,
        &format!("/api/v1/robot-instances/{robot}/counters/restore"),
        json!({ "request_id": request_id }),
    )
    .await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    fleet.hold_chain(robot, vec![restored]);
    for _ in 0..2 {
        fill_gap(&fx.pool, &url, robot).await.expect("filled");
    }
    assert!(fleet.chain_asks().is_empty(), "{:?}", fleet.chain_asks());
}

/// A first row an earlier replacement left refused is not this replacement's:
/// a new controller whose own first row carries no identity is not offered a
/// restore without the held chain's first row.
#[tokio::test]
async fn an_earlier_replacement_s_first_row_does_not_offer_a_restore() {
    let Some(fx) = fixture().await else {
        return;
    };
    let (robot, _) = seed_robot(&fx).await;
    let (fleet, url) = common::stand_in_fleet::spawn_fleet().await;
    running_solution_holding(&fx, robot, &url).await;
    let x = Uuid::new_v4();
    let third = chained(robot, 3, &[7; 32], 101.0, x);
    fleet.hold_counters(vec![third.clone()]);
    pull_fleet(&fx.pool, &url, &[robot]).await.expect("pulled");
    fleet.hold_counters(vec![chained(robot, 1, &[0; 32], 0.5, Uuid::new_v4())]);
    pull_fleet(&fx.pool, &url, &[robot]).await.expect("pulled");
    let manager = role_token(&fx, "counters-review-r7-manager", "Manager").await;
    let uri = format!("/api/v1/robot-instances/{robot}/counters/restore");
    let request_id = Uuid::new_v4();
    let restored = restored_in(robot, 4, &third.hash, request_id, x);
    fleet.hold_write_answer(write_answer(pb::RobotCountersOutcome::Done, vec![restored]));
    let reply = post_as(&fx, &manager, &uri, json!({ "request_id": request_id })).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);

    fleet.hold_counters(vec![chain_row(robot, 1, &[0; 32], 0.2, 0.0)]);
    pull_fleet(&fx.pool, &url, &[robot]).await.expect("pulled");
    let body = counters_of(&fx, robot).await;
    assert_eq!(body["mismatch_reason"], "chain_restarted", "{body}");
    assert_eq!(body["restorable"], false);
    assert!(!copy_of(&fx, robot).await.told_by_identity);
    let writes_before = fleet.writes().len();
    let again = post_as(&fx, &manager, &uri, json!({})).await;
    assert_eq!(again.status, StatusCode::CONFLICT, "{}", again.body);
    assert_eq!(again.body["reason_code"], "robot_counters_no_first_row");
    assert_eq!(fleet.writes().len(), writes_before);
}

/// Holds `robot`'s chain as kept before identities were stored: both identity
/// columns cleared and the chain not yet read for one.
async fn as_before_identities(fx: &Fixture, robot: Uuid) {
    for query in [
        "UPDATE robot_counter_rows SET chain_id = NULL WHERE robot_instance_id = $1",
        "UPDATE robot_counters SET chain_id = NULL, identity_read = false
          WHERE robot_instance_id = $1",
    ] {
        sqlx::query(query)
            .bind(robot)
            .execute(&fx.pool)
            .await
            .expect("as before the migration");
    }
}

/// Rows kept before identities were stored tell the held chain's identity
/// even when the head itself carries none, as one an older build wrote after
/// a downgrade.
#[tokio::test]
async fn the_identity_of_rows_kept_before_it_was_stored_is_read_past_a_head_without_one() {
    let Some(fx) = fixture().await else {
        return;
    };
    let (robot, _) = seed_robot(&fx).await;
    let (fleet, url) = common::stand_in_fleet::spawn_fleet().await;
    running_solution_holding(&fx, robot, &url).await;
    let x = Uuid::new_v4();
    let x1 = chained(robot, 1, &[0; 32], 100.0, x);
    let x2 = chained(robot, 2, &x1.hash, 100.5, x);
    let x3 = chain_row(robot, 3, &x2.hash, 101.0, 9.0);
    fleet.hold_counters(vec![x1, x2, x3.clone()]);
    pull_fleet(&fx.pool, &url, &[robot]).await.expect("pulled");
    as_before_identities(&fx, robot).await;
    fleet.hold_counters(vec![x3.clone()]);
    pull_fleet(&fx.pool, &url, &[robot]).await.expect("pulled");
    fleet.hold_counters(vec![chained(robot, 5, &[5; 32], 0.5, Uuid::new_v4())]);
    pull_fleet(&fx.pool, &url, &[robot]).await.expect("pulled");
    let copy = copy_of(&fx, robot).await;
    assert_eq!(copy.head.hash, x3.hash);
    assert_eq!(copy.chain_id, Some(x.to_string()));
}

/// The restored row going on from the copy a restore sent is that restore's
/// row whatever identity it carries: a robot that was not told the chain's
/// identity picks its own, and the chain goes on under it. The write is not
/// answered as done while its row is refused.
#[tokio::test]
async fn a_restored_row_under_another_identity_than_sent_goes_on_the_chain() {
    let Some(fx) = fixture().await else {
        return;
    };
    let (robot, fleet, url, [_, _, third], x) = identified_robot(&fx).await;
    fleet.hold_counters(vec![chained(robot, 1, &[0; 32], 0.5, Uuid::new_v4())]);
    pull_fleet(&fx.pool, &url, &[robot]).await.expect("pulled");
    let manager = role_token(&fx, "counters-review2-r2-manager", "Manager").await;
    let request_id = Uuid::new_v4();
    let z = Uuid::new_v4();
    let restored = restored_in(robot, 4, &third.hash, request_id, z);
    fleet.hold_write_answer(write_answer(
        pb::RobotCountersOutcome::Done,
        vec![restored.clone()],
    ));
    let reply = post_as(
        &fx,
        &manager,
        &format!("/api/v1/robot-instances/{robot}/counters/restore"),
        json!({ "request_id": request_id }),
    )
    .await;
    assert_eq!(
        fleet.writes().last().expect("asked").restore_chain_id,
        x.to_string()
    );
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert_eq!(reply.body["chain"], "verified", "{}", reply.body);
    assert_eq!(verdict_of(&fx, robot, &restored).await.0, "verified");
    assert_eq!(held_identity(&fx, robot).await, Some(z.to_string()));
}

/// A controller replaced again before the first one's restore came in starts a
/// restart of its own: the first restore's late row still fills its number,
/// and the new controller's evidence, its identified first row among it, still
/// offers a restore.
#[tokio::test]
async fn a_controller_replaced_again_keeps_its_own_restart() {
    let Some(fx) = fixture().await else {
        return;
    };
    let (robot, _) = seed_robot(&fx).await;
    let (fleet, url) = common::stand_in_fleet::spawn_fleet().await;
    running_solution_holding(&fx, robot, &url).await;
    let x = Uuid::new_v4();
    let third = chained(robot, 3, &[7; 32], 101.0, x);
    fleet.hold_counters(vec![third.clone()]);
    pull_fleet(&fx.pool, &url, &[robot]).await.expect("pulled");
    fleet.hold_counters(vec![chained(robot, 1, &[0; 32], 0.5, Uuid::new_v4())]);
    pull_fleet(&fx.pool, &url, &[robot]).await.expect("pulled");
    let manager = role_token(&fx, "counters-review2-r3-manager", "Manager").await;
    let request_id = Uuid::new_v4();
    restore_lost(&fx, &fleet, &manager, robot, request_id).await;
    let restored = restored_in(robot, 4, &third.hash, request_id, x);
    let after = chained(robot, 5, &restored.hash, 101.5, x);
    let z = Uuid::new_v4();
    let z1 = chained(robot, 1, &[0; 32], 0.1, z);
    let z2 = chained(robot, 2, &z1.hash, 0.2, z);
    for row in [after, z1, restored, z2] {
        fleet.hold_counters(vec![row]);
        pull_fleet(&fx.pool, &url, &[robot]).await.expect("pulled");
    }
    let body = counters_of(&fx, robot).await;
    assert_eq!(body["mismatch_reason"], "chain_restarted", "{body}");
    assert_eq!(body["restorable"], true, "{body}");
    assert!(copy_of(&fx, robot).await.told_by_identity);
}

/// A restore retried under its id after its row came in by a pull is sent
/// again as first sent, even without the held chain's first row: the first
/// send passed the check, and the robot answers a repeat with what it did.
#[tokio::test]
async fn a_restore_without_the_first_row_can_be_retried_after_it_came_in() {
    let Some(fx) = fixture().await else {
        return;
    };
    let (robot, _) = seed_robot(&fx).await;
    let (fleet, url) = common::stand_in_fleet::spawn_fleet().await;
    running_solution_holding(&fx, robot, &url).await;
    let x = Uuid::new_v4();
    let third = chained(robot, 3, &[7; 32], 101.0, x);
    fleet.hold_counters(vec![third.clone()]);
    pull_fleet(&fx.pool, &url, &[robot]).await.expect("pulled");
    fleet.hold_counters(vec![chained(robot, 1, &[0; 32], 0.5, Uuid::new_v4())]);
    pull_fleet(&fx.pool, &url, &[robot]).await.expect("pulled");
    let manager = role_token(&fx, "counters-review2-r4-manager", "Manager").await;
    let request_id = Uuid::new_v4();
    restore_lost(&fx, &fleet, &manager, robot, request_id).await;
    let first = fleet.writes().last().cloned().expect("asked");
    let restored = restored_in(robot, 4, &third.hash, request_id, x);
    fleet.hold_counters(vec![restored.clone()]);
    pull_fleet(&fx.pool, &url, &[robot]).await.expect("pulled");
    fleet.hold_write_answer(write_answer(pb::RobotCountersOutcome::Done, vec![restored]));
    let retry = post_as(
        &fx,
        &manager,
        &format!("/api/v1/robot-instances/{robot}/counters/restore"),
        json!({ "request_id": request_id }),
    )
    .await;
    assert_eq!(retry.status, StatusCode::OK, "{}", retry.body);
    let again = fleet.writes().last().cloned().expect("asked again");
    assert_eq!(again.restore_from, first.restore_from);
    assert_eq!(again.restore_chain_id, first.restore_chain_id);
}

/// A later restore asked within the same restart, which the robot refused,
/// does not move where a fill asks from past the earlier restore's row.
#[tokio::test]
async fn a_later_refused_restore_leaves_the_fill_asking_from_the_earlier_copy() {
    let Some(fx) = fixture().await else {
        return;
    };
    let (robot, fleet, url, [_, _, third], x) = identified_robot(&fx).await;
    fleet.hold_counters(vec![chained(robot, 1, &[0; 32], 0.5, Uuid::new_v4())]);
    pull_fleet(&fx.pool, &url, &[robot]).await.expect("pulled");
    let manager = role_token(&fx, "counters-review2-r5-manager", "Manager").await;
    let request_id = Uuid::new_v4();
    restore_lost(&fx, &fleet, &manager, robot, request_id).await;
    fleet.hold_counters(vec![chained(robot, 4, &third.hash, 101.2, x)]);
    pull_fleet(&fx.pool, &url, &[robot]).await.expect("pulled");
    fleet.hold_write_answer(write_answer(pb::RobotCountersOutcome::Refused, Vec::new()));
    post_as(
        &fx,
        &manager,
        &format!("/api/v1/robot-instances/{robot}/counters/restore"),
        json!({ "request_id": Uuid::new_v4() }),
    )
    .await;
    let restored = restored_in(robot, 4, &third.hash, request_id, x);
    let after = chained(robot, 5, &restored.hash, 101.5, x);
    fleet.hold_chain(robot, vec![restored, after]);
    fill_gap(&fx.pool, &url, robot).await.expect("filled");
    assert!(fleet.chain_asks().contains(&3), "{:?}", fleet.chain_asks());
    assert_eq!(
        counters_of(&fx, robot).await["mismatch_reason"],
        "copy_stale"
    );
}

/// A restart no restore was asked for yet is not filled, even with an earlier
/// restart's restore on record.
#[tokio::test]
async fn a_restart_with_no_restore_asked_yet_is_not_filled() {
    let Some(fx) = fixture().await else {
        return;
    };
    let (robot, fleet, url, [_, _, third], x) = identified_robot(&fx).await;
    fleet.hold_counters(vec![chained(robot, 1, &[0; 32], 0.5, Uuid::new_v4())]);
    pull_fleet(&fx.pool, &url, &[robot]).await.expect("pulled");
    let manager = role_token(&fx, "counters-review2-r6-manager", "Manager").await;
    let request_id = Uuid::new_v4();
    let restored = restored_in(robot, 4, &third.hash, request_id, x);
    fleet.hold_write_answer(write_answer(pb::RobotCountersOutcome::Done, vec![restored]));
    let reply = post_as(
        &fx,
        &manager,
        &format!("/api/v1/robot-instances/{robot}/counters/restore"),
        json!({ "request_id": request_id }),
    )
    .await;
    assert_eq!(reply.body["chain"], "verified", "{}", reply.body);
    fleet.hold_counters(vec![chained(robot, 1, &[0; 32], 0.3, Uuid::new_v4())]);
    pull_fleet(&fx.pool, &url, &[robot]).await.expect("pulled");
    assert_eq!(
        counters_of(&fx, robot).await["mismatch_reason"],
        "chain_restarted"
    );
    assert!(
        !probe_solution_server::robot_counters::robots_to_fill(&fx.pool, &[robot])
            .await
            .expect("listed")
            .contains(&robot)
    );
}

/// While a restart is held, a fill takes no first row that nothing ties to the
/// held chain: a row 1 with no identity is not the held chain's first row.
#[tokio::test]
async fn a_fill_awaiting_a_restore_takes_no_unanchored_first_row() {
    let Some(fx) = fixture().await else {
        return;
    };
    let (robot, _) = seed_robot(&fx).await;
    let (fleet, url) = common::stand_in_fleet::spawn_fleet().await;
    running_solution_holding(&fx, robot, &url).await;
    let x = Uuid::new_v4();
    let third = chained(robot, 3, &[7; 32], 101.0, x);
    fleet.hold_counters(vec![third]);
    pull_fleet(&fx.pool, &url, &[robot]).await.expect("pulled");
    fleet.hold_counters(vec![chained(robot, 1, &[0; 32], 0.5, Uuid::new_v4())]);
    pull_fleet(&fx.pool, &url, &[robot]).await.expect("pulled");
    let manager = role_token(&fx, "counters-review2-r7-manager", "Manager").await;
    restore_lost(&fx, &fleet, &manager, robot, Uuid::new_v4()).await;
    let z1 = chain_row(robot, 1, &[0; 32], 0.2, 0.0);
    fleet.hold_chain(robot, vec![z1.clone()]);
    fill_gap(&fx.pool, &url, robot).await.expect("filled");
    assert!(copy_of(&fx, robot).await.first_hash.is_none());
    assert_eq!(verdict_of(&fx, robot, &z1).await.0, "mismatch");
}
