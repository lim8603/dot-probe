//! 헬스 프레임이 원장에 실제로 닿는가 (TASK-064 ②-b · ADR-030 Amendment 1).
//!
//! **이 스위트가 없어서 조용했다.** `apply_frame` 의 상태 갱신은 0031(#145)이 설치본을
//! 아티팩트 참조로 바꾼 뒤 `si.release_id` · `p.version` 이라는 **없는 컬럼**을 계속
//! 가리켰다. 프레임 실패는 `report_health` 가 로그 한 줄로 삼키는 구조라(스트림을 끊지
//! 않는 것이 옳다) 화면에는 *"응답 없음"* 만 남았다. 컴파일도 통과했다 — raw SQL 이라.
//!
//! ```bash
//! export TEST_DATABASE_URL=postgresql://probe:probe@localhost:5432/probe_solution_test
//! cargo test -p probe-solution-server --test agent_reporting
//! ```
// Integration-test binary: `clippy.toml`'s allow-*-in-tests reaches `#[test]`
// functions but not the fixture helpers they call, and a panic in setup *is*
// this suite failing (RSK-014 (3) / TASK-140).
#![allow(clippy::expect_used, clippy::unwrap_used)]

use probe_proto::agent as pb;
use probe_solution_server::agent_reporting::{apply_frame, fingerprint_is_stale};

mod common;
use common::{Fixture, fixture, name};

/// 계열·릴리즈·빌드 한 줄. 이름과 버전으로 프레임이 이 행을 찾아온다.
async fn seed_artifact(fx: &Fixture, package: &str, version: &str) -> uuid::Uuid {
    let package_id: uuid::Uuid = sqlx::query_scalar(
        "INSERT INTO sw_packages (name, target_device_type) VALUES ($1, 'server') RETURNING id",
    )
    .bind(package)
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
        "INSERT INTO sw_release_artifacts (release_id, os, package_hash, signature, storage_path)
         VALUES ($1, 'linux', $2, 'sig', '/dev/null') RETURNING id",
    )
    .bind(release_id)
    .bind(uuid::Uuid::new_v4().simple().to_string())
    .fetch_one(&fx.pool)
    .await
    .expect("seed artifact")
}

fn frame(agent_id: &str, host_name: &str, managed: Vec<pb::ManagedSoftware>) -> pb::HealthReport {
    pb::HealthReport {
        envelope: None,
        agent_id: agent_id.to_owned(),
        host_name: host_name.to_owned(),
        host: None,
        managed,
        agent_uptime_secs: 1,
    }
}

/// 프레임 하나가 **연락 사실**과 **상태** 둘 다 원장에 남긴다 — 그리고 그 대상은
/// 감독자 행과 그 호스트의 설치본 전부다.
#[tokio::test]
async fn a_frame_lands_on_the_agent_row_and_everything_it_supervises() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };

    let agent_pkg = name("probe-agent");
    let other_pkg = name("order-sim");
    let agent_artifact = seed_artifact(&fx, &agent_pkg, "1.0.0").await;
    let other_artifact = seed_artifact(&fx, &other_pkg, "2.3.4").await;

    let agent_key = format!("agent-{}", uuid::Uuid::new_v4().simple());
    let host = name("host");

    let agent_row: uuid::Uuid = sqlx::query_scalar(
        "INSERT INTO sw_instances (artifact_id, host_name, host_kind, agent_id)
         VALUES ($1, $2, 'Server', $3) RETURNING id",
    )
    .bind(agent_artifact)
    .bind(&host)
    .bind(&agent_key)
    .fetch_one(&fx.pool)
    .await
    .expect("seed agent row");

    let child: uuid::Uuid = sqlx::query_scalar(
        "INSERT INTO sw_instances (artifact_id, host_name, host_kind, agent_instance_id)
         VALUES ($1, $2, 'Server', $3) RETURNING id",
    )
    .bind(other_artifact)
    .bind(&host)
    .bind(agent_row)
    .fetch_one(&fx.pool)
    .await
    .expect("seed supervised row");

    let applied = apply_frame(
        &fx.pool,
        &frame(
            &agent_key,
            &host,
            vec![
                pb::ManagedSoftware {
                    package_name: agent_pkg.clone(),
                    version: "1.0.0".to_owned(),
                    state: pb::SoftwareState::SoftwareRunning as i32,
                    ..Default::default()
                },
                pb::ManagedSoftware {
                    package_name: other_pkg.clone(),
                    version: "2.3.4".to_owned(),
                    state: pb::SoftwareState::SoftwareStopped as i32,
                    ..Default::default()
                },
            ],
        ),
    )
    .await
    .expect("the frame applies");

    assert_eq!(applied, 2, "두 행 다 이름이 불렸다");

    let rows: Vec<(uuid::Uuid, String, Option<chrono::DateTime<chrono::Utc>>)> = sqlx::query_as(
        "SELECT id, state, last_seen_at FROM sw_instances WHERE id = ANY($1) ORDER BY id",
    )
    .bind(vec![agent_row, child])
    .fetch_all(&fx.pool)
    .await
    .expect("read back");

    for (id, state, last_seen) in &rows {
        assert!(last_seen.is_some(), "연락 사실이 남아야 한다: {id}");
        let expected = if *id == agent_row {
            "Running"
        } else {
            "Stopped"
        };
        assert_eq!(state, expected, "상태가 반영돼야 한다: {id}");
    }
}

/// 프레임은 사양을 안 싣고 **해시 한 칸**만 싣는다 — 원장이 든 지문과 대면
/// 왕복 없이 *"그새 부품이 바뀌었다"* 를 안다 (TASK-167 잔여).
///
/// **빈 값은 「모른다」이지 「달라졌다」가 아니다** — 양쪽 다 그렇다.
#[tokio::test]
async fn a_changed_revision_marks_the_stored_fingerprint_stale() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };

    let pkg = name("probe-agent");
    let artifact = seed_artifact(&fx, &pkg, "1.0.0").await;
    let agent_key = format!("agent-{}", uuid::Uuid::new_v4().simple());
    let host = name("host");

    sqlx::query(
        "INSERT INTO sw_instances (artifact_id, host_name, host_kind, agent_id,
                                   host_info, host_info_revision, host_info_seen_at)
         VALUES ($1, $2, 'Server', $3, '{}'::jsonb, 'aaaaaaaaaaaaaaaa', now())",
    )
    .bind(artifact)
    .bind(&host)
    .bind(&agent_key)
    .execute(&fx.pool)
    .await
    .expect("seed a fingerprinted agent row");

    assert!(
        !fingerprint_is_stale(&fx.pool, &agent_key, "aaaaaaaaaaaaaaaa")
            .await
            .expect("compare"),
        "같은 리비전은 낡은 것이 아니다"
    );

    assert!(
        fingerprint_is_stale(&fx.pool, &agent_key, "bbbbbbbbbbbbbbbb")
            .await
            .expect("compare"),
        "RAM 을 늘렸으면 원장의 지문은 그 기계를 더 이상 설명하지 않는다"
    );

    assert!(
        !fingerprint_is_stale(&fx.pool, &agent_key, "")
            .await
            .expect("compare"),
        "agent 가 자기를 설명 못 한 프레임이 멀쩡한 캐시를 의심하게 만들면 안 된다"
    );

    // 원장 쪽이 비어 있는 호스트 — 아직 한 번도 안 물어봤다는 뜻이지 낡은 게 아니다.
    let never_asked = format!("agent-{}", uuid::Uuid::new_v4().simple());
    sqlx::query(
        "INSERT INTO sw_instances (artifact_id, host_name, host_kind, agent_id)
         VALUES ($1, $2, 'Server', $3)",
    )
    .bind(artifact)
    .bind(name("host"))
    .bind(&never_asked)
    .execute(&fx.pool)
    .await
    .expect("seed an un-fingerprinted agent row");

    assert!(
        !fingerprint_is_stale(&fx.pool, &never_asked, "bbbbbbbbbbbbbbbb")
            .await
            .expect("compare"),
        "지문이 없는 것은 「낡음」이 아니라 「아직 안 물어봄」이다"
    );
}

/// **이름이 아니라 `agent_id` 로 맞춘다.** 원장의 호스트 이름이 무엇이든, 열쇠가
/// 맞으면 닿고 안 맞으면 안 닿는다.
#[tokio::test]
async fn the_key_is_the_agent_id_not_the_host_name() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };

    let package = name("probe-agent");
    let artifact = seed_artifact(&fx, &package, "1.0.0").await;
    let agent_key = format!("agent-{}", uuid::Uuid::new_v4().simple());

    let row: uuid::Uuid = sqlx::query_scalar(
        "INSERT INTO sw_instances (artifact_id, host_name, agent_id)
         VALUES ($1, $2, $3) RETURNING id",
    )
    .bind(artifact)
    .bind(name("ledger-name"))
    .bind(&agent_key)
    .fetch_one(&fx.pool)
    .await
    .expect("seed");

    let managed = vec![pb::ManagedSoftware {
        package_name: package.clone(),
        version: "1.0.0".to_owned(),
        state: pb::SoftwareState::SoftwareRunning as i32,
        ..Default::default()
    }];

    // 프레임의 호스트 이름은 원장의 것과 다르다 — 그래도 닿아야 한다.
    let applied = apply_frame(
        &fx.pool,
        &frame(&agent_key, "DESKTOP-A1B2C3D", managed.clone()),
    )
    .await
    .expect("applies");
    assert_eq!(applied, 1, "이름이 달라도 열쇠가 맞으면 닿는다");

    // 양성 대조 — 이름이 같아도 열쇠가 다르면 안 닿는다.
    let applied = apply_frame(
        &fx.pool,
        &frame("agent-someone-else", "ledger-name", managed),
    )
    .await
    .expect("applies");
    assert_eq!(applied, 0, "남의 열쇠는 남의 행을 못 건드린다");

    let state: String = sqlx::query_scalar("SELECT state FROM sw_instances WHERE id = $1")
        .bind(row)
        .fetch_one(&fx.pool)
        .await
        .expect("read back");
    assert_eq!(state, "Running");
}
