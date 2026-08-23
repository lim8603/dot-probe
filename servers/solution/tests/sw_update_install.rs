//! 신호 → 설치 트리거의 해소·상태 기계 (TASK-064 ④-c-②).
//!
//! **여기서 볼 수 있는 것은 상태 기계다.** 실제 설치가 agent 를 띄우고 `Alive` 까지 가는
//! 관통은 로봇 호스트 agent 프로세스가 필요해 인프라 게이트다(④-c-①·②b 와 같은 부류).
//! 그 앞까지 — 신호를 claim 하고, (로봇 시리얼 + 릴리즈)를 그 로봇의 설치본과 호스트
//! agent 와 OS 빌드로 **해소**하고, agent 에 붙기를 시도해 그 결과를 원장에 적는 것 — 는
//! DB 만으로 전부 볼 수 있고, 그것이 이 슬라이스가 새로 세운 것이다.
//!
//! **양성 대조가 핵심이다.** 해소가 agent 붙기까지 갔다는 것은 *"agent 가 안 답했다"* 로
//! 실패한다는 사실로 증명된다 — 그 자리에 닿았다는 뜻이다. 그 앞에서 끊기는 두 경우(로봇이
//! 이 계열을 안 돌린다 · 릴리즈가 릴리즈가 아니다)는 **다른 사유**로 실패해야 한다.
//!
//! ```bash
//! export TEST_DATABASE_URL=postgresql://probe:probe@localhost:5432/probe_solution_test
//! cargo test -p probe-solution-server --test sw_update_install
//! ```
// Integration-test binary: `clippy.toml`'s allow-*-in-tests reaches `#[test]`
// functions but not the fixture helpers they call, and a panic in setup *is*
// this suite failing (RSK-014 (3) / TASK-140).
#![allow(clippy::expect_used, clippy::unwrap_used)]

use probe_solution_server::sw_update_installer::{install_signal, reclaim_orphaned};
use sqlx::PgPool;
use uuid::Uuid;

mod common;
use common::{fixture, name};

/// 로봇 하나를 심고 `(instance_id, serial)` 을 돌려준다 — 신호가 시리얼로 지목한다.
async fn seed_robot(pool: &PgPool) -> (Uuid, String) {
    let model_id: Uuid = sqlx::query_scalar(
        "INSERT INTO robot_models (name, robot_type) VALUES ($1, 'amr') RETURNING id",
    )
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

/// 한 계열 아래 한 릴리즈 + 리눅스 빌드를 심고 `(release_id, artifact_id)` 를 돌려준다.
async fn seed_release(pool: &PgPool, package_id: Uuid, version: &str) -> (Uuid, Uuid) {
    let release_id: Uuid = sqlx::query_scalar(
        "INSERT INTO sw_releases (package_id, version) VALUES ($1, $2) RETURNING id",
    )
    .bind(package_id)
    .bind(version)
    .fetch_one(pool)
    .await
    .expect("seed release");
    let artifact_id: Uuid = sqlx::query_scalar(
        "INSERT INTO sw_release_artifacts
            (release_id, os, package_hash, signature, storage_path)
         VALUES ($1, 'linux', $2, 'sig', '/dev/null')
         RETURNING id",
    )
    .bind(release_id)
    // package_hash 는 UNIQUE — 스위트가 여러 빌드를 심어도 안 부딪히게 매번 새 값.
    .bind(Uuid::new_v4().simple().to_string())
    .fetch_one(pool)
    .await
    .expect("seed artifact");
    (release_id, artifact_id)
}

/// 대기 신호 하나를 심고 그 id 를 돌려준다.
async fn seed_signal(pool: &PgPool, serial: &str, robot_id: Uuid, release_id: &str) -> Uuid {
    sqlx::query_scalar(
        "INSERT INTO sw_update_signals (robot_serial, robot_instance_id, release_id)
         VALUES ($1, $2, $3) RETURNING id",
    )
    .bind(serial)
    .bind(robot_id)
    .bind(release_id)
    .fetch_one(pool)
    .await
    .expect("seed signal")
}

/// 신호 한 줄의 결말(상태 · 사유).
async fn outcome(pool: &PgPool, id: Uuid) -> (String, Option<String>) {
    sqlx::query_as("SELECT status, failure_reason FROM sw_update_signals WHERE id = $1")
        .bind(id)
        .fetch_one(pool)
        .await
        .expect("read signal outcome")
}

#[tokio::test]
async fn resolution_reaches_the_agent_and_records_each_outcome() {
    let Some(fx) = fixture().await else {
        return; // TEST_DATABASE_URL unset — skip.
    };
    let pool = fx.pool.clone();

    // ── 준비: 로봇 + 그 로봇이 이미 돌리는 계열 P(v1) + 그 로봇의 호스트 agent ──
    let (robot_id, serial) = seed_robot(&pool).await;
    let package_id: Uuid = sqlx::query_scalar(
        "INSERT INTO sw_packages (name, target_device_type) VALUES ($1, 'robot') RETURNING id",
    )
    .bind(name("family"))
    .fetch_one(&pool)
    .await
    .expect("seed package");
    let (_v1, v1_artifact) = seed_release(&pool, package_id, "1.0.0").await;
    let (v2_release, _v2_artifact) = seed_release(&pool, package_id, "2.0.0").await;

    // 이 로봇의 설치본이자 호스트 agent(둘을 한 행이 겸한다 — probe-agent 가 로봇 위에
    // 산다). `agent_id` 가 있어 `resolve` 의 COALESCE 가 자기를 agent 로 집고, 주소는
    // **아무도 안 듣는 포트**라 붙기가 반드시 실패한다 — 그 실패가 곧 *"해소가 여기까지
    // 왔다"* 의 증거다.
    let dead_addr = "127.0.0.1:59";
    sqlx::query(
        "INSERT INTO sw_instances
            (artifact_id, host_name, host_address, host_kind, robot_instance_id, agent_id, state)
         VALUES ($1, $2, $3, 'Robot', $4, $5, 'Running')",
    )
    .bind(v1_artifact)
    .bind(name("host"))
    .bind(dead_addr)
    .bind(robot_id)
    .bind(name("agt"))
    .execute(&pool)
    .await
    .expect("seed the robot's host agent instance");

    // ① 준비된 로봇: 해소가 agent 붙기까지 가고 — 죽은 주소라 실패하지만 그 사유가
    //    *"agent 가 안 답했다"* 다. 즉 릴리즈·설치본·agent·OS 빌드가 다 풀렸다.
    let ready = seed_signal(&pool, &serial, robot_id, &v2_release.to_string()).await;
    assert!(
        install_signal(&pool, ready).await,
        "a pending signal is claimed"
    );
    let (status, reason) = outcome(&pool, ready).await;
    assert_eq!(status, "failed", "the dead address cannot install");
    let reason = reason.expect("a failure records why");
    assert!(
        reason.contains("did not answer"),
        "resolution reached the agent (release·instance·agent·os all resolved): {reason}"
    );

    // ② 이 계열을 안 돌리는 로봇: 그 앞에서 끊긴다 — **다른 사유**로.
    let (other_robot, other_serial) = seed_robot(&pool).await;
    let not_running = seed_signal(&pool, &other_serial, other_robot, &v2_release.to_string()).await;
    assert!(install_signal(&pool, not_running).await);
    let (status, reason) = outcome(&pool, not_running).await;
    assert_eq!(status, "failed");
    assert!(
        reason
            .expect("reason")
            .contains("not running this software family"),
        "a robot without this family is refused before any agent is contacted"
    );

    // ③ 릴리즈가 릴리즈가 아니다(UUID 조차 아니다): DB 를 치기도 전에 끊긴다.
    let bad = seed_signal(&pool, &serial, robot_id, "not-a-release").await;
    assert!(install_signal(&pool, bad).await);
    let (status, reason) = outcome(&pool, bad).await;
    assert_eq!(status, "failed");
    assert!(reason.expect("reason").contains("not a valid release"));

    // ④ 없는 신호를 밀라 하면 집을 게 없다.
    assert!(
        !install_signal(&pool, Uuid::new_v4()).await,
        "there is nothing to claim for an unknown id"
    );

    // ⑤ 한 번 민 신호는 다시 안 밀린다(더 이상 pending 이 아니다).
    assert!(
        !install_signal(&pool, ready).await,
        "a signal already driven is not pending, so it is not claimed again"
    );
}

#[tokio::test]
async fn a_restart_closes_an_orphaned_install() {
    let Some(fx) = fixture().await else {
        return; // TEST_DATABASE_URL unset — skip.
    };
    let pool = fx.pool.clone();

    // 재시작 직전에 설치를 밀던 신호 = `installing` 인 채 남은 행. 그것을 밀던 프로세스는
    // 죽었으니 다시는 안 움직인다.
    let (robot_id, serial) = seed_robot(&pool).await;
    let orphan = seed_signal(&pool, &serial, robot_id, &Uuid::new_v4().to_string()).await;
    sqlx::query(
        "UPDATE sw_update_signals SET status = 'installing', attempted_at = now() WHERE id = $1",
    )
    .bind(orphan)
    .execute(&pool)
    .await
    .expect("mark the signal as mid-install");

    let closed = reclaim_orphaned(&pool).await.expect("reclaim runs");
    assert!(closed >= 1, "at least this suite's orphan is closed");

    let (status, reason) = outcome(&pool, orphan).await;
    assert_eq!(
        status, "failed",
        "an orphaned install is closed, not left hanging"
    );
    assert!(
        reason
            .expect("reason")
            .contains("interrupted by a Solution restart"),
        "the reason names the restart so an operator does not read it as a real install failure"
    );
}
