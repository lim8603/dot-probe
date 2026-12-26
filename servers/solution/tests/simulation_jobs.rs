//! Simulation job domain integration tests (ADR-043).
//!
//! Through the router on a real database: job CRUD with `ETag`, the single-active
//! invariant, reservation order (part of publication determinism, BR-004), the
//! 422s mapped from the order-sim rules, the role gate that covers reads too, the
//! audit rows, the CASCADE on solution delete, and the scenarios of a solution
//! gone live: kept, read-only, and taken along by its clone.
//!
//! ```bash
//! export TEST_DATABASE_URL=postgresql://probe:probe@localhost:5432/probe_solution_test
//! cargo test -p probe-solution-server --test simulation_jobs
//! ```
// Integration-test binary: `clippy.toml`'s allow-*-in-tests reaches `#[test]`
// functions but not the fixture helpers they call, and a panic in setup *is*
// this suite failing.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use axum::http::StatusCode;
use serde_json::{Value, json};

mod common;
use common::{Fixture, Opts, admin_request, fixture, name, request, role_token, send};

/// A fresh draft solution to hang scenarios off, on a map seeded directly (map
/// CRUD belongs to other suites). Creation needs no world pack: it is produced
/// at promotion (ADR-067).
async fn seed_solution(fx: &Fixture) -> String {
    let map_id: uuid::Uuid = sqlx::query_scalar("INSERT INTO maps (name) VALUES ($1) RETURNING id")
        .bind(name("map"))
        .fetch_one(&fx.pool)
        .await
        .expect("seed map");
    let (status, body) = send(
        &fx.app,
        "POST",
        "/api/v1/solutions",
        Some(json!({ "name": name("sol"), "map_id": map_id })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body = {body}");
    body["id"].as_str().expect("solution id").to_owned()
}

async fn seed_job(fx: &Fixture, solution_id: &str) -> Value {
    let (status, body) = send(
        &fx.app,
        "POST",
        "/api/v1/simulation-jobs",
        Some(json!({ "solution_id": solution_id, "name": name("job") })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body = {body}");
    body
}

#[tokio::test]
async fn job_crud_roundtrip_with_etag() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let solution_id = seed_solution(&fx).await;

    // Create: the run settings default to the same values as the order-sim env defaults.
    let created = seed_job(&fx, &solution_id).await;
    let id = created["id"].as_str().expect("id").to_owned();
    assert_eq!(created["active"], json!(false), "scenarios start inactive");
    assert_eq!(created["rate"], json!(1.0));
    assert_eq!(created["seed"], json!(1));
    assert_eq!(created["cancel_rate"], json!(0.0));

    // List, filtered by owner.
    let (status, page) = send(
        &fx.app,
        "GET",
        &format!("/api/v1/simulation-jobs?filter[solution_id]={solution_id}"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(page["total"], json!(1), "body = {page}");

    // Get carries the version ETag.
    let reply = admin_request(
        &fx.app,
        "GET",
        &format!("/api/v1/simulation-jobs/{id}"),
        None,
        None,
    )
    .await;
    assert_eq!(reply.status, StatusCode::OK);
    let etag = reply.etag().expect("etag");

    // Stale If-Match is a 412, and the row is untouched.
    let stale = admin_request(
        &fx.app,
        "PUT",
        &format!("/api/v1/simulation-jobs/{id}"),
        Some(json!({ "name": name("job-renamed"), "rate": 2.0, "seed": 7, "cancel_rate": 0.1 })),
        Some("\"999\""),
    )
    .await;
    assert_eq!(stale.status, StatusCode::PRECONDITION_FAILED);

    // Fresh If-Match wins and bumps the version.
    let renamed = name("job-renamed");
    let updated = admin_request(
        &fx.app,
        "PUT",
        &format!("/api/v1/simulation-jobs/{id}"),
        Some(json!({ "name": renamed, "rate": 2.0, "seed": 7, "cancel_rate": 0.1 })),
        Some(&etag),
    )
    .await;
    assert_eq!(updated.status, StatusCode::OK, "body = {}", updated.body);
    assert_eq!(updated.body["name"], json!(renamed));
    assert_eq!(updated.body["seed"], json!(7));

    let gone = admin_request(
        &fx.app,
        "DELETE",
        &format!("/api/v1/simulation-jobs/{id}"),
        None,
        updated.etag().as_deref(),
    )
    .await;
    assert_eq!(gone.status, StatusCode::NO_CONTENT);
}

/// Where the payload of a refused withdrawal goes and when the reservations publish first
/// are kept with the scenario: not said, they are `null`; what names no place or no start
/// changes nothing; and a save of the row as it was read keeps both.
#[tokio::test]
async fn a_scenario_keeps_its_cancel_destination_and_first_firing() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let solution_id = seed_solution(&fx).await;
    let created = seed_job(&fx, &solution_id).await;
    let kept = |row: &Value| {
        (
            row["cancel_destination"].clone(),
            row["first_firing"].clone(),
        )
    };
    assert_eq!(kept(&created), (Value::Null, Value::Null));

    let said = json!({
        "solution_id": solution_id, "name": name("job"),
        "cancel_destination": "port-9", "first_firing": "one_period_out",
    });
    let (status, said) = send(&fx.app, "POST", "/api/v1/simulation-jobs", Some(said)).await;
    assert_eq!(status, StatusCode::CREATED, "body = {said}");
    assert_eq!(kept(&said), (json!("port-9"), json!("one_period_out")));

    let uri = format!(
        "/api/v1/simulation-jobs/{}",
        created["id"].as_str().expect("id")
    );
    let with = |row: &Value, key: &str, value: Value| {
        let mut body = row.clone();
        body[key] = value;
        body
    };
    let body = with(&created, "cancel_destination", json!("port-9"));
    let body = with(&body, "first_firing", json!("spread"));
    let (status, saved) = send(&fx.app, "PUT", &uri, Some(body)).await;
    assert_eq!(status, StatusCode::OK, "body = {saved}");
    assert_eq!(kept(&saved), (json!("port-9"), json!("spread")));

    for (key, value) in [
        ("cancel_destination", json!(" ")),
        ("cancel_destination", json!("p".repeat(201))),
        ("first_firing", json!("one-period-out")),
        ("first_firing", json!("")),
    ] {
        let bad = with(&saved, key, value);
        let (status, body) = send(&fx.app, "PUT", &uri, Some(bad.clone())).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
        let (status, body) = send(&fx.app, "POST", "/api/v1/simulation-jobs", Some(bad)).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    }

    let body = with(&saved, "cancel_rate", json!(0.25));
    let (status, again) = send(&fx.app, "PUT", &uri, Some(body)).await;
    assert_eq!(status, StatusCode::OK, "body = {again}");
    assert_eq!(kept(&again), kept(&saved));

    // Turning a scenario on and off leaves its settings alone.
    for act in ["activate", "deactivate"] {
        let (status, row) = send(&fx.app, "POST", &format!("{uri}/{act}"), None).await;
        assert_eq!(status, StatusCode::OK, "body = {row}");
        assert_eq!(kept(&row), kept(&saved), "{act}");
    }

    let body = with(&again, "cancel_destination", Value::Null);
    let body = with(&body, "first_firing", Value::Null);
    let (status, given_back) = send(&fx.app, "PUT", &uri, Some(body)).await;
    assert_eq!(status, StatusCode::OK, "body = {given_back}");
    assert_eq!(kept(&given_back), (Value::Null, Value::Null));
}

#[tokio::test]
async fn one_active_scenario_per_solution() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let solution_id = seed_solution(&fx).await;
    let a = seed_job(&fx, &solution_id).await["id"]
        .as_str()
        .expect("id")
        .to_owned();
    let b = seed_job(&fx, &solution_id).await["id"]
        .as_str()
        .expect("id")
        .to_owned();

    let (status, body) = send(
        &fx.app,
        "POST",
        &format!("/api/v1/simulation-jobs/{a}/activate"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body = {body}");
    assert_eq!(body["active"], json!(true));

    // Activating B demotes A in the same transaction.
    let (status, body) = send(
        &fx.app,
        "POST",
        &format!("/api/v1/simulation-jobs/{b}/activate"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body = {body}");
    assert_eq!(body["active"], json!(true));
    let (_, a_row) = send(
        &fx.app,
        "GET",
        &format!("/api/v1/simulation-jobs/{a}"),
        None,
    )
    .await;
    assert_eq!(a_row["active"], json!(false), "sibling was demoted");

    let active: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM simulation_jobs WHERE solution_id = $1::uuid AND active",
    )
    .bind(&solution_id)
    .fetch_one(&fx.pool)
    .await
    .expect("count active");
    assert_eq!(active, 1, "the invariant the partial unique index pins");

    // Re-activating the active job is a no-op, not a version bump.
    let before = body["version"].clone();
    let (status, again) = send(
        &fx.app,
        "POST",
        &format!("/api/v1/simulation-jobs/{b}/activate"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(again["version"], before, "idempotent activate");

    // Deactivate leaves the solution with no push target at all.
    let (status, body) = send(
        &fx.app,
        "POST",
        &format!("/api/v1/simulation-jobs/{b}/deactivate"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body = {body}");
    assert_eq!(body["active"], json!(false));
}

#[tokio::test]
async fn reservations_keep_their_order() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let solution_id = seed_solution(&fx).await;
    let job = seed_job(&fx, &solution_id).await["id"]
        .as_str()
        .expect("id")
        .to_owned();

    let reservation = |n: &str| {
        json!({
            "name": n, "origin": "port-1", "destination": "port-4",
            "payload_type": "pallet", "period_secs": 600
        })
    };
    let mut ids = Vec::new();
    for n in ["r0", "r1", "r2"] {
        let (status, body) = send(
            &fx.app,
            "POST",
            &format!("/api/v1/simulation-jobs/{job}/reservations"),
            Some(reservation(n)),
        )
        .await;
        assert_eq!(status, StatusCode::CREATED, "body = {body}");
        ids.push(body["id"].as_str().expect("id").to_owned());
    }

    // Appended in order: positions 0, 1, 2.
    let (status, rows) = send(
        &fx.app,
        "GET",
        &format!("/api/v1/simulation-jobs/{job}/reservations"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let names: Vec<&str> = rows
        .as_array()
        .expect("array")
        .iter()
        .map(|r| r["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["r0", "r1", "r2"]);

    // Moving r0 to the back reorders the set — position is part of the
    // publication determinism contract, so the list must follow it.
    let (status, body) = send(
        &fx.app,
        "PUT",
        &format!("/api/v1/simulation-reservations/{}", ids[0]),
        Some(json!({
            "name": "r0", "origin": "port-1", "destination": "port-4",
            "payload_type": "pallet", "period_secs": 600, "position": 5
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body = {body}");
    let (_, rows) = send(
        &fx.app,
        "GET",
        &format!("/api/v1/simulation-jobs/{job}/reservations"),
        None,
    )
    .await;
    let names: Vec<&str> = rows
        .as_array()
        .expect("array")
        .iter()
        .map(|r| r["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["r1", "r2", "r0"]);

    // Full-field roundtrip — the wire says `limit`, steps and extra survive.
    let (status, full) = send(
        &fx.app,
        "POST",
        &format!("/api/v1/simulation-jobs/{job}/reservations"),
        Some(json!({
            "name": "full", "origin": "port-2", "destination": "port-4",
            "payload_type": "tote", "period_secs": 720, "jitter_secs": 30,
            "priority": 2, "limit": 10, "paused": true,
            "extra_json": { "lot": "L-77" },
            "steps": [
                { "kind": "pick", "target": "port-2" },
                { "kind": "drop", "target": "port-4" }
            ]
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body = {full}");
    assert_eq!(full["limit"], json!(10));
    assert_eq!(full["extra_json"]["lot"], json!("L-77"));
    assert_eq!(full["steps"][0]["kind"], json!("pick"));
    assert_eq!(full["priority"], json!(2));

    let (status, _) = send(
        &fx.app,
        "DELETE",
        &format!("/api/v1/simulation-reservations/{}", ids[1]),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
}

/// A reservation that names no priority is normal; a number that is no level is
/// refused.
#[tokio::test]
async fn a_reservation_has_one_of_four_priorities() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let solution_id = seed_solution(&fx).await;
    let job = seed_job(&fx, &solution_id).await["id"]
        .as_str()
        .expect("id")
        .to_owned();
    let named = |name: &str, priority: Option<i32>| {
        let mut body = json!({
            "name": name, "origin": "port-2", "destination": "port-4",
            "payload_type": "tote", "period_secs": 720,
        });
        if let Some(priority) = priority {
            body["priority"] = json!(priority);
        }
        body
    };
    let uri = format!("/api/v1/simulation-jobs/{job}/reservations");
    let (status, row) = send(&fx.app, "POST", &uri, Some(named("unsaid", None))).await;
    assert_eq!(status, StatusCode::CREATED, "body = {row}");
    assert_eq!(row["priority"], json!(1));
    for past in [-1, 4] {
        let (status, _) = send(&fx.app, "POST", &uri, Some(named("past", Some(past)))).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{past}");
    }
}

#[tokio::test]
async fn validation_mirrors_order_sim_rules() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let solution_id = seed_solution(&fx).await;
    let job = seed_job(&fx, &solution_id).await["id"]
        .as_str()
        .expect("id")
        .to_owned();

    // Job settings: the env parser's rules, enforced at the storage edge.
    for bad in [
        json!({ "solution_id": solution_id, "name": name("j"), "rate": 0.0 }),
        json!({ "solution_id": solution_id, "name": name("j"), "cancel_rate": 1.5 }),
        json!({ "solution_id": solution_id, "name": name("j"), "seed": -1 }),
        json!({ "solution_id": solution_id, "name": " " }),
    ] {
        let (status, body) = send(&fx.app, "POST", "/api/v1/simulation-jobs", Some(bad)).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "body = {body}");
    }

    // Reservations: the `ScheduleError` mapping, the step vocabulary and the
    // ADR-036 object rules.
    let base = json!({
        "name": "r", "origin": "port-1", "destination": "port-4",
        "payload_type": "pallet", "period_secs": 600
    });
    let with = |patch: Value| {
        let mut v = base.clone();
        v.as_object_mut()
            .unwrap()
            .extend(patch.as_object().unwrap().clone());
        v
    };
    for bad in [
        with(json!({ "period_secs": 0 })),
        with(json!({ "origin": "" })),
        with(json!({ "jitter_secs": -1 })),
        with(json!({ "limit": -1 })),
        with(json!({ "extra_json": "not-an-object" })),
        with(json!({ "steps": [{ "kind": "teleport", "target": "port-4" }] })),
        with(json!({ "steps": [{ "kind": "pick" }] })),
    ] {
        let (status, body) = send(
            &fx.app,
            "POST",
            &format!("/api/v1/simulation-jobs/{job}/reservations"),
            Some(bad),
        )
        .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "body = {body}");
    }
}

/// The simulation surface is gated down to its reads: an Operator and a Manager
/// get 403 on both. A Manager can **operate** solutions yet cannot read here,
/// which is the negative control showing this gate is not the operate tier.
#[tokio::test]
async fn the_simulation_domain_gates_reads_too() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    for (tag, role) in [("operator", "Operator"), ("manager", "Manager")] {
        let token = role_token(&fx, tag, role).await;
        let read = request(
            &fx.app,
            "GET",
            "/api/v1/simulation-jobs",
            None,
            Opts {
                token: Some(&token),
                ..Opts::default()
            },
        )
        .await;
        assert_eq!(read.status, StatusCode::FORBIDDEN, "{role} read");

        let write = request(
            &fx.app,
            "POST",
            "/api/v1/simulation-jobs",
            Some(json!({ "solution_id": uuid::Uuid::nil(), "name": "x" })),
            Opts {
                token: Some(&token),
                ..Opts::default()
            },
        )
        .await;
        assert_eq!(write.status, StatusCode::FORBIDDEN, "{role} write");
    }
}

#[tokio::test]
async fn mutations_leave_an_audit_trail() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let solution_id = seed_solution(&fx).await;
    let job = seed_job(&fx, &solution_id).await["id"]
        .as_str()
        .expect("id")
        .to_owned();
    let (status, res) = send(
        &fx.app,
        "POST",
        &format!("/api/v1/simulation-jobs/{job}/reservations"),
        Some(json!({
            "name": "audited", "origin": "port-1", "destination": "port-4",
            "payload_type": "pallet", "period_secs": 600
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);

    let job_actions: Vec<String> = sqlx::query_scalar(
        "SELECT action FROM audit_log WHERE target_type = 'simulation_job' AND target_id = $1::uuid",
    )
    .bind(&job)
    .fetch_all(&fx.pool)
    .await
    .expect("job audit rows");
    assert!(
        job_actions.contains(&"simulation_job.create".to_owned()),
        "actions = {job_actions:?}"
    );

    let res_id = res["id"].as_str().expect("id").to_owned();
    let res_actions: Vec<String> = sqlx::query_scalar(
        "SELECT action FROM audit_log WHERE target_type = 'simulation_reservation' AND target_id = $1::uuid",
    )
    .bind(&res_id)
    .fetch_all(&fx.pool)
    .await
    .expect("reservation audit rows");
    assert!(
        res_actions.contains(&"simulation_reservation.create".to_owned()),
        "actions = {res_actions:?}"
    );
}

/// The ownership contract: when a solution goes, its scenarios and reservations
/// go too (the same CASCADE as overlays). This checks in the database that the
/// migration's FKs really are set that way; the contract must hold regardless of
/// the guards in the product's delete API.
#[tokio::test]
async fn deleting_the_solution_cascades_the_scenarios() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let solution_id = seed_solution(&fx).await;
    let job = seed_job(&fx, &solution_id).await["id"]
        .as_str()
        .expect("id")
        .to_owned();
    let (status, _) = send(
        &fx.app,
        "POST",
        &format!("/api/v1/simulation-jobs/{job}/reservations"),
        Some(json!({
            "name": "doomed", "origin": "port-1", "destination": "port-4",
            "payload_type": "pallet", "period_secs": 600
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);

    sqlx::query("DELETE FROM solutions WHERE id = $1::uuid")
        .bind(&solution_id)
        .execute(&fx.pool)
        .await
        .expect("delete solution");

    let jobs: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM simulation_jobs WHERE solution_id = $1::uuid")
            .bind(&solution_id)
            .fetch_one(&fx.pool)
            .await
            .expect("count jobs");
    let reservations: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM simulation_reservations WHERE job_id = $1::uuid")
            .bind(&job)
            .fetch_one(&fx.pool)
            .await
            .expect("count reservations");
    assert_eq!((jobs, reservations), (0, 0), "cascade took both tiers");
}

/// A promoted solution with one active scenario of two reservations: `(solution id,
/// the job, the reservation ids)`.
async fn live_solution_with_a_scenario(fx: &Fixture) -> (String, Value, Vec<String>) {
    let solution_id = seed_solution(fx).await;
    let body = json!({
        "solution_id": solution_id, "name": name("job"), "rate": 2.0, "seed": 7,
        "cancel_rate": 0.25, "cancel_destination": "port-9", "first_firing": "spread",
    });
    let (status, job) = send(&fx.app, "POST", "/api/v1/simulation-jobs", Some(body)).await;
    assert_eq!(status, StatusCode::CREATED, "body = {job}");
    let job_id = job["id"].as_str().expect("id").to_owned();
    let mut reservations = Vec::new();
    for n in ["first", "second"] {
        let (status, body) = send(
            &fx.app,
            "POST",
            &format!("/api/v1/simulation-jobs/{job_id}/reservations"),
            Some(json!({
                "name": n, "origin": "port-1", "destination": "port-4",
                "payload_type": "pallet", "period_secs": 600
            })),
        )
        .await;
        assert_eq!(status, StatusCode::CREATED, "body = {body}");
        reservations.push(body["id"].as_str().expect("id").to_owned());
    }
    let (status, body) = send(
        &fx.app,
        "POST",
        &format!("/api/v1/simulation-jobs/{job_id}/activate"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body = {body}");
    common::make_assemblable(&fx.pool, &solution_id).await;
    common::ensure_live_fleet(&fx.pool, &solution_id).await;
    let (status, outcome) = send(
        &fx.app,
        "POST",
        &format!("/api/v1/solutions/{solution_id}/promote"),
        Some(json!({ "force_approved": true, "force_reason": "scenario rules under test" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body = {outcome}");
    assert_eq!(outcome["promoted"], true, "body = {outcome}");
    (solution_id, job, reservations)
}

/// A solution's only scenario and its reservation names in order.
async fn only_scenario(fx: &Fixture, solution_id: &str) -> (Value, Vec<String>) {
    let (status, jobs) = send(
        &fx.app,
        "GET",
        &format!("/api/v1/simulation-jobs?filter[solution_id]={solution_id}"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body = {jobs}");
    let jobs = jobs["items"].as_array().expect("items").clone();
    assert_eq!(jobs.len(), 1, "{jobs:?}");
    let (_, rows) = send(
        &fx.app,
        "GET",
        &format!(
            "/api/v1/simulation-jobs/{}/reservations",
            jobs[0]["id"].as_str().expect("id")
        ),
        None,
    )
    .await;
    let names = rows
        .as_array()
        .expect("rows")
        .iter()
        .map(|r| r["name"].as_str().unwrap_or_default().to_owned())
        .collect();
    (jobs[0].clone(), names)
}

/// A live solution runs real robots and carries no simulation settings (ADR-082):
/// its scenarios stay on record but refuse every change, and a clone — the next
/// draft — takes them along, active flag and reservation order included.
#[tokio::test]
async fn a_live_solutions_scenarios_are_kept_read_only_and_follow_its_clone() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let (solution_id, job, reservations) = live_solution_with_a_scenario(&fx).await;
    let job_id = job["id"].as_str().expect("id");
    let reservation = json!({
        "name": "third", "origin": "port-1", "destination": "port-4",
        "payload_type": "pallet", "period_secs": 600
    });
    let job_body = json!({ "name": "renamed", "rate": 1.0, "seed": 1, "cancel_rate": 0.0 });
    let refused = [
        (
            "POST",
            "/api/v1/simulation-jobs".to_owned(),
            Some(json!({ "solution_id": solution_id, "name": "more" })),
        ),
        (
            "PUT",
            format!("/api/v1/simulation-jobs/{job_id}"),
            Some(job_body),
        ),
        (
            "POST",
            format!("/api/v1/simulation-jobs/{job_id}/deactivate"),
            None,
        ),
        (
            "POST",
            format!("/api/v1/simulation-jobs/{job_id}/activate"),
            None,
        ),
        (
            "POST",
            format!("/api/v1/simulation-jobs/{job_id}/reservations"),
            Some(reservation.clone()),
        ),
        (
            "PUT",
            format!("/api/v1/simulation-reservations/{}", reservations[0]),
            Some(reservation),
        ),
        (
            "DELETE",
            format!("/api/v1/simulation-reservations/{}", reservations[0]),
            None,
        ),
        ("DELETE", format!("/api/v1/simulation-jobs/{job_id}"), None),
    ];
    for (method, path, body) in refused {
        let (status, answer) = send(&fx.app, method, &path, body).await;
        assert_eq!(status, StatusCode::CONFLICT, "{method} {path}: {answer}");
        assert_eq!(
            answer["reason_code"], "simulation_not_draft",
            "{method} {path}: {answer}"
        );
    }
    let (kept, names) = only_scenario(&fx, &solution_id).await;
    assert_eq!(
        (kept["id"].as_str(), names.len()),
        (Some(job_id), 2),
        "the rows stay"
    );

    let (status, copy) = send(
        &fx.app,
        "POST",
        &format!("/api/v1/solutions/{solution_id}/clone"),
        Some(json!({})),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body = {copy}");
    let (copied, names) = only_scenario(&fx, copy["id"].as_str().expect("id")).await;
    for setting in [
        "name",
        "rate",
        "seed",
        "cancel_rate",
        "cancel_destination",
        "first_firing",
    ] {
        assert_eq!(copied[setting], job[setting], "{setting}");
    }
    assert_eq!(copied["active"], true);
    assert_eq!(names, ["first", "second"]);
}
