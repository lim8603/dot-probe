//! `sw_packages` — 소프트웨어 3층의 **1층, 계열(모델)** (ADR-046 §Decision 1,
//! TASK-160 슬라이스 0).
//!
//! 0011 이 만든 옛 `sw_packages` 는 **이름만 패키지고 내용은 릴리즈**였다. 0031 이
//! 그것을 [`crate::entities::sw_releases`] 로 개명하고, 이 표를 새로 세웠다.
//! 한 행 = 하나의 계열 = `probe-agent` · `fleet-control` · `order-sim` · `robot-drive` ….
//!
//! **이름이 곧 정체성이라 UNIQUE 다** — 오타로 계열이 갈리는 것이 실체화의 첫
//! 동기였다(#140). 그리고 계열이 든 것은 릴리즈에서 뺐다: 같은 사실을 두 곳에 두면
//! 갈린다(KB #33).
//!
//! # 배포 대상은 라벨이지 관문이 아니다 (Master #145)
//!
//! `target_device_type` 은 사람이 *"이건 로봇에 깔리는 것"* 이라 알아보는 칸이다.
//! 설치를 막는 것은 **그 호스트 OS 의 아티팩트가 있는가** 하나이고, 그 판정은
//! [`crate::entities::sw_releases`] 가 든다. 자리가 계열인 이유는 **버전이 올라가도
//! 안 바뀌는 성질**이기 때문이다(시안 판단, 2026-08-06).
//!
//! **조직은 여기 없다** — 3층 중 조직 칸이 있는 것은 설치본뿐이다(ADR-030).

use std::collections::HashMap;

use axum::extract::{Path, Query, State};
use axum::handler::Handler;
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use axum::routing::get;
use axum::{Json, Router, middleware};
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

/// 목록은 뷰를 읽는다 — 시안의 패키지 탭이 한 행에서 *계열 · 배포 대상 · 릴리즈 수 ·
/// 최신 버전 · 설치본 수* 를 전부 읽기 때문이다. 쓰기는 기반 테이블로 간다.
const SPEC: ListSpec = ListSpec {
    table: "sw_packages_list",
    sortable: &[
        "name",
        "target_device_type",
        "release_count",
        "instance_count",
        "created_at",
        "updated_at",
    ],
    filter_exact: &[
        ("target_device_type", ExactKind::Text),
        // 공급사로 좁힌다 (ADR-030 Amendment 1) — 계열은 카탈로그 층이라
        // 소유자가 아니라 **제조사**를 든다.
        ("manufacturer_id", ExactKind::Uuid),
    ],
    // `os_list` like the release list — "windows" narrows to families that ship one.
    filter_like: &["name", "description", "os_list"],
};

/// 목록 행 — 뷰 `sw_packages_list` 의 컬럼과 1:1.
#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct SwPackage {
    pub id: Uuid,
    /// 계열 이름 = 모델. 유일하다.
    pub name: String,
    /// 배포 대상 **라벨**(D3) — 설치를 막지 않는다.
    pub target_device_type: String,
    pub description: Option<String>,
    /// 공급사 = 조직 (ADR-030 Amendment 1). 뷰가 이름도 함께 싣는다.
    pub manufacturer_id: Option<Uuid>,
    pub manufacturer_name: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub release_count: i64,
    /// **등록 시각 기준**의 최신 버전. 시맨틱 정렬이 아니다 — DB 문자열 정렬은
    /// `1.10.0 < 1.9.0` 이라 거짓말을 한다(0031 주석).
    pub latest_version: Option<String>,
    pub instance_count: i64,
    /// Supported OS set, derived from every release artifact of the family (0071 · B67):
    /// `"linux,windows"` sorted, `""` when no release exists. Same fold as
    /// `SwRelease::os_list`, so one client parser reads both.
    pub os_list: String,
}

/// 기반 테이블 행 — 쓰기 응답이 이것을 돌려준다(뷰는 `RETURNING *` 가 파생 컬럼을
/// 못 준다). 형태가 갈리는 것이 싫지만 대안은 쓰기마다 조회를 한 번 더 도는 것이라
/// **왕복 하나를 줄이는 쪽**을 택했다(`sw_instances` 와 같은 관용구).
#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct SwPackageRow {
    pub id: Uuid,
    pub name: String,
    pub target_device_type: String,
    pub description: Option<String>,
    pub manufacturer_id: Option<Uuid>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpsertSwPackage {
    pub name: String,
    pub target_device_type: TargetDeviceType,
    pub description: Option<String>,
    /// 공급사 조직. `null` 이면 비운다.
    pub manufacturer_id: Option<Uuid>,
}

/// 배포 대상 라벨. 자유 텍스트로 두면 오타가 계열을 갈라 놓으므로 닫힌 enum 으로
/// 받는다(#089 Sage / TASK-154 ④). `OpenAPI` 스키마로 나가므로 클라이언트는
/// `generated.ts` 에서 선택지를 얻고 손으로 베낀 거울을 두지 않는다(#102 Sage).
//
// 산문 주석인 것은 의도적이다 — doc comment 는 OpenAPI description 으로 샌다(#097).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum TargetDeviceType {
    Server,
    RobotController,
    ChargerFw,
}

impl TargetDeviceType {
    /// 이 대상의 wire/DB 문자열 (serde `snake_case`).
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Server => "server",
            Self::RobotController => "robot_controller",
            Self::ChargerFw => "charger_fw",
        }
    }
}

/// `/sw-packages` routes.
///
/// 계열을 만들고 지우는 것은 **선반에 올리고 내리는 일**이라 Developer 다
/// (ADR-046 §3-1 — 올려 두는 것은 아무것도 실행하지 않고, Administrator 가 닿지
/// 않는 유일한 rung 이다). 게이트는 핸들러 안이 아니라 **레이어**로 건다 —
/// 추출기보다 먼저 돌아야 거절될 호출자가 본문을 다 올린 뒤에 판정되지 않는다(#142).
pub fn routes() -> Router<AppState> {
    let register_only = || middleware::from_fn(crate::auth::require_package_register_layer);
    Router::new()
        .route(
            "/sw-packages",
            get(list).post(create.layer(register_only())),
        )
        .route(
            "/sw-packages/{id}",
            get(get_one)
                .put(update.layer(register_only()))
                .delete(delete.layer(register_only())),
        )
}

async fn list(
    State(state): State<AppState>,
    Query(raw): Query<HashMap<String, String>>,
) -> ApiResult<Json<Paged<SwPackage>>> {
    let params = PageParams::from_query(&raw)?;
    Ok(Json(fetch_page(&state.pool, &SPEC, &params, None).await?))
}

async fn get_one(State(state): State<AppState>, Path(id): Path<Uuid>) -> ApiResult<Response> {
    let row = sqlx::query_as::<_, SwPackage>("SELECT * FROM sw_packages_list WHERE id = $1")
        .bind(id)
        .fetch_optional(&state.pool)
        .await?
        .ok_or(ApiError::NotFound)?;
    Ok(json_with_etag(row.updated_at, row))
}

async fn create(
    State(state): State<AppState>,
    Json(body): Json<UpsertSwPackage>,
) -> ApiResult<(StatusCode, Json<SwPackageRow>)> {
    validate(&body)?;
    let row = sqlx::query_as::<_, SwPackageRow>(
        "INSERT INTO sw_packages (name, target_device_type, description, manufacturer_id)
         VALUES ($1, $2, $3, $4)
         RETURNING *",
    )
    .bind(body.name.trim())
    .bind(body.target_device_type.as_str())
    .bind(body.description.as_deref().map(str::trim))
    .bind(body.manufacturer_id)
    .fetch_one(&state.pool)
    .await?;
    Ok((StatusCode::CREATED, Json(row)))
}

async fn update(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    Json(body): Json<UpsertSwPackage>,
) -> ApiResult<Response> {
    validate(&body)?;
    let expected = expected_updated_at(&headers)?;
    let row = sqlx::query_as::<_, SwPackageRow>(
        "UPDATE sw_packages SET
            name = $2, target_device_type = $3, description = $4,
            manufacturer_id = $6, updated_at = now()
         WHERE id = $1 AND ($5::timestamptz IS NULL OR updated_at = $5)
         RETURNING *",
    )
    .bind(id)
    .bind(body.name.trim())
    .bind(body.target_device_type.as_str())
    .bind(body.description.as_deref().map(str::trim))
    .bind(expected)
    .bind(body.manufacturer_id)
    .fetch_optional(&state.pool)
    .await?;
    match row {
        Some(row) => Ok(json_with_etag(row.updated_at, row)),
        None => Err(stale_or_missing(&state.pool, "sw_packages", id).await),
    }
}

/// 계열을 지운다. 릴리즈가 남아 있으면 FK `RESTRICT` 가 409 로 막는다 — 계열을
/// 지우는 것은 **그 아래 버전들을 통째로 없애는 일**이라 조용히 흘려보내지 않는다.
async fn delete(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
) -> ApiResult<StatusCode> {
    let expected = expected_updated_at(&headers)?;
    let result = sqlx::query(
        "DELETE FROM sw_packages
         WHERE id = $1 AND ($2::timestamptz IS NULL OR updated_at = $2)",
    )
    .bind(id)
    .bind(expected)
    .execute(&state.pool)
    .await?;
    if result.rows_affected() == 0 {
        return Err(stale_or_missing(&state.pool, "sw_packages", id).await);
    }
    Ok(StatusCode::NO_CONTENT)
}

fn validate(body: &UpsertSwPackage) -> ApiResult<()> {
    if body.name.trim().is_empty() {
        return Err(ApiError::Validation("name must not be empty".into()));
    }
    Ok(())
}
