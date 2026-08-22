//! `sw_instances` — 소프트웨어 3층의 3층, 설치본 (ADR-046, TASK-159).
//!
//! **인스턴스는 기록이 아니라 원격 손이다** (Master #141): probe-agent 를 호스트에
//! 심어 두면 그 호스트에 주문 시뮬·로봇 시뮬·관제·로봇 주행을 화면에서 올린다.
//! 그래서 이 모듈이 답해야 하는 질문은 *"어느 조직에서 어떤 모델·버전이 도는가"* 이고,
//! 그 답은 원격 운영 능력의 부산물이다.
//!
//! **층 관계** — `SwPackage`(계열=모델) → `SwRelease`(버전) → `SwReleaseArtifact`(OS별
//! 빌드) → `SwInstance`(설치본). 0031 이 세 층을 전부 실체화했다.
//!
//! **설치본이 가리키는 것은 아티팩트다** (TASK-160 §D2) — 호스트에 실제로 깔린 것은
//! **OS 빌드 하나**이기 때문이다. 계열·버전·OS·배포 대상은 전부 파생이라 뷰가 실어
//! 주고, 그래서 *"이 호스트 OS 의 빌드가 없으면 고를 것이 없다"* 는 설치 규칙이
//! 스키마에서 바로 나온다.
//!
//! **조직은 여기 붙되 호스트당 한 번이다** (ADR-030 Amendment 1) — 조직은 **소유자**
//! 이고 소유는 호스트를 따르므로, 그 호스트의 `probe-agent` 행이 들고 나머지 설치본은
//! `agent_instance_id` 로 **상속**한다. 위 두 층은 벤더 카탈로그라 소유자가 없고,
//! 대신 **제조사**(같은 명부의 다른 역할)를 든다.
//!
//! **범위 밖** — agent 등록 프로토콜(TASK-064) · 원격 설치의 트리거(TASK-065) ·
//! 화면(TASK-160). 지금 생성 경로는 **사람이 등록하는 것**뿐이고, 그것이 agent 가
//! 서고 난 뒤에도 남아야 하는 경로다(브로드캐스트가 안 닿는 현장이 있다).

use std::collections::HashMap;

use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use axum::routing::get;
use axum::{Json, Router};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::prelude::FromRow;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::app::AppState;
use crate::error::{ApiError, ApiResult};
use crate::page::{
    ExactKind, ListSpec, PageParams, Paged, expected_updated_at, fetch_page, json_with_etag,
    stale_or_missing,
};

/// 목록은 뷰를 읽는다 — 한 행이 *조직 × 모델 × 버전* 을 스스로 말해야 하기 때문이다.
/// 쓰기는 기반 테이블(`sw_instances`)로 간다.
const SPEC: ListSpec = ListSpec {
    table: "sw_instances_list",
    sortable: &[
        "host_name",
        "package_name",
        "release_version",
        "state",
        "installed_at",
        "last_seen_at",
        "created_at",
        "updated_at",
    ],
    filter_exact: &[
        ("organization_id", ExactKind::Uuid),
        ("artifact_id", ExactKind::Uuid),
        // 파생 필터 둘 — 시안의 인스턴스 탭이 **계열**로 좁히고(드릴다운 칩), 릴리즈
        // 상세는 *"이 버전이 도는 호스트"* 로 좁힌다. 아티팩트 id 로만 걸 수 있으면
        // 화면이 OS 수만큼 질의를 나눠야 한다.
        ("package_id", ExactKind::Uuid),
        ("release_id", ExactKind::Uuid),
        ("os", ExactKind::Text),
        ("state", ExactKind::Text),
        ("source", ExactKind::Text),
        ("target_device_type", ExactKind::Text),
        // *"이 호스트가 무엇인가"* — 승인 때 사람이 정한다 (0032).
        ("host_kind", ExactKind::Text),
        // *"이 로봇의 소프트웨어는 무엇인가"* — 로봇 상세가 묻는 방향 (TASK-065).
        ("robot_instance_id", ExactKind::Uuid),
        ("equipment_id", ExactKind::Uuid),
    ],
    filter_like: &[
        "host_name",
        "host_address",
        "package_name",
        "release_version",
        // **사람이 아는 이름으로 찾는다.** 로봇 200대 현장에서 인스턴스는 400+ 이고,
        // 호스트 이름은 그 PC 가 태어날 때 받은 이름이라 *"110번 로봇"* 과 이어지지
        // 않는다 — 남는 단서가 IP 뿐이면 눈으로 대조하게 된다(Master #145).
        // 0030 이 결속을 만든 이유가 이것이고, 뷰가 시리얼·설비명을 싣는 이유도 같다.
        "robot_serial_number",
        "equipment_name",
    ],
};

/// 사람이 등록해 넣는 경로. agent 가 서면 `Discovered` 가 늘지만 이쪽은 남는다.
const SOURCES: [&str; 2] = ["Manual", "Discovered"];

/// 원격에서 관측한 상태. 기본이 `Unknown` 인 이유 = **등록은 사람이 하고 상태는 agent 가
/// 말해 주는데 아직 agent 가 없다.** 아무도 안 본 것을 `Running` 이라 적지 않는다.
const STATES: [&str; 5] = [
    "Unknown",
    "Running",
    "Stopped",
    "Unresponsive",
    "Unreachable",
];

/// 이 호스트가 무엇인가 (0032). **패키지의 `target_device_type` 과 다른 층**이다 —
/// 저쪽은 *소프트웨어가 어디 깔리는가*, 이쪽은 *이 기계가 무엇인가*. 그래서 낱말도
/// 다르다(`charger_fw` = 충전기 **펌웨어** vs `Equipment` = **설비**).
pub(crate) const HOST_KINDS: [&str; 3] = ["Server", "Robot", "Equipment"];

/// 목록 행 — 뷰 `sw_instances_list` 의 컬럼과 1:1.
#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct SwInstance {
    pub id: Uuid,
    /// ②' **실제로 깔린 OS 빌드.** 아래 셋은 여기서 파생된다.
    pub artifact_id: Uuid,
    /// **소유자 조직 — 실효값**(ADR-030 Amendment 1). 상속받는 행은 자기 칸이 비어
    /// 있고 이 값은 감독자 행에서 온다. 필터가 이 칸을 타므로 *"A고객사에서 도는
    /// 소프트웨어"* 에 상속분이 함께 나온다.
    pub organization_id: Option<Uuid>,
    /// 위 값이 **감독자에게서 왔는가.** 화면이 읽기 전용으로 그릴 근거다.
    pub organization_inherited: bool,
    /// **자기 호스트의 `probe-agent` 행**(ADR-030 Amendment 1). agent 행 자신은 비어
    /// 있고, 발견 경로가 없는 현장의 수동 등록분도 비어 있다 — 그때는 조직을 직접 든다.
    pub agent_instance_id: Option<Uuid>,
    pub host_name: String,
    pub host_address: Option<String>,
    /// **이 호스트가 무엇인가** — `Server` / `Robot` / `Equipment` (0032).
    /// 승인 때 사람이 정한다. 패키지의 `target_device_type` 과 **다른 층**이다.
    pub host_kind: Option<String>,
    /// 이 행이 **어느 agent** 인가 (0032). 발견·승인이 같은 기계를 두 번 세우지 않게
    /// 하는 열쇠 — 이름은 사람이 고치고 주소는 DHCP 가 고치지만 이것은 안 바뀐다.
    /// agent 행에만 있다.
    pub agent_id: Option<String>,
    pub source: String,
    pub state: String,
    pub installed_at: Option<DateTime<Utc>>,
    pub last_seen_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    /// ② 그 빌드가 속한 버전.
    pub release_id: Uuid,
    /// 호스트 OS — 정확히는 **깔린 빌드의 OS** 다.
    pub os: String,
    /// 그 빌드의 SHA-256. *"도는 것이 원장이 말하는 그 바이트인가"* 를 물을 때.
    pub package_hash: String,
    /// ① 계열.
    pub package_id: Uuid,
    pub package_name: String,
    pub release_version: String,
    /// 계열이 든 배포 대상 **라벨**(TASK-160 §D3) — 설치를 막지 않는다.
    pub target_device_type: String,
    /// 계열의 **공급사**(ADR-030 Amendment 1) — 이 설치본의 소유자와 다른 축이다.
    pub package_manufacturer_id: Option<Uuid>,
    /// 소유자 조직 이름(붙어 있을 때만). 상속분은 감독자의 조직 이름이다.
    pub organization_name: Option<String>,
    /// **어느 개체에 깔린 것인가** (TASK-065 §결정 1). 둘 다 비면 이 호스트는 어떤
    /// 기계도 아니다 — 관제 서버·주문 시뮬이 그렇다(ADR-048 §Context ④).
    pub robot_instance_id: Option<Uuid>,
    /// 설비 쪽 결속. 이월 **B13 의 설비 잔여가 이 칸으로 닫힌다.**
    pub equipment_id: Option<Uuid>,
    /// 사람이 고르는 것은 UUID 가 아니라 시리얼이다.
    pub robot_serial_number: Option<String>,
    /// 설비 이름.
    pub equipment_name: Option<String>,
}

/// 기반 테이블 행 — 쓰기 응답이 이것을 돌려준다(뷰는 읽기 전용이므로 `RETURNING *`
/// 가 파생 컬럼을 못 준다). 목록/상세와 형태가 갈리는 것이 싫지만, 대안은 쓰기마다
/// 조회를 한 번 더 도는 것이라 **왕복 하나를 줄이는 쪽**을 택했다.
#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct SwInstanceRow {
    pub id: Uuid,
    pub artifact_id: Uuid,
    /// **자기 칸**이다 — 뷰의 실효값과 달리 상속분은 여기가 비어 있다.
    pub organization_id: Option<Uuid>,
    pub agent_instance_id: Option<Uuid>,
    pub host_name: String,
    pub host_address: Option<String>,
    /// **이 호스트가 무엇인가** — `Server` / `Robot` / `Equipment` (0032).
    /// 승인 때 사람이 정한다. 패키지의 `target_device_type` 과 **다른 층**이다.
    pub host_kind: Option<String>,
    /// 이 행이 **어느 agent** 인가 (0032). 발견·승인이 같은 기계를 두 번 세우지 않게
    /// 하는 열쇠 — 이름은 사람이 고치고 주소는 DHCP 가 고치지만 이것은 안 바뀐다.
    /// agent 행에만 있다.
    pub agent_id: Option<String>,
    pub source: String,
    pub state: String,
    pub installed_at: Option<DateTime<Utc>>,
    pub last_seen_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub robot_instance_id: Option<Uuid>,
    pub equipment_id: Option<Uuid>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpsertSwInstance {
    /// 어느 **빌드**(계열 × 버전 × OS)가 깔렸는가. 릴리즈가 아니라 아티팩트를 받는
    /// 이유는 §D2 — 호스트에 깔린 것은 OS 빌드 하나다.
    pub artifact_id: Uuid,
    pub host_name: String,
    pub host_address: Option<String>,
    /// **이 호스트가 무엇인가** (0032). 승인이 정하고, 같은 호스트의 다른 설치본은
    /// 그 값을 따라간다 — 분류는 **호스트의 성질**이라 조직과 반대다.
    pub host_kind: Option<String>,
    /// 소유자 조직; `null` 이면 지운다. **`agent_instance_id` 를 함께 주면 거절된다** —
    /// 상속받는 행이 자기 조직을 들면 같은 사실이 두 곳이 되고, 갈린 뒤에는 어느 쪽이
    /// 참인지 정할 방법이 없다 (ADR-030 Amendment 1).
    pub organization_id: Option<Uuid>,
    /// **자기 호스트의 감독자 행.** 설치는 agent 를 통해 일어나므로 만드는 쪽이 이미
    /// 안다 — 조직은 여기서 상속된다.
    pub agent_instance_id: Option<Uuid>,
    #[serde(default = "default_source")]
    pub source: String,
    #[serde(default = "default_state")]
    pub state: String,
    pub installed_at: Option<DateTime<Utc>>,
    pub last_seen_at: Option<DateTime<Utc>>,
    /// **이 설치본이 어느 로봇인가** (TASK-065 §결정 1·3). 입력 시점은 **설치할
    /// 때**다 — 승인 때는 무엇을 깔지 아직 모른다.
    pub robot_instance_id: Option<Uuid>,
    /// 설비 쪽 결속. 로봇과 **동시에는 못 든다**.
    pub equipment_id: Option<Uuid>,
}

fn default_source() -> String {
    "Manual".to_owned()
}

fn default_state() -> String {
    "Unknown".to_owned()
}

/// CHECK 제약에 닿기 전에 어휘를 돌려준다 — 호출자가 제약 이름 대신 고를 값을 본다.
fn validate_vocab(value: &str, allowed: &[&str], field: &str) -> ApiResult<()> {
    if allowed.contains(&value) {
        Ok(())
    } else {
        Err(ApiError::Validation(format!(
            "{field} must be one of {}",
            allowed.join(" / ")
        )))
    }
}

fn validate(body: &UpsertSwInstance) -> ApiResult<()> {
    if body.host_name.trim().is_empty() {
        return Err(ApiError::Validation("host_name must not be empty".into()));
    }
    // 한 설치본은 최대 한 대를 든다. DB CHECK 가 최종 방어선이지만, 여기서 걸러야
    // 호출자가 제약 이름 대신 **무엇이 문제인지**를 읽는다.
    if body.robot_instance_id.is_some() && body.equipment_id.is_some() {
        return Err(ApiError::Validation(
            "a software instance binds to at most one machine — set robot_instance_id or \
             equipment_id, not both"
                .into(),
        ));
    }
    // 상속받는 행은 자기 조직을 들지 않는다 (ADR-030 Amendment 1). DB CHECK 가 최종
    // 방어선이지만, 여기서 걸러야 호출자가 **어느 칸을 비워야 하는지** 읽는다.
    if body.agent_instance_id.is_some() && body.organization_id.is_some() {
        return Err(ApiError::Validation(
            "an instance that inherits from its host agent carries no organization of its own — \
             clear organization_id or clear agent_instance_id"
                .into(),
        ));
    }
    if let Some(kind) = &body.host_kind {
        validate_vocab(kind, &HOST_KINDS, "host_kind")?;
    }
    // 결속은 분류를 따른다 (0032). 어긋나면 둘 중 하나가 거짓인데 **어느 쪽인지 알
    // 방법이 없다.** 반대 방향은 강제하지 않는다 — 분류가 `Robot` 인데 어느 로봇인지
    // 아직 안 정한 상태는 정상이다.
    let kind = body.host_kind.as_deref();
    if body.robot_instance_id.is_some() && kind != Some("Robot") {
        return Err(ApiError::Validation(
            "robot_instance_id requires host_kind = Robot".into(),
        ));
    }
    if body.equipment_id.is_some() && kind != Some("Equipment") {
        return Err(ApiError::Validation(
            "equipment_id requires host_kind = Equipment".into(),
        ));
    }
    validate_vocab(&body.source, &SOURCES, "source")?;
    validate_vocab(&body.state, &STATES, "state")
}

/// `/sw-instances` CRUD routes.
pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/sw-instances", get(list).post(create))
        .route(
            "/sw-instances/{id}",
            get(get_one).put(update).delete(delete),
        )
}

async fn list(
    State(state): State<AppState>,
    Query(raw): Query<HashMap<String, String>>,
) -> ApiResult<Json<Paged<SwInstance>>> {
    let params = PageParams::from_query(&raw)?;
    Ok(Json(fetch_page(&state.pool, &SPEC, &params, None).await?))
}

async fn get_one(State(state): State<AppState>, Path(id): Path<Uuid>) -> ApiResult<Response> {
    let row = sqlx::query_as::<_, SwInstance>("SELECT * FROM sw_instances_list WHERE id = $1")
        .bind(id)
        .fetch_optional(&state.pool)
        .await?
        .ok_or(ApiError::NotFound)?;
    Ok(json_with_etag(row.updated_at, row))
}

async fn create(
    State(state): State<AppState>,
    user: crate::auth::AuthUser,
    Json(body): Json<UpsertSwInstance>,
) -> ApiResult<(StatusCode, Json<SwInstanceRow>)> {
    crate::auth::require_sw_install(&user)?;
    validate(&body)?;
    let row = sqlx::query_as::<_, SwInstanceRow>(
        "INSERT INTO sw_instances
            (artifact_id, organization_id, host_name, host_address, host_kind,
             source, state, installed_at, last_seen_at,
             robot_instance_id, equipment_id, agent_instance_id)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)
         RETURNING *",
    )
    .bind(body.artifact_id)
    .bind(body.organization_id)
    .bind(body.host_name.trim())
    .bind(&body.host_address)
    .bind(&body.host_kind)
    .bind(&body.source)
    .bind(&body.state)
    .bind(body.installed_at)
    .bind(body.last_seen_at)
    .bind(body.robot_instance_id)
    .bind(body.equipment_id)
    .bind(body.agent_instance_id)
    .fetch_one(&state.pool)
    .await?;
    Ok((StatusCode::CREATED, Json(row)))
}

async fn update(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    user: crate::auth::AuthUser,
    headers: HeaderMap,
    Json(body): Json<UpsertSwInstance>,
) -> ApiResult<Response> {
    crate::auth::require_sw_install(&user)?;
    validate(&body)?;
    let expected = expected_updated_at(&headers)?;
    let row = sqlx::query_as::<_, SwInstanceRow>(
        "UPDATE sw_instances SET
            artifact_id = $2, organization_id = $3, host_name = $4, host_address = $5,
            host_kind = $6, source = $7, state = $8, installed_at = $9, last_seen_at = $10,
            robot_instance_id = $11, equipment_id = $12, agent_instance_id = $14,
            updated_at = now()
         WHERE id = $1 AND ($13::timestamptz IS NULL OR updated_at = $13)
         RETURNING *",
    )
    .bind(id)
    .bind(body.artifact_id)
    .bind(body.organization_id)
    .bind(body.host_name.trim())
    .bind(&body.host_address)
    .bind(&body.host_kind)
    .bind(&body.source)
    .bind(&body.state)
    .bind(body.installed_at)
    .bind(body.last_seen_at)
    .bind(body.robot_instance_id)
    .bind(body.equipment_id)
    .bind(expected)
    .bind(body.agent_instance_id)
    .fetch_optional(&state.pool)
    .await?;
    match row {
        Some(row) => Ok(json_with_etag(row.updated_at, row)),
        None => Err(stale_or_missing(&state.pool, "sw_instances", id).await),
    }
}

async fn delete(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    user: crate::auth::AuthUser,
    headers: HeaderMap,
) -> ApiResult<StatusCode> {
    // 회수도 설치와 같은 등급이다 — 도는 것을 원장에서 지우는 일이라 더 위험하다.
    crate::auth::require_sw_install(&user)?;
    let expected = expected_updated_at(&headers)?;
    let result = sqlx::query(
        "DELETE FROM sw_instances
         WHERE id = $1 AND ($2::timestamptz IS NULL OR updated_at = $2)",
    )
    .bind(id)
    .bind(expected)
    .execute(&state.pool)
    .await?;
    if result.rows_affected() == 0 {
        return Err(stale_or_missing(&state.pool, "sw_instances", id).await);
    }
    Ok(StatusCode::NO_CONTENT)
}
