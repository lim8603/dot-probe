//! agent 발견 → 후보 → 승인 → 원장 (TASK-064 슬라이스 ①).
//!
//! **진짜 agent 를 세운다.** 손으로 만든 응답자를 쓰면 우리 디코더가 우리 인코더와
//! 맞는다는 것만 증명되고, 두 크레이트가 갈라지는 순간을 못 잡는다.
//!
//! 스캔은 `127.0.0.1` 로 쏜다 — 브로드캐스트는 컨테이너·CI 에서 형상을 타서
//! *"기능이 아니라 망을 시험하는"* 테스트가 된다. 유니캐스트는 같은 코드 경로를
//! 지나면서 결정론적이다.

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
        Some(json!({ "targets": ["127.0.0.1"], "window_ms": 400, "port": port })),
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
    // agent 가 알린 것은 OS 호스트명일 뿐이다 — 승인자가 현장에서 부르는 이름으로 고친다.
    let renamed = name("named-host");
    let (status, approved) = send(
        &fx.app,
        "POST",
        &format!("/api/v1/agent-discovery/candidates/{agent_id}/approve"),
        // **승인이 이름과 분류를 함께 받는다** (0032, Master #145) — agent 는 winget·apt 로
        // 깔리는 백그라운드 서비스라 설치 시점에 물을 자리가 없고, 여기가 사람이 앉아
        // 있는 유일한 순간이다. 이름을 고쳐 주면 agent 가 알린 OS 호스트명을 이긴다.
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
    // 호스트명(`host`)을 알린다 — 이름으로 대조하면 여기서 같은 기계를 새것으로 보고
    // 두 번 승인시킨다. 열쇠가 `agent_id` 인 이유가 이 단언이다(0032).
    let again = scan(&fx, port).await;
    let seen = again
        .as_array()
        .expect("array")
        .iter()
        .find(|c| c["host_name"] == host.as_str())
        .expect("still answering");
    assert_eq!(
        seen["already_registered"], true,
        "이름을 고쳐도 같은 agent 는 이미 등록된 것으로 보여야 한다: {again}"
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
#[tokio::test]
async fn a_host_only_multicast_can_reach_still_becomes_a_candidate() {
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
        Some(json!({ "targets": ["203.0.113.1"], "window_ms": 2500, "port": 47411 })),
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
