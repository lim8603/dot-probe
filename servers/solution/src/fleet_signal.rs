//! `FleetSignalService` — Fleet 가 말하고 **Solution 이 듣는다** (TASK-064 ④-c-①).
//!
//! 새 방향(ADR-048 §B-2): ④-b-②b 가 로봇을 안전한 곳에 세우고 붙들면, 관제(Fleet)는 그
//! 사실을 **신호로 넘기고** Solution 이 받아 원장에 세운다 — 파일·매니페스트·설치는
//! Solution 이 소유한다. 이 표면은 **방향만** 세운다(④-c-①): 신호를 받아 `sw_update_signals`
//! 에 남긴다. 그 신호로 실제 Stage/Install 을 거는 것은 ④-c-②, 설치가 끝나 관제의 hold 를
//! 푸는 것은 ④-c-③ 이다.
//!
//! **agent 표면(47420)과 다른 포트**에 산다 — 청중이 agent 가 아니라 Fleet 이다(Master #155).
//! serial→로봇 해소는 여기서, `agent_id` 해소(어느 호스트가 까나)는 ④-c-② 몫이다.

use probe_proto::fleetsignal as pb;
use probe_proto::fleetsignal::fleet_signal_service_server::FleetSignalService;
use sqlx::PgPool;
use tonic::{Request, Response, Status};

/// Fleet 신호 표면의 기본 주소. **agent 표면(47420)과 다른 포트** — 청중이 다르다
/// (Master #155). 같은 47xxx 묶음의 다음 자리.
pub const DEFAULT_FLEET_SIGNAL_ADDR: &str = "0.0.0.0:47421";

/// 거절 사유 토큰 — 자유 문장이 아니라 닫힌 토큰(Fleet 의 `RejectionReason` 과 같은 규율:
/// 부르는 쪽이 이 값으로 분기하지 문장을 파싱하지 않는다).
const REASON_UNKNOWN_ROBOT: &str = "unknown_robot";

/// Fleet 의 업데이트 준비 신호를 받는 쪽.
pub struct FleetSignal {
    pool: PgPool,
}

impl FleetSignal {
    /// 원장에 쓰는 풀로 표면을 연다.
    #[must_use]
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[tonic::async_trait]
impl FleetSignalService for FleetSignal {
    async fn robot_ready_for_update(
        &self,
        request: Request<pb::RobotReadyForUpdateRequest>,
    ) -> Result<Response<pb::RobotReadyForUpdateResponse>, Status> {
        let req = request.into_inner();
        let serial = req.robot_serial.trim();
        let release_id = req.release_id.trim();
        if serial.is_empty() {
            return Err(Status::invalid_argument("robot_serial is required"));
        }
        if release_id.is_empty() {
            return Err(Status::invalid_argument("release_id is required"));
        }

        // 시리얼을 원장의 로봇으로 해소한다 — 모르는 로봇이면 신호를 세우지 않는다
        // (accepted = false). Fleet 과 Solution 이 로스터를 다르게 아는 것은 운영자가
        // 고칠 일이지, 유령에 대한 신호를 원장에 남길 이유가 아니다.
        let instance_id: Option<uuid::Uuid> =
            sqlx::query_scalar("SELECT id FROM robot_instances WHERE serial_number = $1")
                .bind(serial)
                .fetch_optional(&self.pool)
                .await
                .map_err(|e| Status::internal(format!("could not resolve robot serial: {e}")))?;

        let Some(instance_id) = instance_id else {
            return Ok(Response::new(pb::RobotReadyForUpdateResponse {
                envelope: None,
                accepted: false,
                reason: REASON_UNKNOWN_ROBOT.to_owned(),
            }));
        };

        sqlx::query(
            "INSERT INTO sw_update_signals (robot_serial, robot_instance_id, release_id)
             VALUES ($1, $2, $3)",
        )
        .bind(serial)
        .bind(instance_id)
        .bind(release_id)
        .execute(&self.pool)
        .await
        .map_err(|e| Status::internal(format!("could not record the readiness signal: {e}")))?;

        tracing::info!(
            robot = %serial,
            release = %release_id,
            "fleet signalled a robot ready for a software update"
        );

        Ok(Response::new(pb::RobotReadyForUpdateResponse {
            envelope: None,
            accepted: true,
            reason: String::new(),
        }))
    }
}
