//! 원격 조작 REST 표면 (TASK-160 슬라이스 1).
//!
//! **RPC 는 이미 다 있다** — 발견·승인(#142) · 기동/정지(#143) · Stage/Install(#144) ·
//! 헬스(#143). 없던 것은 **화면이 부를 자리**뿐이었다. ADR-046 이 정한 *"사람이
//! 클릭한다"* 의 그 클릭이 지금까지 example 바이너리로만 있었다.
//!
//! # 어느 agent 에게 말하는가
//!
//! 조작은 **설치본**에 걸리는데 말을 듣는 것은 **그 호스트의 agent** 다. 둘을 잇는 줄이
//! `agent_instance_id` 이고(ADR-030 Amendment 1), 그래서 이 모듈은 조직 상속과 **같은
//! 줄을 탄다** — 상속이 끊긴 행은 조작도 못 한다는 뜻이고, 그것이 맞다.
//!
//! | 행 | 누구에게 말하나 |
//! |---|---|
//! | agent 자신 (`agent_id` 있음) | 자기 주소 |
//! | 그 호스트의 다른 설치본 | `agent_instance_id` 가 가리키는 행의 주소 |
//! | 어느 agent 에도 안 매인 수동 등록분 | **아무에게도** — 409 로 거절한다 |
//!
//! # 상태는 요청이 아니라 관측으로 쓴다
//!
//! `Control` 은 **거부될 수 있다**(#143 — 아래 축이 `QuerySafety` 를 먼저 묻는다).
//! 그래서 조작이 성공해도 원장에 `Running` 을 적지 않는다. **조작 → 재관측 → 그 결과를
//! 적는다.** 화면이 보는 값은 언제나 *누가 무엇을 요청했나*가 아니라 *지금 무엇이
//! 도는가*다.
//!
//! # 관측을 원장에 쓰는 곳은 한 곳이다
//!
//! `GetStatus` 응답을 헬스 프레임 모양으로 옮겨 [`apply_frame`](crate::agent_reporting)
//! 에 넘긴다. 헬스 스트림과 **같은 문장**이 원장을 쓴다 — 두 벌로 두면 한쪽만 고쳐진 채
//! 갈라지고, #146 이 고친 결함이 정확히 그 부류였다.

use std::time::Duration;

use axum::extract::{Path, State};
use axum::response::Response;
use axum::routing::post;
use axum::{Json, Router};
use probe_proto::agent as pb;
use serde::Deserialize;
use tonic::transport::Channel;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::app::AppState;
use crate::error::{ApiError, ApiResult};
use crate::page::json_with_etag;

/// 제어 표면에 붙는 데 주는 시간. `agent_discovery` 와 같은 값이다 — 사람이 버튼을
/// 누르고 기다리는 경로라 길게 잡을 자리가 아니다.
const CONTROL_TIMEOUT: Duration = Duration::from_secs(3);

/// 화면이 보낼 수 있는 조작. 어휘를 닫아 둔다 — 자유 문자열이면 오타가 **조용히
/// 아무 일도 안 하는 요청**이 된다.
const VERBS: [&str; 3] = ["Start", "Stop", "Restart"];

/// 조작 대상 한 줄 — 설치본과 **그 호스트 agent** 를 함께 푼 것.
///
/// `pub(crate)` 인 것은 신호 트리거 설치(`sw_update_installer`, ④-c-②)가 같은 해소를
/// 재사용하기 때문이다 — 사람이 클릭하든 관제가 신호하든 *"어느 agent 에게 말하나"* 는
/// 한 조인이 답한다.
pub(crate) struct Target {
    pub(crate) instance_id: Uuid,
    /// 이 설치본의 계열 이름. `Control` 이 이 이름으로 대상을 고른다.
    pub(crate) package_name: String,
    /// 말을 들을 agent 행의 `agent_id`. 관측 결과를 원장에 쓸 때의 열쇠다.
    pub(crate) agent_id: String,
    /// 그 agent 의 호스트 이름 — 프레임이 함께 싣는다.
    pub(crate) agent_host_name: String,
    /// `ip:port`. 승인이 **관측한 출처**를 그대로 쓴다.
    pub(crate) agent_address: String,
    /// **그 호스트의 OS** — 정확히는 감독자 agent 가 깔린 빌드의 OS 다. 설치가
    /// 고를 아티팩트를 이 값 하나가 가른다(§D3 — 거르는 것은 OS 하나다).
    pub(crate) agent_os: String,
    /// 이 설치본이 **어느 기계에 결속됐는가** (0030). 로봇이든 설비든 하나라도
    /// 채워져 있으면 강제 종료(B46-B)는 관제-안전 질의 없이 열리지 않는다 — 이
    /// 값이 그 판정의 재료다. 둘 다 `None` 이면 호스트는 어떤 기계도 아니다.
    pub(crate) robot_instance_id: Option<Uuid>,
    pub(crate) equipment_id: Option<Uuid>,
}

#[derive(sqlx::FromRow)]
struct TargetRow {
    instance_id: Uuid,
    package_name: String,
    agent_id: Option<String>,
    agent_host_name: String,
    agent_address: Option<String>,
    agent_os: String,
    robot_instance_id: Option<Uuid>,
    equipment_id: Option<Uuid>,
}

/// 설치본 하나를 조작 대상으로 푼다.
///
/// **자기참조 조인 하나로 세 경우가 다 풀린다** — agent 행은 `agent_instance_id` 가
/// 비어 있어 `COALESCE` 가 자기 id 를 집고, 상속받는 행은 감독자와 조인되며, 어디에도
/// 안 매인 행은 자기 자신과 조인된 뒤 `agent_id` 가 비어 있어 아래에서 걸린다.
pub(crate) async fn resolve(pool: &sqlx::PgPool, id: Uuid) -> ApiResult<Target> {
    let row: Option<TargetRow> = sqlx::query_as(
        "SELECT si.id                 AS instance_id,
                p.name                AS package_name,
                ag.agent_id           AS agent_id,
                ag.host_name          AS agent_host_name,
                ag.host_address       AS agent_address,
                aga.os                AS agent_os,
                si.robot_instance_id  AS robot_instance_id,
                si.equipment_id       AS equipment_id
           FROM sw_instances si
           JOIN sw_release_artifacts a ON a.id = si.artifact_id
           JOIN sw_releases r ON r.id = a.release_id
           JOIN sw_packages p ON p.id = r.package_id
           JOIN sw_instances ag ON ag.id = COALESCE(si.agent_instance_id, si.id)
           JOIN sw_release_artifacts aga ON aga.id = ag.artifact_id
          WHERE si.id = $1",
    )
    .bind(id)
    .fetch_optional(pool)
    .await?;

    let row = row.ok_or(ApiError::NotFound)?;

    // **매이지 않은 행은 조작할 수 없다.** 원격은 agent 를 통해서만 존재하므로
    // (ADR-046) 이것은 결함이 아니라 그 설치본의 사실이다 — 브로드캐스트가 안 닿는
    // 현장의 수동 등록분이 정확히 이 상태이고, 원장에 남아 있는 것 자체는 맞다.
    let (Some(agent_id), Some(agent_address)) = (row.agent_id, row.agent_address) else {
        return Err(ApiError::Conflict(
            "this instance is not tied to a host agent — remote operations exist only through one"
                .to_owned(),
        ));
    };

    Ok(Target {
        instance_id: row.instance_id,
        package_name: row.package_name,
        agent_id,
        agent_host_name: row.agent_host_name,
        agent_address,
        agent_os: row.agent_os,
        robot_instance_id: row.robot_instance_id,
        equipment_id: row.equipment_id,
    })
}

pub(crate) type ControlClient =
    pb::agent_control_service_client::AgentControlServiceClient<Channel>;

/// agent 제어 표면에 붙는다. 못 붙으면 `None` — 부르는 쪽이 그 사실을 원장에 적는다.
///
/// 스킴은 `endpoint_for` 가 환경의 TLS 재료로 정한다(mTLS 를 켜면 `https`) — agent 제어
/// 표면은 이미 client-cert 를 요구하며 서빙하므로(agent `serve`), 여기서 손으로 `http://`
/// 를 박으면 그 순간 이 붙기만 조용히 죽는다.
pub(crate) async fn connect(target: &Target) -> Option<ControlClient> {
    let endpoint = probe_tls::grpc::endpoint_for(&target.agent_address).ok()?;
    let channel = endpoint
        .connect_timeout(CONTROL_TIMEOUT)
        .connect()
        .await
        .ok()?;
    Some(ControlClient::new(channel))
}

/// 닿지 않는다는 사실을 원장에 적는다 — **그 호스트의 모든 행**에.
///
/// agent 에 못 닿으면 그 위의 설치본에 대해 아는 것이 없다. 옛 상태를 그대로 두면
/// 화면은 *"실행 중"* 이라고 말하는데 확인할 방법은 없는 상태가 된다.
async fn mark_unreachable(pool: &sqlx::PgPool, agent_id: &str) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE sw_instances si
            SET state = 'Unreachable', updated_at = now()
           FROM sw_instances ag
          WHERE ag.agent_id = $1
            AND (si.id = ag.id OR si.agent_instance_id = ag.id)",
    )
    .bind(agent_id)
    .execute(pool)
    .await?;
    Ok(())
}

/// agent 에게 묻고 그 답을 원장에 적는다.
async fn observe(pool: &sqlx::PgPool, target: &Target) -> Result<(), sqlx::Error> {
    let Some(mut client) = connect(target).await else {
        return mark_unreachable(pool, &target.agent_id).await;
    };

    let Ok(status) = client
        .get_status(pb::GetStatusRequest { envelope: None })
        .await
    else {
        return mark_unreachable(pool, &target.agent_id).await;
    };
    let status = status.into_inner();

    crate::agent_reporting::apply_frame(
        pool,
        &pb::HealthReport {
            envelope: None,
            agent_id: target.agent_id.clone(),
            host_name: target.agent_host_name.clone(),
            host: None,
            managed: status.managed,
            agent_uptime_secs: status.uptime_secs,
        },
    )
    .await?;

    // **agent 자신은 자기 원장에 없다** — `managed` 는 agent 가 *감독하는* 것들이라
    // 자기 자신이 빠져 있다. 그런데 답했다는 사실 자체가 증거다.
    sqlx::query(
        "UPDATE sw_instances
            SET state = 'Running', last_seen_at = now(), updated_at = now()
          WHERE agent_id = $1",
    )
    .bind(&target.agent_id)
    .execute(pool)
    .await?;

    Ok(())
}

/// 조작 뒤 그 설치본의 현재 행을 돌려준다 — 화면이 한 왕복으로 갱신된다.
async fn current(state: &AppState, id: Uuid) -> ApiResult<Response> {
    let row = sqlx::query_as::<_, super::sw_instances::SwInstance>(
        "SELECT * FROM sw_instances_list WHERE id = $1",
    )
    .bind(id)
    .fetch_optional(&state.pool)
    .await?
    .ok_or(ApiError::NotFound)?;
    Ok(json_with_etag(row.updated_at, row))
}

/// 화면이 보내는 조작.
#[derive(Debug, Deserialize, ToSchema)]
pub struct ControlRequest {
    /// `Start` / `Stop` / `Restart`.
    pub verb: String,
}

fn verb_of(raw: &str) -> ApiResult<pb::ControlVerb> {
    match raw {
        "Start" => Ok(pb::ControlVerb::ControlStart),
        "Stop" => Ok(pb::ControlVerb::ControlStop),
        "Restart" => Ok(pb::ControlVerb::ControlRestart),
        _ => Err(ApiError::Validation(format!(
            "verb must be one of {}",
            VERBS.join(" / ")
        ))),
    }
}

/// 화면이 고르는 것 — **계열과 버전**이다. OS 는 고르지 않는다.
///
/// 아티팩트 id 를 화면이 계산해 보내게 하면 *"설치를 가르는 것은 OS 하나"* 라는
/// 규칙이 **화면에 살게 된다**(§D3). 그러면 두 번째 호출자가 생길 때 그 규칙도
/// 복제되고, 한쪽만 고쳐진 채 갈라진다.
#[derive(Debug, Deserialize, ToSchema)]
pub struct InstallRequest {
    /// 어느 계열을 깔 것인가.
    pub package_id: Uuid,
    /// 그 계열의 어느 버전인가.
    pub version: String,
}

/// `(계열, 버전, 그 호스트 OS)` 로 빌드 하나를 집는다.
///
/// 없으면 **결함이 아니라 사실**이다 — 그 버전이 이 OS 로 빌드되지 않았다는 뜻이고,
/// 사유에 OS 를 적어야 운영자가 *"Linux 빌드를 올려야겠구나"* 를 안다.
async fn resolve_artifact(pool: &sqlx::PgPool, body: &InstallRequest, os: &str) -> ApiResult<Uuid> {
    let found: Option<(Uuid,)> = sqlx::query_as(
        "SELECT a.id
           FROM sw_release_artifacts a
           JOIN sw_releases r ON r.id = a.release_id
          WHERE r.package_id = $1 AND r.version = $2 AND a.os = $3",
    )
    .bind(body.package_id)
    .bind(&body.version)
    .bind(os)
    .fetch_optional(pool)
    .await?;

    found.map(|(id,)| id).ok_or_else(|| {
        ApiError::Conflict(format!(
            "version {} has no {os} build — installing is decided by the host OS alone",
            body.version
        ))
    })
}

/// 스트림 하나를 끝까지 읽는다 — **실패는 마지막 프레임**이다(#144 D1).
///
/// 두 국면이 같은 모양으로 실패하므로 프레임에서 사유를 뽑는 일만 호출자가 준다.
async fn drain<T>(
    mut stream: tonic::Streaming<T>,
    phase: &str,
    fail: impl Fn(&T) -> Option<String>,
) -> ApiResult<()> {
    loop {
        let next = stream.message().await.map_err(|e| {
            ApiError::Conflict(format!(
                "the host agent broke off during {phase} ({:?}): {}",
                e.code(),
                e.message()
            ))
        })?;
        let Some(frame) = next else { return Ok(()) };
        if let Some(reason) = fail(&frame) {
            return Err(ApiError::Conflict(format!("{phase} failed: {reason}")));
        }
    }
}

/// 두 국면(내려받기 → 설치)을 이어 한 아티팩트를 그 agent 에 깐다.
///
/// **사람이 누르든(REST) 관제가 신호하든(④-c-②) 같은 문장이 설치를 건다** — 두 벌로
/// 두면 프로토콜 필드가 바뀔 때 한쪽만 고쳐진 채 갈라진다(#146 이 고친 결함의 부류).
/// 두 경로가 다른 것은 **안전 근거** 하나뿐이다: 사람이 방금 그 기계를 봤는가
/// (`HumanAtSite`), 아니면 관제가 안전한 곳에 세워 배차를 붙들어 뒀는가
/// (`FleetPrepared`). 그래서 그 값과 개체값만 호출자가 준다.
///
/// `Stage` 는 바이트만 내리고 설치하지 않는다(로봇이 일하는 중에도 돈다). `Install` 만
/// 안전 조건을 요구하고(ADR-048 §Decision 1), 그 조건의 관제 쪽 넷을 **누가 만들었는지**
/// 가 `safety_basis` 다. 진행률은 흘리지 않고 **실패는 마지막 프레임**으로만 읽는다.
pub(crate) async fn stage_and_install(
    client: &mut ControlClient,
    artifact_id: Uuid,
    safety_basis: pb::SafetyBasis,
    instance_config: std::collections::HashMap<String, String>,
) -> ApiResult<()> {
    // ① 내려받기. 해시·서명·이름은 **비운다** — 스트림이 원장에서 읽어 실어 오고,
    //    채워 보내면 agent 가 대조해 어긋날 때 받지 않는다(`stage::reconcile`).
    let staging = client
        .stage(pb::StageCommand {
            envelope: None,
            release_id: artifact_id.to_string(),
            download_url: String::new(),
            package_hash: String::new(),
            signature: String::new(),
            package_name: String::new(),
            version: String::new(),
        })
        .await
        .map_err(|e| {
            ApiError::Conflict(format!(
                "the host agent refused to stage ({:?}): {}",
                e.code(),
                e.message()
            ))
        })?
        .into_inner();
    drain(staging, "staging", |p: &pb::TransferProgress| {
        (!p.error_message.is_empty()).then(|| p.error_message.clone())
    })
    .await?;

    // ② 설치. 매니페스트는 **비운다** — 정본은 아티팩트 안의 `probe-manifest.json`
    //    이고, 명령이 다른 것을 실어 보내면 agent 가 거절한다(ADR-048 Amendment 1).
    let installing = client
        .install(pb::InstallCommand {
            envelope: None,
            release_id: artifact_id.to_string(),
            manifest: None,
            instance_config,
            safety_basis: safety_basis as i32,
        })
        .await
        .map_err(|e| {
            ApiError::Conflict(format!(
                "the host agent refused to install ({:?}): {}",
                e.code(),
                e.message()
            ))
        })?
        .into_inner();
    drain(installing, "installing", |p: &pb::InstallProgress| {
        (p.state == pb::InstallState::InstallFailed as i32).then(|| {
            if p.message.is_empty() {
                "the agent did not say why".to_owned()
            } else {
                p.message.clone()
            }
        })
    })
    .await?;

    Ok(())
}

/// 원격 조작 라우트.
pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/sw-instances/{id}/observe", post(observe_one))
        .route("/sw-instances/{id}/control", post(control_one))
        .route("/sw-instances/{id}/force-stop", post(force_stop_one))
        .route("/sw-instances/{id}/install", post(install_one))
}

/// `POST /sw-instances/{id}/observe` — **「상태 확인」**.
///
/// 조작이 아니라 질의다. 그래서 「연결 끊김」에서도 열려 있어야 하고(시안 A-6), 그것이
/// 끊긴 행이 화면으로 돌아오는 유일한 길이다.
#[utoipa::path(
    post, path = "/api/v1/sw-instances/{id}/observe",
    params(("id" = Uuid, Path, description = "설치본 id")),
    responses(
        (status = 200, description = "관측 후의 설치본"),
        (status = 404, description = "없는 설치본"),
        (status = 409, description = "어느 agent 에도 매이지 않았다"),
    ),
    tag = "sw-instances"
)]
async fn observe_one(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    user: crate::auth::AuthUser,
) -> ApiResult<Response> {
    // 질의는 조작보다 낮은 문이어야 하지만, 지금은 **설치와 같은 선**을 쓴다(권한 모델
    // 전면 재정립은 이월 B34). 낮추는 것은 그 결정과 함께 한다.
    crate::auth::require_sw_install(&user)?;
    let target = resolve(&state.pool, id).await?;
    observe(&state.pool, &target).await?;
    current(&state, id).await
}

/// `POST /sw-instances/{id}/control` — 기동 · 정지 · 재기동.
///
/// **거부는 오류가 아니다.** 아래 축이 안전을 이유로 거절하면 그 사유를 그대로 409 로
/// 올린다 — 화면이 *"요청했고 거절됐다"* 를 말할 수 있어야 한다(#143).
#[utoipa::path(
    post, path = "/api/v1/sw-instances/{id}/control",
    params(("id" = Uuid, Path, description = "설치본 id")),
    request_body = ControlRequest,
    responses(
        (status = 200, description = "조작 후 재관측된 설치본"),
        (status = 404, description = "없는 설치본"),
        (status = 409, description = "매이지 않았거나, 아래 축이 거절했다"),
        (status = 422, description = "모르는 verb"),
    ),
    tag = "sw-instances"
)]
async fn control_one(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    user: crate::auth::AuthUser,
    Json(body): Json<ControlRequest>,
) -> ApiResult<Response> {
    crate::auth::require_sw_install(&user)?;
    let verb = verb_of(&body.verb)?;
    let target = resolve(&state.pool, id).await?;

    let Some(mut client) = connect(&target).await else {
        mark_unreachable(&state.pool, &target.agent_id).await?;
        return Err(ApiError::Conflict(format!(
            "the host agent at {} did not answer — nothing was requested",
            target.agent_address
        )));
    };

    let ack = client
        .control(pb::ControlCommand {
            envelope: None,
            package_name: target.package_name.clone(),
            verb: verb as i32,
        })
        .await
        // **`Status` 를 그대로 쓰지 않는다.** `Display` 가 `details: []` 와
        // `MetadataMap { headers: {…} }` 까지 뱉어서, 운영자가 읽어야 할 한 문장이
        // 전송 계층 덤프에 묻힌다. 사유는 `message()` 한 줄이고 코드는 그 옆이다.
        .map_err(|e| {
            ApiError::Conflict(format!(
                "the host agent refused the call ({:?}): {}",
                e.code(),
                e.message()
            ))
        })?
        .into_inner();

    if !ack.accepted {
        // 거절 사유는 아래 축이 안다(작업 중 · 안전 조건 미충족). 그대로 올린다 —
        // 우리가 다시 쓰면 운영자가 무엇을 기다려야 하는지가 사라진다.
        return Err(ApiError::Conflict(if ack.error_message.is_empty() {
            "the software refused the request".to_owned()
        } else {
            ack.error_message
        }));
    }

    // **요청이 받아들여진 것과 상태가 바뀐 것은 다르다.** 다시 물어서 적는다.
    observe(&state.pool, &target).await?;
    current(&state, target.instance_id).await
}

/// `POST /sw-instances/{id}/force-stop` — **강제 종료** (B46-B).
///
/// 정상 정지([`control_one`])와 두 자리에서 갈린다.
///
/// **등급이 한 칸 위다** — `require_force_stop`(Developer 전용)이다. 정상 조작은
/// Administrator 인데, 이것은 안전 질의를 건너뛰는 유일한 조작이라 사다리 맨 위에
/// 둔다(Master #147, `solution:forceStop`).
///
/// **개체에 결속된 설치본은 거절한다.** 로봇·설비에 매인 프로세스를 안전 판정 없이
/// 죽이는 것은 *"작업 중인 로봇이었는가"* 를 아무도 묻지 않는 것이다 — 그 판정은
/// 관제가 로봇을 안전한 곳에 세우는 경로(TASK-064 ④)로 와야 한다. B46-B 는
/// **호스트 레벨(비결속) 프로세스만** 연다. 결속분은 409 로 돌려보내고, 관제-안전
/// 경로는 후속이다.
///
/// 본문은 없다 — 대상은 경로가 주고, verb 는 이 엔드포인트가 곧 `ForceStop` 이다.
/// 성공하면 정상 조작과 같이 **재관측한 행**을 돌려준다(강제 종료 뒤엔 `Stopped`).
#[utoipa::path(
    post, path = "/api/v1/sw-instances/{id}/force-stop",
    params(("id" = Uuid, Path, description = "설치본 id")),
    responses(
        (status = 200, description = "강제 종료 후 재관측된 설치본"),
        (status = 403, description = "Developer 등급이 아니다"),
        (status = 404, description = "없는 설치본"),
        (status = 409, description = "매이지 않았거나, 개체에 결속돼 관제 질의가 먼저 필요하다"),
    ),
    tag = "sw-instances"
)]
async fn force_stop_one(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    user: crate::auth::AuthUser,
) -> ApiResult<Response> {
    crate::auth::require_force_stop(&user)?;
    let target = resolve(&state.pool, id).await?;

    // 안전 경계 — 개체(로봇·설비)에 결속된 설치본은 관제-안전 질의 없이 강제
    // 종료하지 않는다(B46-B 는 비결속 호스트 프로세스만 연다).
    if target.robot_instance_id.is_some() || target.equipment_id.is_some() {
        return Err(ApiError::Conflict(
            "this instance is bound to a robot or equipment — force-stop needs a control-plane \
             safety check first (bring the machine to a safe state); host-level processes only"
                .to_owned(),
        ));
    }

    let Some(mut client) = connect(&target).await else {
        mark_unreachable(&state.pool, &target.agent_id).await?;
        return Err(ApiError::Conflict(format!(
            "the host agent at {} did not answer — nothing was force-stopped",
            target.agent_address
        )));
    };

    let ack = client
        .control(pb::ControlCommand {
            envelope: None,
            package_name: target.package_name.clone(),
            verb: pb::ControlVerb::ControlForceStop as i32,
        })
        .await
        .map_err(|e| {
            ApiError::Conflict(format!(
                "the host agent refused the call ({:?}): {}",
                e.code(),
                e.message()
            ))
        })?
        .into_inner();

    if !ack.accepted {
        return Err(ApiError::Conflict(if ack.error_message.is_empty() {
            "the host agent could not force-stop the process".to_owned()
        } else {
            ack.error_message
        }));
    }

    // 강제 종료해도 상태는 **관측으로** 쓴다 — agent 가 자리를 `Stopped` 로 적었고,
    // 재관측이 그 사실을 원장에 옮긴다(control 과 같은 관용구).
    observe(&state.pool, &target).await?;
    current(&state, target.instance_id).await
}

/// `POST /sw-instances/{id}/install` — **「패키지 설치」**.
///
/// `{id}` 는 **주소일 뿐**이다. 이 호출이 하는 말은 *"이 설치본이 사는 호스트에
/// 저것을 깔아라"* 이고, 실제로 말을 듣는 것은 언제나 그 호스트의 agent 다
/// (`resolve` 가 셋을 한 조인으로 푼다). 화면이 이 버튼을 감독자 행에만 다는 것은
/// 사람이 읽기 좋은 자리라서이지 서버의 제약이 아니다.
///
/// # 두 국면을 여기서 잇는다
///
/// `Stage` 는 바이트만 내리고 **설치하지 않는다** — 로봇이 일하는 중에도 돈다.
/// `Install` 만 안전 조건을 요구한다(ADR-048 §Decision 1). 화면에서는 한 번의
/// 클릭이므로 **둘을 여기서 이어 준다.** 진행률은 흘리지 않고 마지막 상태만
/// 돌려준다 — 시안에 진행률 자리가 없고, 그것을 만들면 SSE/WS 축이 함께 열린다.
///
/// # 안전 근거는 「사람이 현장에 있었다」이다
///
/// 화면에서 사람이 누른 첫 설치는 관제가 만든 안전이 아니다 — 관리 대상이 아직
/// 없어 물을 상대가 없고, 판정자는 방금 그 기계를 본 사람이다(TASK-065).
///
/// ⚠ **오래 걸린다.** 아티팩트가 256 MB 까지 갈 수 있고 그 전송이 이 요청 안에서
/// 끝난다. 지금은 그것이 맞다 — 사람이 버튼을 누르고 결과를 기다리는 경로다.
/// 비동기 작업으로 뺄지는 진행률 표시가 필요해지는 시점에 함께 판단한다.
#[utoipa::path(
    post, path = "/api/v1/sw-instances/{id}/install",
    params(("id" = Uuid, Path, description = "설치가 걸릴 호스트의 설치본 id")),
    request_body = InstallRequest,
    responses(
        (status = 200, description = "설치 후 재관측된 설치본"),
        (status = 404, description = "없는 설치본"),
        (status = 409, description = "매이지 않았거나, 그 OS 빌드가 없거나, 아래 축이 거절했다"),
    ),
    tag = "sw-instances"
)]
async fn install_one(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    user: crate::auth::AuthUser,
    Json(body): Json<InstallRequest>,
) -> ApiResult<Response> {
    crate::auth::require_sw_install(&user)?;
    let target = resolve(&state.pool, id).await?;
    // **OS 는 호스트가 정한다** — 요청이 아니라 원장이 그 값을 든다.
    let artifact_id = resolve_artifact(&state.pool, &body, &target.agent_os).await?;

    let Some(mut client) = connect(&target).await else {
        mark_unreachable(&state.pool, &target.agent_id).await?;
        return Err(ApiError::Conflict(format!(
            "the host agent at {} did not answer — nothing was installed",
            target.agent_address
        )));
    };

    // 두 국면을 잇는 문장은 신호 트리거(④-c-②)와 **공유한다**. 사람이 누른 이 경로의
    // 안전 근거는 `HumanAtSite` 이고, 개체값은 **아직 화면에 없다**(TASK-065 결정 2).
    stage_and_install(
        &mut client,
        artifact_id,
        pb::SafetyBasis::HumanAtSite,
        std::collections::HashMap::default(),
    )
    .await?;

    // 설치가 원장에 새 줄을 만드는 것은 **헬스 프레임**이다 — 여기서 직접 쓰지
    // 않는다(그러면 원장을 쓰는 문장이 두 벌이 되고, #146 이 고친 결함이 그 부류다).
    observe(&state.pool, &target).await?;
    current(&state, target.instance_id).await
}
