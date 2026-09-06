//! 소프트웨어 설치본 통합 테스트 (ADR-046, TASK-159).
//!
//! 실DB 라우터 관통: 설치본 CRUD + `ETag`, 3층 조인이 목록에 실려 오는가
//! (*"어느 조직에서 어떤 모델·버전이 도는가"*), 조직 필터, 호스트×릴리즈 유일성,
//! 어휘 422, **조직 삭제 가드의 양성 대조**(설치본이 실제로 막고, 치우면 풀린다).
//!
//! ```bash
//! export TEST_DATABASE_URL=postgresql://probe:probe@localhost:5432/probe_solution_test
//! cargo test -p probe-solution-server --test sw_instances
//! ```
// Integration-test binary: `clippy.toml`'s allow-*-in-tests reaches `#[test]`
// functions but not the fixture helpers they call, and a panic in setup *is*
// this suite failing (RSK-014 (3) / TASK-140).
#![allow(clippy::expect_used, clippy::unwrap_used)]

use axum::http::StatusCode;
use serde_json::json;

mod common;
use common::{Fixture, fixture, name, send};

/// 계열 → 릴리즈 → **OS 빌드** 한 줄을 직접 심고, 설치본이 가리킬 **아티팩트 id** 를
/// 돌려준다(0031 · TASK-160 §D2).
///
/// 업로드 경로는 multipart + Ed25519 서명이라 `ota.rs` 소관이고, 이 스위트가 보려는
/// 것은 그 위에 서는 3층이다 — `lifecycle.rs` 가 맵·월드팩을 직접 심는 것과 같은 관용구.
async fn seed_release(fx: &Fixture, version: &str) -> uuid::Uuid {
    let package_id: uuid::Uuid = sqlx::query_scalar(
        "INSERT INTO sw_packages (name, target_device_type) VALUES ($1, 'server') RETURNING id",
    )
    .bind(name("rel"))
    .fetch_one(&fx.pool)
    .await
    .expect("seed package");

    let release_id: uuid::Uuid = sqlx::query_scalar(
        "INSERT INTO sw_releases (package_id, version) VALUES ($1, $2) RETURNING id",
    )
    .bind(package_id)
    .bind(version)
    .fetch_one(&fx.pool)
    .await
    .expect("seed release");

    sqlx::query_scalar(
        "INSERT INTO sw_release_artifacts
            (release_id, os, package_hash, signature, storage_path)
         VALUES ($1, 'linux', $2, 'sig', '/dev/null')
         RETURNING id",
    )
    .bind(release_id)
    // `package_hash` 는 UNIQUE 라 스위트가 여러 빌드를 심을 때 충돌하면 안 된다.
    .bind(uuid::Uuid::new_v4().simple().to_string())
    .fetch_one(&fx.pool)
    .await
    .expect("seed artifact")
}

async fn seed_org(fx: &Fixture) -> String {
    let (status, org) = send(
        &fx.app,
        "POST",
        "/api/v1/organizations",
        Some(json!({ "name": name("org"), "code": format!("SWI-{}", &uuid::Uuid::new_v4().to_string()[..8]) })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body = {org}");
    org["id"].as_str().expect("org id").to_owned()
}

/// 목록 한 행이 *조직 × 모델 × 버전* 을 스스로 말한다 — 뷰가 하는 일 전부.
#[tokio::test]
async fn list_row_carries_org_model_version() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };

    let artifact_id = seed_release(&fx, "1.0.0").await;
    let org_id = seed_org(&fx).await;
    let host = name("host");

    let (status, created) = send(
        &fx.app,
        "POST",
        "/api/v1/sw-instances",
        Some(json!({
            "artifact_id": artifact_id,
            "organization_id": org_id,
            "host_name": host,
            "host_address": "10.0.0.9:7000",
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body = {created}");
    let id = created["id"].as_str().expect("id").to_owned();

    // 등록은 사람이 하고 상태는 agent 가 말해 주는데 아직 agent 가 없다 — 그래서
    // 기본값이 `Unknown` 이다. 아무도 안 본 것을 `Running` 이라 적지 않는다.
    assert_eq!(created["source"], "Manual");
    assert_eq!(created["state"], "Unknown");

    let (status, got) = send(&fx.app, "GET", &format!("/api/v1/sw-instances/{id}"), None).await;
    assert_eq!(status, StatusCode::OK);
    // 3층 조인 — 이 셋이 없으면 목록 화면이 릴리즈를 따로 조회해야 한다.
    assert_eq!(got["release_version"], "1.0.0");
    assert_eq!(got["target_device_type"], "server");
    assert!(
        got["package_name"].as_str().is_some_and(|n| !n.is_empty()),
        "계열 이름이 실려 와야 한다: {got}"
    );
    assert!(
        got["organization_name"].as_str().is_some(),
        "조직 이름이 실려 와야 한다: {got}"
    );

    // 조직 필터 — 조직 라벨의 용도가 이것이다(ADR-030: 필터는 사용자가 거는 것).
    let (status, page) = send(
        &fx.app,
        "GET",
        &format!("/api/v1/sw-instances?filter[organization_id]={org_id}"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(page["total"], 1, "body = {page}");
    assert_eq!(page["items"][0]["id"], id);
}

/// 같은 호스트에 같은 릴리즈가 두 번 설치될 수는 없다. 버전이 다르면 다른 릴리즈이므로
/// 이 제약은 업그레이드를 막지 않는다 — 업그레이드는 행의 `artifact_id` 를 옮기는 일이다.
#[tokio::test]
async fn same_host_same_release_rejected_but_upgrade_allowed() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };

    let v1 = seed_release(&fx, "1.0.0").await;
    let v2 = seed_release(&fx, "2.0.0").await;
    let host = name("host");

    let body = |release: uuid::Uuid| json!({ "artifact_id": release, "host_name": host });

    let (status, created) = send(&fx.app, "POST", "/api/v1/sw-instances", Some(body(v1))).await;
    assert_eq!(status, StatusCode::CREATED, "body = {created}");
    let id = created["id"].as_str().expect("id").to_owned();

    let (status, dup) = send(&fx.app, "POST", "/api/v1/sw-instances", Some(body(v1))).await;
    assert_eq!(status, StatusCode::CONFLICT, "body = {dup}");

    // 양성 대조 — 제약이 *같은 릴리즈*만 막는지 확인한다. 다른 버전이 같은 호스트에
    // 서는 것까지 막혔다면 업그레이드 경로가 없는 셈이고, 그건 제약이 과한 것이다.
    let (status, other) = send(&fx.app, "POST", "/api/v1/sw-instances", Some(body(v2))).await;
    assert_eq!(status, StatusCode::CREATED, "body = {other}");

    // 그리고 업그레이드 본체 — 기존 행의 릴리즈를 옮긴다.
    let (status, got) = send(&fx.app, "GET", &format!("/api/v1/sw-instances/{id}"), None).await;
    assert_eq!(status, StatusCode::OK);
    let (status, moved) = send(
        &fx.app,
        "PUT",
        &format!("/api/v1/sw-instances/{id}"),
        Some(json!({ "artifact_id": v2, "host_name": got["host_name"], "state": "Running" })),
    )
    .await;
    // v2 는 방금 다른 행이 같은 호스트에 세웠으므로 유일 제약이 옳게 막는다.
    assert_eq!(status, StatusCode::CONFLICT, "body = {moved}");
}

/// CHECK 제약에 닿기 전에 고를 값을 돌려준다 — 호출자가 제약 이름 대신 어휘를 본다.
#[tokio::test]
async fn vocabulary_is_validated_before_the_constraint() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };

    let artifact_id = seed_release(&fx, "1.0.0").await;

    for (field, bad) in [("state", "Alive"), ("source", "Magic")] {
        let mut body = json!({ "artifact_id": artifact_id, "host_name": name("host") });
        body[field] = json!(bad);
        let (status, err) = send(&fx.app, "POST", "/api/v1/sw-instances", Some(body)).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "body = {err}");
        let detail = err.to_string();
        assert!(detail.contains(field), "어휘를 돌려줘야 한다: {detail}");
    }

    let (status, err) = send(
        &fx.app,
        "POST",
        "/api/v1/sw-instances",
        Some(json!({ "artifact_id": artifact_id, "host_name": "   " })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "body = {err}");
}

/// 조직 삭제 가드가 설치본을 실제로 세는가 — **양성 대조 포함**.
///
/// 참조 표에 행 하나를 더하는 일은 조용히 빠뜨리기 쉽고, 빠지면 *"아무것도 참조하지
/// 않습니다"* 라고 말하는 화면 뒤에서 데이터가 지워진다. 그래서 막히는 것과
/// **치우면 풀리는 것**을 함께 본다 — 앞만 보면 항상 막히는 버그와 구별되지 않는다.
#[tokio::test]
async fn organization_delete_guard_counts_instances() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };

    let artifact_id = seed_release(&fx, "1.0.0").await;
    let org_id = seed_org(&fx).await;

    let (status, created) = send(
        &fx.app,
        "POST",
        "/api/v1/sw-instances",
        Some(json!({
            "artifact_id": artifact_id,
            "organization_id": org_id,
            "host_name": name("host"),
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body = {created}");
    let instance_id = created["id"].as_str().expect("id").to_owned();

    // 통계 카드가 읽는 자리 — 9번째 항목이 여기 서야 화면에 칸이 생긴다.
    let (status, refs) = send(
        &fx.app,
        "GET",
        &format!("/api/v1/organizations/{org_id}/references"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let counts = refs["counts"].as_array().expect("counts");
    let sw = counts
        .iter()
        .find(|c| c["entity"] == "sw_instances")
        .unwrap_or_else(|| panic!("sw_instances 행이 없다: {refs}"));
    assert_eq!(sw["count"], 1);

    let (status, blocked) = send(
        &fx.app,
        "DELETE",
        &format!("/api/v1/organizations/{org_id}"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "body = {blocked}");
    assert!(
        blocked.to_string().contains("sw_instances"),
        "무엇이 막는지 말해야 한다: {blocked}"
    );

    // 양성 대조 — 설치본을 치우면 같은 삭제가 통과한다.
    let (status, _) = send(
        &fx.app,
        "DELETE",
        &format!("/api/v1/sw-instances/{instance_id}"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);

    let (status, freed) = send(
        &fx.app,
        "DELETE",
        &format!("/api/v1/organizations/{org_id}"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT, "body = {freed:?}");
}

/// 살아 있는 설치본이 물고 있는 릴리즈는 지울 수 없다 — 지우면 *"무엇이 도는지"* 가
/// 증발한다. 회수는 설치본을 먼저 지우는 순서로만 성립한다.
#[tokio::test]
async fn release_with_live_instance_cannot_be_deleted() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };

    let artifact_id = seed_release(&fx, "1.0.0").await;
    let (status, created) = send(
        &fx.app,
        "POST",
        "/api/v1/sw-instances",
        Some(json!({ "artifact_id": artifact_id, "host_name": name("host") })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body = {created}");

    let result: Result<_, sqlx::Error> =
        sqlx::query("DELETE FROM sw_release_artifacts WHERE id = $1")
            .bind(artifact_id)
            .execute(&fx.pool)
            .await;
    let err = result.expect_err("설치본이 물고 있는 빌드 삭제는 막혀야 한다");
    assert_eq!(
        err.as_database_error()
            .and_then(sqlx::error::DatabaseError::code)
            .as_deref(),
        Some("23503"),
        "foreign key 위반이어야 한다: {err}"
    );
}

/// 로봇 모델·개체를 하나씩 심는다 — 결속 시험의 상대편.
async fn seed_robot(fx: &Fixture) -> (uuid::Uuid, String) {
    let model_id: uuid::Uuid = sqlx::query_scalar(
        "INSERT INTO robot_models (name, robot_type) VALUES ($1, 'amr') RETURNING id",
    )
    .bind(name("model"))
    .fetch_one(&fx.pool)
    .await
    .expect("seed model");

    let serial = name("sn");
    let robot_id: uuid::Uuid = sqlx::query_scalar(
        "INSERT INTO robot_instances (model_id, serial_number) VALUES ($1, $2) RETURNING id",
    )
    .bind(model_id)
    .bind(&serial)
    .fetch_one(&fx.pool)
    .await
    .expect("seed robot");
    (robot_id, serial)
}

/// B46-B — 강제 종료는 **Developer 전용**이고 **개체 결속분을 지킨다**: 로봇·설비에
/// 매인 프로세스는 관제-안전 질의 없이 강제로 죽일 수 없다. 비결속(호스트) 프로세스만
/// 결속 게이트를 지나 agent 에 닿고 — 죽은 주소의 실패가 곧 *"게이트를 통과했다"* 의
/// 증거다(`sw_update_install` 의 양성 대조와 같은 관용구).
#[tokio::test]
async fn force_stop_is_developer_only_and_spares_machine_bound_instances() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let dev = common::developer_token().await;
    // 아무도 안 듣는 포트 — 붙기가 반드시 실패한다. 그 실패가 *"결속 게이트를
    // 지나 connect 까지 왔다"* 를 증명한다.
    let dead_addr = "127.0.0.1:59";

    // ── 로봇에 결속된 설치본(그 로봇의 호스트 agent 를 겸한다) ──
    let bound_artifact = seed_release(&fx, "1.0.0").await;
    let (robot_id, _serial) = seed_robot(&fx).await;
    let bound_id: uuid::Uuid = sqlx::query_scalar(
        "INSERT INTO sw_instances
            (artifact_id, host_name, host_address, host_kind, robot_instance_id, agent_id, state)
         VALUES ($1, $2, $3, 'Robot', $4, $5, 'Unresponsive') RETURNING id",
    )
    .bind(bound_artifact)
    .bind(name("robot-host"))
    .bind(dead_addr)
    .bind(robot_id)
    .bind(name("agt"))
    .fetch_one(&fx.pool)
    .await
    .expect("seed robot-bound host agent");

    // Developer 지만 로봇에 매여 있다 → agent 에 닿기도 전에 거절된다.
    let reply = common::request(
        &fx.app,
        "POST",
        &format!("/api/v1/sw-instances/{bound_id}/force-stop"),
        None,
        common::Opts {
            token: Some(&dev),
            ..common::Opts::default()
        },
    )
    .await;
    assert_eq!(reply.status, StatusCode::CONFLICT, "body = {}", reply.body);
    assert!(
        reply.body["error"]
            .as_str()
            .unwrap_or_default()
            .contains("bound to a robot"),
        "거절이 안전 경계를 이름으로 밝혀야 한다: {}",
        reply.body
    );

    // ── 개체에 매이지 않은 호스트 프로세스(server) — 죽은 agent 주소 ──
    let free_artifact = seed_release(&fx, "2.0.0").await;
    let free_id: uuid::Uuid = sqlx::query_scalar(
        "INSERT INTO sw_instances
            (artifact_id, host_name, host_address, host_kind, agent_id, state)
         VALUES ($1, $2, $3, 'Server', $4, 'Unresponsive') RETURNING id",
    )
    .bind(free_artifact)
    .bind(name("server-host"))
    .bind(dead_addr)
    .bind(name("agt"))
    .fetch_one(&fx.pool)
    .await
    .expect("seed unbound host agent");

    // Developer + 비결속 → 결속 게이트를 지나 agent 에 닿고, 죽은 주소가 실패시킨다.
    let reply = common::request(
        &fx.app,
        "POST",
        &format!("/api/v1/sw-instances/{free_id}/force-stop"),
        None,
        common::Opts {
            token: Some(&dev),
            ..common::Opts::default()
        },
    )
    .await;
    assert_eq!(reply.status, StatusCode::CONFLICT, "body = {}", reply.body);
    assert!(
        reply.body["error"]
            .as_str()
            .unwrap_or_default()
            .contains("did not answer"),
        "비결속 설치본은 connect 까지 닿는다(결속 게이트 통과): {}",
        reply.body
    );

    // ── 게이트는 Developer 전용이다: Administrator 는 거절된다(사다리 맨 위 칸). ──
    let admin = common::auth_token().await;
    let reply = common::request(
        &fx.app,
        "POST",
        &format!("/api/v1/sw-instances/{free_id}/force-stop"),
        None,
        common::Opts {
            token: Some(&admin),
            ..common::Opts::default()
        },
    )
    .await;
    assert_eq!(
        reply.status,
        StatusCode::FORBIDDEN,
        "Administrator 는 강제 종료를 못 한다: {}",
        reply.body
    );
}

/// **결속이 붙으면 「어느 기계인가」에 답이 생긴다** (TASK-065 §결정 1).
///
/// 목록이 시리얼을 실어 오는 것이 요점 — 사람이 고르는 것은 UUID 가 아니다.
#[tokio::test]
async fn an_instance_bound_to_a_robot_says_which_machine_it_is() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };

    let artifact_id = seed_release(&fx, "1.0.0").await;
    let (robot_id, serial) = seed_robot(&fx).await;
    let host = name("host");

    let (status, created) = send(
        &fx.app,
        "POST",
        "/api/v1/sw-instances",
        Some(json!({
            "artifact_id": artifact_id,
            "host_name": host,
            "host_kind": "Robot",
            "robot_instance_id": robot_id,
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body = {created}");

    let (status, listed) = send(
        &fx.app,
        "GET",
        &format!("/api/v1/sw-instances?filter[robot_instance_id]={robot_id}"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body = {listed}");
    let row = &listed["items"][0];
    assert_eq!(row["host_name"], host);
    assert_eq!(
        row["robot_serial_number"], serial,
        "the list has to name the machine, not just its id: {listed}"
    );
    assert!(row["equipment_name"].is_null());

    // **시리얼로도 찾을 수 있어야 한다** (Master #145). 로봇 200대 현장에서 인스턴스는
    // 400+ 이고 호스트 이름은 *"110번 로봇"* 과 이어지지 않는다 — id 로만 걸 수 있으면
    // 사람이 IP 를 눈으로 대조하게 된다. 부분 문자열로도 걸려야 한다: 사람이 치는 것은
    // 전체 시리얼이 아니라 번호다.
    let fragment = &serial[serial.len() - 4..];
    let (status, searched) = send(
        &fx.app,
        "GET",
        &format!("/api/v1/sw-instances?filter[robot_serial_number]={fragment}"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body = {searched}");
    assert!(
        searched["items"]
            .as_array()
            .expect("items")
            .iter()
            .any(|r| r["host_name"] == host.as_str()),
        "searching by a serial fragment has to find the install: {searched}"
    );
}

/// **결속은 분류를 따른다** (0032). 어긋나면 둘 중 하나가 거짓인데 어느 쪽인지 알 방법이
/// 없으므로, 두 칸이 서로를 지킨다. 반대 방향은 강제하지 않는다 — 분류만 정하고 어느
/// 개체인지는 나중에 붙어도 된다(그 로봇이 아직 기준정보에 없을 수 있다).
#[tokio::test]
async fn binding_requires_the_matching_host_kind() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let artifact_id = seed_release(&fx, "1.0.0").await;
    let (robot_id, _serial) = seed_robot(&fx).await;

    // 로봇을 물렸는데 분류가 `Server` — 거절.
    let (status, body) = send(
        &fx.app,
        "POST",
        "/api/v1/sw-instances",
        Some(json!({
            "artifact_id": artifact_id,
            "host_name": name("host"),
            "host_kind": "Server",
            "robot_instance_id": robot_id,
        })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "body = {body}");

    // 분류를 안 적어도 거절 — 결속이 있는데 그것이 무엇인지 원장이 모른다.
    let (status, body) = send(
        &fx.app,
        "POST",
        "/api/v1/sw-instances",
        Some(json!({
            "artifact_id": artifact_id,
            "host_name": name("host"),
            "robot_instance_id": robot_id,
        })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "body = {body}");

    // 맞춰 주면 통과.
    let (status, created) = send(
        &fx.app,
        "POST",
        "/api/v1/sw-instances",
        Some(json!({
            "artifact_id": artifact_id,
            "host_name": name("host"),
            "host_kind": "Robot",
            "robot_instance_id": robot_id,
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body = {created}");

    // **양성 대조** — 분류만 있고 결속이 없는 것은 정상이다. 그 로봇이 아직 원장에
    // 없을 수 있고, 분류는 승인 때 정해지지만 결속은 나중에 붙는다.
    let (status, later) = send(
        &fx.app,
        "POST",
        "/api/v1/sw-instances",
        Some(json!({
            "artifact_id": artifact_id,
            "host_name": name("host"),
            "host_kind": "Robot",
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body = {later}");

    // 어휘 밖의 값은 CHECK 에 닿기 전에 고를 값을 돌려준다.
    let (status, body) = send(
        &fx.app,
        "POST",
        "/api/v1/sw-instances",
        Some(json!({
            "artifact_id": artifact_id,
            "host_name": name("host"),
            "host_kind": "robot",
        })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "body = {body}");
}

/// **한 설치본은 최대 한 대를 든다.** 둘 다 주면 DB CHECK 에 닿기 전에 사유를 돌려준다.
#[tokio::test]
async fn an_instance_cannot_be_two_machines_at_once() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };

    let artifact_id = seed_release(&fx, "1.0.0").await;
    let (robot_id, _) = seed_robot(&fx).await;
    let equipment_id: uuid::Uuid = sqlx::query_scalar(
        "INSERT INTO equipments (name, type_id)
         VALUES ($1, (SELECT id FROM equipment_types WHERE is_system AND kind = 'Conveyor'))
         RETURNING id",
    )
    .bind(name("equip"))
    .fetch_one(&fx.pool)
    .await
    .expect("seed equipment");

    let (status, body) = send(
        &fx.app,
        "POST",
        "/api/v1/sw-instances",
        Some(json!({
            "artifact_id": artifact_id,
            "host_name": name("host"),
            "robot_instance_id": robot_id,
            "equipment_id": equipment_id,
        })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "body = {body}");
    assert!(
        body["error"]
            .as_str()
            .unwrap_or_default()
            .contains("one machine"),
        "the reason has to say what to do: {body}"
    );
}

/// 결속된 로봇은 **지워지지 않는다** — 그 소프트웨어가 어디 깔렸는지가 증발한다.
#[tokio::test]
async fn a_robot_with_installed_software_cannot_be_deleted() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };

    let artifact_id = seed_release(&fx, "1.0.0").await;
    let (robot_id, _) = seed_robot(&fx).await;
    let (status, created) = send(
        &fx.app,
        "POST",
        "/api/v1/sw-instances",
        Some(json!({
            "artifact_id": artifact_id,
            "host_name": name("host"),
            "host_kind": "Robot",
            "robot_instance_id": robot_id,
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body = {created}");

    let result: Result<_, sqlx::Error> = sqlx::query("DELETE FROM robot_instances WHERE id = $1")
        .bind(robot_id)
        .execute(&fx.pool)
        .await;
    let err = result.expect_err("결속된 로봇 삭제는 막혀야 한다");
    assert_eq!(
        err.as_database_error()
            .and_then(sqlx::error::DatabaseError::code)
            .as_deref(),
        Some("23503"),
        "foreign key 위반이어야 한다: {err}"
    );

    // 양성 대조 — 설치본을 치우면 풀린다.
    sqlx::query("DELETE FROM sw_instances WHERE robot_instance_id = $1")
        .bind(robot_id)
        .execute(&fx.pool)
        .await
        .expect("clear the binding");
    sqlx::query("DELETE FROM robot_instances WHERE id = $1")
        .bind(robot_id)
        .execute(&fx.pool)
        .await
        .expect("the robot is deletable once nothing is installed on it");
}

/// **조직은 호스트당 한 번이다** (ADR-030 Amendment 1) — 감독자 행이 들고, 같은
/// 호스트의 다른 설치본은 상속한다. 그리고 상속받는 행이 자기 조직을 들면 거절된다.
#[tokio::test]
async fn an_instance_inherits_its_organization_from_the_host_agent() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };

    let agent_artifact = seed_release(&fx, "9.1.0").await;
    let other_artifact = seed_release(&fx, "9.2.0").await;
    let org_id = seed_org(&fx).await;
    let host = name("host");

    // 감독자 행 — 조직을 **직접** 든다.
    let (status, agent_row) = send(
        &fx.app,
        "POST",
        "/api/v1/sw-instances",
        Some(json!({
            "artifact_id": agent_artifact,
            "organization_id": org_id,
            "host_name": host,
            "host_kind": "Server",
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body = {agent_row}");
    let agent_instance_id = agent_row["id"].as_str().expect("id").to_owned();

    // 같은 호스트의 다른 설치본 — 조직 칸을 **비우고** 감독자를 가리킨다.
    let (status, child) = send(
        &fx.app,
        "POST",
        "/api/v1/sw-instances",
        Some(json!({
            "artifact_id": other_artifact,
            "host_name": host,
            "host_kind": "Server",
            "agent_instance_id": agent_instance_id,
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body = {child}");
    assert!(
        child["organization_id"].is_null(),
        "기반 행은 자기 칸이 비어 있어야 한다: {child}"
    );
    let child_id = child["id"].as_str().expect("id").to_owned();

    // 목록(뷰)은 **실효값**을 말한다 — 그리고 상속이라고 밝힌다.
    let (status, listed) = send(
        &fx.app,
        "GET",
        &format!("/api/v1/sw-instances/{child_id}"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        listed["organization_id"].as_str(),
        Some(org_id.as_str()),
        "상속분이 감독자의 조직을 말해야 한다: {listed}"
    );
    assert_eq!(listed["organization_inherited"], true, "{listed}");

    // 조직 필터가 상속분까지 데려온다 — *"A고객사에서 도는 소프트웨어"* 가 이것이다.
    let (status, page) = send(
        &fx.app,
        "GET",
        &format!("/api/v1/sw-instances?filter[organization_id]={org_id}"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let ids: Vec<&str> = page["items"]
        .as_array()
        .expect("items")
        .iter()
        .filter_map(|row| row["id"].as_str())
        .collect();
    assert!(
        ids.contains(&child_id.as_str()),
        "상속분이 조직 필터에 나와야 한다: {page}"
    );

    // 양성 대조 — 두 곳에 적으려 하면 거절된다.
    let (status, refused) = send(
        &fx.app,
        "POST",
        "/api/v1/sw-instances",
        Some(json!({
            "artifact_id": seed_release(&fx, "9.3.0").await,
            "organization_id": org_id,
            "host_name": host,
            "host_kind": "Server",
            "agent_instance_id": agent_instance_id,
        })),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "상속받는 행이 자기 조직을 들면 안 된다: {refused}"
    );
}

/// **감독자를 지우려면 그 호스트의 설치본을 먼저 치운다** — 순서가 반대면 남은
/// 설치본이 조직을 잃는다.
#[tokio::test]
async fn the_host_agent_cannot_be_removed_while_software_still_points_at_it() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };

    let agent_artifact = seed_release(&fx, "8.1.0").await;
    let other_artifact = seed_release(&fx, "8.2.0").await;
    let host = name("host");

    let (_, agent_row) = send(
        &fx.app,
        "POST",
        "/api/v1/sw-instances",
        Some(json!({ "artifact_id": agent_artifact, "host_name": host })),
    )
    .await;
    let agent_instance_id = agent_row["id"].as_str().expect("id").to_owned();

    let (_, child) = send(
        &fx.app,
        "POST",
        "/api/v1/sw-instances",
        Some(json!({
            "artifact_id": other_artifact,
            "host_name": host,
            "agent_instance_id": agent_instance_id,
        })),
    )
    .await;
    let child_id = child["id"].as_str().expect("id").to_owned();

    let agent_uuid: uuid::Uuid = agent_instance_id.parse().expect("uuid");
    let result: Result<_, sqlx::Error> = sqlx::query("DELETE FROM sw_instances WHERE id = $1")
        .bind(agent_uuid)
        .execute(&fx.pool)
        .await;
    let err = result.expect_err("감독자 삭제는 막혀야 한다");
    assert_eq!(
        err.as_database_error()
            .and_then(sqlx::error::DatabaseError::code)
            .as_deref(),
        Some("23503"),
        "foreign key 위반이어야 한다: {err}"
    );

    // 양성 대조 — 딸린 설치본을 치우면 풀린다.
    let child_uuid: uuid::Uuid = child_id.parse().expect("uuid");
    sqlx::query("DELETE FROM sw_instances WHERE id = $1")
        .bind(child_uuid)
        .execute(&fx.pool)
        .await
        .expect("clear the dependant");
    sqlx::query("DELETE FROM sw_instances WHERE id = $1")
        .bind(agent_uuid)
        .execute(&fx.pool)
        .await
        .expect("the agent row is removable once nothing points at it");
}

/// **매이지 않은 설치본은 조작할 수 없다** (TASK-160 슬라이스 1).
///
/// 원격은 agent 를 통해서만 존재하므로(ADR-046) 이것은 결함이 아니라 그 설치본의
/// 사실이다 — 브로드캐스트가 안 닿는 현장의 수동 등록분이 정확히 이 상태다.
#[tokio::test]
async fn an_instance_with_no_host_agent_cannot_be_operated() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };

    let artifact_id = seed_release(&fx, "7.0.0").await;
    let (_, created) = send(
        &fx.app,
        "POST",
        "/api/v1/sw-instances",
        Some(json!({ "artifact_id": artifact_id, "host_name": name("host") })),
    )
    .await;
    let id = created["id"].as_str().expect("id").to_owned();

    for (path, body) in [
        (format!("/api/v1/sw-instances/{id}/observe"), None),
        (
            format!("/api/v1/sw-instances/{id}/control"),
            Some(json!({ "verb": "Stop" })),
        ),
        (
            format!("/api/v1/sw-instances/{id}/install"),
            Some(json!({ "package_id": uuid::Uuid::new_v4(), "version": "1.0.0" })),
        ),
    ] {
        let (status, refused) = send(&fx.app, "POST", &path, body).await;
        assert_eq!(
            status,
            StatusCode::CONFLICT,
            "매이지 않은 설치본은 409 여야 한다 ({path}): {refused}"
        );
    }

    // 없는 설치본은 **404** 다 — 409 로 답하면 *"있는데 못 한다"* 로 읽힌다.
    let (status, _) = send(
        &fx.app,
        "POST",
        &format!("/api/v1/sw-instances/{}/observe", uuid::Uuid::new_v4()),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // 모르는 verb 는 **어휘를 돌려준다** — 게이트에 닿기 전에 걸린다.
    let (status, err) = send(
        &fx.app,
        "POST",
        &format!("/api/v1/sw-instances/{id}/control"),
        Some(json!({ "verb": "Obliterate" })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "body = {err}");
    assert!(
        err.to_string().contains("Start"),
        "고를 값을 말해 줘야 한다: {err}"
    );
}

/// **닿지 않는 agent 는 그 호스트 전체를 `Unreachable` 로 적는다.**
///
/// 옛 상태를 그대로 두면 화면은 *"실행 중"* 이라 말하는데 확인할 방법은 없는 상태가
/// 된다. 그리고 그 판정이 **상속받는 행까지** 간다 — 같은 호스트이므로.
#[tokio::test]
async fn an_agent_that_does_not_answer_marks_its_whole_host_unreachable() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };

    let agent_artifact = seed_release(&fx, "7.1.0").await;
    let other_artifact = seed_release(&fx, "7.2.0").await;
    let host = name("host");
    let agent_key = format!("agent-{}", uuid::Uuid::new_v4().simple());

    // 아무도 안 듣는 포트를 준다 — 이 스위트는 제어 표면을 띄우지 않는다.
    let agent_row: uuid::Uuid = sqlx::query_scalar(
        "INSERT INTO sw_instances (artifact_id, host_name, host_address, agent_id, state)
         VALUES ($1, $2, '127.0.0.1:1', $3, 'Running') RETURNING id",
    )
    .bind(agent_artifact)
    .bind(&host)
    .bind(&agent_key)
    .fetch_one(&fx.pool)
    .await
    .expect("seed agent row");

    let child: uuid::Uuid = sqlx::query_scalar(
        "INSERT INTO sw_instances (artifact_id, host_name, agent_instance_id, state)
         VALUES ($1, $2, $3, 'Running') RETURNING id",
    )
    .bind(other_artifact)
    .bind(&host)
    .bind(agent_row)
    .fetch_one(&fx.pool)
    .await
    .expect("seed supervised row");

    // 상속받는 행으로 물어도 **그 호스트의 agent** 에게 간다.
    let (status, observed) = send(
        &fx.app,
        "POST",
        &format!("/api/v1/sw-instances/{child}/observe"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "질의는 성공한다: {observed}");
    assert_eq!(
        observed["state"], "Unreachable",
        "닿지 않았다는 사실이 적혀야 한다: {observed}"
    );

    let agent_state: String = sqlx::query_scalar("SELECT state FROM sw_instances WHERE id = $1")
        .bind(agent_row)
        .fetch_one(&fx.pool)
        .await
        .expect("read back");
    assert_eq!(
        agent_state, "Unreachable",
        "감독자 행도 함께 내려가야 한다 — 같은 호스트다"
    );

    // 조작은 **409** 다. 질의와 달리 아무것도 요청되지 않았다.
    let (status, refused) = send(
        &fx.app,
        "POST",
        &format!("/api/v1/sw-instances/{child}/control"),
        Some(json!({ "verb": "Start" })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "body = {refused}");
    assert!(
        refused.to_string().contains("nothing was requested"),
        "요청조차 못 갔다는 것을 말해야 한다: {refused}"
    );
}

/// **설치를 가르는 것은 호스트 OS 하나다** (TASK-160 §D3, 슬라이스 2).
///
/// 화면은 계열과 버전만 고른다 — OS 는 원장이 든다. 그 버전이 이 호스트의 OS 로
/// 빌드되지 않았으면 **고를 것이 없고**, 사유가 OS 를 말해야 운영자가 *"Linux
/// 빌드를 올려야겠구나"* 를 안다.
///
/// 이 판정은 **agent 에 붙기 전에** 난다 — 그래서 제어 표면 없이 검증된다.
#[tokio::test]
async fn installing_a_version_with_no_build_for_this_host_os_is_refused_by_os() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };

    // 호스트에 깔린 감독자는 **linux** 빌드다 — `seed_release` 가 linux 를 심는다.
    let agent_artifact = seed_release(&fx, "8.0.0").await;
    let host = name("host");
    let agent_key = format!("agent-{}", uuid::Uuid::new_v4().simple());
    let agent_row: uuid::Uuid = sqlx::query_scalar(
        "INSERT INTO sw_instances (artifact_id, host_name, host_address, agent_id, state)
         VALUES ($1, $2, '127.0.0.1:1', $3, 'Running') RETURNING id",
    )
    .bind(agent_artifact)
    .bind(&host)
    .bind(&agent_key)
    .fetch_one(&fx.pool)
    .await
    .expect("seed agent row");

    // 깔려는 계열은 **windows 빌드만** 들고 있다.
    let package_id: uuid::Uuid = sqlx::query_scalar(
        "INSERT INTO sw_packages (name, target_device_type) VALUES ($1, 'server') RETURNING id",
    )
    .bind(name("winonly"))
    .fetch_one(&fx.pool)
    .await
    .expect("seed package");
    let release_id: uuid::Uuid = sqlx::query_scalar(
        "INSERT INTO sw_releases (package_id, version) VALUES ($1, '3.1.0') RETURNING id",
    )
    .bind(package_id)
    .fetch_one(&fx.pool)
    .await
    .expect("seed release");
    sqlx::query(
        "INSERT INTO sw_release_artifacts (release_id, os, package_hash, signature, storage_path)
         VALUES ($1, 'windows', $2, 'sig', '/dev/null')",
    )
    .bind(release_id)
    .bind(uuid::Uuid::new_v4().simple().to_string())
    .execute(&fx.pool)
    .await
    .expect("seed windows-only artifact");

    let (status, refused) = send(
        &fx.app,
        "POST",
        &format!("/api/v1/sw-instances/{agent_row}/install"),
        Some(json!({ "package_id": package_id, "version": "3.1.0" })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "body = {refused}");
    assert!(
        refused.to_string().contains("linux"),
        "어느 OS 빌드가 없는지를 말해야 한다: {refused}"
    );

    // **양성 대조** — 같은 버전에 linux 빌드를 얹으면 OS 관문은 통과하고, 그 다음
    // 관문(닿지 않는 agent)에서 걸린다. 두 사유가 갈리는 것이 요점이다.
    sqlx::query(
        "INSERT INTO sw_release_artifacts (release_id, os, package_hash, signature, storage_path)
         VALUES ($1, 'linux', $2, 'sig', '/dev/null')",
    )
    .bind(release_id)
    .bind(uuid::Uuid::new_v4().simple().to_string())
    .execute(&fx.pool)
    .await
    .expect("seed linux artifact");

    let (status, refused) = send(
        &fx.app,
        "POST",
        &format!("/api/v1/sw-instances/{agent_row}/install"),
        Some(json!({ "package_id": package_id, "version": "3.1.0" })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "body = {refused}");
    assert!(
        refused.to_string().contains("nothing was installed"),
        "이제는 OS 가 아니라 **닿지 않는다**가 사유여야 한다: {refused}"
    );
}
