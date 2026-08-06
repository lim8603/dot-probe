//! `sw_instances` — 소프트웨어 3층의 3층, 설치본 (ADR-046, TASK-159).
//!
//! **인스턴스는 기록이 아니라 원격 손이다** (Master #141): probe-agent 를 호스트에
//! 심어 두면 그 호스트에 주문 시뮬·로봇 시뮬·관제·로봇 주행을 화면에서 올린다.
//! 그래서 이 모듈이 답해야 하는 질문은 *"어느 조직에서 어떤 모델·버전이 도는가"* 이고,
//! 그 답은 원격 운영 능력의 부산물이다.
//!
//! **층 관계** — `SwPackage`(계열=모델) → `SwRelease`(버전) → `SwInstance`(설치본).
//! 가운데 층은 **현행 `sw_packages` 테이블이 실질적으로 그것**이라 `release_id` 가
//! 그 표를 가리킨다. 1층은 아직 파생 개념이고(「계열 실체화」는 트리거 대기),
//! 그동안 계열 이름은 릴리즈가 들고 있는 `name` 이 그대로 맡는다.
//!
//! **조직은 여기 붙는다** — 3층 중 조직 칸이 있는 유일한 표다(위 둘은 벤더 카탈로그).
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
        ("release_id", ExactKind::Uuid),
        ("state", ExactKind::Text),
        ("source", ExactKind::Text),
        ("target_device_type", ExactKind::Text),
    ],
    filter_like: &[
        "host_name",
        "host_address",
        "package_name",
        "release_version",
    ],
};

/// 사람이 등록해 넣는 경로. agent 가 서면 `Discovered` 가 늘지만 이쪽은 남는다.
const SOURCES: [&str; 2] = ["Manual", "Discovered"];

/// 원격에서 관측한 상태. 기본이 `Unknown` 인 이유 = **등록은 사람이 하고 상태는 agent 가
/// 말해 주는데 아직 agent 가 없다.** 아무도 안 본 것을 `Running` 이라 적지 않는다.
const STATES: [&str; 4] = ["Unknown", "Running", "Stopped", "Unreachable"];

/// 목록 행 — 뷰 `sw_instances_list` 의 컬럼과 1:1.
#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct SwInstance {
    pub id: Uuid,
    /// ② 릴리즈(현행 `sw_packages`) 참조.
    pub release_id: Uuid,
    /// 조직 라벨(ADR-030). 발견 직후에는 아직 비어 있을 수 있다.
    pub organization_id: Option<Uuid>,
    pub host_name: String,
    pub host_address: Option<String>,
    pub source: String,
    pub state: String,
    pub installed_at: Option<DateTime<Utc>>,
    pub last_seen_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    /// ① 계열 이름 — 실체화 전까지는 릴리즈가 들고 있는 문자열이 곧 계열이다.
    pub package_name: String,
    pub release_version: String,
    pub target_device_type: String,
    /// 조직 이름(라벨이 붙어 있을 때만).
    pub organization_name: Option<String>,
}

/// 기반 테이블 행 — 쓰기 응답이 이것을 돌려준다(뷰는 읽기 전용이므로 `RETURNING *`
/// 가 파생 컬럼을 못 준다). 목록/상세와 형태가 갈리는 것이 싫지만, 대안은 쓰기마다
/// 조회를 한 번 더 도는 것이라 **왕복 하나를 줄이는 쪽**을 택했다.
#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct SwInstanceRow {
    pub id: Uuid,
    pub release_id: Uuid,
    pub organization_id: Option<Uuid>,
    pub host_name: String,
    pub host_address: Option<String>,
    pub source: String,
    pub state: String,
    pub installed_at: Option<DateTime<Utc>>,
    pub last_seen_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpsertSwInstance {
    /// 어느 릴리즈(모델 × 버전)가 깔렸는가.
    pub release_id: Uuid,
    pub host_name: String,
    pub host_address: Option<String>,
    /// 조직 라벨; `null` 이면 지운다.
    pub organization_id: Option<Uuid>,
    #[serde(default = "default_source")]
    pub source: String,
    #[serde(default = "default_state")]
    pub state: String,
    pub installed_at: Option<DateTime<Utc>>,
    pub last_seen_at: Option<DateTime<Utc>>,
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
            (release_id, organization_id, host_name, host_address,
             source, state, installed_at, last_seen_at)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
         RETURNING *",
    )
    .bind(body.release_id)
    .bind(body.organization_id)
    .bind(body.host_name.trim())
    .bind(&body.host_address)
    .bind(&body.source)
    .bind(&body.state)
    .bind(body.installed_at)
    .bind(body.last_seen_at)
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
            release_id = $2, organization_id = $3, host_name = $4, host_address = $5,
            source = $6, state = $7, installed_at = $8, last_seen_at = $9,
            updated_at = now()
         WHERE id = $1 AND ($10::timestamptz IS NULL OR updated_at = $10)
         RETURNING *",
    )
    .bind(id)
    .bind(body.release_id)
    .bind(body.organization_id)
    .bind(body.host_name.trim())
    .bind(&body.host_address)
    .bind(&body.source)
    .bind(&body.state)
    .bind(body.installed_at)
    .bind(body.last_seen_at)
    .bind(expected)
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
