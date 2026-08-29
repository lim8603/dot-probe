//! `AgentReportingService` — agent 가 말하고 **Solution 이 듣는다** (TASK-064 ②-b).
//!
//! # 이 서버가 이 리포에서 처음이다
//!
//! Solution 은 지금까지 tonic 을 **클라이언트로만** 썼다(`fleet_client`·`ordersim_client`).
//! 여기가 인바운드 첫 표면이고, 그래서 **axum 과 다른 포트**에 선다 — 같은 포트에 얹으면
//! `insecure-plaintext` 경계가 그 포트 하나에 두 뜻으로 걸린다 (ADR-041).
//!
//! # 무엇을 갱신하는가
//!
//! | 칸 | 규칙 |
//! |---|---|
//! | `last_seen_at` | **그 호스트의 모든 행.** agent 가 말하고 있다는 것은 그 호스트와 지금 연락이 된다는 뜻이고, 그 사실은 어느 설치본에 대해서도 참이다 |
//! | `state` | **프레임이 이름을 댄 행만.** 대지 않은 것은 `Unknown` 으로 남는다 — *"연락은 되는데 이 설치본은 모른다"* 가 실제 상태다 |
//!
//! **「그 호스트」를 정하는 것은 `agent_id` 다** (ADR-030 Amendment 1) — 이름이 아니다.
//! 이름으로 맞추면 같은 OS 이름 호스트가 둘일 때 남의 행을 갱신하고, 원장과 프레임이
//! 다른 이름을 들면 **아무 행도 못 갱신한 채 조용히 지나간다.**
//!
//! **원장에 없는 것은 만들지 않는다.** agent 가 모르는 패키지를 보고해도 행이 생기지
//! 않는다 — 발견은 신뢰가 아니고 원장 진입은 승인이다 (ADR-047 §3). 대신 남긴다.

use futures_util::StreamExt as _;
use probe_proto::agent as pb;
use probe_proto::agent::agent_reporting_service_server::AgentReportingService;
use sqlx::PgPool;
use tonic::{Request, Response, Status, Streaming};

/// 인바운드 표면의 기본 주소. axum(8080)·Fleet(21061)·order-sim(21081) 과 겹치지
/// 않는 대역이고, agent 의 제어 포트(27412)와 같은 27xxx 묶음에 둔다.
pub const DEFAULT_REPORTING_ADDR: &str = "0.0.0.0:27420";

/// 헬스 스트림을 받는 쪽.
pub struct AgentReporting {
    pool: PgPool,
}

impl AgentReporting {
    /// 원장에 쓰는 풀로 표면을 연다.
    #[must_use]
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

/// proto 의 상태 열거를 원장의 문자열로. **모르는 값은 `Unknown`** — 새 상태를 아는
/// agent 가 모르는 Solution 에게 말하는 일이 언젠가 생기고, 그때 `CHECK` 제약을
/// 깨뜨리며 스트림을 끊는 것보다 모른다고 적는 편이 낫다.
fn state_label(state: i32) -> &'static str {
    match pb::SoftwareState::try_from(state) {
        Ok(pb::SoftwareState::SoftwareRunning) => "Running",
        Ok(pb::SoftwareState::SoftwareStopped) => "Stopped",
        Ok(pb::SoftwareState::SoftwareUnresponsive) => "Unresponsive",
        Ok(pb::SoftwareState::SoftwareUnreachable) => "Unreachable",
        _ => "Unknown",
    }
}

/// 한 프레임을 원장에 반영한다. 반영된 행 수를 돌려준다.
///
/// # Errors
///
/// 데이터베이스 오류. **한 프레임의 실패가 스트림을 끊지는 않는다** — 부르는 쪽이
/// 사유를 남기고 다음 프레임을 계속 받는다.
pub async fn apply_frame(pool: &PgPool, frame: &pb::HealthReport) -> Result<u64, sqlx::Error> {
    // ① 연락 사실 — 이 호스트의 모든 행.
    //
    // **열쇠는 `agent_id` 다** (ADR-030 Amendment 1). 이름으로 맞추면 두 가지로 깨진다:
    // 같은 OS 이름을 가진 호스트가 둘이면 남의 행을 갱신하고, 원장과 프레임이 다른
    // 이름을 들면 **아무 행도 못 갱신하고 조용히 0행이 된다.** 0032 가
    // `already_registered` 를 이름에서 `agent_id` 로 옮긴 것과 같은 이유이고,
    // 그때 이 경로만 빠져 있었다.
    //
    // 「이 호스트의 모든 행」 = agent 행 자신 + 그 agent 를 가리키는 설치본들.
    sqlx::query(
        "UPDATE sw_instances si
            SET last_seen_at = now(), updated_at = now()
           FROM sw_instances ag
          WHERE ag.agent_id = $1
            AND (si.id = ag.id OR si.agent_instance_id = ag.id)",
    )
    .bind(&frame.agent_id)
    .execute(pool)
    .await?;

    // ② 상태 — 이름을 댄 것만. 릴리즈는 (계열 이름, 버전)으로 찾는다: 프레임은
    // `artifact_id` 를 모른다(agent 는 자기 원장의 이름·버전으로 말하고, uuid 는
    // Solution 쪽 개념이다).
    //
    // ⚠ **이 조인은 0031 이후 세 단이다** — 설치본은 아티팩트를 가리키고(OS 빌드),
    // 버전은 릴리즈가, 이름은 계열이 든다. 0031 전에는 `si.release_id = p.id` 에
    // `p.version` 이었고 **그 문장이 0031 뒤에도 남아 있었다** — 컬럼이 사라졌으므로
    // 이 경로는 매 프레임 SQL 오류였고, 실패가 로그 한 줄로 흘러가는 구조라
    // 조용했다(#146 실측).
    let mut applied = 0;
    for managed in &frame.managed {
        let result = sqlx::query(
            "UPDATE sw_instances si
                SET state = $1, last_seen_at = now(), updated_at = now()
               FROM sw_instances ag,
                    sw_release_artifacts a
                    JOIN sw_releases r ON r.id = a.release_id
                    JOIN sw_packages p ON p.id = r.package_id
              WHERE si.artifact_id = a.id
                AND ag.agent_id = $2
                AND (si.id = ag.id OR si.agent_instance_id = ag.id)
                AND p.name = $3
                AND r.version = $4",
        )
        .bind(state_label(managed.state))
        .bind(&frame.agent_id)
        .bind(&managed.package_name)
        .bind(&managed.version)
        .execute(pool)
        .await?;

        if result.rows_affected() == 0 {
            // 원장에 없는 것을 보고했다. 만들지 않는다 — 만들면 발견이 곧 등록이
            // 되고 승인 관문이 무의미해진다. 다만 조용히 버리지도 않는다:
            // 운영자가 승인해야 할 것이 있다는 신호다.
            tracing::info!(
                host = %frame.host_name,
                package = %managed.package_name,
                version = %managed.version,
                "agent reports software that is not in the ledger — approval pending?"
            );
        }
        applied += result.rows_affected();
    }

    // ③ 지문이 아직 맞는가 — **왕복 없이 묻는다** (TASK-167 잔여).
    //
    // 프레임은 사양을 안 싣고 그 해시 한 칸만 싣는다. 원장이 든 것과 같으면 우리가
    // 캐시한 `host_info` 가 아직 그 기계를 설명한다는 뜻이고, 다르면 **부품이
    // 바뀌었다**(RAM 증설·디스크 교체·OS 업그레이드).
    //
    // ⚠ **여기서 다시 당기지는 않는다.** 대조 점수는 MAC 겹침이 지배하므로(70점)
    // 사양이 낡아도 재바인딩 제안은 여전히 그 행을 짚는다 — 즉 급한 일이 아니다.
    // 그리고 헬스 경로에서 제어 표면으로 나가면 **한 틱이 세 방향**이 된다. 지금은
    // 알리기만 하고, 다시 당기는 것은 사람이 「지문 조회」로 한다.
    if let Some(host) = &frame.host
        && fingerprint_is_stale(pool, &frame.agent_id, &host.host_info_revision).await?
    {
        tracing::info!(
            agent_id = %frame.agent_id,
            host = %frame.host_name,
            reported = %host.host_info_revision,
            "host specs changed since we last looked — the stored fingerprint is stale"
        );
    }

    Ok(applied)
}

/// 원장이 든 지문이 이 프레임이 말하는 기계와 어긋나는가.
///
/// **빈 리비전은 「모른다」이지 「달라졌다」가 아니다** — 양쪽 다 그렇다. agent 가
/// 자기를 설명하지 못한 프레임(`platform()` 실패)이 멀쩡한 캐시를 의심하게 만들면
/// 안 되고, 원장이 비어 있는 것은 **아직 한 번도 안 물어본 호스트**라는 뜻이지
/// 낡았다는 뜻이 아니다(그 사실은 화면의 「지문 조회」가 이미 말한다).
///
/// # Errors
///
/// 데이터베이스 오류.
pub async fn fingerprint_is_stale(
    pool: &PgPool,
    agent_id: &str,
    reported: &str,
) -> Result<bool, sqlx::Error> {
    if reported.is_empty() {
        return Ok(false);
    }

    // 감독자 행에만 지문이 붙는다(0034 CHECK) — `agent_id` 가 그 행을 유일하게 짚는다.
    let stored: Option<Option<String>> =
        sqlx::query_scalar("SELECT host_info_revision FROM sw_instances WHERE agent_id = $1")
            .bind(agent_id)
            .fetch_optional(pool)
            .await?;

    Ok(matches!(stored, Some(Some(stored)) if stored != reported))
}

#[tonic::async_trait]
impl AgentReportingService for AgentReporting {
    async fn report_health(
        &self,
        request: Request<Streaming<pb::HealthReport>>,
    ) -> Result<Response<pb::HealthAck>, Status> {
        let mut stream = request.into_inner();
        let mut accepted_frames = 0u64;

        while let Some(frame) = stream.next().await {
            let frame = frame?;
            if frame.host_name.trim().is_empty() {
                return Err(Status::invalid_argument("host_name is required"));
            }

            if let Some(host) = &frame.host
                && !host.degraded_reason.is_empty()
            {
                // 지표를 못 읽는 것과 호스트가 죽은 것은 다르다. 프레임이 왔다는
                // 사실 자체가 후자를 배제하므로, 사유는 경고로만 남긴다.
                tracing::warn!(
                    host = %frame.host_name,
                    reason = %host.degraded_reason,
                    "agent reports degraded host indicators"
                );
            }

            match apply_frame(&self.pool, &frame).await {
                Ok(_) => accepted_frames += 1,
                // **스트림을 끊지 않는다.** 한 프레임의 DB 오류로 연결을 닫으면
                // agent 는 재연결 폭풍을 만들고, 그동안 그 호스트는 통째로 안 보인다.
                Err(e) => tracing::error!(
                    host = %frame.host_name,
                    error = %e,
                    "could not apply a health frame"
                ),
            }
        }

        Ok(Response::new(pb::HealthAck {
            envelope: None,
            accepted_frames,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_states_map_onto_the_ledger_vocabulary() {
        assert_eq!(
            state_label(pb::SoftwareState::SoftwareRunning as i32),
            "Running"
        );
        assert_eq!(
            state_label(pb::SoftwareState::SoftwareStopped as i32),
            "Stopped"
        );
        assert_eq!(
            state_label(pb::SoftwareState::SoftwareUnreachable as i32),
            "Unreachable"
        );
    }

    #[test]
    fn an_unknown_state_is_unknown_not_a_broken_stream() {
        // `sw_instances_state_check` 는 넷만 받는다. 모르는 값을 그대로 쓰면
        // 제약 위반이 스트림을 끊는다.
        assert_eq!(state_label(9_999), "Unknown");
        assert_eq!(
            state_label(pb::SoftwareState::Unspecified as i32),
            "Unknown"
        );
    }
}
