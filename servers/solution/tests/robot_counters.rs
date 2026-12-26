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
use probe_solution_server::robot_counters::{
    fill_gap, pull_fleet as pull_naming, refuse_forked_chains,
};
use prost::Message as _;
use serde_json::{Value, json};
use sha2::{Digest as _, Sha256};
use uuid::Uuid;

mod common;
use common::stand_in_fleet::{Restores, StandIn};
use common::{Fixture, Opts, fixture, name, request, role_token, send};

/// One pull of the fleet that names nothing as taken: how many rows changed
/// the copy.
async fn pull_fleet(
    pool: &sqlx::PgPool,
    addresses: &str,
    robots: &[Uuid],
) -> Result<usize, String> {
    pull_naming(pool, addresses, robots, &[])
        .await
        .map(|pulled| pulled.changed)
}

/// One robot instance of a fresh model; returns its id and serial.
async fn seed_robot(fx: &Fixture) -> (Uuid, String) {
    let model: Uuid =
        sqlx::query_scalar("INSERT INTO robot_models (name) VALUES ($1) RETURNING id")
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

/// The identity of the chain `robot`'s first controller keeps.
fn origin(robot: Uuid) -> Uuid {
    Uuid::from_u128(robot.as_u128() ^ 0x5a5a)
}

/// A chain row for `robot` the way the robot builds it, with an odometer of
/// `odometer` metres and a lift of `strokes`, in the chain of its first
/// controller.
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
        chain_id: origin(robot).to_string(),
        host_id: String::new(),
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
            "restore_blocked": null,
            "previous_restore_unknown": false,
            "unknown_restores": 0,
            "overlapped_restores": [],
            "unverified_reason": null,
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

/// A filled row of the held chain numbered like one already held but with
/// another hash is a fork of the chain: the chain is a mismatch for a person,
/// not verified on the first of the two.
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
    assert_eq!(body["mismatch_reason"], "forked");
    assert_eq!(
        rows_kept(&fx, robot).await.last(),
        Some(&(3, "mismatch".to_owned(), Some("forked".to_owned()))),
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
    assert_eq!(body["mismatch_reason"], "forked");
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
    let controller = Uuid::new_v4();
    link(&fleet, robot, controller);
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
    assert_eq!(
        asked[0].target,
        (controller.to_string(), host_of(controller)),
        "meant for the controller connected"
    );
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
    link(&fleet, robot, Uuid::new_v4());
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
    link(&fleet, robot, Uuid::new_v4());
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
    link(&fleet, robot, Uuid::new_v4());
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

/// The hardware value of the PC whose controller keeps chain `chain`, as that
/// controller announces it.
fn host_of(chain: Uuid) -> String {
    format!("hw-{chain}")
}

/// Lists `robot` with the fleet as connected with the controller of chain
/// `chain`, one that carries restores aimed at it.
fn link(fleet: &StandIn, robot: Uuid, chain: Uuid) {
    fleet.hold_link(robot, &chain.to_string(), &host_of(chain), true);
}

/// [`link`], read by a pull.
async fn relink(fx: &Fixture, fleet: &StandIn, url: &str, robot: Uuid, chain: Uuid) {
    link(fleet, robot, chain);
    pull_fleet(&fx.pool, url, &[robot]).await.expect("pulled");
}

/// A new controller of chain `chain` connected with `robot`: its first row is
/// pulled and refused as a restart. Returns that row.
async fn replaced_by(
    fx: &Fixture,
    fleet: &StandIn,
    url: &str,
    robot: Uuid,
    chain: Uuid,
) -> pb::RobotCountersRow {
    let first = chained(robot, 1, &[0; 32], 0.5, chain);
    link(fleet, robot, chain);
    fleet.hold_counters(vec![first.clone()]);
    pull_fleet(&fx.pool, url, &[robot]).await.expect("pulled");
    first
}

async fn ask_restore(fx: &Fixture, manager: &str, robot: Uuid, request_id: Uuid) -> common::Reply {
    post_as(
        fx,
        manager,
        &format!("/api/v1/robot-instances/{robot}/counters/restore"),
        json!({ "request_id": request_id }),
    )
    .await
}

/// The last restore the fleet was asked to relay.
fn last_restore(fleet: &StandIn) -> common::stand_in_fleet::CountersWrite {
    fleet
        .writes()
        .into_iter()
        .rev()
        .find(|w| w.restore_from.is_some())
        .expect("a restore asked")
}

/// The identity the restore under `request_id` sent for its restored chain.
fn continuation_of(fleet: &StandIn, request_id: Uuid) -> Uuid {
    let sent = fleet
        .writes()
        .into_iter()
        .find(|w| w.request_id == request_id.to_string())
        .expect("the restore was asked");
    Uuid::parse_str(&sent.restore_chain_id).expect("a UUID")
}

/// The restored row the stand-in robot made for `request_id`.
fn made_for(fleet: &StandIn, request_id: Uuid) -> pb::RobotCountersRow {
    fleet
        .restored_rows()
        .into_iter()
        .find(|row| {
            pb::CountersBody::decode(row.body.as_slice())
                .is_ok_and(|b| b.request_id == request_id.to_string())
        })
        .expect("the robot made its restored row")
}

/// Asks a restore of `robot` under `request_id` that the robot carries out but
/// whose answer is lost on the way back. Returns the restored row it made.
async fn restore_lost(
    fx: &Fixture,
    fleet: &StandIn,
    manager: &str,
    robot: Uuid,
    request_id: Uuid,
) -> pb::RobotCountersRow {
    fleet.restores(Restores::AppliesUnanswered);
    let lost = ask_restore(fx, manager, robot, request_id).await;
    assert_eq!(lost.status, StatusCode::CONFLICT, "{}", lost.body);
    assert_eq!(lost.body["reason_code"], "robot_counters_failed");
    made_for(fleet, request_id)
}

/// Takes `row` in by a pull.
async fn pull_row(
    fx: &Fixture,
    fleet: &StandIn,
    url: &str,
    robot: Uuid,
    row: &pb::RobotCountersRow,
) {
    fleet.hold_counters(vec![row.clone()]);
    pull_fleet(&fx.pool, url, &[robot]).await.expect("pulled");
}

/// A robot whose chain held rows 1 to 3 of its first controller's chain, and
/// whose new controller, of chain `y`, is connected: its own row 1 was refused
/// as a restart. Returns the robot, its fleet, the fleet's url, the three rows
/// and `y`.
async fn restarted_robot(fx: &Fixture) -> (Uuid, StandIn, String, [pb::RobotCountersRow; 3], Uuid) {
    let (robot, _) = seed_robot(fx).await;
    let (fleet, url) = common::stand_in_fleet::spawn_fleet().await;
    running_solution_holding(fx, robot, &url).await;
    let first = chain_row(robot, 1, &[0; 32], 100.0, 7.0);
    let second = chain_row(robot, 2, &first.hash, 100.5, 8.0);
    let third = chain_row(robot, 3, &second.hash, 101.0, 9.0);
    fleet.hold_counters(vec![first.clone(), second.clone(), third.clone()]);
    assert_eq!(pull_fleet(&fx.pool, &url, &[robot]).await, Ok(3));
    let y = Uuid::new_v4();
    replaced_by(fx, &fleet, &url, robot, y).await;
    assert_eq!(counters_of(fx, robot).await["restorable"], true);
    (robot, fleet, url, [first, second, third], y)
}

/// A robot whose new controller began its own chain reads as a mismatch a
/// restore is waiting for. A Manager restores it from the newest row held and
/// that chain's first row's hash, meant for the controller connected and
/// going on under a fresh identity; the restored row goes on from that row,
/// the chain checks out again under that identity and nothing is left to
/// restore. A role below Manager may not, and a robot with nothing held has
/// nothing to restore from.
#[tokio::test]
async fn a_replaced_controller_is_restored_from_the_newest_row_held() {
    let Some(fx) = fixture().await else {
        return;
    };
    let (robot, fleet, url, [first, _, third], y) = restarted_robot(&fx).await;
    let before = counters_of(&fx, robot).await;
    assert_eq!(before["chain"], "mismatch");
    assert_eq!(before["mismatch_reason"], "chain_restarted");
    assert_eq!(before["restorable"], true);
    assert_eq!(before["restore_blocked"], Value::Null);

    let uri = format!("/api/v1/robot-instances/{robot}/counters/restore");
    let operator = role_token(&fx, "counters-restore-operator", "Operator").await;
    assert_eq!(
        post_as(&fx, &operator, &uri, json!({})).await.status,
        StatusCode::FORBIDDEN
    );

    let manager = role_token(&fx, "counters-restore-manager", "Manager").await;
    fleet.restores(Restores::Applies);
    let reply = ask_restore(&fx, &manager, robot, Uuid::new_v4()).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert_eq!(reply.body["reported"]["seq"], 4);
    assert_eq!(reply.body["reported"]["kind"], "restored");
    assert_eq!(reply.body["chain"], "verified");
    assert_eq!(reply.body["restorable"], false);
    assert_eq!(reply.body["unknown_restores"], 0);
    let asked = last_restore(&fleet);
    assert_eq!(
        asked.restore_from,
        Some((3, third.hash.clone(), Some(first.hash.clone()))),
        "the newest row held and the chain's first"
    );
    assert_eq!(asked.target, (y.to_string(), host_of(y)));
    assert_eq!(asked.restore_copy_chain_id, origin(robot).to_string());
    let continued = Uuid::parse_str(&asked.restore_chain_id).expect("a fresh identity");
    assert_ne!(continued, y);
    assert_eq!(held_identity(&fx, robot).await, Some(continued.to_string()));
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

/// Rows of the new controller's chain that come after its restart, whether
/// past a gap or right after the row held, are its own chain's, not the one
/// held: they leave the held head where it was, so a restore still goes on
/// from the chain before.
#[tokio::test]
async fn rows_after_a_restart_leave_the_head_on_the_chain_before() {
    let Some(fx) = fixture().await else {
        return;
    };
    let (robot, fleet, url, [first, _, third], y) = restarted_robot(&fx).await;
    let new_first = chained(robot, 1, &[0; 32], 0.5, y);
    let new_second = chained(robot, 2, &new_first.hash, 0.6, y);
    let new_third = chained(robot, 3, &new_second.hash, 0.7, y);
    let new_fourth = chained(robot, 4, &new_third.hash, 0.8, y);
    let new_fifth = chained(robot, 5, &new_fourth.hash, 0.9, y);
    pull_row(&fx, &fleet, &url, robot, &new_fifth).await;
    pull_row(&fx, &fleet, &url, robot, &new_fourth).await;
    let body = counters_of(&fx, robot).await;
    assert_eq!(body["reported"]["seq"], 3, "{body}");
    assert_eq!(body["mismatch_reason"], "chain_restarted");
    assert_eq!(body["restorable"], true);

    let manager = role_token(&fx, "counters-restart-head-manager", "Manager").await;
    fleet.restores(Restores::Applies);
    let reply = ask_restore(&fx, &manager, robot, Uuid::new_v4()).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert_eq!(
        last_restore(&fleet).restore_from,
        Some((3, third.hash.clone(), Some(first.hash.clone()))),
        "the copy is the chain before's newest row"
    );
    assert_eq!(reply.body["chain"], "verified", "{}", reply.body);
}

/// `row` as software older than chain identities sends it: its body carries
/// none, and its hash is taken again.
fn without_identity(mut row: pb::RobotCountersRow) -> pb::RobotCountersRow {
    let mut body = pb::CountersBody::decode(row.body.as_slice()).unwrap();
    body.chain_id.clear();
    row.body = body.encode_to_vec();
    row.hash = Sha256::digest(&row.body).to_vec();
    row
}

/// A row whose body carries no chain identity cannot be told to any chain: it
/// is refused as `identity_missing`, following the head or as a chain's first
/// row, and the head stays where it was with no restart opened.
#[tokio::test]
async fn a_row_without_an_identity_is_refused_and_leaves_the_head() {
    let Some(fx) = fixture().await else {
        return;
    };
    let (robot, _) = seed_robot(&fx).await;
    let (fleet, url) = common::stand_in_fleet::spawn_fleet().await;
    let first = chain_row(robot, 1, &[0; 32], 100.0, 7.0);
    pull_row(&fx, &fleet, &url, robot, &first).await;
    let unnamed = without_identity(chain_row(robot, 2, &first.hash, 101.0, 7.0));
    pull_row(&fx, &fleet, &url, robot, &unnamed).await;
    assert_eq!(
        verdict_of(&fx, robot, &unnamed).await,
        ("mismatch".to_owned(), Some("identity_missing".to_owned()))
    );
    let body = counters_of(&fx, robot).await;
    assert_eq!(body["chain"], "mismatch", "{body}");
    assert_eq!(body["mismatch_reason"], "identity_missing");
    assert_eq!(body["reported"]["seq"], 1);
    assert_eq!(head_hash(&fx, robot).await, first.hash);
    let restarts: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM robot_counter_restarts WHERE robot_instance_id = $1",
    )
    .bind(robot)
    .fetch_one(&fx.pool)
    .await
    .expect("restarts");
    assert_eq!(restarts, 0);

    let (fresh, _) = seed_robot(&fx).await;
    let unnamed_first = without_identity(chain_row(fresh, 1, &[0; 32], 100.0, 7.0));
    pull_row(&fx, &fleet, &url, fresh, &unnamed_first).await;
    let body = counters_of(&fx, fresh).await;
    assert_eq!(body["reported"], false, "{body}");
    assert_eq!(body["mismatch_reason"], "identity_missing");
}

/// A restore joins the new controller to the chain before, which clears the
/// restart, but not a mismatch of another kind found after it: that one
/// stays, and is what the chain now reads as.
#[tokio::test]
async fn a_restore_leaves_another_mismatch_found_after_the_restart() {
    let Some(fx) = fixture().await else {
        return;
    };
    let (robot, fleet, url, [_, _, third], _) = restarted_robot(&fx).await;
    // A late row of the chain before: it follows row 3 but counts less.
    let decreased = chain_row(robot, 4, &third.hash, 90.0, 9.0);
    pull_row(&fx, &fleet, &url, robot, &decreased).await;

    let manager = role_token(&fx, "counters-other-mismatch-manager", "Manager").await;
    fleet.restores(Restores::Applies);
    let reply = ask_restore(&fx, &manager, robot, Uuid::new_v4()).await;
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
    let (robot, fleet, _, [_, second, _], _) = restarted_robot(&fx).await;
    let manager = role_token(&fx, "counters-restore-answer-manager", "Manager").await;
    let request_id = Uuid::new_v4();
    let elsewhere = made_row(robot, 6, &second.hash, "restored", None, request_id);
    fleet.hold_write_answer(write_answer(
        pb::RobotCountersOutcome::Done,
        vec![elsewhere],
    ));
    let reply = ask_restore(&fx, &manager, robot, request_id).await;
    assert_eq!(reply.status, StatusCode::CONFLICT, "{}", reply.body);
    assert_eq!(reply.body["reason_code"], "robot_counters_answer_mismatch");
    let body = counters_of(&fx, robot).await;
    assert_eq!(body["chain"], "mismatch");
    assert_eq!(body["mismatch_reason"], "chain_restarted");
    assert_eq!(body["reported"]["seq"], 3);
}

/// A restore whose answer was lost, its row taken in by a pull first, is
/// settled by that pull, and a retry under the same id sends the same request
/// again and is answered as done, recorded once.
#[tokio::test]
async fn a_restore_retried_after_a_pull_took_its_row_is_done_once() {
    let Some(fx) = fixture().await else {
        return;
    };
    let (robot, fleet, url, _, _) = restarted_robot(&fx).await;
    let manager = role_token(&fx, "counters-restore-retry-manager", "Manager").await;
    let request_id = Uuid::new_v4();
    let restored = restore_lost(&fx, &fleet, &manager, robot, request_id).await;
    let first = last_restore(&fleet);

    pull_row(&fx, &fleet, &url, robot, &restored).await;
    fill_gap(&fx.pool, &url, robot).await.expect("settled");
    let pulled = counters_of(&fx, robot).await;
    assert_eq!(pulled["chain"], "verified", "{pulled}");
    assert_eq!(pulled["restorable"], false);
    assert_eq!(pulled["unknown_restores"], 0);

    fleet.restores(Restores::Applies);
    let retry = ask_restore(&fx, &manager, robot, request_id).await;
    assert_eq!(retry.status, StatusCode::OK, "{}", retry.body);
    assert_eq!(retry.body["chain"], "verified");
    assert_eq!(last_restore(&fleet), first, "the request first sent");
    assert_eq!(audits_of(&fx, request_id).await.len(), 1);
}

/// A write recorded by an earlier version, which named no controller, is not
/// sent again under its id, even with a controller connected now: it may have
/// been carried out by another. The console asks a new one. An id used for
/// another part is still refused.
#[tokio::test]
async fn a_write_recorded_before_writes_named_their_controller_is_not_sent_again() {
    let Some(fx) = fixture().await else {
        return;
    };
    let (robot, _) = seed_robot(&fx).await;
    let (fleet, url) = common::stand_in_fleet::spawn_fleet().await;
    running_solution_holding(&fx, robot, &url).await;
    let first = chain_row(robot, 1, &[0; 32], 100.0, 7.0);
    link(&fleet, robot, Uuid::new_v4());
    pull_row(&fx, &fleet, &url, robot, &first).await;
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
    assert_eq!(reply.status, StatusCode::CONFLICT, "{}", reply.body);
    assert_eq!(reply.body["reason_code"], "robot_counters_request_outdated");
    assert!(fleet.writes().is_empty(), "the robot is not asked");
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

/// A write asked while the robot is not heard is refused before it is
/// recorded: its id is not tied to no controller, so the same id is sent once
/// the robot is heard again.
#[tokio::test]
async fn a_write_asked_while_the_robot_is_not_heard_can_be_retried_once_it_is() {
    let Some(fx) = fixture().await else {
        return;
    };
    let (robot, _) = seed_robot(&fx).await;
    let (fleet, url) = common::stand_in_fleet::spawn_fleet().await;
    running_solution_holding(&fx, robot, &url).await;
    let first = chain_row(robot, 1, &[0; 32], 100.0, 7.0);
    pull_row(&fx, &fleet, &url, robot, &first).await;
    let manager = role_token(&fx, "counters-unheard-manager", "Manager").await;
    let uri = format!("/api/v1/robot-instances/{robot}/counters/part-replacements");
    let request_id = Uuid::new_v4();
    let body = json!({ "part": "lift", "request_id": request_id });
    let unheard = post_as(&fx, &manager, &uri, body.clone()).await;
    assert_eq!(unheard.status, StatusCode::CONFLICT, "{}", unheard.body);
    assert_eq!(unheard.body["reason_code"], "robot_counters_not_connected");
    assert!(fleet.writes().is_empty());

    let controller = Uuid::new_v4();
    relink(&fx, &fleet, &url, robot, controller).await;
    let replaced = made_row(robot, 2, &first.hash, "part_replaced", None, request_id);
    fleet.hold_write_answer(write_answer(pb::RobotCountersOutcome::Done, vec![replaced]));
    let heard = post_as(&fx, &manager, &uri, body).await;
    assert_eq!(heard.status, StatusCode::OK, "{}", heard.body);
    assert_eq!(
        fleet.writes()[0].target,
        (controller.to_string(), host_of(controller))
    );
    assert_eq!(audits_of(&fx, request_id).await.len(), 1);
}

/// A write to a robot that is heard but whose software names no controller of
/// its own is refused as unsupported, with no retry: asking again cannot help
/// until the robot is updated. Once it is not heard, the answer is the
/// retryable one again.
#[tokio::test]
async fn a_write_to_a_robot_too_old_to_name_its_controller_says_update_it_first() {
    let Some(fx) = fixture().await else {
        return;
    };
    let (robot, _) = seed_robot(&fx).await;
    let (fleet, url) = common::stand_in_fleet::spawn_fleet().await;
    running_solution_holding(&fx, robot, &url).await;
    let first = chain_row(robot, 1, &[0; 32], 100.0, 7.0);
    pull_row(&fx, &fleet, &url, robot, &first).await;
    fleet.hold_link(robot, "", "hw-older", false);
    pull_fleet(&fx.pool, &url, &[robot]).await.expect("pulled");
    let manager = role_token(&fx, "counters-older-manager", "Manager").await;
    let uri = format!("/api/v1/robot-instances/{robot}/counters/part-replacements");
    let request_id = Uuid::new_v4();
    let body = json!({ "part": "lift", "request_id": request_id });

    let older = post_as(&fx, &manager, &uri, body.clone()).await;
    assert_eq!(older.status, StatusCode::CONFLICT, "{}", older.body);
    assert_eq!(older.body["reason_code"], "robot_counters_unsupported");
    assert_eq!(older.body["retry_after_secs"], 0, "{}", older.body);
    assert!(fleet.writes().is_empty(), "the robot is not asked");
    assert!(
        audits_of(&fx, request_id).await.is_empty(),
        "nothing recorded"
    );

    fleet.drop_link(robot);
    pull_fleet(&fx.pool, &url, &[robot]).await.expect("pulled");
    let unheard = post_as(&fx, &manager, &uri, body).await;
    assert_eq!(unheard.status, StatusCode::CONFLICT, "{}", unheard.body);
    assert_eq!(unheard.body["reason_code"], "robot_counters_not_connected");
    assert_eq!(unheard.body["retry_after_secs"], 5, "{}", unheard.body);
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

/// A robot whose held chain is rows 1 to 3 of chain `x`. Returns the robot,
/// its fleet, the fleet's url, the three rows and `x`.
async fn identified_robot(
    fx: &Fixture,
) -> (Uuid, StandIn, String, [pb::RobotCountersRow; 3], Uuid) {
    let (robot, _) = seed_robot(fx).await;
    let (fleet, url) = common::stand_in_fleet::spawn_fleet().await;
    running_solution_holding(fx, robot, &url).await;
    let x = Uuid::new_v4();
    let first = chained(robot, 1, &[0; 32], 100.0, x);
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

/// A row of another chain's identity is another controller's, whatever its
/// number: even one past the head held does not move it, so the copy a
/// restore sends is still the chain before's newest row, named by that
/// chain's identity, and the restored chain goes on under an identity of its
/// own.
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
    link(&fleet, robot, y);
    pull_row(&fx, &fleet, &url, robot, &new_rows[4]).await;
    let body = counters_of(&fx, robot).await;
    assert_eq!(body["reported"]["seq"], 3, "{body}");
    assert_eq!(body["mismatch_reason"], "chain_restarted");
    assert_eq!(body["restorable"], true);
    assert_eq!(
        verdict_of(&fx, robot, &new_rows[4]).await,
        ("mismatch".to_owned(), Some("chain_restarted".to_owned()))
    );

    let manager = role_token(&fx, "counters-identity-head-manager", "Manager").await;
    fleet.restores(Restores::Applies);
    let reply = ask_restore(&fx, &manager, robot, Uuid::new_v4()).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    let asked = last_restore(&fleet);
    assert_eq!(
        asked.restore_from,
        Some((3, third.hash.clone(), Some(first.hash.clone())))
    );
    assert_eq!(asked.restore_copy_chain_id, x.to_string());
    assert!(
        ![x.to_string(), y.to_string(), String::new()].contains(&asked.restore_chain_id),
        "{asked:?}"
    );
    assert_eq!(reply.body["chain"], "verified", "{}", reply.body);
}

/// Rows the restored chain made after its restored row, arriving before it,
/// are kept apart: the head stays the copy until the restored row comes, and
/// they are then taken in after it, oldest first.
#[tokio::test]
async fn rows_of_a_restored_chain_wait_for_its_restored_row() {
    let Some(fx) = fixture().await else {
        return;
    };
    let (robot, fleet, url, _, _) = identified_robot(&fx).await;
    replaced_by(&fx, &fleet, &url, robot, Uuid::new_v4()).await;
    let manager = role_token(&fx, "counters-restored-wait-manager", "Manager").await;
    let request_id = Uuid::new_v4();
    let restored = restore_lost(&fx, &fleet, &manager, robot, request_id).await;
    let continued = continuation_of(&fleet, request_id);
    let fifth = chained(robot, 5, &restored.hash, 101.5, continued);
    let sixth = chained(robot, 6, &fifth.hash, 102.0, continued);
    for row in [&sixth, &fifth] {
        pull_row(&fx, &fleet, &url, robot, row).await;
        assert_eq!(verdict_of(&fx, robot, row).await, ("held".to_owned(), None));
    }
    let body = counters_of(&fx, robot).await;
    assert_eq!(body["reported"]["seq"], 3, "{body}");
    assert_eq!(body["mismatch_reason"], "chain_restarted");
    assert_eq!(body["unknown_restores"], 1);
    assert!(
        probe_solution_server::robot_counters::robots_to_fill(&fx.pool, &[robot])
            .await
            .expect("listed")
            .contains(&robot),
        "a restore whose outcome is unknown is looked for"
    );

    pull_row(&fx, &fleet, &url, robot, &restored).await;
    for row in [&restored, &fifth, &sixth] {
        assert_eq!(verdict_of(&fx, robot, row).await.0, "verified");
    }
    fill_gap(&fx.pool, &url, robot).await.expect("filled");
    let body = counters_of(&fx, robot).await;
    assert_eq!(body["reported"]["seq"], 6, "{body}");
    assert_eq!(body["chain"], "verified", "{body}");
    assert_eq!(body["restorable"], false);
    assert_eq!(body["unknown_restores"], 0);
    assert_eq!(held_identity(&fx, robot).await, Some(continued.to_string()));
}

/// A restored row going on from a copy its own chain went past, a late row of
/// the old controller numbered above the copy, is a stale copy however it
/// comes in, by the write's answer, a pull or a fill: the head stays that
/// late row, and the chain says why rather than offering a restore the robot
/// would refuse.
#[tokio::test]
async fn a_restored_row_from_a_copy_its_chain_went_past_is_stale_however_it_comes() {
    let Some(fx) = fixture().await else {
        return;
    };
    let manager = role_token(&fx, "counters-stale-manager", "Manager").await;
    for way in ["the write's answer", "a pull", "a fill"] {
        let (robot, fleet, url, [_, _, third], x) = identified_robot(&fx).await;
        replaced_by(&fx, &fleet, &url, robot, Uuid::new_v4()).await;
        let request_id = Uuid::new_v4();
        let restored = restore_lost(&fx, &fleet, &manager, robot, request_id).await;
        // A late row of the old controller, sent before it was taken out.
        let late = chained(robot, 4, &third.hash, 101.2, x);
        pull_row(&fx, &fleet, &url, robot, &late).await;
        match way {
            "the write's answer" => {
                fleet.restores(Restores::Applies);
                let reply = ask_restore(&fx, &manager, robot, request_id).await;
                assert_eq!(reply.status, StatusCode::CONFLICT, "{}", reply.body);
                assert_eq!(reply.body["reason_code"], "robot_counters_copy_stale");
            }
            "a pull" => pull_row(&fx, &fleet, &url, robot, &restored).await,
            _ => {
                fleet.hold_chain(robot, vec![restored.clone()]);
                fill_gap(&fx.pool, &url, robot).await.expect("filled");
                assert!(fleet.chain_asks().contains(&3), "{:?}", fleet.chain_asks());
            }
        }
        let body = counters_of(&fx, robot).await;
        assert_eq!(body["mismatch_reason"], "copy_stale", "{way}: {body}");
        assert_eq!(body["reported"]["seq"], 4, "{way}");
        assert_eq!(body["reported"]["kind"], "report", "{way}: the late row");
        assert_eq!(body["restorable"], false, "{way}");
        assert_eq!(
            verdict_of(&fx, robot, &restored).await,
            ("mismatch".to_owned(), Some("copy_stale".to_owned())),
            "{way}"
        );
    }
}

/// Only the restored row that goes on from the copy recorded for its request
/// ends a restart: a row of the restored chain going on from another row is
/// kept apart, and the restore stays unknown.
#[tokio::test]
async fn a_restored_row_not_from_the_recorded_copy_does_not_end_a_restart() {
    let Some(fx) = fixture().await else {
        return;
    };
    let (robot, fleet, url, [_, _, third], x) = identified_robot(&fx).await;
    replaced_by(&fx, &fleet, &url, robot, Uuid::new_v4()).await;
    let manager = role_token(&fx, "counters-identity-copy-manager", "Manager").await;
    let request_id = Uuid::new_v4();
    restore_lost(&fx, &fleet, &manager, robot, request_id).await;
    let late = chained(robot, 4, &third.hash, 101.0, x);
    let elsewhere = restored_in(
        robot,
        5,
        &late.hash,
        request_id,
        continuation_of(&fleet, request_id),
    );
    for row in [&late, &elsewhere] {
        pull_row(&fx, &fleet, &url, robot, row).await;
    }
    assert_eq!(verdict_of(&fx, robot, &elsewhere).await.0, "held");
    let body = counters_of(&fx, robot).await;
    assert_eq!(body["chain"], "mismatch", "{body}");
    assert_eq!(body["mismatch_reason"], "chain_restarted");
    assert_eq!(body["unknown_restores"], 1);
}

/// A robot tells the copy from its own rows by the held chain's identity: a
/// restore is offered and asked without the held chain's first row.
#[tokio::test]
async fn a_restore_needs_no_first_row_of_the_held_chain() {
    let Some(fx) = fixture().await else {
        return;
    };
    let (robot, _) = seed_robot(&fx).await;
    let (fleet, url) = common::stand_in_fleet::spawn_fleet().await;
    running_solution_holding(&fx, robot, &url).await;
    let x = Uuid::new_v4();
    let third = chained(robot, 3, &[7; 32], 101.0, x);
    pull_row(&fx, &fleet, &url, robot, &third).await;
    replaced_by(&fx, &fleet, &url, robot, Uuid::new_v4()).await;
    let body = counters_of(&fx, robot).await;
    assert_eq!(body["mismatch_reason"], "chain_restarted", "{body}");
    assert_eq!(body["restorable"], true, "{body}");

    let manager = role_token(&fx, "counters-identity-first-manager", "Manager").await;
    fleet.restores(Restores::Applies);
    let reply = ask_restore(&fx, &manager, robot, Uuid::new_v4()).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    let asked = last_restore(&fleet);
    assert_eq!(asked.restore_from, Some((3, third.hash.clone(), None)));
    assert_eq!(asked.restore_copy_chain_id, x.to_string());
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
    let (robot, fleet, url, _, _) = identified_robot(&fx).await;
    replaced_by(&fx, &fleet, &url, robot, Uuid::new_v4()).await;
    let manager = role_token(&fx, "counters-identity-fork-manager", "Manager").await;
    let request_id = Uuid::new_v4();
    fleet.restores(Restores::Applies);
    let reply = ask_restore(&fx, &manager, robot, request_id).await;
    assert_eq!(reply.body["chain"], "verified", "{}", reply.body);
    let restored = made_for(&fleet, request_id);
    let continued = continuation_of(&fleet, request_id);

    let fifth = chained(robot, 5, &restored.hash, 101.5, continued);
    pull_row(&fx, &fleet, &url, robot, &fifth).await;
    let clone = chained(robot, 5, &restored.hash, 101.7, continued);
    pull_row(&fx, &fleet, &url, robot, &clone).await;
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

/// The hash of the head row held.
async fn head_hash(fx: &Fixture, robot: Uuid) -> Vec<u8> {
    sqlx::query_scalar("SELECT hash FROM robot_counters WHERE robot_instance_id = $1")
        .bind(robot)
        .fetch_one(&fx.pool)
        .await
        .expect("a head")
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
    let third = chained(robot, 3, &[7; 32], 101.0, Uuid::new_v4());
    pull_row(&fx, &fleet, &url, robot, &third).await;
    replaced_by(&fx, &fleet, &url, robot, Uuid::new_v4()).await;
    let manager = role_token(&fx, "counters-review-r6-manager", "Manager").await;
    let request_id = Uuid::new_v4();
    fleet.restores(Restores::Applies);
    let reply = ask_restore(&fx, &manager, robot, request_id).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    fleet.hold_chain(robot, vec![made_for(&fleet, request_id)]);
    for _ in 0..2 {
        fill_gap(&fx.pool, &url, robot).await.expect("filled");
    }
    assert!(fleet.chain_asks().is_empty(), "{:?}", fleet.chain_asks());
}

/// A restored row that carries another identity than the one its restore
/// sent is not that restore's: it is another controller's row, refused as a
/// restart. The write is answered as carried out but refused from the chain,
/// and the restore stays unknown.
#[tokio::test]
async fn a_restored_row_under_another_identity_than_sent_is_not_that_restores() {
    let Some(fx) = fixture().await else {
        return;
    };
    let (robot, fleet, url, [_, _, third], x) = identified_robot(&fx).await;
    replaced_by(&fx, &fleet, &url, robot, Uuid::new_v4()).await;
    let manager = role_token(&fx, "counters-review2-r2-manager", "Manager").await;
    let request_id = Uuid::new_v4();
    let restored = restored_in(robot, 4, &third.hash, request_id, Uuid::new_v4());
    fleet.hold_write_answer(write_answer(
        pb::RobotCountersOutcome::Done,
        vec![restored.clone()],
    ));
    let reply = ask_restore(&fx, &manager, robot, request_id).await;
    assert_eq!(reply.status, StatusCode::CONFLICT, "{}", reply.body);
    assert_eq!(reply.body["reason_code"], "robot_counters_row_refused");
    assert_eq!(reply.body["reason_params"]["reason"], "chain_restarted");
    assert_eq!(
        verdict_of(&fx, robot, &restored).await,
        ("mismatch".to_owned(), Some("chain_restarted".to_owned()))
    );
    assert_eq!(held_identity(&fx, robot).await, Some(x.to_string()));
    let body = counters_of(&fx, robot).await;
    assert_eq!(body["reported"]["seq"], 3, "{body}");
    assert_eq!(body["unknown_restores"], 1);
}

/// A controller replaced again before the first one's restore came in keeps a
/// restart of its own: the first restore's late row ends only the restart it
/// was for, and the controller connected now is still offered a restore.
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
    pull_row(&fx, &fleet, &url, robot, &third).await;
    replaced_by(&fx, &fleet, &url, robot, Uuid::new_v4()).await;
    let manager = role_token(&fx, "counters-review2-r3-manager", "Manager").await;
    let request_id = Uuid::new_v4();
    let restored = restore_lost(&fx, &fleet, &manager, robot, request_id).await;
    let after = chained(
        robot,
        5,
        &restored.hash,
        101.5,
        continuation_of(&fleet, request_id),
    );
    pull_row(&fx, &fleet, &url, robot, &after).await;
    let z = Uuid::new_v4();
    let z1 = replaced_by(&fx, &fleet, &url, robot, z).await;
    pull_row(&fx, &fleet, &url, robot, &restored).await;
    let body = counters_of(&fx, robot).await;
    assert_eq!(body["reported"]["seq"], 5, "{body}");
    assert_eq!(body["mismatch_reason"], "chain_restarted", "{body}");
    assert_eq!(body["restorable"], true, "{body}");
    let z2 = chained(robot, 2, &z1.hash, 0.2, z);
    pull_row(&fx, &fleet, &url, robot, &z2).await;
    let body = counters_of(&fx, robot).await;
    assert_eq!(body["mismatch_reason"], "chain_restarted", "{body}");
    assert_eq!(body["restorable"], true, "{body}");
}

/// A controller seen once and taken out again leaves no restart that keeps
/// the chain waiting: once the restored controller is the one connected, its
/// restore's late row makes the chain whole again.
#[tokio::test]
async fn a_controller_taken_out_again_leaves_the_chain_restored() {
    let Some(fx) = fixture().await else {
        return;
    };
    let (robot, _) = seed_robot(&fx).await;
    let (fleet, url) = common::stand_in_fleet::spawn_fleet().await;
    running_solution_holding(&fx, robot, &url).await;
    let x = Uuid::new_v4();
    let third = chained(robot, 3, &[7; 32], 101.0, x);
    pull_row(&fx, &fleet, &url, robot, &third).await;
    replaced_by(&fx, &fleet, &url, robot, Uuid::new_v4()).await;
    let manager = role_token(&fx, "counters-taken-out-manager", "Manager").await;
    let request_id = Uuid::new_v4();
    let restored = restore_lost(&fx, &fleet, &manager, robot, request_id).await;
    replaced_by(&fx, &fleet, &url, robot, Uuid::new_v4()).await;
    let continued = continuation_of(&fleet, request_id);
    fleet.hold_link(robot, &continued.to_string(), "", true);
    pull_row(&fx, &fleet, &url, robot, &restored).await;
    let body = counters_of(&fx, robot).await;
    assert_eq!(body["reported"]["seq"], 4, "{body}");
    assert_eq!(body["chain"], "unverified", "{body}");
    assert_eq!(body["mismatch_reason"], Value::Null, "{body}");
    assert_eq!(body["restorable"], false, "{body}");
}

/// A later restore asked within the same restart, which the robot refused,
/// does not move where a fill asks from past the earlier restore's copy.
#[tokio::test]
async fn a_later_refused_restore_leaves_the_fill_asking_from_the_earlier_copy() {
    let Some(fx) = fixture().await else {
        return;
    };
    let (robot, fleet, url, [_, _, third], x) = identified_robot(&fx).await;
    replaced_by(&fx, &fleet, &url, robot, Uuid::new_v4()).await;
    let manager = role_token(&fx, "counters-review2-r5-manager", "Manager").await;
    let request_id = Uuid::new_v4();
    let restored = restore_lost(&fx, &fleet, &manager, robot, request_id).await;
    pull_row(
        &fx,
        &fleet,
        &url,
        robot,
        &chained(robot, 4, &third.hash, 101.2, x),
    )
    .await;
    fleet.restores(Restores::AsHeld);
    fleet.hold_write_answer(write_answer(pb::RobotCountersOutcome::Refused, Vec::new()));
    let refused = ask_restore(&fx, &manager, robot, Uuid::new_v4()).await;
    assert_eq!(
        refused.status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "{}",
        refused.body
    );
    let after = chained(
        robot,
        5,
        &restored.hash,
        101.5,
        continuation_of(&fleet, request_id),
    );
    fleet.hold_chain(robot, vec![restored, after]);
    fill_gap(&fx.pool, &url, robot).await.expect("filled");
    assert!(fleet.chain_asks().contains(&3), "{:?}", fleet.chain_asks());
    let body = counters_of(&fx, robot).await;
    assert_eq!(body["mismatch_reason"], "copy_stale", "{body}");
    assert_eq!(body["unknown_restores"], 0, "applied, and refused");
}

/// A restart no restore was asked for yet is not filled, even with an earlier
/// restart's restore on record.
#[tokio::test]
async fn a_restart_with_no_restore_asked_yet_is_not_filled() {
    let Some(fx) = fixture().await else {
        return;
    };
    let (robot, fleet, url, _, _) = identified_robot(&fx).await;
    replaced_by(&fx, &fleet, &url, robot, Uuid::new_v4()).await;
    let manager = role_token(&fx, "counters-review2-r6-manager", "Manager").await;
    fleet.restores(Restores::Applies);
    let reply = ask_restore(&fx, &manager, robot, Uuid::new_v4()).await;
    assert_eq!(reply.body["chain"], "verified", "{}", reply.body);
    replaced_by(&fx, &fleet, &url, robot, Uuid::new_v4()).await;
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

/// The outcome recorded for the restore under `request_id`.
async fn outcome_of(fx: &Fixture, request_id: Uuid) -> String {
    sqlx::query_scalar("SELECT outcome FROM robot_counter_restores WHERE request_id = $1")
        .bind(request_id)
        .fetch_one(&fx.pool)
        .await
        .expect("a restore recorded")
}

/// Another controller's `WRONG_CONTROLLER` answer to a restore retried proves
/// only that that one did not carry it out: the restore stays unknown, and a
/// restore asked meanwhile shows that an earlier one's outcome is unknown.
/// The first restore's row coming in later settles it as carried out, and the
/// two restores show as overlapped, the first one listed.
#[tokio::test]
async fn a_wrong_controller_answer_leaves_a_restore_unknown_until_its_row_comes() {
    let Some(fx) = fixture().await else {
        return;
    };
    let (robot, fleet, url, _, _) = identified_robot(&fx).await;
    let y = Uuid::new_v4();
    replaced_by(&fx, &fleet, &url, robot, y).await;
    let manager = role_token(&fx, "counters-wrong-controller-manager", "Manager").await;
    let first = Uuid::new_v4();
    let first_row = restore_lost(&fx, &fleet, &manager, robot, first).await;

    replaced_by(&fx, &fleet, &url, robot, Uuid::new_v4()).await;
    fleet.restores(Restores::AsHeld);
    fleet.hold_write_answer(write_answer(
        pb::RobotCountersOutcome::WrongController,
        Vec::new(),
    ));
    let refused = ask_restore(&fx, &manager, robot, first).await;
    assert_eq!(refused.status, StatusCode::CONFLICT, "{}", refused.body);
    assert_eq!(
        refused.body["reason_code"],
        "robot_counters_wrong_controller"
    );
    assert_eq!(last_restore(&fleet).target, (y.to_string(), host_of(y)));
    assert_eq!(outcome_of(&fx, first).await, "sent");
    let body = counters_of(&fx, robot).await;
    assert_eq!(body["unknown_restores"], 1, "{body}");
    assert_eq!(body["previous_restore_unknown"], true);
    assert_eq!(body["restorable"], true, "the controller connected now");

    fleet.restores(Restores::Applies);
    let later = Uuid::new_v4();
    let reply = ask_restore(&fx, &manager, robot, later).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert_eq!(reply.body["unknown_restores"], 1);
    assert_eq!(reply.body["previous_restore_unknown"], true);
    assert_eq!(reply.body["overlapped_restores"], json!([]));

    pull_row(&fx, &fleet, &url, robot, &first_row).await;
    assert_eq!(outcome_of(&fx, first).await, "applied");
    let body = counters_of(&fx, robot).await;
    assert_eq!(body["mismatch_reason"], "restores_overlapped", "{body}");
    assert_eq!(body["unknown_restores"], 0);
    assert_eq!(body["previous_restore_unknown"], false);
    assert_eq!(body["overlapped_restores"], json!([first]));
    assert_eq!(
        held_identity(&fx, robot).await,
        Some(continuation_of(&fleet, later).to_string()),
        "the later restore's chain stays the one held"
    );
}

/// Every attempt under one restore request id sends what its first record
/// fixed, the controller it is meant for, the identity the restored chain
/// goes on under and the copy, even after another controller was connected
/// between them. A part replacement retried after the controller connected
/// changed is still sent to the first.
#[tokio::test]
async fn attempts_under_one_request_id_send_what_was_first_recorded() {
    let Some(fx) = fixture().await else {
        return;
    };
    let (robot, fleet, url, _, x) = identified_robot(&fx).await;
    let y = Uuid::new_v4();
    replaced_by(&fx, &fleet, &url, robot, y).await;
    let manager = role_token(&fx, "counters-attempts-manager", "Manager").await;
    let request_id = Uuid::new_v4();
    fleet.hold_write_answer(write_answer(pb::RobotCountersOutcome::Failed, Vec::new()));
    let first = ask_restore(&fx, &manager, robot, request_id).await;
    assert_eq!(first.status, StatusCode::CONFLICT, "{}", first.body);
    let z = Uuid::new_v4();
    replaced_by(&fx, &fleet, &url, robot, z).await;
    let again = ask_restore(&fx, &manager, robot, request_id).await;
    assert_eq!(again.status, StatusCode::CONFLICT, "{}", again.body);
    let writes = fleet.writes();
    assert_eq!(writes.len(), 2);
    assert_eq!(writes[0], writes[1]);
    assert_eq!(writes[1].target, (y.to_string(), host_of(y)));
    assert_eq!(writes[1].restore_copy_chain_id, x.to_string());
    assert!(!writes[1].restore_chain_id.is_empty());

    let uri = format!("/api/v1/robot-instances/{robot}/counters/part-replacements");
    let replacement = json!({ "part": "lift", "request_id": Uuid::new_v4() });
    post_as(&fx, &manager, &uri, replacement.clone()).await;
    relink(&fx, &fleet, &url, robot, Uuid::new_v4()).await;
    post_as(&fx, &manager, &uri, replacement).await;
    let writes = fleet.writes();
    assert_eq!(writes.len(), 4);
    for write in &writes[2..] {
        assert_eq!(write.target, (z.to_string(), host_of(z)));
    }
}

/// With two restores' outcomes unknown when a third is asked, the third
/// records both. Once each of the two is found carried out, whichever comes
/// first, the chain shows the restores overlapped and lists both, oldest
/// first, for a person to read off their controllers.
#[tokio::test]
async fn three_restores_show_each_earlier_one_overlapped() {
    let Some(fx) = fixture().await else {
        return;
    };
    let (robot, fleet, url, _, _) = identified_robot(&fx).await;
    let manager = role_token(&fx, "counters-three-manager", "Manager").await;
    let (first, second, third) = (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());
    replaced_by(&fx, &fleet, &url, robot, Uuid::new_v4()).await;
    let first_row = restore_lost(&fx, &fleet, &manager, robot, first).await;
    replaced_by(&fx, &fleet, &url, robot, Uuid::new_v4()).await;
    let second_row = restore_lost(&fx, &fleet, &manager, robot, second).await;
    replaced_by(&fx, &fleet, &url, robot, Uuid::new_v4()).await;
    let body = counters_of(&fx, robot).await;
    assert_eq!(body["unknown_restores"], 2, "{body}");
    assert_eq!(body["previous_restore_unknown"], true);

    fleet.restores(Restores::Applies);
    let reply = ask_restore(&fx, &manager, robot, third).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    let unknown_before: Vec<Uuid> = sqlx::query_scalar(
        "SELECT unknown_before FROM robot_counter_restores WHERE request_id = $1",
    )
    .bind(third)
    .fetch_one(&fx.pool)
    .await
    .expect("recorded");
    assert_eq!(unknown_before, vec![first, second]);

    pull_row(&fx, &fleet, &url, robot, &second_row).await;
    let body = counters_of(&fx, robot).await;
    assert_eq!(body["overlapped_restores"], json!([second]), "{body}");
    pull_row(&fx, &fleet, &url, robot, &first_row).await;
    let body = counters_of(&fx, robot).await;
    assert_eq!(body["mismatch_reason"], "restores_overlapped", "{body}");
    assert_eq!(body["unknown_restores"], 0);
    assert_eq!(body["overlapped_restores"], json!([first, second]));
}

/// Whether a pull's round lists `robot` among those whose chains are filled.
async fn to_fill(fx: &Fixture, robot: Uuid) -> bool {
    probe_solution_server::robot_counters::robots_to_fill(&fx.pool, &[robot])
        .await
        .expect("listed")
        .contains(&robot)
}

/// A restore whose outcome is unknown is looked for from its copy's number
/// only while the robot is connected with the controller it was meant for,
/// or with the one that carried it out, under the restored chain's identity:
/// another controller's answer would prove nothing of it, so none is asked of
/// it.
#[tokio::test]
async fn a_fill_for_an_unknown_restore_asks_only_its_own_controller() {
    let Some(fx) = fixture().await else {
        return;
    };
    let (robot, fleet, url, _, _) = identified_robot(&fx).await;
    replaced_by(&fx, &fleet, &url, robot, Uuid::new_v4()).await;
    let manager = role_token(&fx, "counters-fill-own-manager", "Manager").await;
    let request_id = Uuid::new_v4();
    restore_lost(&fx, &fleet, &manager, robot, request_id).await;
    fleet.hold_chain(robot, Vec::new());

    assert!(to_fill(&fx, robot).await, "the target connected");
    fill_gap(&fx.pool, &url, robot).await.expect("filled");
    assert_eq!(fleet.chain_asks(), vec![3]);

    let continued = continuation_of(&fleet, request_id);
    relink(&fx, &fleet, &url, robot, continued).await;
    assert!(
        to_fill(&fx, robot).await,
        "the restored chain's controller connected"
    );
    fill_gap(&fx.pool, &url, robot).await.expect("filled");
    assert_eq!(fleet.chain_asks(), vec![3, 3]);

    replaced_by(&fx, &fleet, &url, robot, Uuid::new_v4()).await;
    assert!(!to_fill(&fx, robot).await, "another controller connected");
    fill_gap(&fx.pool, &url, robot).await.expect("filled");
    assert_eq!(fleet.chain_asks(), vec![3, 3]);
    assert_eq!(counters_of(&fx, robot).await["unknown_restores"], 1);
}

/// Two rows of a controller's identity that share a number with different
/// hashes, as a disk cloned from it makes them, mark its restart forked: no
/// restore can tell which of the two it would be meant for, so none is
/// offered or asked.
#[tokio::test]
async fn a_restart_whose_identity_went_two_ways_offers_no_restore() {
    let Some(fx) = fixture().await else {
        return;
    };
    let (robot, fleet, url, _, _) = identified_robot(&fx).await;
    let y = Uuid::new_v4();
    replaced_by(&fx, &fleet, &url, robot, y).await;
    assert_eq!(counters_of(&fx, robot).await["restorable"], true);
    pull_row(
        &fx,
        &fleet,
        &url,
        robot,
        &chained(robot, 1, &[0; 32], 0.7, y),
    )
    .await;
    let body = counters_of(&fx, robot).await;
    assert_eq!(body["mismatch_reason"], "chain_restarted", "{body}");
    assert_eq!(body["restorable"], false, "{body}");
    assert_eq!(body["restore_blocked"], Value::Null);

    let manager = role_token(&fx, "counters-forked-restart-manager", "Manager").await;
    let reply = ask_restore(&fx, &manager, robot, Uuid::new_v4()).await;
    assert_eq!(reply.status, StatusCode::CONFLICT, "{}", reply.body);
    assert_eq!(reply.body["reason_code"], "robot_counters_not_restorable");
    assert!(fleet.writes().is_empty(), "the robot is not asked");
}

/// A restore request id recorded only in the audit log, as restores were
/// before they named the controller they are meant for, is not sent again:
/// the console asks a new one.
#[tokio::test]
async fn a_restore_recorded_before_restores_named_their_controller_is_outdated() {
    let Some(fx) = fixture().await else {
        return;
    };
    let (robot, fleet, _, [_, _, third], _) = restarted_robot(&fx).await;
    let manager = role_token(&fx, "counters-outdated-manager", "Manager").await;
    let asker = user_id_of(&fx, &manager).await;
    let request_id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO audit_log (user_id, action, target_type, target_id, detail)
         VALUES ($1, 'robot_counters.restore', 'robot_instance', $2, $3)",
    )
    .bind(asker)
    .bind(robot)
    .bind(json!({
        "request_id": request_id.to_string(),
        "head_seq": 3,
        "head_hash": hex::encode(&third.hash),
    }))
    .execute(&fx.pool)
    .await
    .expect("an earlier version's record");

    fleet.restores(Restores::Applies);
    let reply = ask_restore(&fx, &manager, robot, request_id).await;
    assert_eq!(reply.status, StatusCode::CONFLICT, "{}", reply.body);
    assert_eq!(reply.body["reason_code"], "robot_counters_request_outdated");
    assert!(fleet.writes().is_empty(), "the robot is not asked");
    let body = counters_of(&fx, robot).await;
    assert_eq!(body["unknown_restores"], 0, "{body}");
    assert_eq!(body["restorable"], true);
}

/// While a chain waits for a restore, why one cannot be asked now is shown
/// and answered: `not_connected` while no controller is listed connected,
/// `needs_update` while the one connected does not carry restores aimed at it
/// or names no chain of its own.
#[tokio::test]
async fn why_a_restore_cannot_be_asked_now_is_shown() {
    let Some(fx) = fixture().await else {
        return;
    };
    let (robot, fleet, url, _, y) = restarted_robot(&fx).await;
    let manager = role_token(&fx, "counters-blocked-manager", "Manager").await;
    let not_connected = ("not_connected", "robot_counters_not_connected");
    let needs_update = ("needs_update", "robot_counters_restore_target_unsupported");
    let mut cases = Vec::new();

    sqlx::query("DELETE FROM robot_counter_links WHERE robot_instance_id = $1")
        .bind(robot)
        .execute(&fx.pool)
        .await
        .expect("no link read yet");
    cases.push((
        "never listed",
        not_connected,
        counters_of(&fx, robot).await,
        ask_restore(&fx, &manager, robot, Uuid::new_v4()).await,
    ));
    fleet.drop_link(robot);
    pull_fleet(&fx.pool, &url, &[robot]).await.expect("pulled");
    cases.push((
        "not listed now",
        not_connected,
        counters_of(&fx, robot).await,
        ask_restore(&fx, &manager, robot, Uuid::new_v4()).await,
    ));
    fleet.hold_link(robot, &y.to_string(), &host_of(y), false);
    pull_fleet(&fx.pool, &url, &[robot]).await.expect("pulled");
    cases.push((
        "older software",
        needs_update,
        counters_of(&fx, robot).await,
        ask_restore(&fx, &manager, robot, Uuid::new_v4()).await,
    ));
    fleet.hold_link(robot, "", &host_of(y), true);
    pull_fleet(&fx.pool, &url, &[robot]).await.expect("pulled");
    cases.push((
        "no chain of its own",
        needs_update,
        counters_of(&fx, robot).await,
        ask_restore(&fx, &manager, robot, Uuid::new_v4()).await,
    ));
    for (case, (shown, code), body, reply) in cases {
        assert_eq!(body["restore_blocked"], shown, "{case}: {body}");
        assert_eq!(body["restorable"], false, "{case}");
        assert_eq!(reply.status, StatusCode::CONFLICT, "{case}: {}", reply.body);
        assert_eq!(reply.body["reason_code"], code, "{case}");
    }
    assert!(fleet.writes().is_empty(), "the robot is not asked");

    relink(&fx, &fleet, &url, robot, y).await;
    let body = counters_of(&fx, robot).await;
    assert_eq!(body["restore_blocked"], Value::Null, "{body}");
    assert_eq!(body["restorable"], true);
}

/// A restore found to go on from a stale copy has not taken the chain over,
/// so an earlier restore carried out after it is judged on its own copy: the
/// chain held went past that copy too, so it is stale as well, not
/// overlapped, and the rows its chain made after it are refused with it
/// rather than answered done.
#[tokio::test]
async fn a_restore_after_a_stale_one_is_stale_itself_not_overlapped() {
    let Some(fx) = fixture().await else {
        return;
    };
    let (robot, fleet, url, [_, _, third], x) = identified_robot(&fx).await;
    let manager = role_token(&fx, "counters-stale-after-stale-manager", "Manager").await;
    let (earlier, later) = (Uuid::new_v4(), Uuid::new_v4());
    replaced_by(&fx, &fleet, &url, robot, Uuid::new_v4()).await;
    let earlier_row = restore_lost(&fx, &fleet, &manager, robot, earlier).await;
    replaced_by(&fx, &fleet, &url, robot, Uuid::new_v4()).await;
    let later_row = restore_lost(&fx, &fleet, &manager, robot, later).await;
    // A late row of the first controller went past the copy both were sent.
    let late = chained(robot, 4, &third.hash, 101.2, x);
    pull_row(&fx, &fleet, &url, robot, &late).await;
    pull_row(&fx, &fleet, &url, robot, &later_row).await;
    assert_eq!(
        verdict_of(&fx, robot, &later_row).await,
        ("mismatch".to_owned(), Some("copy_stale".to_owned()))
    );

    pull_row(&fx, &fleet, &url, robot, &earlier_row).await;
    assert_eq!(
        verdict_of(&fx, robot, &earlier_row).await,
        ("mismatch".to_owned(), Some("copy_stale".to_owned()))
    );
    let body = counters_of(&fx, robot).await;
    assert_eq!(body["mismatch_reason"], "copy_stale", "{body}");
    assert_eq!(body["overlapped_restores"], json!([]), "{body}");
    assert_eq!(body["reported"]["seq"], 4, "{body}");
    let after = chained(
        robot,
        5,
        &earlier_row.hash,
        101.5,
        continuation_of(&fleet, earlier),
    );
    pull_row(&fx, &fleet, &url, robot, &after).await;
    assert_eq!(
        verdict_of(&fx, robot, &after).await,
        ("mismatch".to_owned(), Some("copy_stale".to_owned()))
    );
}

/// Two attempts under one request id at the same moment record it once and
/// both send what was recorded.
#[tokio::test]
async fn attempts_at_once_under_one_request_id_record_it_once() {
    use probe_solution_server::robot_counters::restores;
    let Some(fx) = fixture().await else {
        return;
    };
    for _ in 0..8 {
        let (robot, _fleet, _url, _, _) = restarted_robot(&fx).await;
        let request_id = Uuid::new_v4();
        let (one, two) = tokio::join!(
            restores::ask(&fx.pool, robot, request_id),
            restores::ask(&fx.pool, robot, request_id),
        );
        let one = one.expect("no database error").expect("asked");
        let two = two.expect("no database error").expect("asked");
        assert_eq!(one.continue_chain_id, two.continue_chain_id);
    }
}

/// A request id first used for another counters write is refused for a
/// restore before anything is recorded of it: no restore is left whose
/// outcome reads unknown.
#[tokio::test]
async fn a_request_id_used_for_another_write_records_no_restore() {
    let Some(fx) = fixture().await else {
        return;
    };
    let (robot, fleet, _url, _, _) = restarted_robot(&fx).await;
    let manager = role_token(&fx, "counters-restore-reused-id-manager", "Manager").await;
    let request_id = Uuid::new_v4();
    fleet.hold_write_answer(write_answer(pb::RobotCountersOutcome::Refused, Vec::new()));
    let replaced = post_as(
        &fx,
        &manager,
        &format!("/api/v1/robot-instances/{robot}/counters/part-replacements"),
        json!({ "part": "lift", "request_id": request_id }),
    )
    .await;
    assert_eq!(
        replaced.status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "{}",
        replaced.body
    );

    let reply = ask_restore(&fx, &manager, robot, request_id).await;
    assert_eq!(
        reply.status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "{}",
        reply.body
    );
    let body = counters_of(&fx, robot).await;
    assert_eq!(body["unknown_restores"], 0, "{body}");
    assert_eq!(body["previous_restore_unknown"], false);
    let recorded: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM robot_counter_restores WHERE request_id = $1)",
    )
    .bind(request_id)
    .fetch_one(&fx.pool)
    .await
    .expect("read");
    assert!(!recorded);
}

/// Two rows of one number and identity in a restored chain still kept apart
/// are a fork of that chain: the second is refused as one, and the chain says
/// so once the restored row comes, rather than reading as another controller
/// waiting for a restore.
#[tokio::test]
async fn a_fork_of_a_restored_chain_kept_apart_is_a_fork() {
    let Some(fx) = fixture().await else {
        return;
    };
    let (robot, fleet, url, _, _) = identified_robot(&fx).await;
    replaced_by(&fx, &fleet, &url, robot, Uuid::new_v4()).await;
    let manager = role_token(&fx, "counters-apart-fork-manager", "Manager").await;
    let request_id = Uuid::new_v4();
    let restored = restore_lost(&fx, &fleet, &manager, robot, request_id).await;
    let continued = continuation_of(&fleet, request_id);
    let fifth = chained(robot, 5, &restored.hash, 101.5, continued);
    let clone = chained(robot, 5, &restored.hash, 101.7, continued);
    pull_row(&fx, &fleet, &url, robot, &fifth).await;
    pull_row(&fx, &fleet, &url, robot, &clone).await;
    assert_eq!(
        verdict_of(&fx, robot, &clone).await,
        ("mismatch".to_owned(), Some("forked".to_owned()))
    );
    assert_eq!(counters_of(&fx, robot).await["mismatch_reason"], "forked");

    pull_row(&fx, &fleet, &url, robot, &restored).await;
    let body = counters_of(&fx, robot).await;
    assert_eq!(body["mismatch_reason"], "forked", "{body}");
    assert_eq!(body["restorable"], false);
}

/// Rows kept apart that clash, left by a server before such rows were refused,
/// are found when the worker starts: the chain is a fork rather than one
/// waiting for a restore.
#[tokio::test]
async fn a_fork_kept_apart_is_found_at_start() {
    let Some(fx) = fixture().await else {
        return;
    };
    let (robot, fleet, url, _, _) = identified_robot(&fx).await;
    replaced_by(&fx, &fleet, &url, robot, Uuid::new_v4()).await;
    let manager = role_token(&fx, "counters-apart-fork-start-manager", "Manager").await;
    let request_id = Uuid::new_v4();
    let restored = restore_lost(&fx, &fleet, &manager, robot, request_id).await;
    let continued = continuation_of(&fleet, request_id);
    let fifth = chained(robot, 5, &restored.hash, 101.5, continued);
    let clone = chained(robot, 5, &restored.hash, 101.7, continued);
    pull_row(&fx, &fleet, &url, robot, &fifth).await;
    sqlx::query(
        "INSERT INTO robot_counter_rows
                (robot_instance_id, seq, kind, body, hash, fleet_received_at, verdict, chain_id)
         VALUES ($1, 5, 'report', $2, $3, now(), 'held', $4)",
    )
    .bind(robot)
    .bind(&clone.body)
    .bind(&clone.hash)
    .bind(continued.to_string())
    .execute(&fx.pool)
    .await
    .expect("keep the clashing row apart");
    assert_eq!(
        counters_of(&fx, robot).await["mismatch_reason"],
        "chain_restarted"
    );

    let refused = refuse_forked_chains(&fx.pool).await.expect("refuse forks");
    assert!(refused.contains(&robot), "{refused:?}");
    assert_eq!(counters_of(&fx, robot).await["mismatch_reason"], "forked");
}

/// A filled row numbered like one held is checked on its own before it is
/// read as a fork: one whose hash is not its body's is refused for that, and
/// the identity it names opens no restart.
#[tokio::test]
async fn a_filled_row_that_clashes_is_checked_on_its_own_first() {
    let Some(fx) = fixture().await else {
        return;
    };
    let (robot, fleet, url, [_, _, third], x) = identified_robot(&fx).await;
    let fourth = chained(robot, 4, &third.hash, 101.2, x);
    let fifth = chained(robot, 5, &fourth.hash, 101.4, x);
    pull_row(&fx, &fleet, &url, robot, &fifth).await;
    assert_eq!(counters_of(&fx, robot).await["chain"], "unverified");
    let stranger = Uuid::new_v4();
    let mut forged = chained(robot, 5, &fourth.hash, 101.9, stranger);
    forged.hash = vec![7; 32];
    fleet.hold_chain(robot, vec![fourth, forged.clone()]);
    fill_gap(&fx.pool, &url, robot).await.expect("filled");

    assert_eq!(
        verdict_of(&fx, robot, &forged).await,
        ("mismatch".to_owned(), Some("hash".to_owned()))
    );
    let restarts: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM robot_counter_restarts
          WHERE robot_instance_id = $1 AND new_chain_id = $2",
    )
    .bind(robot)
    .bind(stranger.to_string())
    .fetch_one(&fx.pool)
    .await
    .expect("read");
    assert_eq!(restarts, 0);
}

/// Rows held before a restored row are not the robot's to give, so a chain
/// missing its first rows is still checked from the restored row on once a
/// fill closes a gap after it: a row that went down is found.
#[tokio::test]
async fn a_filled_gap_after_a_restore_without_the_first_rows_is_checked() {
    let Some(fx) = fixture().await else {
        return;
    };
    let (robot, _) = seed_robot(&fx).await;
    let (fleet, url) = common::stand_in_fleet::spawn_fleet().await;
    running_solution_holding(&fx, robot, &url).await;
    let x = Uuid::new_v4();
    let first = chained(robot, 1, &[0; 32], 100.0, x);
    let second = chained(robot, 2, &first.hash, 100.5, x);
    let third = chained(robot, 3, &second.hash, 101.0, x);
    pull_row(&fx, &fleet, &url, robot, &third).await;
    replaced_by(&fx, &fleet, &url, robot, Uuid::new_v4()).await;
    let manager = role_token(&fx, "counters-settle-base-manager", "Manager").await;
    let request_id = Uuid::new_v4();
    fleet.restores(Restores::Applies);
    let reply = ask_restore(&fx, &manager, robot, request_id).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    let restored = made_for(&fleet, request_id);
    let continued = continuation_of(&fleet, request_id);
    let fifth = chained(robot, 5, &restored.hash, 101.5, continued);
    let sixth = chained(robot, 6, &fifth.hash, 50.0, continued);
    pull_row(&fx, &fleet, &url, robot, &sixth).await;
    fleet.hold_chain(robot, vec![fifth, sixth.clone()]);
    fill_gap(&fx.pool, &url, robot).await.expect("filled");

    let body = counters_of(&fx, robot).await;
    assert_eq!(body["chain"], "mismatch", "{body}");
    assert_eq!(body["mismatch_reason"], "decreased");
    assert_eq!(
        verdict_of(&fx, robot, &sixth).await.1.as_deref(),
        Some("decreased")
    );
}

/// A copy of `row` whose hash is not its body's.
fn corrupted(row: &pb::RobotCountersRow) -> pb::RobotCountersRow {
    let mut row = row.clone();
    row.hash[0] ^= 1;
    row
}

/// Whether a restart of `robot` is still open, its controller not restored.
async fn a_restart_is_open(fx: &Fixture, robot: Uuid) -> bool {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM robot_counter_restarts
                         WHERE robot_instance_id = $1 AND ended_at IS NULL)",
    )
    .bind(robot)
    .fetch_one(&fx.pool)
    .await
    .expect("read")
}

/// A restored row that is not what it says it is on its own, whose hash is not
/// its body's, settles nothing: the restore stays unknown and the restart
/// stays open, so the controller's real restored row can still end it.
#[tokio::test]
async fn a_restored_row_refused_on_its_own_settles_no_restore() {
    let Some(fx) = fixture().await else {
        return;
    };
    let (robot, fleet, url, _, _) = identified_robot(&fx).await;
    replaced_by(&fx, &fleet, &url, robot, Uuid::new_v4()).await;
    let manager = role_token(&fx, "counters-corrupt-restored-manager", "Manager").await;
    let request_id = Uuid::new_v4();
    let restored = restore_lost(&fx, &fleet, &manager, robot, request_id).await;

    let corrupt = corrupted(&restored);
    pull_row(&fx, &fleet, &url, robot, &corrupt).await;
    assert_eq!(
        verdict_of(&fx, robot, &corrupt).await,
        ("mismatch".to_owned(), Some("hash".to_owned()))
    );
    assert_eq!(outcome_of(&fx, request_id).await, "sent");
    assert!(a_restart_is_open(&fx, robot).await);

    pull_row(&fx, &fleet, &url, robot, &restored).await;
    assert_eq!(outcome_of(&fx, request_id).await, "applied");
    assert!(!a_restart_is_open(&fx, robot).await);
}

/// A row of a restored chain kept apart is checked on its own first: one whose
/// hash is not its body's is refused for that, not read as a fork of the row
/// kept apart under its number.
#[tokio::test]
async fn a_row_kept_apart_is_checked_on_its_own_before_it_is_read_as_a_fork() {
    let Some(fx) = fixture().await else {
        return;
    };
    let (robot, fleet, url, _, _) = identified_robot(&fx).await;
    replaced_by(&fx, &fleet, &url, robot, Uuid::new_v4()).await;
    let manager = role_token(&fx, "counters-corrupt-apart-manager", "Manager").await;
    let request_id = Uuid::new_v4();
    let restored = restore_lost(&fx, &fleet, &manager, robot, request_id).await;
    let continued = continuation_of(&fleet, request_id);
    let fifth = chained(robot, 5, &restored.hash, 101.5, continued);
    pull_row(&fx, &fleet, &url, robot, &fifth).await;
    let corrupt = corrupted(&fifth);
    pull_row(&fx, &fleet, &url, robot, &corrupt).await;
    assert_eq!(
        verdict_of(&fx, robot, &corrupt).await,
        ("mismatch".to_owned(), Some("hash".to_owned()))
    );
    assert_ne!(counters_of(&fx, robot).await["mismatch_reason"], "forked");
}

/// A fork of the held chain found while another controller waits for a restore
/// is the reason the chain shows: no restore answers it, so none is offered.
#[tokio::test]
async fn a_fork_found_while_a_controller_waits_replaces_the_restart_as_the_reason() {
    let Some(fx) = fixture().await else {
        return;
    };
    let (robot, fleet, url, [_, second, _], x) = identified_robot(&fx).await;
    replaced_by(&fx, &fleet, &url, robot, Uuid::new_v4()).await;
    assert_eq!(
        counters_of(&fx, robot).await["mismatch_reason"],
        "chain_restarted"
    );
    let clone = chained(robot, 3, &second.hash, 101.9, x);
    pull_row(&fx, &fleet, &url, robot, &clone).await;
    assert_eq!(
        verdict_of(&fx, robot, &clone).await,
        ("mismatch".to_owned(), Some("forked".to_owned()))
    );
    let body = counters_of(&fx, robot).await;
    assert_eq!(body["mismatch_reason"], "forked", "{body}");
    assert_eq!(body["restorable"], false);
}

/// Restores that overlapped never hide a reason a restore does not answer:
/// a fork found before stays the chain's reason.
#[tokio::test]
async fn overlapped_restores_keep_a_fork_as_the_reason() {
    let Some(fx) = fixture().await else {
        return;
    };
    let (robot, fleet, url, _, _) = identified_robot(&fx).await;
    let manager = role_token(&fx, "counters-overlap-fork-manager", "Manager").await;
    let (first, second) = (Uuid::new_v4(), Uuid::new_v4());
    replaced_by(&fx, &fleet, &url, robot, Uuid::new_v4()).await;
    let first_row = restore_lost(&fx, &fleet, &manager, robot, first).await;
    let first_chain = continuation_of(&fleet, first);
    replaced_by(&fx, &fleet, &url, robot, Uuid::new_v4()).await;
    let second_row = restore_lost(&fx, &fleet, &manager, robot, second).await;

    let fifth = chained(robot, 5, &first_row.hash, 101.5, first_chain);
    let clone = chained(robot, 5, &first_row.hash, 101.7, first_chain);
    pull_row(&fx, &fleet, &url, robot, &fifth).await;
    pull_row(&fx, &fleet, &url, robot, &clone).await;
    assert_eq!(counters_of(&fx, robot).await["mismatch_reason"], "forked");
    pull_row(&fx, &fleet, &url, robot, &second_row).await;
    pull_row(&fx, &fleet, &url, robot, &first_row).await;
    let body = counters_of(&fx, robot).await;
    assert_eq!(body["mismatch_reason"], "forked", "{body}");
}

/// A restore that takes the chain over from an earlier one's lineage leaves
/// that lineage's rows kept apart, so the later lineage's rows, filled in
/// whatever order, are not read as forks of them.
#[tokio::test]
async fn a_restore_that_took_the_chain_over_demotes_the_earlier_lineage() {
    let Some(fx) = fixture().await else {
        return;
    };
    let (robot, fleet, url, _, _) = identified_robot(&fx).await;
    let manager = role_token(&fx, "counters-takeover-demote-manager", "Manager").await;
    let (first, second) = (Uuid::new_v4(), Uuid::new_v4());
    replaced_by(&fx, &fleet, &url, robot, Uuid::new_v4()).await;
    let u4 = restore_lost(&fx, &fleet, &manager, robot, first).await;
    let u_chain = continuation_of(&fleet, first);
    replaced_by(&fx, &fleet, &url, robot, Uuid::new_v4()).await;
    let v4 = restore_lost(&fx, &fleet, &manager, robot, second).await;
    let v_chain = continuation_of(&fleet, second);

    let u5 = chained(robot, 5, &u4.hash, 101.5, u_chain);
    for row in [&u4, &u5, &v4] {
        pull_row(&fx, &fleet, &url, robot, row).await;
    }
    let v5 = chained(robot, 5, &v4.hash, 101.6, v_chain);
    let v6 = chained(robot, 6, &v5.hash, 101.7, v_chain);
    for row in [&v6, &v5] {
        pull_row(&fx, &fleet, &url, robot, row).await;
    }
    for row in [&u4, &u5] {
        assert_eq!(verdict_of(&fx, robot, row).await, ("held".to_owned(), None));
    }
    for row in [&v4, &v5, &v6] {
        let (verdict, reason) = verdict_of(&fx, robot, row).await;
        assert_ne!(verdict, "mismatch", "{row:?} refused for {reason:?}");
    }
    let body = counters_of(&fx, robot).await;
    assert_eq!(body["mismatch_reason"], "restores_overlapped", "{body}");
}

/// A row of a restored chain kept apart numbered like the restored row, or
/// below it, with another hash is a fork of that chain, found when the
/// restored row comes in, not left held for good beside it.
#[tokio::test]
async fn a_row_kept_apart_where_the_restored_row_comes_is_a_fork() {
    let Some(fx) = fixture().await else {
        return;
    };
    let (robot, fleet, url, [_, _, third], _) = identified_robot(&fx).await;
    replaced_by(&fx, &fleet, &url, robot, Uuid::new_v4()).await;
    let manager = role_token(&fx, "counters-apart-first-number-manager", "Manager").await;
    let request_id = Uuid::new_v4();
    let restored = restore_lost(&fx, &fleet, &manager, robot, request_id).await;
    let continued = continuation_of(&fleet, request_id);
    let early = chained(robot, 4, &third.hash, 101.9, continued);
    pull_row(&fx, &fleet, &url, robot, &early).await;
    assert_eq!(
        verdict_of(&fx, robot, &early).await,
        ("held".to_owned(), None)
    );

    pull_row(&fx, &fleet, &url, robot, &restored).await;
    assert_eq!(
        verdict_of(&fx, robot, &early).await,
        ("mismatch".to_owned(), Some("forked".to_owned()))
    );
    let body = counters_of(&fx, robot).await;
    assert_eq!(body["mismatch_reason"], "forked", "{body}");
    assert_eq!(body["restorable"], false);
}

/// A write whose row waits among the rows kept apart, since the rows before it
/// were refused, did not go on the chain: it is not answered as done.
#[tokio::test]
async fn a_write_whose_row_is_left_kept_apart_is_not_answered_as_done() {
    let Some(fx) = fixture().await else {
        return;
    };
    let (robot, fleet, url, _, _) = identified_robot(&fx).await;
    replaced_by(&fx, &fleet, &url, robot, Uuid::new_v4()).await;
    let manager = role_token(&fx, "counters-apart-write-manager", "Manager").await;
    let request_id = Uuid::new_v4();
    let restored = restore_lost(&fx, &fleet, &manager, robot, request_id).await;
    let continued = continuation_of(&fleet, request_id);
    let fifth = chained(robot, 5, &[9; 32], 101.5, continued);
    let write_id = Uuid::new_v4();
    let replaced = in_chain(
        made_row(
            robot,
            6,
            &fifth.hash,
            "part_replaced",
            Some("L-2"),
            write_id,
        ),
        continued,
    );
    pull_row(&fx, &fleet, &url, robot, &fifth).await;
    pull_row(&fx, &fleet, &url, robot, &replaced).await;
    pull_row(&fx, &fleet, &url, robot, &restored).await;
    assert_eq!(
        verdict_of(&fx, robot, &fifth).await,
        ("mismatch".to_owned(), Some("prev_hash".to_owned()))
    );
    assert_eq!(
        verdict_of(&fx, robot, &replaced).await,
        ("mismatch".to_owned(), Some("prev_hash".to_owned()))
    );

    fleet.hold_write_answer(write_answer(
        pb::RobotCountersOutcome::Done,
        vec![replaced.clone()],
    ));
    let reply = post_as(
        &fx,
        &manager,
        &format!("/api/v1/robot-instances/{robot}/counters/part-replacements"),
        json!({ "part": "lift", "serial": "L-2", "request_id": write_id }),
    )
    .await;
    assert_eq!(reply.status, StatusCode::CONFLICT, "{}", reply.body);
    assert_eq!(reply.body["reason_code"], "robot_counters_row_refused");
}

/// A row kept apart that clashes with a row of its chain taken in, left by a
/// server before such rows were checked, is found when the worker starts.
#[tokio::test]
async fn a_row_kept_apart_clashing_with_one_taken_in_is_found_at_start() {
    let Some(fx) = fixture().await else {
        return;
    };
    let (robot, fleet, url, [_, _, third], _) = identified_robot(&fx).await;
    replaced_by(&fx, &fleet, &url, robot, Uuid::new_v4()).await;
    let manager = role_token(&fx, "counters-apart-clash-start-manager", "Manager").await;
    let request_id = Uuid::new_v4();
    let restored = restore_lost(&fx, &fleet, &manager, robot, request_id).await;
    let continued = continuation_of(&fleet, request_id);
    pull_row(&fx, &fleet, &url, robot, &restored).await;
    assert_ne!(counters_of(&fx, robot).await["chain"], "mismatch");
    let early = chained(robot, 4, &third.hash, 101.9, continued);
    sqlx::query(
        "INSERT INTO robot_counter_rows
                (robot_instance_id, seq, kind, body, hash, fleet_received_at, verdict, chain_id)
         VALUES ($1, 4, 'report', $2, $3, now(), 'held', $4)",
    )
    .bind(robot)
    .bind(&early.body)
    .bind(&early.hash)
    .bind(continued.to_string())
    .execute(&fx.pool)
    .await
    .expect("keep the clashing row apart");

    let refused = refuse_forked_chains(&fx.pool).await.expect("refuse forks");
    assert!(refused.contains(&robot), "{refused:?}");
    assert_eq!(counters_of(&fx, robot).await["mismatch_reason"], "forked");
}

/// Whether a restore is recorded under `request_id`, on any robot.
async fn restore_recorded(fx: &Fixture, request_id: Uuid) -> bool {
    sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM robot_counter_restores WHERE request_id = $1)")
        .bind(request_id)
        .fetch_one(&fx.pool)
        .await
        .expect("read")
}

/// A restore is recorded only under a request id no other write has: the
/// check is the record's own, made under the request id's lock, not before it.
#[tokio::test]
async fn a_restore_is_not_recorded_under_an_id_another_write_has() {
    use probe_solution_server::robot_counters::restores;
    let Some(fx) = fixture().await else {
        return;
    };
    let (robot, fleet, _url, _, _) = restarted_robot(&fx).await;
    let manager = role_token(&fx, "counters-ask-used-id-manager", "Manager").await;
    let request_id = Uuid::new_v4();
    fleet.hold_write_answer(write_answer(pb::RobotCountersOutcome::Refused, Vec::new()));
    let replaced = post_as(
        &fx,
        &manager,
        &format!("/api/v1/robot-instances/{robot}/counters/part-replacements"),
        json!({ "part": "lift", "request_id": request_id }),
    )
    .await;
    assert_eq!(replaced.status, StatusCode::UNPROCESSABLE_ENTITY);

    let asked = restores::ask(&fx.pool, robot, request_id)
        .await
        .expect("no database error");
    assert!(asked.is_err(), "{asked:?}");
    assert!(!restore_recorded(&fx, request_id).await);
}

/// A request id is one write's on one robot: a write asked under an id a
/// restore was recorded under is refused, so the restore's record stays the
/// only one of it.
#[tokio::test]
async fn a_write_is_not_recorded_under_an_id_a_restore_has() {
    use probe_solution_server::robot_counters::restores;
    let Some(fx) = fixture().await else {
        return;
    };
    let (robot, _fleet, _url, _, _) = restarted_robot(&fx).await;
    let manager = role_token(&fx, "counters-write-restore-id-manager", "Manager").await;
    let request_id = Uuid::new_v4();
    restores::ask(&fx.pool, robot, request_id)
        .await
        .expect("no database error")
        .expect("asked");

    let replaced = post_as(
        &fx,
        &manager,
        &format!("/api/v1/robot-instances/{robot}/counters/part-replacements"),
        json!({ "part": "lift", "request_id": request_id }),
    )
    .await;
    assert_eq!(
        replaced.status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "{}",
        replaced.body
    );
    assert!(audits_of(&fx, request_id).await.is_empty());
}

/// A request id used for restores of two robots at once is refused for one,
/// not failed on the record's key.
#[tokio::test]
async fn attempts_at_once_for_two_robots_under_one_request_id_record_it_once() {
    use probe_solution_server::robot_counters::restores;
    let Some(fx) = fixture().await else {
        return;
    };
    for _ in 0..8 {
        let (one, _, _, _, _) = restarted_robot(&fx).await;
        let (two, _, _, _, _) = restarted_robot(&fx).await;
        let request_id = Uuid::new_v4();
        let (first, second) = tokio::join!(
            restores::ask(&fx.pool, one, request_id),
            restores::ask(&fx.pool, two, request_id),
        );
        let first = first.expect("no database error");
        let second = second.expect("no database error");
        assert_eq!(
            [first.is_ok(), second.is_ok()]
                .into_iter()
                .filter(|ok| *ok)
                .count(),
            1,
            "{first:?} {second:?}"
        );
    }
}

/// A row refused on its own that came first is no evidence of a fork: the real
/// row of a restored chain, kept apart after it, is kept apart, not refused.
#[tokio::test]
async fn a_row_refused_on_its_own_is_no_fork_of_the_real_row_after_it() {
    let Some(fx) = fixture().await else {
        return;
    };
    let (robot, fleet, url, _, _) = identified_robot(&fx).await;
    replaced_by(&fx, &fleet, &url, robot, Uuid::new_v4()).await;
    let manager = role_token(&fx, "counters-corrupt-first-apart-manager", "Manager").await;
    let request_id = Uuid::new_v4();
    let restored = restore_lost(&fx, &fleet, &manager, robot, request_id).await;
    let continued = continuation_of(&fleet, request_id);
    let fifth = chained(robot, 5, &restored.hash, 101.5, continued);
    pull_row(&fx, &fleet, &url, robot, &corrupted(&fifth)).await;
    pull_row(&fx, &fleet, &url, robot, &fifth).await;
    assert_eq!(
        verdict_of(&fx, robot, &fifth).await,
        ("held".to_owned(), None)
    );
    assert_ne!(counters_of(&fx, robot).await["mismatch_reason"], "forked");
}

/// The same for a new controller's first row: a corrupted one before it does
/// not make its restart a fork that no restore answers.
#[tokio::test]
async fn a_row_refused_on_its_own_does_not_fork_the_restart_of_the_real_row() {
    let Some(fx) = fixture().await else {
        return;
    };
    let (robot, fleet, url, _, _) = identified_robot(&fx).await;
    let y = Uuid::new_v4();
    let first = chained(robot, 1, &[0; 32], 0.5, y);
    link(&fleet, robot, y);
    pull_row(&fx, &fleet, &url, robot, &corrupted(&first)).await;
    pull_row(&fx, &fleet, &url, robot, &first).await;
    let forked: bool = sqlx::query_scalar(
        "SELECT forked FROM robot_counter_restarts
          WHERE robot_instance_id = $1 AND new_chain_id = $2",
    )
    .bind(robot)
    .bind(y.to_string())
    .fetch_one(&fx.pool)
    .await
    .expect("the restart is recorded");
    assert!(!forked);
}

/// A write whose row waits under a restore not settled has an outcome not yet
/// known: it is answered as one to ask again, not as refused for good.
#[tokio::test]
async fn a_write_whose_row_waits_under_an_unsettled_restore_is_not_known_refused() {
    let Some(fx) = fixture().await else {
        return;
    };
    let (robot, fleet, url, _, _) = identified_robot(&fx).await;
    replaced_by(&fx, &fleet, &url, robot, Uuid::new_v4()).await;
    let manager = role_token(&fx, "counters-pending-write-manager", "Manager").await;
    let request_id = Uuid::new_v4();
    let restored = restore_lost(&fx, &fleet, &manager, robot, request_id).await;
    let continued = continuation_of(&fleet, request_id);
    let write_id = Uuid::new_v4();
    let replaced = in_chain(
        made_row(
            robot,
            5,
            &restored.hash,
            "part_replaced",
            Some("L-2"),
            write_id,
        ),
        continued,
    );
    fleet.hold_write_answer(write_answer(
        pb::RobotCountersOutcome::Done,
        vec![replaced.clone()],
    ));
    let reply = post_as(
        &fx,
        &manager,
        &format!("/api/v1/robot-instances/{robot}/counters/part-replacements"),
        json!({ "part": "lift", "serial": "L-2", "request_id": write_id }),
    )
    .await;
    assert_eq!(reply.status, StatusCode::CONFLICT, "{}", reply.body);
    assert_eq!(reply.body["reason_code"], "robot_counters_failed");
    assert_eq!(verdict_of(&fx, robot, &replaced).await.0, "held");

    pull_row(&fx, &fleet, &url, robot, &restored).await;
    assert_eq!(verdict_of(&fx, robot, &replaced).await.0, "verified");
}

/// A row as the fleet lists it when it is named as taken.
fn named(robot: Uuid, row: &pb::RobotCountersRow) -> pb::RobotCountersTaken {
    pb::RobotCountersTaken {
        robot_id: robot.to_string(),
        seq: row.seq,
        hash: row.hash.clone(),
    }
}

/// The next pull names exactly the rows the last one kept, whether they were
/// new or held already; a row the database did not take is not named, so the
/// fleet lists it again.
#[tokio::test]
async fn the_next_pull_names_the_rows_the_last_one_kept() {
    let Some(fx) = fixture().await else {
        return;
    };
    let (robot, _) = seed_robot(&fx).await;
    // A robot the database does not know: its row cannot be kept.
    let stranger = Uuid::new_v4();
    let (fleet, url) = common::stand_in_fleet::spawn_fleet().await;
    let first = chain_row(robot, 1, &[0; 32], 100.0, 1.0);
    let lost = chain_row(stranger, 1, &[0; 32], 5.0, 1.0);
    fleet.hold_counters(vec![first.clone(), lost.clone()]);

    let pulled = pull_naming(&fx.pool, &url, &[robot, stranger], &[])
        .await
        .expect("pulled");
    assert_eq!(pulled.changed, 1);
    assert_eq!(pulled.kept, vec![named(robot, &first)]);

    let again = pull_naming(&fx.pool, &url, &[robot, stranger], &pulled.kept)
        .await
        .expect("pulled");
    assert_eq!(again.changed, 0);
    assert!(again.kept.is_empty(), "the first row was let go: {again:?}");
    assert_eq!(
        fleet.counters_taken(),
        vec![vec![], vec![named(robot, &first)]],
        "the row that could not be kept is never named"
    );

    // A row held already, listed again, is named as well.
    fleet.hold_counters(vec![first.clone()]);
    let held = pull_naming(&fx.pool, &url, &[robot], &[])
        .await
        .expect("pulled");
    assert_eq!((held.changed, held.kept), (0, vec![named(robot, &first)]));
}

/// A fleet that answers a page at a time is read on at once: each request
/// names the page before it, and every row is taken in one round.
#[tokio::test]
async fn a_fleet_holding_more_than_a_page_is_read_page_by_page() {
    let Some(fx) = fixture().await else {
        return;
    };
    let (robot, _) = seed_robot(&fx).await;
    let (fleet, url) = common::stand_in_fleet::spawn_fleet().await;
    let mut rows: Vec<pb::RobotCountersRow> = Vec::new();
    for seq in 1..=5_u32 {
        let prev = rows.last().map_or(vec![0; 32], |r| r.hash.clone());
        rows.push(chain_row(
            robot,
            u64::from(seq),
            &prev,
            100.0 + f64::from(seq),
            1.0,
        ));
    }
    fleet.hold_counters(rows.clone());
    fleet.hold_counters_page(2);

    let pulled = pull_naming(&fx.pool, &url, &[robot], &[])
        .await
        .expect("pulled");
    assert_eq!(pulled.changed, 5);
    assert_eq!(counters_of(&fx, robot).await["reported"]["seq"], 5);
    assert_eq!(counters_of(&fx, robot).await["chain"], "verified");
    assert_eq!(
        fleet.counters_taken(),
        vec![
            vec![],
            vec![named(robot, &rows[0]), named(robot, &rows[1])],
            vec![named(robot, &rows[2]), named(robot, &rows[3])],
        ]
    );
    assert_eq!(pulled.kept, vec![named(robot, &rows[4])]);
}

/// Rows 4 to 6 of a chain were held back by the fleet while row 7 came first
/// and left the chain unverified; the controller connected now is a new one.
/// The rows are taken from the fleet, so the chain is whole again and the
/// robot is not asked for them.
#[tokio::test]
async fn rows_the_fleet_held_back_complete_a_chain_without_asking_the_robot() {
    let Some(fx) = fixture().await else {
        return;
    };
    let (robot, fleet, url, [_, _, third], x) = identified_robot(&fx).await;
    let fourth = chained(robot, 4, &third.hash, 101.5, x);
    let fifth = chained(robot, 5, &fourth.hash, 102.0, x);
    let sixth = chained(robot, 6, &fifth.hash, 102.5, x);
    let seventh = chained(robot, 7, &sixth.hash, 103.0, x);
    pull_row(&fx, &fleet, &url, robot, &seventh).await;
    assert_eq!(counters_of(&fx, robot).await["chain"], "unverified");

    link(&fleet, robot, Uuid::new_v4());
    fleet.hold_counters(vec![fourth, fifth, sixth, seventh]);
    pull_fleet(&fx.pool, &url, &[robot]).await.expect("pulled");
    fill_gap(&fx.pool, &url, robot).await.expect("settled");
    let body = counters_of(&fx, robot).await;
    assert_eq!(body["chain"], "verified", "{body}");
    assert_eq!(body["unverified_reason"], Value::Null);
    assert!(fleet.chain_asks().is_empty(), "{:?}", fleet.chain_asks());
}

/// A gap in the held chain is asked of the controller that wrote the chain
/// only: while another is connected the robot is not asked, and the view says
/// why; once the first is connected again it is asked.
#[tokio::test]
async fn a_gap_is_asked_only_of_the_controller_that_wrote_the_chain() {
    let Some(fx) = fixture().await else {
        return;
    };
    let (robot, fleet, url, [_, _, third], x) = identified_robot(&fx).await;
    let fourth = chained(robot, 4, &third.hash, 101.5, x);
    let fifth = chained(robot, 5, &fourth.hash, 102.0, x);
    let sixth = chained(robot, 6, &fifth.hash, 102.5, x);
    pull_row(&fx, &fleet, &url, robot, &sixth).await;
    assert_eq!(counters_of(&fx, robot).await["chain"], "unverified");
    fleet.hold_chain(robot, vec![fourth.clone(), fifth, sixth.clone()]);

    // No link read yet: asked as before, and the view shows no reason.
    assert_eq!(
        counters_of(&fx, robot).await["unverified_reason"],
        Value::Null
    );

    let y = Uuid::new_v4();
    relink(&fx, &fleet, &url, robot, y).await;
    assert_eq!(
        counters_of(&fx, robot).await["unverified_reason"],
        "controller_replaced"
    );
    assert_eq!(fill_gap(&fx.pool, &url, robot).await, Ok(0));
    assert!(fleet.chain_asks().is_empty(), "{:?}", fleet.chain_asks());
    assert_eq!(counters_of(&fx, robot).await["chain"], "unverified");

    relink(&fx, &fleet, &url, robot, x).await;
    assert_eq!(
        counters_of(&fx, robot).await["unverified_reason"],
        Value::Null
    );
    assert_eq!(fill_gap(&fx.pool, &url, robot).await, Ok(2));
    assert_eq!(fleet.chain_asks(), vec![3]);
    let body = counters_of(&fx, robot).await;
    assert_eq!(body["chain"], "verified", "{body}");
    assert_eq!(body["unverified_reason"], Value::Null);
}

/// A chain left unverified because rows below a restored row were never held
/// shows why: no controller can give them.
#[tokio::test]
async fn rows_missing_below_a_restored_row_show_the_controller_was_replaced() {
    let Some(fx) = fixture().await else {
        return;
    };
    let (robot, _) = seed_robot(&fx).await;
    let (fleet, url) = common::stand_in_fleet::spawn_fleet().await;
    running_solution_holding(&fx, robot, &url).await;
    let third = chained(robot, 3, &[7; 32], 101.0, Uuid::new_v4());
    pull_row(&fx, &fleet, &url, robot, &third).await;
    replaced_by(&fx, &fleet, &url, robot, Uuid::new_v4()).await;
    let manager = role_token(&fx, "counters-s4-manager", "Manager").await;
    let request_id = Uuid::new_v4();
    fleet.restores(Restores::Applies);
    let reply = ask_restore(&fx, &manager, robot, request_id).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    fleet.hold_chain(robot, vec![made_for(&fleet, request_id)]);
    for _ in 0..2 {
        fill_gap(&fx.pool, &url, robot).await.expect("filled");
    }
    let body = counters_of(&fx, robot).await;
    assert_eq!(body["chain"], "unverified", "{body}");
    assert_eq!(body["unverified_reason"], "controller_replaced", "{body}");
}

/// A chain left unverified for rows below a restored row, which no controller
/// can give, is not handed to a fill again once it was settled.
#[tokio::test]
async fn a_chain_missing_rows_below_a_restored_row_is_not_filled_again() {
    let Some(fx) = fixture().await else {
        return;
    };
    let (robot, _) = seed_robot(&fx).await;
    let (fleet, url) = common::stand_in_fleet::spawn_fleet().await;
    running_solution_holding(&fx, robot, &url).await;
    let third = chained(robot, 3, &[7; 32], 101.0, Uuid::new_v4());
    pull_row(&fx, &fleet, &url, robot, &third).await;
    replaced_by(&fx, &fleet, &url, robot, Uuid::new_v4()).await;
    let manager = role_token(&fx, "counters-r3-manager", "Manager").await;
    let request_id = Uuid::new_v4();
    fleet.restores(Restores::Applies);
    let reply = ask_restore(&fx, &manager, robot, request_id).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    fleet.hold_chain(robot, vec![made_for(&fleet, request_id)]);
    fill_gap(&fx.pool, &url, robot).await.expect("filled");
    assert_eq!(counters_of(&fx, robot).await["chain"], "unverified");
    assert!(!to_fill(&fx, robot).await, "nothing can be asked of anyone");
}

/// A gap only the controller that wrote the chain can fill is asked again once
/// that controller is connected; not while another one is.
#[tokio::test]
async fn a_gap_of_another_controller_is_filled_again_when_it_returns() {
    let Some(fx) = fixture().await else {
        return;
    };
    let (robot, fleet, url, [_, _, third], x) = identified_robot(&fx).await;
    let fourth = chained(robot, 4, &third.hash, 101.5, x);
    let fifth = chained(robot, 5, &fourth.hash, 102.0, x);
    pull_row(&fx, &fleet, &url, robot, &fifth).await;
    assert!(to_fill(&fx, robot).await, "no link read yet: asked");
    relink(&fx, &fleet, &url, robot, Uuid::new_v4()).await;
    assert!(
        !to_fill(&fx, robot).await,
        "another controller is connected"
    );
    relink(&fx, &fleet, &url, robot, x).await;
    assert!(to_fill(&fx, robot).await, "the writer is connected again");
}

/// Rows the fleet's copy brought settle the chain by the pull alone, with no
/// fill asking the robot.
#[tokio::test]
async fn a_gap_the_fleets_copy_fills_is_settled_by_the_pull() {
    let Some(fx) = fixture().await else {
        return;
    };
    let (robot, fleet, url, [_, _, third], x) = identified_robot(&fx).await;
    let fourth = chained(robot, 4, &third.hash, 101.5, x);
    let fifth = chained(robot, 5, &fourth.hash, 102.0, x);
    let sixth = chained(robot, 6, &fifth.hash, 102.5, x);
    pull_row(&fx, &fleet, &url, robot, &sixth).await;
    assert_eq!(counters_of(&fx, robot).await["chain"], "unverified");
    fleet.hold_counters(vec![fourth, fifth]);
    pull_fleet(&fx.pool, &url, &[robot]).await.expect("pulled");
    assert_eq!(counters_of(&fx, robot).await["chain"], "verified");
    assert!(!to_fill(&fx, robot).await);
    assert!(fleet.chain_asks().is_empty());
}

/// A page that fails after one was taken in keeps that page's rows to name.
#[tokio::test]
async fn a_later_page_that_fails_keeps_the_rows_of_the_page_before() {
    let Some(fx) = fixture().await else {
        return;
    };
    let (robot, _) = seed_robot(&fx).await;
    let (fleet, url) = common::stand_in_fleet::spawn_fleet().await;
    let mut rows: Vec<pb::RobotCountersRow> = Vec::new();
    for seq in 1..=5_u32 {
        let prev = rows.last().map_or(vec![0; 32], |r| r.hash.clone());
        rows.push(chain_row(
            robot,
            u64::from(seq),
            &prev,
            100.0 + f64::from(seq),
            1.0,
        ));
    }
    fleet.hold_counters(rows.clone());
    fleet.hold_counters_page(2);
    fleet.fail_counters_from(1);
    let pulled = pull_naming(&fx.pool, &url, &[robot], &[])
        .await
        .expect("the first page was read");
    assert_eq!(pulled.changed, 2);
    assert_eq!(
        pulled.kept,
        vec![named(robot, &rows[0]), named(robot, &rows[1])]
    );
}

/// A row below the head, past a gap, is checked against the nearest rows held
/// on both sides on the robot's own values.
#[tokio::test]
async fn a_row_below_the_head_past_a_gap_may_not_lower_the_robots_values() {
    let Some(fx) = fixture().await else {
        return;
    };
    let (robot, fleet, url, _, x) = identified_robot(&fx).await;
    let seventh = chained(robot, 7, &[7; 32], 103.0, x);
    pull_row(&fx, &fleet, &url, robot, &seventh).await;
    let fifth = chained(robot, 5, &[5; 32], 50.0, x);
    pull_row(&fx, &fleet, &url, robot, &fifth).await;
    let body = counters_of(&fx, robot).await;
    assert_eq!(body["chain"], "mismatch", "{body}");
    assert_eq!(body["mismatch_reason"], "decreased", "{body}");
}

/// The same row, higher than the head held above it, is refused alike.
#[tokio::test]
async fn a_row_below_the_head_past_a_gap_may_not_exceed_the_head() {
    let Some(fx) = fixture().await else {
        return;
    };
    let (robot, fleet, url, _, x) = identified_robot(&fx).await;
    let seventh = chained(robot, 7, &[7; 32], 103.0, x);
    pull_row(&fx, &fleet, &url, robot, &seventh).await;
    let fifth = chained(robot, 5, &[5; 32], 110.0, x);
    pull_row(&fx, &fleet, &url, robot, &fifth).await;
    let body = counters_of(&fx, robot).await;
    assert_eq!(body["chain"], "mismatch", "{body}");
    assert_eq!(body["mismatch_reason"], "decreased", "{body}");
}

/// A row between its neighbours' values is taken in, leaving the chain
/// unverified.
#[tokio::test]
async fn a_row_below_the_head_past_a_gap_between_its_neighbours_is_taken_in() {
    let Some(fx) = fixture().await else {
        return;
    };
    let (robot, fleet, url, _, x) = identified_robot(&fx).await;
    let seventh = chained(robot, 7, &[7; 32], 103.0, x);
    pull_row(&fx, &fleet, &url, robot, &seventh).await;
    let fifth = chained(robot, 5, &[5; 32], 102.0, x);
    pull_row(&fx, &fleet, &url, robot, &fifth).await;
    assert_eq!(counters_of(&fx, robot).await["chain"], "unverified");
}

/// A row numbered 0 is no row of the chain: it does not stand in for the
/// first row missing below a restored one.
#[tokio::test]
async fn a_row_numbered_zero_does_not_hide_that_rows_are_missing_below_a_restore() {
    let Some(fx) = fixture().await else {
        return;
    };
    let (robot, _) = seed_robot(&fx).await;
    let (fleet, url) = common::stand_in_fleet::spawn_fleet().await;
    running_solution_holding(&fx, robot, &url).await;
    let x = Uuid::new_v4();
    let zero = chained(robot, 0, &[0; 32], 100.0, x);
    pull_row(&fx, &fleet, &url, robot, &zero).await;
    let second = chained(robot, 2, &[2; 32], 101.0, x);
    pull_row(&fx, &fleet, &url, robot, &second).await;
    replaced_by(&fx, &fleet, &url, robot, Uuid::new_v4()).await;
    let manager = role_token(&fx, "counters-r10-manager", "Manager").await;
    let request_id = Uuid::new_v4();
    fleet.restores(Restores::Applies);
    let reply = ask_restore(&fx, &manager, robot, request_id).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    fleet.hold_chain(robot, vec![made_for(&fleet, request_id)]);
    for _ in 0..2 {
        fill_gap(&fx.pool, &url, robot).await.expect("filled");
    }
    let body = counters_of(&fx, robot).await;
    assert_eq!(body["chain"], "unverified", "{body}");
    assert_eq!(body["unverified_reason"], "controller_replaced", "{body}");
}

/// `row` carrying an odometer of `odometer` metres, its hash taken again.
fn with_odometer(mut row: pb::RobotCountersRow, odometer: f64) -> pb::RobotCountersRow {
    let mut body = pb::CountersBody::decode(row.body.as_slice()).unwrap();
    body.robot[0].value = odometer;
    row.body = body.encode_to_vec();
    row.hash = Sha256::digest(&row.body).to_vec();
    row
}

/// A robot restored from its row 3 (101 m) once its new controller, of chain
/// `y`, had counted 0.7 m in its rows 1 to 3, of which only row 1 was pulled
/// before the restore: the restored row adds the copy to those 0.7 m, as the
/// robot does. Returns the robot, its fleet, the fleet's url and the new
/// controller's rows 1 to 3.
async fn restored_before_its_rows_came(
    fx: &Fixture,
    manager: &str,
) -> (Uuid, StandIn, String, [pb::RobotCountersRow; 3]) {
    let (robot, fleet, url, [_, _, third], y) = restarted_robot(fx).await;
    let new_first = chained(robot, 1, &[0; 32], 0.5, y);
    let new_second = chained(robot, 2, &new_first.hash, 0.6, y);
    let new_third = chained(robot, 3, &new_second.hash, 0.7, y);
    let manager = role_token(fx, manager, "Manager").await;
    let request_id = Uuid::new_v4();
    restore_lost(fx, &fleet, &manager, robot, request_id).await;
    let continued = continuation_of(&fleet, request_id);
    let restored = with_odometer(
        restored_in(robot, 4, &third.hash, request_id, continued),
        101.7,
    );
    pull_row(fx, &fleet, &url, robot, &restored).await;
    let body = counters_of(fx, robot).await;
    assert_ne!(body["chain"], "mismatch", "{body}");
    (robot, fleet, url, [new_first, new_second, new_third])
}

/// Rows the new controller wrote before its restore, coming only after it,
/// were counted by that restore: they are kept as that controller's restart,
/// and the chain stays restored.
#[tokio::test]
async fn rows_a_controller_wrote_before_its_restore_leave_the_chain_restored() {
    let Some(fx) = fixture().await else {
        return;
    };
    let (robot, fleet, url, [_, new_second, new_third]) =
        restored_before_its_rows_came(&fx, "counters-late-rows-manager").await;
    let before = counters_of(&fx, robot).await;
    fleet.hold_counters(vec![new_second.clone(), new_third.clone()]);
    pull_fleet(&fx.pool, &url, &[robot]).await.expect("pulled");
    let after = counters_of(&fx, robot).await;
    assert_eq!(after["chain"], before["chain"], "{after}");
    assert_eq!(after["mismatch_reason"], Value::Null, "{after}");
    assert_eq!(after["reported"]["seq"], 4, "{after}");
    for row in [&new_second, &new_third] {
        assert_eq!(
            verdict_of(&fx, robot, row).await,
            ("mismatch".to_owned(), Some("chain_restarted".to_owned()))
        );
    }
}

/// A row of a restored controller's own chain holding more than its restore
/// counted was not written before it: it is a restart again.
#[tokio::test]
async fn a_row_past_what_a_restore_counted_is_a_restart() {
    let Some(fx) = fixture().await else {
        return;
    };
    let (robot, fleet, url, [_, _, new_third]) =
        restored_before_its_rows_came(&fx, "counters-past-restore-manager").await;
    let y = pb::CountersBody::decode(new_third.body.as_slice())
        .unwrap()
        .chain_id;
    let later = chained(robot, 4, &new_third.hash, 5.0, Uuid::parse_str(&y).unwrap());
    pull_row(&fx, &fleet, &url, robot, &later).await;
    let body = counters_of(&fx, robot).await;
    assert_eq!(body["chain"], "mismatch", "{body}");
    assert_eq!(body["mismatch_reason"], "chain_restarted", "{body}");
}

/// A row past a gap above a restored row, below which rows are missing, is
/// checked against the row before it once the fleet's copy fills that gap:
/// one that does not follow it makes the chain a mismatch.
#[tokio::test]
async fn a_gap_above_a_restored_row_filled_from_the_fleet_is_checked() {
    let Some(fx) = fixture().await else {
        return;
    };
    let (robot, _) = seed_robot(&fx).await;
    let (fleet, url) = common::stand_in_fleet::spawn_fleet().await;
    running_solution_holding(&fx, robot, &url).await;
    let third = chained(robot, 3, &[7; 32], 101.0, Uuid::new_v4());
    pull_row(&fx, &fleet, &url, robot, &third).await;
    replaced_by(&fx, &fleet, &url, robot, Uuid::new_v4()).await;
    let manager = role_token(&fx, "counters-r1-1219-manager", "Manager").await;
    let request_id = Uuid::new_v4();
    fleet.restores(Restores::Applies);
    let reply = ask_restore(&fx, &manager, robot, request_id).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    let restored = made_for(&fleet, request_id);
    let continued = continuation_of(&fleet, request_id);
    let fifth = chained(robot, 5, &restored.hash, 101.5, continued);
    let sixth = chained(robot, 6, &[9; 32], 102.0, continued);
    pull_row(&fx, &fleet, &url, robot, &sixth).await;
    pull_row(&fx, &fleet, &url, robot, &fifth).await;
    let body = counters_of(&fx, robot).await;
    assert_eq!(body["chain"], "mismatch", "{body}");
    assert_eq!(body["mismatch_reason"], "prev_hash", "{body}");
}

/// A row below the head that follows the row before it may still not exceed
/// the nearest row held above it.
#[tokio::test]
async fn a_row_below_the_head_that_follows_may_not_exceed_the_row_above() {
    let Some(fx) = fixture().await else {
        return;
    };
    let (robot, fleet, url, [_, _, third], x) = identified_robot(&fx).await;
    let seventh = chained(robot, 7, &[7; 32], 103.0, x);
    pull_row(&fx, &fleet, &url, robot, &seventh).await;
    let fourth = chained(robot, 4, &third.hash, 110.0, x);
    pull_row(&fx, &fleet, &url, robot, &fourth).await;
    let body = counters_of(&fx, robot).await;
    assert_eq!(body["chain"], "mismatch", "{body}");
    assert_eq!(body["mismatch_reason"], "decreased", "{body}");
}

/// A row below a restored row that does not follow the row held before it is
/// found once the chain is settled, though rows further below are missing for
/// good.
#[tokio::test]
async fn a_row_below_a_restored_row_is_checked_against_the_row_before_it() {
    let Some(fx) = fixture().await else {
        return;
    };
    let (robot, _) = seed_robot(&fx).await;
    let (fleet, url) = common::stand_in_fleet::spawn_fleet().await;
    running_solution_holding(&fx, robot, &url).await;
    let x = Uuid::new_v4();
    let first = chained(robot, 1, &[0; 32], 100.0, x);
    let fourth = chained(robot, 4, &[9; 32], 102.0, x);
    let third = chained(robot, 3, &[3; 32], 101.0, x);
    for row in [&first, &fourth, &third] {
        pull_row(&fx, &fleet, &url, robot, row).await;
    }
    replaced_by(&fx, &fleet, &url, robot, Uuid::new_v4()).await;
    let manager = role_token(&fx, "counters-f1-1219-manager", "Manager").await;
    let request_id = Uuid::new_v4();
    let restored = restore_lost(&fx, &fleet, &manager, robot, request_id).await;
    pull_row(&fx, &fleet, &url, robot, &restored).await;
    let body = counters_of(&fx, robot).await;
    assert_eq!(body["chain"], "mismatch", "{body}");
    assert_eq!(body["mismatch_reason"], "prev_hash", "{body}");
}
