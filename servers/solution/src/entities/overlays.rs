//! `overlays` — 솔루션이 소유한 오버레이 기하 (ADR-020 축1, `domain_model.md`
//! §Solution/Overlay). 배경(`maps`)은 전역 불변 마스터이고, 그 위에 얹히는
//! 존·노드·링크·앵커·배치는 솔루션 소유다. **레이아웃 = 이 둘의 합성**이며
//! 레이아웃 편집기(TASK-059)가 편집하는 대상이 이 행이다.
//!
//! 오버레이는 솔루션당 1개(1:1)라 컬렉션 CRUD 가 아니라 **단일 문서 GET/PUT**
//! 이다. 행이 아직 없는 솔루션은 `version: 0` 의 빈 오버레이로 읽히고, 첫
//! PUT 이 행을 만든다 — 읽기가 쓰기를 유발하지 않게 하려는 의도.
//!
//! 쓰기는 **draft 전용**(ADR-020: live/retired 번들은 불변, 고치려면 clone).
//! 가드는 `solutions::update` 선례대로 SQL 술어에 태워 버전 검사와 같은
//! 원자성을 갖는다.

use axum::extract::{Path, State};
use axum::http::HeaderMap;
use axum::response::Response;
use axum::routing::get;
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sqlx::prelude::FromRow;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::app::AppState;
use crate::error::{ApiError, ApiResult};
use crate::page::{expected_version, json_with_version_etag};

/// 존 분류 — 운영 용도축 6종 (`domain_model` §`ZoneTaxonomy`, #099 개정판).
const ZONE_TAXONOMY: [&str; 6] = ["work", "route", "restricted", "charge", "wait", "safety"];

/// 링크 방향 — `probe_world::Direction` 의 `serde` 표기(`PascalCase`) 그대로.
/// 오버레이의 노드·링크·앵커·장비 형태는 `core/probe-world/src/entity.rs` 를
/// 따른다(TASK-059B 스트림 A) — 후속 합성(overlay → World IR)이 필드 변환 없이
/// 매핑되게 하려는 의도.
const LINK_DIRECTIONS: [&str; 3] = ["Forward", "Backward", "Bidirectional"];

/// 폴리곤 최소 정점 수 — 2점 이하는 면적이 없어 존이 될 수 없다.
const MIN_POLYGON_VERTICES: usize = 3;

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct Overlay {
    pub solution_id: Uuid,
    /// `{ "zones": [ { id, name, taxonomy, polygon: [[x, y], ...] } ],
    ///    "nodes": [ { id, label?, position: { x, y, theta }, constraints? } ],
    ///    "links": [ { id, from, to, direction, speed_limit?, cost? } ],
    ///    "anchors": [ { id, label?, pose: { x, y, theta } } ],
    ///    "equipments": [ { id, label?, equipment_type, pose, properties? } ] }`
    /// — 노드·링크·앵커·장비 형태는 `probe_world::entity` 캐노니컬을 따른다.
    pub data: Value,
    pub version: i32,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpsertOverlay {
    pub data: Value,
}

/// `/solutions/{id}/overlay` — 단일 문서 GET/PUT.
pub fn routes() -> Router<AppState> {
    Router::new().route("/solutions/{id}/overlay", get(get_one).put(upsert))
}

async fn get_one(State(state): State<AppState>, Path(id): Path<Uuid>) -> ApiResult<Response> {
    let solution_exists: bool =
        sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM solutions WHERE id = $1)")
            .bind(id)
            .fetch_one(&state.pool)
            .await?;
    if !solution_exists {
        return Err(ApiError::NotFound);
    }

    let row = sqlx::query_as::<_, Overlay>(
        "SELECT solution_id, data, version FROM overlays WHERE solution_id = $1",
    )
    .bind(id)
    .fetch_optional(&state.pool)
    .await?;

    // 행이 없는 솔루션 = 아직 아무것도 그리지 않은 상태. 404 대신 version 0 의
    // 빈 오버레이로 답해, 편집기가 "없음"과 "빈 것"을 구분하지 않아도 되게 한다.
    let row = row.unwrap_or(Overlay {
        solution_id: id,
        data: json!({ "zones": [] }),
        version: 0,
    });
    Ok(json_with_version_etag(row.version, row))
}

async fn upsert(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    Json(body): Json<UpsertOverlay>,
) -> ApiResult<Response> {
    let expected = expected_version(&headers)?;
    validate(&body.data)?;

    // draft 가드는 solutions 를 건 SELECT 가, 버전 검사는 ON CONFLICT 의
    // WHERE 가 맡는다.
    //
    // SELECT 의 마지막 절이 미묘하다: `INSERT ... SELECT` 가 행을 제안하지
    // **않으면** 충돌 자체가 없어 `DO UPDATE` 도 발화하지 않는다. 그래서 이미
    // 행이 있는 경우(EXISTS)는 버전 기대값과 무관하게 일단 제안시키고 판정을
    // ON CONFLICT 로 넘긴다. 행이 없을 때만 "빈 오버레이를 전제한 If-Match"
    // (없음 또는 0)로 좁혀, stale 한 기대값이 새 행을 만들지 못하게 한다.
    let row = sqlx::query_as::<_, Overlay>(
        "INSERT INTO overlays (solution_id, data)
         SELECT $1, $2 FROM solutions s
          WHERE s.id = $1 AND s.lifecycle = 'draft'
            AND ($3::integer IS NULL OR $3 = 0
                 OR EXISTS (SELECT 1 FROM overlays o WHERE o.solution_id = $1))
         ON CONFLICT (solution_id) DO UPDATE
            SET data = EXCLUDED.data,
                version = overlays.version + 1,
                updated_at = now()
          WHERE ($3::integer IS NULL OR overlays.version = $3)
         RETURNING solution_id, data, version",
    )
    .bind(id)
    .bind(&body.data)
    .bind(expected)
    .fetch_optional(&state.pool)
    .await?;

    match row {
        Some(row) => Ok(json_with_version_etag(row.version, row)),
        None => Err(refusal(&state, id, expected).await),
    }
}

/// 가드된 upsert 가 0행을 맞췄을 때의 이유 판별. 되돌릴 수 없는 조건
/// (없는 솔루션 / draft 아님)이 재시도 가능한 stale 버전보다 우선한다
/// — `solutions::refusal` 과 같은 규칙.
async fn refusal(state: &AppState, id: Uuid, expected: Option<i32>) -> ApiError {
    let lifecycle: Option<String> =
        match sqlx::query_scalar("SELECT lifecycle FROM solutions WHERE id = $1")
            .bind(id)
            .fetch_optional(&state.pool)
            .await
        {
            Ok(v) => v,
            Err(e) => return ApiError::from(e),
        };
    match lifecycle {
        None => ApiError::NotFound,
        Some(lc) if lc != "draft" => ApiError::Conflict(format!(
            "a {lc} solution refuses overlay edits — clone it to modify (ADR-020)"
        )),
        // draft 인데도 0행이면 남은 원인은 버전 불일치뿐. 행이 없는데 If-Match
        // 가 0이 아닌 경우도 여기로 떨어진다 (동일하게 재시도 대상).
        Some(_) => {
            let _ = expected;
            ApiError::PreconditionFailed
        }
    }
}

/// 오버레이 구조 검증 (422). 편집기가 보내는 기하라 서버가 형태를 안 보면
/// 렌더 시점에야 깨진다 — `job_templates` 의 골격 검증과 같은 자리다.
///
/// 아는 컬렉션 5종(zones·nodes·links·anchors·equipments)만 검증하고, 그 밖의
/// 키는 통과시킨다 — 봉투는 열려 있고 클라이언트도 모르는 키를 보존한다.
///
/// `pub(crate)`: promote 게이트(`solutions::promote`)가 라이브 전환 직전 저장된
/// 오버레이 기하를 같은 규칙으로 재검증한다(A3 — #106). 쓰기 시점과 게이트가
/// 단일 정의를 공유해, 검증 규칙이 조여질 때 둘이 조용히 어긋나지 않게 한다.
pub(crate) fn validate(data: &Value) -> Result<(), ApiError> {
    let obj = data
        .as_object()
        .ok_or_else(|| ApiError::Validation("overlay data must be an object".to_owned()))?;

    validate_zones(obj)?;
    let node_ids = validate_nodes(obj)?;
    validate_links(obj, &node_ids)?;
    validate_anchors(obj)?;
    validate_equipments(obj)?;
    Ok(())
}

/// `key` 를 배열로 꺼낸다. 없으면 빈 배열 취급, 배열 아닌 값이면 422.
fn collection<'a>(
    obj: &'a serde_json::Map<String, Value>,
    key: &str,
) -> Result<&'a [Value], ApiError> {
    match obj.get(key) {
        None => Ok(&[]),
        Some(Value::Array(items)) => Ok(items),
        Some(_) => Err(ApiError::Validation(format!("`{key}` must be an array"))),
    }
}

/// 항목 공통 골격: 객체 + 비어있지 않은 유일 `id`.
fn item_object<'a>(
    item: &'a Value,
    ctx: &str,
    seen: &mut Vec<&'a str>,
) -> Result<(&'a serde_json::Map<String, Value>, &'a str), ApiError> {
    let o = item
        .as_object()
        .ok_or_else(|| ApiError::Validation(format!("{ctx} must be an object")))?;
    let id = o
        .get("id")
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| ApiError::Validation(format!("{ctx}.id must be a non-empty string")))?;
    if seen.contains(&id) {
        return Err(ApiError::Validation(format!(
            "duplicate id `{id}` in {ctx}"
        )));
    }
    seen.push(id);
    Ok((o, id))
}

/// probe-world `Pose` — `{ x, y, theta }` 숫자 3필드 (`super::validate_pose_value` 공유).
fn validate_pose(o: &serde_json::Map<String, Value>, key: &str, ctx: &str) -> Result<(), ApiError> {
    let value = o.get(key).unwrap_or(&Value::Null);
    super::validate_pose_value(value, &format!("{ctx}.{key}"))
}

fn validate_zones(obj: &serde_json::Map<String, Value>) -> Result<(), ApiError> {
    let zones = collection(obj, "zones")?;
    let mut seen: Vec<&str> = Vec::with_capacity(zones.len());
    for (i, zone) in zones.iter().enumerate() {
        let z = zone
            .as_object()
            .ok_or_else(|| ApiError::Validation(format!("zone[{i}] must be an object")))?;

        let id = z
            .get("id")
            .and_then(Value::as_str)
            .filter(|s| !s.trim().is_empty())
            .ok_or_else(|| {
                ApiError::Validation(format!("zone[{i}].id must be a non-empty string"))
            })?;
        if seen.contains(&id) {
            return Err(ApiError::Validation(format!("duplicate zone id `{id}`")));
        }
        seen.push(id);

        let taxonomy = z
            .get("taxonomy")
            .and_then(Value::as_str)
            .ok_or_else(|| ApiError::Validation(format!("zone[{i}].taxonomy must be a string")))?;
        if !ZONE_TAXONOMY.contains(&taxonomy) {
            return Err(ApiError::Validation(format!(
                "zone[{i}].taxonomy `{taxonomy}` is not one of {ZONE_TAXONOMY:?}"
            )));
        }

        let polygon = z
            .get("polygon")
            .and_then(Value::as_array)
            .ok_or_else(|| ApiError::Validation(format!("zone[{i}].polygon must be an array")))?;
        if polygon.len() < MIN_POLYGON_VERTICES {
            return Err(ApiError::Validation(format!(
                "zone[{i}].polygon needs at least {MIN_POLYGON_VERTICES} vertices, got {}",
                polygon.len()
            )));
        }
        for (v, point) in polygon.iter().enumerate() {
            let ok = point
                .as_array()
                .is_some_and(|p| p.len() == 2 && p.iter().all(Value::is_number));
            if !ok {
                return Err(ApiError::Validation(format!(
                    "zone[{i}].polygon[{v}] must be a [x, y] number pair"
                )));
            }
        }
    }
    Ok(())
}

/// 노드 검증 + 링크 교차참조용 id 집합 반환.
fn validate_nodes(obj: &serde_json::Map<String, Value>) -> Result<Vec<String>, ApiError> {
    let nodes = collection(obj, "nodes")?;
    let mut seen: Vec<&str> = Vec::with_capacity(nodes.len());
    for (i, node) in nodes.iter().enumerate() {
        let ctx = format!("node[{i}]");
        let (n, _) = item_object(node, &ctx, &mut seen)?;
        validate_pose(n, "position", &ctx)?;
        if let Some(constraints) = n.get("constraints") {
            let ok = constraints
                .as_array()
                .is_some_and(|c| c.iter().all(Value::is_string));
            if !ok {
                return Err(ApiError::Validation(format!(
                    "{ctx}.constraints must be an array of strings"
                )));
            }
        }
    }
    Ok(seen.into_iter().map(str::to_owned).collect())
}

/// 링크 검증 — from/to 는 **같은 문서의 노드**를 가리켜야 한다. 끊어진 링크는
/// 렌더도 라우팅도 못 하므로 저장 자체를 거부한다.
fn validate_links(
    obj: &serde_json::Map<String, Value>,
    node_ids: &[String],
) -> Result<(), ApiError> {
    let links = collection(obj, "links")?;
    let mut seen: Vec<&str> = Vec::with_capacity(links.len());
    for (i, link) in links.iter().enumerate() {
        let ctx = format!("link[{i}]");
        let (l, _) = item_object(link, &ctx, &mut seen)?;

        for endpoint in ["from", "to"] {
            let node = l
                .get(endpoint)
                .and_then(Value::as_str)
                .filter(|s| !s.trim().is_empty())
                .ok_or_else(|| {
                    ApiError::Validation(format!("{ctx}.{endpoint} must be a non-empty string"))
                })?;
            if !node_ids.iter().any(|id| id == node) {
                return Err(ApiError::Validation(format!(
                    "{ctx}.{endpoint} references unknown node `{node}`"
                )));
            }
        }

        let direction = l
            .get("direction")
            .and_then(Value::as_str)
            .ok_or_else(|| ApiError::Validation(format!("{ctx}.direction must be a string")))?;
        if !LINK_DIRECTIONS.contains(&direction) {
            return Err(ApiError::Validation(format!(
                "{ctx}.direction `{direction}` is not one of {LINK_DIRECTIONS:?}"
            )));
        }

        // probe-world RouteLink: speed_limit(m/s)·cost 는 선택이되 음수 금지.
        for field in ["speed_limit", "cost"] {
            if let Some(value) = l.get(field) {
                let ok = value.as_f64().is_some_and(|v| v >= 0.0);
                if !ok {
                    return Err(ApiError::Validation(format!(
                        "{ctx}.{field} must be a non-negative number"
                    )));
                }
            }
        }
    }
    Ok(())
}

fn validate_anchors(obj: &serde_json::Map<String, Value>) -> Result<(), ApiError> {
    let anchors = collection(obj, "anchors")?;
    let mut seen: Vec<&str> = Vec::with_capacity(anchors.len());
    for (i, anchor) in anchors.iter().enumerate() {
        let ctx = format!("anchor[{i}]");
        let (a, _) = item_object(anchor, &ctx, &mut seen)?;
        validate_pose(a, "pose", &ctx)?;
    }
    Ok(())
}

fn validate_equipments(obj: &serde_json::Map<String, Value>) -> Result<(), ApiError> {
    let equipments = collection(obj, "equipments")?;
    let mut seen: Vec<&str> = Vec::with_capacity(equipments.len());
    for (i, equipment) in equipments.iter().enumerate() {
        let ctx = format!("equipment[{i}]");
        let (e, _) = item_object(equipment, &ctx, &mut seen)?;
        if e.get("equipment_type")
            .and_then(Value::as_str)
            .is_none_or(|s| s.trim().is_empty())
        {
            return Err(ApiError::Validation(format!(
                "{ctx}.equipment_type must be a non-empty string"
            )));
        }
        validate_pose(e, "pose", &ctx)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::ZONE_TAXONOMY;

    /// The taxonomy is defined in three places (probe-world enum, this server
    /// array, client `overlayTypes.ZONE_TAXONOMY`); this pins the two Rust
    /// definitions to each other so they cannot drift silently (#102 Sage —
    /// the client side is pinned by its own vitest against the same strings).
    #[test]
    fn zone_taxonomy_mirrors_probe_world_enum() {
        use probe_world::ZoneTaxonomy as T;
        // Compile-time exhaustiveness: a new enum variant fails this match,
        // forcing the array (and both contract mirrors) to be revisited.
        let all = [
            T::Work,
            T::Route,
            T::Restricted,
            T::Charge,
            T::Wait,
            T::Safety,
        ];
        for t in all {
            match t {
                T::Work | T::Route | T::Restricted | T::Charge | T::Wait | T::Safety => {}
            }
        }
        let serialized: Vec<String> = all
            .iter()
            .map(|t| {
                serde_json::to_value(t)
                    .expect("serialize taxonomy")
                    .as_str()
                    .expect("taxonomy serializes as a string")
                    .to_owned()
            })
            .collect();
        assert_eq!(serialized, ZONE_TAXONOMY);
    }
}
