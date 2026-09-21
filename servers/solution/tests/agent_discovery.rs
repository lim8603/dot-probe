//! agent 발견 → 후보 → 승인 → 원장 (TASK-064 슬라이스 ①).
//!
//! **진짜 agent 를 세운다.** 손으로 만든 응답자를 쓰면 우리 디코더가 우리 인코더와
//! 맞는다는 것만 증명되고, 두 크레이트가 갈라지는 순간을 못 잡는다.
//!
//! 스캔은 `127.0.0.1` 로 쏜다 — 브로드캐스트는 컨테이너·CI 에서 형상을 타서
//! *"기능이 아니라 망을 시험하는"* 테스트가 된다. 유니캐스트는 같은 코드 경로를
//! 지나면서 결정론적이다.
// Integration-test binary: `clippy.toml`'s allow-*-in-tests reaches `#[test]`
// functions but not the fixture helpers they call, and a panic in setup *is*
// this suite failing (RSK-014 (3) / TASK-140).
#![allow(clippy::expect_used, clippy::unwrap_used)]

use serde_json::json;
use tokio::net::UdpSocket;
use uuid::Uuid;

use probe_agent_server::identity::AgentIdentity;
use probe_agent_server::net::serve_discovery_on;

mod common;
use common::{Fixture, fixture, name, send};

/// 계열 → 릴리즈 → **이 호스트 OS 의 빌드** (0031). 승인은 `(릴리즈, 후보가 알린 OS)`
/// 로 빌드를 집으므로, OS 를 상수로 박으면 다른 OS 에서 도는 순간 죽는다 — 진짜 agent 가
/// `std::env::consts::OS` 를 알리기 때문이다.
async fn seed_release(fx: &Fixture) -> Uuid {
    let package_id: Uuid = sqlx::query_scalar(
        "INSERT INTO sw_packages (name, target_device_type) VALUES ($1, 'server') RETURNING id",
    )
    .bind(name("agent-rel"))
    .fetch_one(&fx.pool)
    .await
    .expect("seed package");

    let release_id: Uuid = sqlx::query_scalar(
        "INSERT INTO sw_releases (package_id, version) VALUES ($1, '1.0.0') RETURNING id",
    )
    .bind(package_id)
    .fetch_one(&fx.pool)
    .await
    .expect("seed release");

    sqlx::query(
        "INSERT INTO sw_release_artifacts
            (release_id, os, package_hash, signature, storage_path)
         VALUES ($1, $2, $3, 'sig', '/dev/null')",
    )
    .bind(release_id)
    .bind(std::env::consts::OS)
    .bind(Uuid::new_v4().simple().to_string())
    .execute(&fx.pool)
    .await
    .expect("seed artifact");

    release_id
}

/// 빈 포트에서 진짜 발견 응답자를 띄우고, 그 포트를 돌려준다.
async fn spawn_agent(host_name: &str) -> u16 {
    let socket = UdpSocket::bind("127.0.0.1:0").await.expect("bind agent");
    let port = socket.local_addr().expect("addr").port();
    let identity = AgentIdentity::new(Uuid::new_v4(), host_name.to_owned(), 47412);
    tokio::spawn(async move {
        let _ = serve_discovery_on(socket, identity).await;
    });
    port
}

async fn scan(fx: &Fixture, port: u16) -> serde_json::Value {
    let (status, body) = send(
        &fx.app,
        "POST",
        "/api/v1/agent-discovery/scan",
        // 루프백만 겨누고 mDNS 는 끈다 — 멀티캐스트 가입이 호스트 방화벽 프롬프트를
        // 부르고, 테스트 빌드마다 새 바이너리라 매번 묻는다(#209).
        Some(json!({ "targets": ["127.0.0.1"], "window_ms": 400, "port": port, "mdns": false })),
    )
    .await;
    assert_eq!(status, axum::http::StatusCode::OK, "scan: {body}");
    body
}

#[tokio::test]
async fn a_discovered_host_reaches_the_ledger_only_through_approval() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let host = name("host");
    let port = spawn_agent(&host).await;

    // ── 발견 ──
    let found = scan(&fx, port).await;
    let mine = found
        .as_array()
        .expect("array")
        .iter()
        .find(|c| c["host_name"] == host.as_str())
        .unwrap_or_else(|| panic!("agent did not answer the probe: {found}"));
    assert_eq!(mine["os"], std::env::consts::OS);
    assert_eq!(
        mine["host_address"], "127.0.0.1",
        "주소는 응답자가 주장한 값이 아니라 우리가 관측한 출처여야 한다"
    );
    assert_eq!(mine["already_registered"], false);
    let agent_id = mine["agent_id"].as_str().expect("agent_id").to_owned();

    // ── 후보는 원장이 아니다 (ADR-047 §3) ──
    let rows: i64 = sqlx::query_scalar("SELECT count(*) FROM sw_instances WHERE host_name = $1")
        .bind(&host)
        .fetch_one(&fx.pool)
        .await
        .expect("count");
    assert_eq!(rows, 0, "발견만으로 원장에 행이 서면 승인이 관문이 아니다");

    // ── 승인 ──
    let release_id = seed_release(&fx).await;
    let renamed = name("named-host");
    let (status, approved) = send(
        &fx.app,
        "POST",
        &format!("/api/v1/agent-discovery/candidates/{agent_id}/approve"),
        // **승인이 이름을 프리필로 받고 사람이 고친다** (Master #146). OS 호스트명은
        // 유일하지 않다 — 세팅 끝난 SSD 를 복제해 만든 기계들은 **같은 이름을 알린다**.
        // 그래서 갈라 주는 자리가 필요하고, 고쳐도 대조는 `agent_id` 라 안 깨진다.
        Some(json!({
            "release_id": release_id,
            "host_name": renamed,
            "host_kind": "Server",
        })),
    )
    .await;
    assert_eq!(
        status,
        axum::http::StatusCode::CREATED,
        "approve: {approved}"
    );

    let (source, state, address, kind): (String, String, Option<String>, Option<String>) =
        sqlx::query_as(
            "SELECT source, state, host_address, host_kind FROM sw_instances WHERE host_name = $1",
        )
        .bind(&renamed)
        .fetch_one(&fx.pool)
        .await
        .expect("the approved host is on the ledger under the name the approver gave it");
    assert_eq!(kind.as_deref(), Some("Server"));
    assert_eq!(source, "Discovered");
    // 제어 표면은 이 스위트가 띄우지 않았으므로 닿지 않는다 — 그래도 행은 선다.
    // 승인은 사람의 결정이고, 네트워크가 그것을 취소하지 않는다.
    assert_eq!(state, "Unreachable");
    assert_eq!(address.as_deref(), Some("127.0.0.1:47412"));

    // ── 두 번 승인하지 않게 표시된다 ──
    //
    // ⚠ **이름을 고쳤는데도 알아봐야 한다.** 원장은 `renamed` 를 들고 후보는 여전히 OS
    // 호스트명(`host`)을 알린다 — 이름으로 대조하면 같은 기계를 새것으로 보고 두 번
    // 승인시킨다. 열쇠가 `agent_id` 인 이유가 이 단언이다(0032).
    let again = scan(&fx, port).await;
    let seen = again
        .as_array()
        .expect("array")
        .iter()
        .find(|c| c["host_name"] == host.as_str())
        .expect("still answering");
    assert_eq!(
        seen["already_registered"], true,
        "같은 agent 는 이미 등록된 것으로 보여야 한다: {again}"
    );
}

#[tokio::test]
async fn an_unknown_candidate_cannot_be_approved() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let release_id = seed_release(&fx).await;
    let (status, _) = send(
        &fx.app,
        "POST",
        &format!(
            "/api/v1/agent-discovery/candidates/{}/approve",
            Uuid::new_v4()
        ),
        Some(json!({ "release_id": release_id })),
    )
    .await;
    assert_eq!(
        status,
        axum::http::StatusCode::NOT_FOUND,
        "스캔에서 본 적 없는 것을 승인하면 원장이 관측 없이 커진다"
    );
}

/// 이 스위트가 심은 릴리즈의 **이 호스트 OS 빌드** id.
async fn artifact_of(fx: &Fixture, release_id: Uuid) -> Uuid {
    sqlx::query_scalar("SELECT id FROM sw_release_artifacts WHERE release_id = $1 AND os = $2")
        .bind(release_id)
        .bind(std::env::consts::OS)
        .fetch_one(&fx.pool)
        .await
        .expect("the seeded build for this host's OS")
}

/// **정체를 잃은 호스트를 옛 행에 다시 잇는다** (TASK-167 ②).
///
/// `agent_id` 는 `<root>/agent-id` 파일이라 디스크를 갈면 사라지고 agent 는 새 id 를
/// 만든다. 재바인딩이 없으면 옛 행은 막다른 길이다 — 영영 `Unreachable` 이고, 딸린
/// 설치본은 그 행을 가리켜 조작이 함께 죽고, FK RESTRICT 라 지울 수도 없다.
#[tokio::test]
async fn a_host_that_lost_its_identity_can_be_bound_back_to_its_ledger_row() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };

    let release_id = seed_release(&fx).await;
    let artifact_id = artifact_of(&fx, release_id).await;
    let host = name("rebind-host");

    // 옛 행 — 정체를 잃기 전에 서 있던 감독자.
    let stale_id = format!("lost-{}", Uuid::new_v4().simple());
    let agent_row: Uuid = sqlx::query_scalar(
        "INSERT INTO sw_instances (artifact_id, host_name, host_address, agent_id, state)
         VALUES ($1, $2, '10.0.0.9:47412', $3, 'Unreachable') RETURNING id",
    )
    .bind(artifact_id)
    .bind(&host)
    .bind(&stale_id)
    .fetch_one(&fx.pool)
    .await
    .expect("seed the stale supervisor row");

    // 그 아래 딸린 설치본 — **손대지 않아도 함께 살아나야 한다.**
    //
    // 빌드는 감독자와 달라야 한다: `(host_name, artifact_id)` 가 유니크다 — 한
    // 호스트에 같은 빌드를 두 번 깔 수 없다. 실제 형상도 그렇다(agent + 그 위의 SW).
    let other_release = seed_release(&fx).await;
    let child_artifact = artifact_of(&fx, other_release).await;
    let child: Uuid = sqlx::query_scalar(
        "INSERT INTO sw_instances (artifact_id, host_name, agent_instance_id, state)
         VALUES ($1, $2, $3, 'Unreachable') RETURNING id",
    )
    .bind(child_artifact)
    .bind(&host)
    .bind(agent_row)
    .fetch_one(&fx.pool)
    .await
    .expect("seed the supervised row");

    // 같은 기계가 **새 정체로** 답한다.
    let port = spawn_agent(&host).await;
    let found = scan(&fx, port).await;
    // 스캔 결과는 **이 기계만** 들고 오지 않는다 — UDP 프로브와 mDNS 브라우즈를 합치고
    // `agent_id` 오름차순으로 세우므로, 같은 바이너리에서 나란히 도는 mDNS 광고 테스트의
    // 후보가 먼저 설 수 있다. 첫 항목을 집으면 **남의 에이전트에 원장 행을 묶는다**(CI 에서
    // 실제로 그렇게 됐다 — 링크-로컬 IPv6 주소가 원장에 실렸다). 이 파일의 다른 세 자리가
    // 쓰는 대로 내가 띄운 호스트 이름으로 고른다.
    let fresh_id = found
        .as_array()
        .expect("array")
        .iter()
        .find(|c| c["host_name"] == host.as_str())
        .unwrap_or_else(|| panic!("agent did not answer the probe: {found}"))["agent_id"]
        .as_str()
        .expect("agent_id")
        .to_owned();
    assert_ne!(fresh_id, stale_id, "새 기동은 새 id 를 만든다");

    // ── 감독자가 아닌 행에는 붙지 않는다 ──
    //
    // 상속받는 설치본에는 `agent_id` 자리가 없다(0032). 붙을 수 있는 척하면 요청은
    // 200 인데 아무 일도 안 일어난다.
    let (status, refused) = send(
        &fx.app,
        "POST",
        &format!("/api/v1/agent-discovery/candidates/{fresh_id}/rebind"),
        Some(json!({ "instance_id": child })),
    )
    .await;
    assert_eq!(status, axum::http::StatusCode::CONFLICT, "body = {refused}");
    assert!(
        refused.to_string().contains("not a host agent"),
        "왜 안 되는지를 말해야 한다: {refused}"
    );

    // ── 잇는다 ──
    let (status, bound) = send(
        &fx.app,
        "POST",
        &format!("/api/v1/agent-discovery/candidates/{fresh_id}/rebind"),
        Some(json!({ "instance_id": agent_row })),
    )
    .await;
    assert_eq!(status, axum::http::StatusCode::OK, "rebind: {bound}");

    let (now_id, address): (Option<String>, Option<String>) =
        sqlx::query_as("SELECT agent_id, host_address FROM sw_instances WHERE id = $1")
            .bind(agent_row)
            .fetch_one(&fx.pool)
            .await
            .expect("read back");
    assert_eq!(now_id.as_deref(), Some(fresh_id.as_str()));
    assert_eq!(
        address.as_deref(),
        Some("127.0.0.1:47412"),
        "관측된 주소로 함께 옮겨야 다시 말을 걸 수 있다"
    );

    // **딸린 설치본은 건드리지 않았는데 이어져 있다** — `agent_instance_id` 가
    // 행을 가리키지 정체를 가리키지 않기 때문이다. 이것이 재바인딩이 새 승인보다
    // 나은 이유 전부다.
    let still: Option<Uuid> =
        sqlx::query_scalar("SELECT agent_instance_id FROM sw_instances WHERE id = $1")
            .bind(child)
            .fetch_one(&fx.pool)
            .await
            .expect("read back");
    assert_eq!(still, Some(agent_row));

    // ── 같은 정체를 두 번 잇지 않는다 ──
    let (status, again) = send(
        &fx.app,
        "POST",
        &format!("/api/v1/agent-discovery/candidates/{fresh_id}/rebind"),
        Some(json!({ "instance_id": agent_row })),
    )
    .await;
    assert_eq!(status, axum::http::StatusCode::CONFLICT, "body = {again}");
    assert!(
        again.to_string().contains("nothing to rebind"),
        "이미 그 정체를 든 행이라는 것을 말해야 한다: {again}"
    );

    // 뒷정리 — 자식이 먼저다(FK RESTRICT).
    for id in [child, agent_row] {
        sqlx::query("DELETE FROM sw_instances WHERE id = $1")
            .bind(id)
            .execute(&fx.pool)
            .await
            .expect("cleanup");
    }
}

/// **OS 가 다르면 정체를 잃은 것이 아니라 다른 기계다** (TASK-167 ②).
///
/// 여기서 세우지 않으면 운영자가 엉뚱한 행을 되살리고, 원장은 설치된 빌드와 실제
/// 호스트가 어긋난 채 조용히 산다.
#[tokio::test]
async fn a_host_running_another_os_is_a_different_machine_not_a_lost_identity() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };

    // 이 호스트가 아닌 OS 의 빌드를 든 행 — 그 행에 지금 기계를 이으려 하면 거절된다.
    let other_os = if std::env::consts::OS == "windows" {
        "linux"
    } else {
        "windows"
    };
    let package_id: Uuid = sqlx::query_scalar(
        "INSERT INTO sw_packages (name, target_device_type) VALUES ($1, 'server') RETURNING id",
    )
    .bind(name("otheros"))
    .fetch_one(&fx.pool)
    .await
    .expect("seed package");
    let release_id: Uuid = sqlx::query_scalar(
        "INSERT INTO sw_releases (package_id, version) VALUES ($1, '1.0.0') RETURNING id",
    )
    .bind(package_id)
    .fetch_one(&fx.pool)
    .await
    .expect("seed release");
    let artifact_id: Uuid = sqlx::query_scalar(
        "INSERT INTO sw_release_artifacts (release_id, os, package_hash, signature, storage_path)
         VALUES ($1, $2, $3, 'sig', '/dev/null') RETURNING id",
    )
    .bind(release_id)
    .bind(other_os)
    .bind(Uuid::new_v4().simple().to_string())
    .fetch_one(&fx.pool)
    .await
    .expect("seed artifact");

    let host = name("otheros-host");
    let row: Uuid = sqlx::query_scalar(
        "INSERT INTO sw_instances (artifact_id, host_name, agent_id, state)
         VALUES ($1, $2, $3, 'Unreachable') RETURNING id",
    )
    .bind(artifact_id)
    .bind(&host)
    .bind(format!("lost-{}", Uuid::new_v4().simple()))
    .fetch_one(&fx.pool)
    .await
    .expect("seed row");

    let port = spawn_agent(&host).await;
    let found = scan(&fx, port).await;
    // 스캔 결과는 **이 기계만** 들고 오지 않는다 — UDP 프로브와 mDNS 브라우즈를 합치고
    // `agent_id` 오름차순으로 세우므로, 같은 바이너리에서 나란히 도는 mDNS 광고 테스트의
    // 후보가 먼저 설 수 있다. 첫 항목을 집으면 **남의 에이전트에 원장 행을 묶는다**(CI 에서
    // 실제로 그렇게 됐다 — 링크-로컬 IPv6 주소가 원장에 실렸다). 이 파일의 다른 세 자리가
    // 쓰는 대로 내가 띄운 호스트 이름으로 고른다.
    let fresh_id = found
        .as_array()
        .expect("array")
        .iter()
        .find(|c| c["host_name"] == host.as_str())
        .unwrap_or_else(|| panic!("agent did not answer the probe: {found}"))["agent_id"]
        .as_str()
        .expect("agent_id")
        .to_owned();

    let (status, refused) = send(
        &fx.app,
        "POST",
        &format!("/api/v1/agent-discovery/candidates/{fresh_id}/rebind"),
        Some(json!({ "instance_id": row })),
    )
    .await;
    assert_eq!(status, axum::http::StatusCode::CONFLICT, "body = {refused}");
    assert!(
        refused.to_string().contains("different machine"),
        "정체 분실과 다른 기계를 갈라 말해야 한다: {refused}"
    );

    sqlx::query("DELETE FROM sw_instances WHERE id = $1")
        .bind(row)
        .execute(&fx.pool)
        .await
        .expect("cleanup");
}

#[tokio::test]
async fn a_target_that_is_not_an_address_is_reported_not_skipped() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let (status, body) = send(
        &fx.app,
        "POST",
        "/api/v1/agent-discovery/scan",
        Some(json!({ "targets": ["10.0.0.1", "typo-here"] })),
    )
    .await;
    assert_eq!(
        status,
        axum::http::StatusCode::UNPROCESSABLE_ENTITY,
        "조용히 건너뛰면 운영자가 「아무도 없다」와 「주소를 잘못 적었다」를 구별하지 못한다: {body}"
    );
}

/// 두 번째 갈래 — mDNS 로만 보이는 호스트도 후보가 된다 (ADR-047 §1).
///
/// UDP 대상은 **아무도 없는 주소**로 쏜다. 그래야 이 테스트가 재는 것이 mDNS 갈래
/// 하나임이 분명해진다 — 둘 다 열어 두면 UDP 가 찾아 놓고 mDNS 를 통과시킬 수 있다.
///
/// ⚠ **멀티캐스트는 환경을 탄다.** Windows 에서 확인했고 Linux·macOS 는 CI 쿼터가
/// 리셋되는 9/1 전까지 미확인이다(TASK-064 §슬라이스 ①-b 참조).
///
/// 옵트인이다 — 멀티캐스트 가입이 호스트 방화벽 프롬프트를 부르고 테스트 빌드마다 새
/// 바이너리라 개발 기계에서는 매번 묻는다(#209). `PROBE_TEST_MDNS=1` 이나, 전수 실행의
/// 깃발인 `PROBE_REQUIRE_DB=1`(건너뛰기 없는 실행 · #113) 이 서면 돈다. CI 는 둘 다 켠다.
#[tokio::test]
async fn a_host_only_multicast_can_reach_still_becomes_a_candidate() {
    if std::env::var("PROBE_TEST_MDNS").is_err() && std::env::var("PROBE_REQUIRE_DB").is_err() {
        eprintln!(
            "skipping: neither PROBE_TEST_MDNS nor PROBE_REQUIRE_DB is set (multicast join prompts the host firewall)"
        );
        return;
    }
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let host = name("mdns-host");
    let identity = AgentIdentity::new(Uuid::new_v4(), host.clone(), 47412);
    let advert =
        probe_agent_server::mdns::advertise_service(&identity).expect("advertise over mDNS");

    // 광고가 망에 자리 잡을 틈. 브라우즈 창과 별개다.
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;

    let (status, body) = send(
        &fx.app,
        "POST",
        "/api/v1/agent-discovery/scan",
        // 203.0.113.0/24 는 문서용 대역 — 아무도 답하지 않는다 (RFC 5737).
        Some(json!({ "targets": ["203.0.113.1"], "window_ms": 2500, "port": 47411, "mdns": true })),
    )
    .await;
    advert.shutdown();

    assert_eq!(status, axum::http::StatusCode::OK, "scan: {body}");
    let mine = body
        .as_array()
        .expect("array")
        .iter()
        .find(|c| c["agent_id"] == identity.agent_id.to_string().as_str())
        .unwrap_or_else(|| panic!("mDNS advertisement was not seen: {body}"));

    assert_eq!(
        mine["via"],
        json!(["mdns"]),
        "UDP 는 아무도 없는 곳으로 쐈다"
    );
    assert_eq!(mine["host_name"], host.as_str());
    assert_eq!(mine["os"], std::env::consts::OS);
    assert_eq!(mine["control_port"], 47412, "포트는 SRV 레코드가 나른다");
}
