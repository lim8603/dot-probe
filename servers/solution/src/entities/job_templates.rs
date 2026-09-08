//! `job_templates` — job template (mission skeleton) master data
//! (`domain_model.md` §`JobTemplate`, ADR-021).
//!
//! 저장된 재사용 임무 골격(L3, 기준정보). 인스턴스 tier 가 없다 — 관제에서
//! 파라미터를 채워 임무를 생성하는 핸드오프 개념(인스턴스화 없음). `version` 은
//! 낙관적 잠금 카운터이자 **머리 번호**다(ADR-065 결정 8): PUT 마다 `version + 1`
//! 이고 저장마다 `job_template_versions` 에 스냅샷이 선다. 복원은 옛 스냅샷 본문을
//! 머리에 쓰는 저장(`restored_from` 기록). 솔루션은 `job_template_pins` 로
//! `{template_id, version}` 을 핀한다 — 기록자는 아직 없다(TASK-177 S0).
//!
//! `mission_skeleton` = 순차 스텝(JSONB 배열). 각 스텝의 `kind` 는
//! `Primitive`(VDA5050 표준 action) 또는 `PackRef`(작업지시서 참조)다. 여기서는
//! 구조(배열 + 유효한 kind)만 검증한다 — `PackRef` 가 Approved Pack 을 가리키는지의
//! 교차 검증과 시각적 DAG(분기·동기·보상)는 TASK-146 이월(tracer 스코프).

use std::collections::HashMap;

use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::prelude::FromRow;
use utoipa::ToSchema;
use uuid::Uuid;

use super::empty_array;
use super::protocols::ReferencedBy;
use crate::app::AppState;
use crate::auth::AuthUser;
use crate::error::{ApiError, ApiResult};
use crate::page::{
    ExactKind, ListSpec, PageParams, Paged, expected_version, fetch_page, json_with_version_etag,
    stale_or_missing,
};

/// Reads go through `job_template_rows` (0053) — the table plus who pins it.
const SPEC: ListSpec = ListSpec {
    table: "job_template_rows",
    sortable: &["name", "version", "created_at", "updated_at"],
    filter_exact: &[("organization_id", ExactKind::Uuid)],
    filter_like: &["name"],
};

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct JobTemplate {
    pub id: Uuid,
    pub name: String,
    pub description: Option<String>,
    /// 순차 스텝 골격 (JSONB 배열) — 각 원소는 `{ kind, ... }`.
    pub mission_skeleton: Value,
    /// Organization label (ADR-030) — a filter aid, not an access boundary.
    pub organization_id: Option<Uuid>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    /// Head version — also the If-Match lock number.
    pub version: i32,
    /// Solutions that pin this template at any version.
    pub referenced_by_count: i64,
    #[sqlx(flatten)]
    pub referenced_by: ReferencedBy,
    /// The distinct `{name}` slots an order fills, derived from the skeleton's
    /// step targets in first-appearance order — the exact bindings the console's
    /// job-order form must prompt for (TASK-060 작업 탭). Not a column: computed
    /// on read (`#[sqlx(default)]` = empty until a handler fills it), so it stays
    /// a single source with the target that holds the `{…}` tokens.
    #[sqlx(default)]
    #[serde(default)]
    pub placeholders: Vec<String>,
}

/// One frozen version of a template — the 「버전」 tab row (ADR-065 Amendment 1).
#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct JobTemplateVersion {
    pub template_id: Uuid,
    pub version: i32,
    pub name: String,
    pub description: Option<String>,
    pub mission_skeleton: Value,
    /// The version this one re-published, when it came from a restore.
    pub restored_from: Option<i32>,
    pub created_by: Option<Uuid>,
    pub created_by_name: Option<String>,
    /// Non-draft solutions pinning exactly this version.
    pub referenced_by: i64,
    pub created_at: DateTime<Utc>,
}

/// One solution that pins the template — `GET /job-templates/{id}/pins`.
#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct JobTemplateReference {
    pub solution_id: Uuid,
    pub solution_name: String,
    /// `draft` | `live` | `retired`.
    pub lifecycle: String,
    pub organization_id: Option<Uuid>,
    pub version: Option<i32>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpsertJobTemplate {
    pub name: String,
    pub description: Option<String>,
    #[serde(default = "empty_array")]
    pub mission_skeleton: Value,
    /// Organization label; `null` clears it.
    pub organization_id: Option<Uuid>,
}

/// `mission_skeleton` 구조 검증 — JSONB 배열이며 각 스텝이 유효한 `kind` 를
/// 갖는지만 본다(tracer). `Primitive` 는 비어 있지 않은 `action`, `PackRef` 는
/// `pack_id`(UUID) 를 요구한다. 스텝의 `target` 에 든 자리(`{name}`)는 이름이
/// 있어야 한다 — 빈 이름 `{}` 는 채울 값이 없어 오더가 거부되므로 422 로 막는다
/// (TASK-060 작업 탭 · 자리 형식화). 위반 시 422.
fn validate_skeleton(skeleton: &Value) -> ApiResult<()> {
    let steps = skeleton
        .as_array()
        .ok_or_else(|| ApiError::Validation("mission_skeleton must be an array".to_owned()))?;
    for (i, step) in steps.iter().enumerate() {
        let obj = step
            .as_object()
            .ok_or_else(|| ApiError::Validation(format!("step {i} must be an object")))?;
        match obj.get("kind").and_then(Value::as_str) {
            Some("Primitive") => {
                let action = obj.get("action").and_then(Value::as_str).unwrap_or("");
                if action.trim().is_empty() {
                    return Err(ApiError::Validation(format!(
                        "step {i} (Primitive) requires a non-empty action"
                    )));
                }
            }
            Some("PackRef") => {
                let pack_id = obj.get("pack_id").and_then(Value::as_str).unwrap_or("");
                if Uuid::parse_str(pack_id).is_err() {
                    return Err(ApiError::Validation(format!(
                        "step {i} (PackRef) requires a valid pack_id"
                    )));
                }
            }
            _ => {
                return Err(ApiError::Validation(format!(
                    "step {i} has an unknown kind (expected Primitive | PackRef)"
                )));
            }
        }
        if let Some(target) = obj.get("target").and_then(Value::as_str)
            && placeholder_tokens(target)
                .iter()
                .any(|name| name.is_empty())
        {
            return Err(ApiError::Validation(format!(
                "step {i} target has an empty {{}} placeholder"
            )));
        }
    }
    Ok(())
}

/// Every `{…}` name in `raw` between matched braces, in order (empty names
/// included, for validation to reject). Mirrors the fleet's `substitute` brace
/// scan (`servers/fleet/src/template.rs`): an unmatched `{` ends the scan and
/// its tail is a literal, so what we enumerate here is exactly what expansion
/// will fill — the two must not drift.
pub(crate) fn placeholder_tokens(raw: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut rest = raw;
    while let Some(open) = rest.find('{') {
        let after = &rest[open + 1..];
        let Some(close) = after.find('}') else { break };
        out.push(&after[..close]);
        rest = &after[close + 1..];
    }
    out
}

/// The distinct, non-empty `{name}` placeholders across a skeleton's step
/// targets, in first-appearance order — the bindings an order must supply. A
/// skeleton that is not an array, or a step without a string `target`, simply
/// contributes none.
fn skeleton_placeholders(skeleton: &Value) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    let Some(steps) = skeleton.as_array() else {
        return out;
    };
    for step in steps {
        let Some(target) = step
            .as_object()
            .and_then(|o| o.get("target"))
            .and_then(Value::as_str)
        else {
            continue;
        };
        for name in placeholder_tokens(target) {
            if !name.is_empty() && seen.insert(name) {
                out.push(name.to_owned());
            }
        }
    }
    out
}

/// `/job-templates` CRUD routes.
pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/job-templates", get(list).post(create))
        .route(
            "/job-templates/{id}",
            get(get_one).put(update).delete(delete),
        )
        .route("/job-templates/{id}/pins", get(list_references))
        .route("/job-templates/{id}/versions", get(list_versions))
        .route("/job-templates/{id}/versions/{version}", get(get_version))
        .route(
            "/job-templates/{id}/versions/{version}/restore",
            post(restore_version),
        )
}

async fn fetch(pool: &sqlx::PgPool, id: Uuid) -> ApiResult<JobTemplate> {
    let mut row = sqlx::query_as::<_, JobTemplate>("SELECT * FROM job_template_rows WHERE id = $1")
        .bind(id)
        .fetch_optional(pool)
        .await?
        .ok_or(ApiError::NotFound)?;
    row.placeholders = skeleton_placeholders(&row.mission_skeleton);
    Ok(row)
}

async fn fetch_version(
    pool: &sqlx::PgPool,
    id: Uuid,
    version: i32,
) -> ApiResult<JobTemplateVersion> {
    sqlx::query_as::<_, JobTemplateVersion>(
        "SELECT * FROM job_template_version_rows WHERE template_id = $1 AND version = $2",
    )
    .bind(id)
    .bind(version)
    .fetch_optional(pool)
    .await?
    .ok_or(ApiError::NotFound)
}

/// Write (or refresh) the snapshot row of `version` from the head inside `tx`.
async fn snapshot(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    id: Uuid,
    version: i32,
    user: Uuid,
    restored_from: Option<i32>,
) -> ApiResult<()> {
    sqlx::query(
        "INSERT INTO job_template_versions
            (template_id, version, name, description, mission_skeleton, created_by, restored_from)
         SELECT id, $2, name, description, mission_skeleton, $3, $4
           FROM job_templates WHERE id = $1
         ON CONFLICT (template_id, version) DO UPDATE SET
            name = EXCLUDED.name, description = EXCLUDED.description,
            mission_skeleton = EXCLUDED.mission_skeleton, created_by = EXCLUDED.created_by,
            restored_from = EXCLUDED.restored_from, created_at = now()",
    )
    .bind(id)
    .bind(version)
    .bind(user)
    .bind(restored_from)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

async fn list(
    State(state): State<AppState>,
    Query(raw): Query<HashMap<String, String>>,
) -> ApiResult<Json<Paged<JobTemplate>>> {
    let params = PageParams::from_query(&raw)?;
    let mut page: Paged<JobTemplate> = fetch_page(&state.pool, &SPEC, &params, None).await?;
    for row in &mut page.items {
        row.placeholders = skeleton_placeholders(&row.mission_skeleton);
    }
    Ok(Json(page))
}

async fn get_one(State(state): State<AppState>, Path(id): Path<Uuid>) -> ApiResult<Response> {
    let row = fetch(&state.pool, id).await?;
    Ok(json_with_version_etag(row.version, row))
}

async fn create(
    State(state): State<AppState>,
    user: AuthUser,
    Json(body): Json<UpsertJobTemplate>,
) -> ApiResult<(StatusCode, Json<JobTemplate>)> {
    validate_skeleton(&body.mission_skeleton)?;
    let mut tx = state.pool.begin().await?;
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO job_templates (name, description, mission_skeleton, organization_id)
         VALUES ($1, $2, $3, $4)
         RETURNING id",
    )
    .bind(&body.name)
    .bind(&body.description)
    .bind(&body.mission_skeleton)
    .bind(body.organization_id)
    .fetch_one(&mut *tx)
    .await?;
    snapshot(&mut tx, id, 1, user.user_id, None).await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(fetch(&state.pool, id).await?)))
}

/// Every save is a new version (ADR-065 결정 8 — the lock number is the head
/// number), and every version keeps its snapshot.
async fn update(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    user: AuthUser,
    Json(body): Json<UpsertJobTemplate>,
) -> ApiResult<Response> {
    validate_skeleton(&body.mission_skeleton)?;
    let expected = expected_version(&headers)?;
    let mut tx = state.pool.begin().await?;
    let version: Option<i32> = sqlx::query_scalar(
        "UPDATE job_templates SET
            name = $2, description = $3, mission_skeleton = $4,
            organization_id = $6,
            version = version + 1, updated_at = now()
         WHERE id = $1 AND ($5::integer IS NULL OR version = $5)
         RETURNING version",
    )
    .bind(id)
    .bind(&body.name)
    .bind(&body.description)
    .bind(&body.mission_skeleton)
    .bind(expected)
    .bind(body.organization_id)
    .fetch_optional(&mut *tx)
    .await?;
    let Some(version) = version else {
        tx.rollback().await?;
        return Err(stale_or_missing(&state.pool, SPEC.table, id).await);
    };
    snapshot(&mut tx, id, version, user.user_id, None).await?;
    tx.commit().await?;
    let row = fetch(&state.pool, id).await?;
    Ok(json_with_version_etag(row.version, row))
}

/// Delete — refused while any solution pins the template.
async fn delete(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
) -> ApiResult<StatusCode> {
    let expected = expected_version(&headers)?;
    let current = fetch(&state.pool, id).await?;
    if current.referenced_by_count > 0 {
        return Err(ApiError::Conflict(format!(
            "job template is pinned by {} solution(s)",
            current.referenced_by_count
        )));
    }
    let result = sqlx::query(
        "DELETE FROM job_templates
         WHERE id = $1 AND ($2::integer IS NULL OR version = $2)",
    )
    .bind(id)
    .bind(expected)
    .execute(&state.pool)
    .await?;
    if result.rows_affected() == 0 {
        return Err(stale_or_missing(&state.pool, SPEC.table, id).await);
    }
    Ok(StatusCode::NO_CONTENT)
}

/// `GET /job-templates/{id}/pins` — every solution that pins the template.
async fn list_references(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Vec<JobTemplateReference>>> {
    fetch(&state.pool, id).await?;
    let rows = sqlx::query_as::<_, JobTemplateReference>(
        "SELECT s.id AS solution_id,
                s.name AS solution_name,
                s.lifecycle,
                s.organization_id,
                (SELECT (pin->>'version')::int FROM jsonb_array_elements(s.job_template_pins) pin
                  WHERE pin->>'template_id' = $1::text LIMIT 1) AS version
           FROM solutions s
          WHERE s.job_template_pins @> jsonb_build_array(jsonb_build_object('template_id', $1::text))
          ORDER BY (s.lifecycle = 'live') DESC, (s.lifecycle = 'retired') DESC, s.name",
    )
    .bind(id)
    .fetch_all(&state.pool)
    .await?;
    Ok(Json(rows))
}

async fn list_versions(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Vec<JobTemplateVersion>>> {
    fetch(&state.pool, id).await?;
    let rows = sqlx::query_as::<_, JobTemplateVersion>(
        "SELECT * FROM job_template_version_rows WHERE template_id = $1 ORDER BY version",
    )
    .bind(id)
    .fetch_all(&state.pool)
    .await?;
    Ok(Json(rows))
}

async fn get_version(
    State(state): State<AppState>,
    Path((id, version)): Path<(Uuid, i32)>,
) -> ApiResult<Json<JobTemplateVersion>> {
    Ok(Json(fetch_version(&state.pool, id, version).await?))
}

/// `POST /job-templates/{id}/versions/{version}/restore` — the old snapshot's
/// skeleton becomes the head again as a new version (every save is one here);
/// the resulting snapshot says `restored_from`. No body.
async fn restore_version(
    State(state): State<AppState>,
    Path((id, version)): Path<(Uuid, i32)>,
    user: AuthUser,
) -> ApiResult<Response> {
    let current = fetch(&state.pool, id).await?;
    if version == current.version {
        return Err(ApiError::Conflict(
            "this is already the head version — nothing to restore".to_owned(),
        ));
    }
    let from = fetch_version(&state.pool, id, version).await?;
    let mut tx = state.pool.begin().await?;
    let new_version: i32 = sqlx::query_scalar(
        "UPDATE job_templates SET
            name = $2, description = $3, mission_skeleton = $4,
            version = version + 1, updated_at = now()
         WHERE id = $1
         RETURNING version",
    )
    .bind(id)
    .bind(&from.name)
    .bind(&from.description)
    .bind(&from.mission_skeleton)
    .fetch_one(&mut *tx)
    .await?;
    snapshot(&mut tx, id, new_version, user.user_id, Some(version)).await?;
    tx.commit().await?;
    let row = fetch(&state.pool, id).await?;
    Ok(json_with_version_etag(row.version, row))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// Placeholders are the distinct `{name}` tokens across step targets, in
    /// first-appearance order — the exact bindings the console must prompt for.
    #[test]
    fn placeholders_are_distinct_targets_in_order() {
        let skeleton = json!([
            { "kind": "Primitive", "action": "navigate", "target": "{station}" },
            { "kind": "Primitive", "action": "pick", "target": "{station}" },
            { "kind": "Primitive", "action": "drop", "target": "{dock}-in" },
        ]);
        assert_eq!(skeleton_placeholders(&skeleton), vec!["station", "dock"]);
    }

    /// A literal target (no braces) and a step without a target contribute no
    /// placeholders — a fully concrete template needs no bindings.
    #[test]
    fn literal_targets_yield_no_placeholders() {
        let skeleton = json!([
            { "kind": "Primitive", "action": "navigate", "target": "N-DOCK" },
            { "kind": "PackRef", "pack_id": "00000000-0000-0000-0000-000000000000" },
        ]);
        assert!(skeleton_placeholders(&skeleton).is_empty());
    }

    /// Two placeholders in one target both surface; the scan mirrors the fleet's
    /// `substitute`, so an unmatched `{` ends the scan (its tail is a literal).
    #[test]
    fn scan_matches_substitute_semantics() {
        assert_eq!(placeholder_tokens("{a}-{b}"), vec!["a", "b"]);
        assert_eq!(
            placeholder_tokens("{a}-{b"),
            vec!["a"],
            "unmatched brace ends scan"
        );
        assert!(placeholder_tokens("N-DOCK").is_empty());
    }

    /// An empty-name placeholder is refused — the operator could never fill a
    /// `{}` slot, so the order would only ever be rejected downstream.
    #[test]
    fn an_empty_placeholder_is_rejected() {
        let skeleton = json!([
            { "kind": "Primitive", "action": "navigate", "target": "{}" },
        ]);
        assert!(validate_skeleton(&skeleton).is_err());
    }

    /// A well-formed `{name}` target passes structure validation — the fleet
    /// fills it at expansion.
    #[test]
    fn a_named_placeholder_target_is_valid() {
        let skeleton = json!([
            { "kind": "Primitive", "action": "pick", "target": "{station}" },
        ]);
        assert!(validate_skeleton(&skeleton).is_ok());
    }
}
