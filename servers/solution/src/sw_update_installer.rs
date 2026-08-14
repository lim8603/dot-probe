//! 신호를 받아 **실제로 설치를 거는** 코디네이터 (TASK-064 ④-c-②).
//!
//! ④-c-① 은 방향만 세웠다 — 관제(Fleet)가 로봇을 안전한 곳에 세워 붙들면 그 사실을
//! Solution 에 신호로 넘기고, 핸들러([`crate::fleet_signal`])가 `sw_update_signals` 에
//! 남긴다. 이 모듈은 그 신호를 집어 **그 로봇의 호스트 agent 에 `Stage`+`Install` 을
//! 건다** — 사람이 화면에서 누르는 [`crate::entities::sw_operations`] 의 설치와 **같은
//! 문장**을 쓰되, 안전 근거만 다르다.
//!
//! # 왜 워커인가 (핸들러 인라인이 아니라)
//!
//! Fleet 은 신호를 **fire-and-forget** 으로 보낸다(④-c-① H2) — ack 를 기다리지 않는다.
//! 설치는 아티팩트가 256 MB 까지 가고 몇 분이 걸릴 수 있으니, 신호 ack 를 그 설치로
//! 막으면 안 된다. 그래서 핸들러는 **원장에 적기만** 하고, 이 워커가 `pending` 을 집어
//! 별도로 민다. 그리고 원장에 남은 행은 **재시작에도 살아남는다** — 도중에 끊긴 설치를
//! 프로세스 죽음이 잊지 않는다(`reclaim_orphaned`, `map_versions::fail_orphaned_jobs` 형제).
//!
//! # 안전 근거는 「관제가 만들었다」이다
//!
//! 첫 설치(사람이 현장에서, `HumanAtSite`)와 달리, 여기 안전은 **관제가** 만들었다 —
//! 로봇을 service_point 로 보내고 배차를 붙들어 뒀다(④-b-②b). 그래서 명령이
//! [`SafetyBasis::FleetPrepared`](probe_proto::agent::SafetyBasis) 를 들고 가고, agent 는
//! 아래 축의 침묵을 **미도달**로 읽는다(진행 근거가 아니다). 그 판정은 agent 쪽에 이미
//! 서 있다(`install::admit`, #144).
//!
//! # 무엇이 아직 없나 (의도적 경계)
//!
//! - **완료 loopback**(④-c-③) — 설치가 `installed` 로 서도 관제의 hold 는 안 풀린다.
//!   이 모듈은 `sw_update_signals.status` 를 세울 뿐, Fleet 으로 되돌아가지 않는다.
//! - **mTLS 경화** — agent 에 붙는 채널은 [`sw_operations::connect`] 를 그대로 써서
//!   평문이다(④-c-① tracer 와 같은 경계). 경화는 ④-c-② 후속.
//! - **로봇 첫 설치** — 그 로봇이 이 계열을 아직 안 돌고 있으면 신호는 실패로 기록된다.
//!   첫 설치는 사람이 현장에서 판정한다(TASK-065).

use std::collections::HashMap;
use std::time::Duration;

use probe_proto::agent as pb;
use sqlx::PgPool;
use uuid::Uuid;

use crate::entities::sw_operations;

/// `pending` 신호를 얼마나 자주 훑나. 로봇 주차는 저빈도 이벤트라 촘촘할 이유가 없다 —
/// 핸들러가 원장에 적자마자 다음 틱이 집는다.
const POLL_INTERVAL: Duration = Duration::from_secs(5);

/// claim 한 신호 한 줄 — 무엇을, 어느 로봇에.
#[derive(sqlx::FromRow)]
struct Signal {
    id: Uuid,
    robot_serial: String,
    robot_instance_id: Uuid,
    /// 관제가 이 로봇에 돌라고 한 릴리즈. 계약상 `sw_releases.id` 다(④-c-②) — 설치할
    /// 아티팩트를 이 값 + 호스트 OS 로 집는다.
    release_id: String,
}

/// 신호 설치 워커. 프로세스가 사는 동안 `pending` 신호를 집어 설치를 건다.
///
/// 시작할 때 재시작이 남긴 `installing` 을 먼저 닫는다 — 그 설치를 밀던 프로세스는 이미
/// 죽었으니 다시는 안 움직인다(ADR-028 §7 와 같은 이유). 그 뒤로는 틱마다 pending 을
/// **바닥날 때까지** 집어 순서대로 민다.
pub async fn run(pool: PgPool) {
    match reclaim_orphaned(&pool).await {
        Ok(0) => {}
        Ok(closed) => {
            tracing::warn!(closed, "closed update installs orphaned by a restart");
        }
        Err(err) => tracing::error!(%err, "could not reclaim orphaned update installs"),
    }

    let mut ticker = tokio::time::interval(POLL_INTERVAL);
    loop {
        ticker.tick().await;
        // 이 틱에 쌓인 pending 을 **바닥날 때까지** 순서대로 민다.
        while install_one_pending(&pool).await {}
    }
}

/// 가장 오래된 pending 신호 하나를 집어 밀고, 집을 게 있었는지 돌려준다 — 워커 틱의 한
/// 걸음이다.
pub async fn install_one_pending(pool: &PgPool) -> bool {
    drive_claimed(pool, claim_next(pool).await).await
}

/// **이 id 의** 신호가 아직 pending 이면 집어 민다. 워커의 「가장 오래된 것」과 달리
/// 특정 신호를 집는다 — 원장을 공유하는 다른 스위트의 pending 을 건드리지 않고 자기 것만
/// 미는 테스트의 자리이자, 나중에 「이 신호를 다시 걸어라」의 손잡이가 될 자리다.
pub async fn install_signal(pool: &PgPool, id: Uuid) -> bool {
    drive_claimed(pool, claim_by_id(pool, id).await).await
}

/// claim 결과를 밀고, 집을 게 있었는지 돌려준다. `install_one_pending` 과 `install_signal`
/// 이 같은 문장을 쓴다.
async fn drive_claimed(pool: &PgPool, claimed: Result<Option<Signal>, sqlx::Error>) -> bool {
    match claimed {
        Ok(Some(signal)) => {
            process(pool, signal).await;
            true
        }
        Ok(None) => false,
        Err(err) => {
            tracing::error!(%err, "could not claim an update signal");
            false
        }
    }
}

/// 재시작이 도중에 남긴 설치를 실패로 닫는다. 반환 = 닫은 수.
///
/// `installing` 인 채 남은 행은 그것을 밀던 프로세스가 죽었다는 뜻이다 — 다시 pending
/// 으로 되돌려 재시도하지 않는다. 부분 설치가 어디까지 갔는지 모르는 채 다시 거는 것보다
/// **사람이 보고 다시 신호하게** 두는 쪽이 안전하다(`fail_orphaned_jobs` 와 같은 판정).
///
/// # Errors
///
/// 원장 갱신이 실패하면 그 `sqlx::Error` 를 그대로 올린다 — 부르는 쪽(워커 시작)이 로그만
/// 남기고 계속 간다(회수 실패가 서버 기동을 막을 이유는 아니다).
pub async fn reclaim_orphaned(pool: &PgPool) -> Result<u64, sqlx::Error> {
    let done = sqlx::query(
        "UPDATE sw_update_signals
            SET status = 'failed',
                failure_reason = 'interrupted by a Solution restart mid-install',
                completed_at = now()
          WHERE status = 'installing'",
    )
    .execute(pool)
    .await?;
    Ok(done.rows_affected())
}

/// 다음 `pending` 신호를 원자적으로 집어 `installing` 으로 표시한다.
///
/// `FOR UPDATE SKIP LOCKED` 라 워커가 여럿이어도(또는 다중 프로세스여도) 둘이 같은 행을
/// 안 집는다. 반환이 `None` 이면 집을 것이 없다.
async fn claim_next(pool: &PgPool) -> Result<Option<Signal>, sqlx::Error> {
    sqlx::query_as(
        "UPDATE sw_update_signals
            SET status = 'installing', attempted_at = now()
          WHERE id = (
              SELECT id FROM sw_update_signals
               WHERE status = 'pending'
               ORDER BY signaled_at
               LIMIT 1
               FOR UPDATE SKIP LOCKED
          )
        RETURNING id, robot_serial, robot_instance_id, release_id",
    )
    .fetch_optional(pool)
    .await
}

/// 이 id 의 신호가 아직 pending 이면 `installing` 으로 집는다. 이미 다른 상태면 `None`
/// (한 신호는 한 번만 밀린다).
async fn claim_by_id(pool: &PgPool, id: Uuid) -> Result<Option<Signal>, sqlx::Error> {
    sqlx::query_as(
        "UPDATE sw_update_signals
            SET status = 'installing', attempted_at = now()
          WHERE id = $1 AND status = 'pending'
        RETURNING id, robot_serial, robot_instance_id, release_id",
    )
    .bind(id)
    .fetch_optional(pool)
    .await
}

/// 신호 하나를 밀고 그 결과를 원장에 확정한다.
async fn process(pool: &PgPool, signal: Signal) {
    let id = signal.id;
    match drive(pool, &signal).await {
        Ok(()) => {
            if let Err(err) = mark(pool, id, "installed", None).await {
                tracing::error!(%err, %id, "installed a robot but could not record it");
                return;
            }
            tracing::info!(%id, robot = %signal.robot_serial, "software update installed");
            // Close the loop (④-c-③): tell the fleet to release the hold so the
            // robot returns to the pool. Best-effort — the install stands
            // recorded; a fleet that does not hear this leaves the robot held
            // for a retry, which is recoverable, not a reason to unwind.
            match crate::fleet_client::report_software_update_installed(
                &signal.robot_serial,
                &signal.release_id,
            )
            .await
            {
                Ok(true) => {
                    tracing::info!(robot = %signal.robot_serial, "fleet released the hold — robot returns");
                }
                Ok(false) => {
                    tracing::warn!(robot = %signal.robot_serial, "fleet had no held update to release (or no fleet is configured)");
                }
                Err(err) => {
                    tracing::warn!(%err, robot = %signal.robot_serial, "could not tell the fleet the update installed — the robot stays held until a retry");
                }
            }
        }
        Err(reason) => {
            tracing::warn!(%id, robot = %signal.robot_serial, %reason, "software update failed");
            if let Err(err) = mark(pool, id, "failed", Some(&reason)).await {
                tracing::error!(%err, %id, "an update install failed and the failure could not be recorded");
            }
        }
    }
}

/// 신호의 결말을 적는다 — `installed` 는 사유 없이, `failed` 는 사유와 함께.
async fn mark(
    pool: &PgPool,
    id: Uuid,
    status: &str,
    reason: Option<&str>,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE sw_update_signals
            SET status = $2, failure_reason = $3, completed_at = now()
          WHERE id = $1",
    )
    .bind(id)
    .bind(status)
    .bind(reason)
    .execute(pool)
    .await?;
    Ok(())
}

/// 신호 하나를 실제 설치로 민다. `Ok` = agent 가 국면을 다 통과. `Err(reason)` = 운영자가
/// 읽을 실패 사유.
///
/// 해소는 [`sw_operations`] 의 조인을 **재사용**한다 — 설치본을 agent 로 잇는 줄은 사람이
/// 누르든 관제가 신호하든 같은 조인이 답한다. 다른 것은 **시작점**뿐이다: REST 는 설치본
/// id 로 시작하고, 여기는 (로봇 시리얼 + 릴리즈)로 시작해 **그 로봇이 이미 돌리는 같은
/// 계열의 설치본**을 찾아 거기서부터 같은 길을 간다.
async fn drive(pool: &PgPool, signal: &Signal) -> Result<(), String> {
    let release_id = Uuid::parse_str(signal.release_id.trim())
        .map_err(|_| format!("release id `{}` is not a valid release", signal.release_id))?;

    // 릴리즈의 계열이 **어느 설치본을 갱신할지**를 좁힌다. 릴리즈가 카탈로그에 없으면
    // 신호가 가리키는 것이 없는 것이다.
    let package_id: Option<Uuid> =
        sqlx::query_scalar("SELECT package_id FROM sw_releases WHERE id = $1")
            .bind(release_id)
            .fetch_optional(pool)
            .await
            .map_err(|e| internal("could not resolve the release", &e))?;
    let Some(package_id) = package_id else {
        return Err(format!("release {release_id} is not in the catalog"));
    };

    // 이 로봇이 **이미 돌리는 그 계열의 설치본** — 갱신 대상이다. 없으면 로봇이 이
    // 계열을 아직 안 돌린다는 뜻이고, 첫 설치는 사람이 현장에서 판정한다(TASK-065).
    let target_instance: Option<Uuid> = sqlx::query_scalar(
        "SELECT si.id
           FROM sw_instances si
           JOIN sw_release_artifacts a ON a.id = si.artifact_id
           JOIN sw_releases r ON r.id = a.release_id
          WHERE si.robot_instance_id = $1 AND r.package_id = $2
          LIMIT 1",
    )
    .bind(signal.robot_instance_id)
    .bind(package_id)
    .fetch_optional(pool)
    .await
    .map_err(|e| internal("could not resolve the robot's software", &e))?;
    let Some(target_instance) = target_instance else {
        return Err(format!(
            "robot {} is not running this software family yet — a first install is decided by a \
             human at the site (TASK-065)",
            signal.robot_serial
        ));
    };

    // 설치본 → 그 호스트 agent(주소·OS). REST 와 같은 조인.
    let target = sw_operations::resolve(pool, target_instance)
        .await
        .map_err(|e| e.to_string())?;

    // 깔 빌드는 **호스트 OS 하나**가 집는다(§D3). 그 OS 빌드가 없으면 결함이 아니라
    // 사실이다 — 운영자가 그 빌드를 올려야 한다.
    let artifact_id: Option<Uuid> = sqlx::query_scalar(
        "SELECT a.id FROM sw_release_artifacts a WHERE a.release_id = $1 AND a.os = $2",
    )
    .bind(release_id)
    .bind(&target.agent_os)
    .fetch_optional(pool)
    .await
    .map_err(|e| internal("could not resolve the release artifact", &e))?;
    let Some(artifact_id) = artifact_id else {
        return Err(format!(
            "release {release_id} has no {} build — installing is decided by the host OS alone",
            target.agent_os
        ));
    };

    let Some(mut client) = sw_operations::connect(&target).await else {
        return Err(format!(
            "the host agent at {} did not answer — nothing was installed",
            target.agent_address
        ));
    };

    // 안전 근거는 **관제가 만든 것**이다(로봇을 안전한 곳에 세워 붙들었다). 개체값은
    // 아직 화면에 없다(TASK-065 결정 2) — 첫 설치가 세운다.
    sw_operations::stage_and_install(
        &mut client,
        artifact_id,
        pb::SafetyBasis::FleetPrepared,
        HashMap::default(),
    )
    .await
    .map_err(|e| e.to_string())
}

/// DB 오류는 **전체를 로그로** 남기고 운영자에겐 짧은 문장만 준다 — 드라이버 메시지가
/// 컬럼값·테이블 내부를 실어 나르기 때문이다(#102).
fn internal(what: &str, err: &sqlx::Error) -> String {
    tracing::error!(%err, "{what}");
    format!("{what} — see the server log")
}
