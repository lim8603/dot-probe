//! 시뮬레이션 작업 도메인 통합 테스트 (ADR-043, TASK-158 ①).
//!
//! 실DB 라우터 관통: 잡 CRUD + `ETag`, 활성 1 불변식, 예약 순서(발행 결정론의
//! 일부 — BR-004), order-sim 규칙을 사상한 422, 읽기까지 걸리는 역할 게이트
//! (IA-Q9), 감사 행, 솔루션 삭제 CASCADE.
//!
//! ```bash
//! export TEST_DATABASE_URL=postgresql://probe:probe@localhost:5432/probe_solution_test
//! cargo test -p probe-solution-server --test simulation_jobs
//! ```
// Integration-test binary: `clippy.toml`'s allow-*-in-tests reaches `#[test]`
// functions but not the fixture helpers they call, and a panic in setup *is*
// this suite failing (RSK-014 (3) / TASK-140).
#![allow(clippy::expect_used, clippy::unwrap_used)]

use axum::http::StatusCode;
use serde_json::{Value, json};

mod common;
use common::{Fixture, Opts, admin_request, fixture, name, request, role_token, send};

/// A fresh Draft solution to hang scenarios off. Solutions pin a world pack,
/// so a map + pack are seeded directly first (their CRUD paths belong to other
/// suites — lifecycle.rs idiom).
async fn seed_solution(fx: &Fixture) -> String {
    let map_id: uuid::Uuid = sqlx::query_scalar("INSERT INTO maps (name) VALUES ($1) RETURNING id")
        .bind(name("map"))
        .fetch_one(&fx.pool)
        .await
        .expect("seed map");
    let hash = format!("t-simulation_jobs-{}", uuid::Uuid::new_v4().simple());
    sqlx::query(
        "INSERT INTO world_packs (map_id, world_pack_hash, manifest, world_ir)
         VALUES ($1, $2, '{}', '{}')",
    )
    .bind(map_id)
    .bind(&hash)
    .execute(&fx.pool)
    .await
    .expect("seed world pack");
    let (status, body) = send(
        &fx.app,
        "POST",
        "/api/v1/solutions",
        Some(json!({ "name": name("sol"), "map_id": map_id, "world_pack_hash": hash })),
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

    // Create — 실행 설정은 order-sim env 기본값과 같은 기본을 갖는다.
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

    let (status, _) = send(
        &fx.app,
        "DELETE",
        &format!("/api/v1/simulation-reservations/{}", ids[1]),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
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

    // Job settings — the env parser's rules, now at the storage edge.
    for bad in [
        json!({ "solution_id": solution_id, "name": name("j"), "rate": 0.0 }),
        json!({ "solution_id": solution_id, "name": name("j"), "cancel_rate": 1.5 }),
        json!({ "solution_id": solution_id, "name": name("j"), "seed": -1 }),
        json!({ "solution_id": solution_id, "name": " " }),
    ] {
        let (status, body) = send(&fx.app, "POST", "/api/v1/simulation-jobs", Some(bad)).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "body = {body}");
    }

    // Reservations — ScheduleError 의 사상 + 스텝 어휘 + ADR-036 객체 규칙.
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

/// IA-Q9 (#131): 시뮬레이션 표면은 읽기까지 Developer/Administrator 다 —
/// Manager 는 솔루션을 **운영**할 수 있는 역할인데도 여기는 못 읽는다는 것이
/// 이 게이트가 operate 등급이 아니라는 음성 대조다.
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

/// 소유 관계의 계약: 솔루션이 지면 그 시나리오와 예약도 진다 (overlays 관례와
/// 같은 CASCADE). 마이그레이션의 FK 가 실제로 그렇게 걸렸는지를 DB 에서 직접
/// 본다 — 제품 삭제 API 의 가드와 무관하게 성립해야 하는 계약이다.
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
