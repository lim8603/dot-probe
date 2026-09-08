//! `overlays` — 솔루션이 소유한 오버레이 기하 (ADR-020 축1, `domain_model.md`
//! §Solution/Overlay). 배경(`maps`)은 전역 불변 마스터이고, 그 위에 얹히는
//! 존·노드·링크·포트·배치는 솔루션 소유다. **레이아웃 = 이 둘의 합성**이며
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
/// 오버레이의 노드·링크·포트·설비 형태는 `core/probe-world/src/entity.rs` 를
/// 따른다(TASK-059B 스트림 A) — 후속 합성(overlay → World IR)이 필드 변환 없이
/// 매핑되게 하려는 의도.
const LINK_DIRECTIONS: [&str; 3] = ["Forward", "Backward", "Bidirectional"];

/// 폴리곤 최소 정점 수 — 2점 이하는 면적이 없어 존이 될 수 없다.
const MIN_POLYGON_VERTICES: usize = 3;

/// 도달 불가 노드를 사유 문구에 몇 개까지 이름으로 적을지. 전부 열거하면 사유가
/// 화면을 넘긴다 — 앞의 몇 개와 총계면 찾아가기에 충분하다.
const UNREACHABLE_SHOWN: usize = 5;

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct Overlay {
    pub solution_id: Uuid,
    /// `{ "zones": [ { id, name, taxonomy, polygon: [[x, y], ...] } ],
    ///    "nodes": [ { id, label?, position: { x, y, theta }, constraints? } ],
    ///    "links": [ { id, from, to, direction, speed_limit?, cost? } ],
    ///    "ports": [ { id, label?, node_id, level?, pose?, workspace? } ],
    ///    "equipments": [ { id, equipment_id?, label?, equipment_type?, pose, properties?,
    ///                       direct_comm?: { protocol_id, timeout_overrides? } } ] }`
    /// — 노드·링크·포트·설비 형태는 `probe_world::entity` 캐노니컬을 따른다. 설비는
    /// `equipment_id`(기준정보 개체 참조, ADR-062)가 있으면 `label`·`equipment_type`·
    /// `properties`·`type_name`·`manufacturer_id`·`type_is_system` 을 **읽을 때 채워 주고**
    /// 저장할 때 벗긴다; 없으면 옛 오버레이(종류 문자열)다. `direct_comm` 은 규약
    /// **참조**(ADR-063 결정 5)로, 읽을 때 `protocol_name`·`protocol_medium`·
    /// `protocol_version`·`protocol_stage_count`·`protocol_is_system` 을 채워 주고 저장할 때 벗긴다.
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
    let mut row = row.unwrap_or(Overlay {
        solution_id: id,
        data: json!({ "zones": [] }),
        version: 0,
    });
    // 개체 참조 배치는 읽을 때 개체·타입의 사실을 입는다 (ADR-062 결정 3).
    enrich(&state.pool, &mut row.data).await?;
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
    check_refs_exist(&state.pool, &body.data).await?;
    check_protocol_refs(&state.pool, id, &body.data).await?;
    let mut data = body.data;
    strip_derived(&mut data);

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
    .bind(&data)
    .bind(expected)
    .fetch_optional(&state.pool)
    .await?;

    match row {
        Some(mut row) => {
            enrich(&state.pool, &mut row.data).await?;
            Ok(json_with_version_etag(row.version, row))
        }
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
/// 아는 컬렉션 5종(zones·nodes·links·ports·equipments)만 검증하고, 그 밖의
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
    // 설비가 포트보다 먼저다 — 포트의 소유(`equip_id`)가 같은 오버레이의 설비
    // 배치 id 를 가리키는지 검사하려면 그 목록이 먼저 서 있어야 한다.
    let equipment_ids = validate_equipments(obj)?;
    validate_ports(obj, &node_ids, &equipment_ids)?;
    Ok(())
}

/// 저장된 오버레이의 **경로 그래프 도달성** 검사 — 결함이 있으면 사람이 읽을
/// 사유를 돌려준다 (D3, ADR-020 Layout Integrity).
///
/// [`validate`] 와 **의도적으로 분리한다**. 구조 검증은 쓰기 시점(PUT)에도
/// 걸리는데, 편집기는 노드를 하나씩 찍어 나가므로 그리는 도중의 그래프는 거의
/// 항상 끊겨 있다 — 도달성을 저장에 걸면 편집 자체가 불가능해진다. 그래서
/// 도달성은 **승격 게이트에서만** 본다: 그 시점이 "이 레이아웃으로 로봇을
/// 굴리겠다"고 선언하는 자리다.
///
/// 판정 = **강한 연결성**(모든 노드가 모든 노드에 도달 가능). 약한 연결성만
/// 보면 일방통행 함정을 놓친다 — 들어갈 수는 있으나 나오는 간선이 없는 노드에
/// 로봇이 들어가면 그대로 갇힌다. 반대로 도달 자체가 안 되는 노드는 그려 두고
/// 못 쓰는 구역이다. 둘 다 "그림은 멀쩡한데 현장에서 멈춘다"는 같은 부류다.
///
/// 노드가 0~1개면 통과시킨다 — 검사할 경로가 없다. 특히 **노드 0개는 정상**
/// 이다: 존만 그린 레이아웃도 이 마일스톤의 유효한 산출물이라, 여기서 막으면
/// 게이트가 아니라 기능 제한이 된다.
pub(crate) fn route_graph_defect(data: &Value) -> Option<String> {
    let obj = data.as_object()?;
    let nodes = obj.get("nodes")?.as_array()?;
    let ids: Vec<&str> = nodes
        .iter()
        .filter_map(|n| n.get("id").and_then(Value::as_str))
        .collect();
    if ids.len() < 2 {
        return None;
    }

    let index = |id: &str| ids.iter().position(|candidate| *candidate == id);
    let mut forward = vec![Vec::new(); ids.len()];
    let mut backward = vec![Vec::new(); ids.len()];
    let empty = Vec::new();
    for link in obj.get("links").and_then(Value::as_array).unwrap_or(&empty) {
        let (Some(from), Some(to), Some(direction)) = (
            link.get("from").and_then(Value::as_str).and_then(index),
            link.get("to").and_then(Value::as_str).and_then(index),
            link.get("direction").and_then(Value::as_str),
        ) else {
            continue;
        };
        // `Backward` 는 to→from 한 방향이다(편집기가 링크를 뒤집는 대신 방향을
        // 바꾼다). `Bidirectional` 만 양쪽에 간선을 놓는다.
        let arcs: &[(usize, usize)] = match direction {
            "Forward" => &[(from, to)],
            "Backward" => &[(to, from)],
            "Bidirectional" => &[(from, to), (to, from)],
            _ => &[],
        };
        for (tail, head) in arcs {
            forward[*tail].push(*head);
            backward[*head].push(*tail);
        }
    }

    let reachable = |adjacency: &Vec<Vec<usize>>| {
        let mut seen = vec![false; ids.len()];
        let mut stack = vec![0];
        seen[0] = true;
        while let Some(at) = stack.pop() {
            for next in &adjacency[at] {
                if !seen[*next] {
                    seen[*next] = true;
                    stack.push(*next);
                }
            }
        }
        seen
    };
    // 0번 노드에서 나가며 닿는 집합과, 0번 노드로 들어오며 닿는 집합. 둘 다
    // 전체면 강한 연결(어느 노드든 0번을 거쳐 서로 오갈 수 있다).
    let out = reachable(&forward);
    let into = reachable(&backward);

    let unreachable: Vec<&str> = ids
        .iter()
        .zip(out.iter().zip(&into))
        .filter(|(_, (o, i))| !(**o && **i))
        .map(|(id, _)| *id)
        .collect();
    if unreachable.is_empty() {
        return None;
    }

    let head = unreachable
        .iter()
        .take(UNREACHABLE_SHOWN)
        .copied()
        .collect::<Vec<_>>()
        .join(", ");
    let suffix = if unreachable.len() > UNREACHABLE_SHOWN {
        format!(" 외 {}개", unreachable.len() - UNREACHABLE_SHOWN)
    } else {
        String::new()
    };
    Some(format!(
        "경로 그래프가 이어져 있지 않습니다 — 노드 {head}{suffix} 가 다른 노드와 오갈 수 없습니다 \
         (도달 불가 {}/{}). 링크 연결과 방향을 확인하세요.",
        unreachable.len(),
        ids.len()
    ))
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

/// 포트 검증 — **접점 노드가 필수**이고 그 노드가 실재해야 한다.
///
/// 링크의 `from`/`to` 와 같은 규칙을 쓰는 이유가 있다: 포트는 주문이 지목하는
/// 목적지이고, 없는 노드를 가리키는 포트는 **저장 시점에는 조용하다가 주문
/// 발행 때 `DestinationUnavailable` 로** 드러난다 — 원인(레이아웃)에서 가장 먼
/// 자리다.
///
/// 같은 노드를 여러 포트가 가리키는 것은 **정상**이다(다단 적재 랙의 1층·2층은
/// x·y 가 같고 노드는 z 를 갖지 않는다). 그래서 `node_id` 중복은 막지 않고,
/// `level` 이 그 스택의 순서를 준다.
fn validate_ports(
    obj: &serde_json::Map<String, Value>,
    node_ids: &[String],
    equipment_ids: &[String],
) -> Result<(), ApiError> {
    let ports = collection(obj, "ports")?;
    let mut seen: Vec<&str> = Vec::with_capacity(ports.len());
    for (i, port) in ports.iter().enumerate() {
        let ctx = format!("port[{i}]");
        let (p, _) = item_object(port, &ctx, &mut seen)?;

        let node = p
            .get("node_id")
            .and_then(Value::as_str)
            .filter(|s| !s.trim().is_empty())
            .ok_or_else(|| {
                ApiError::Validation(format!("{ctx}.node_id must be a non-empty string"))
            })?;
        if !node_ids.iter().any(|id| id == node) {
            return Err(ApiError::Validation(format!(
                "{ctx}.node_id references unknown node `{node}`"
            )));
        }

        // `level` 은 스택 순서라 정수여야 한다. 없으면 그 노드의 단일 포트다.
        if let Some(level) = p.get("level")
            && !level.is_i64()
        {
            return Err(ApiError::Validation(format!("{ctx}.level must be integer")));
        }

        // 포트 고유 좌표는 선택 — 없으면 접점 노드의 위치가 대신한다.
        if p.contains_key("pose") {
            validate_pose(p, "pose", &ctx)?;
        }

        // 방향은 있으면 In/Out/Both 중 하나 — 없으면 Both(양방향)로 읽힌다
        // (`probe_world::PortDirection`). 오타를 저장 시점에 막는다.
        if let Some(direction) = p.get("direction")
            && !direction
                .as_str()
                .is_some_and(|s| matches!(s, "In" | "Out" | "Both"))
        {
            return Err(ApiError::Validation(format!(
                "{ctx}.direction must be one of In | Out | Both"
            )));
        }

        // 소유는 있으면 같은 오버레이의 설비 배치 id — 없으면 물리만 있는 포트다
        // (ADR-060 Slice 2 D2: `None` 은 누락이 아니라 "직접 통신 대상이 아니다").
        match p.get("equip_id") {
            None | Some(Value::Null) => {}
            Some(Value::String(equip)) => {
                if !equipment_ids.iter().any(|e| e == equip) {
                    return Err(ApiError::Validation(format!(
                        "{ctx}.equip_id `{equip}` is not an equipment placement in this overlay"
                    )));
                }
            }
            Some(_) => {
                return Err(ApiError::Validation(format!(
                    "{ctx}.equip_id must be an equipment placement id string"
                )));
            }
        }

        // 통신 ID(RF 주소)는 있으면 비어 있지 않은 문자열 — 없으면 없는 것이다.
        // RF 포트에 비어 있는 것은 저장 거부가 아니라 편집기 경고다(시안): 결선
        // 전에 도면을 그리는 것이 정상이고, 실효는 실행 구동(ADR-061 범위 밖)에서.
        match p.get("comm_id") {
            None | Some(Value::Null) => {}
            Some(Value::String(comm)) if !comm.trim().is_empty() => {}
            Some(_) => {
                return Err(ApiError::Validation(format!(
                    "{ctx}.comm_id must be a non-empty string or null"
                )));
            }
        }
    }
    Ok(())
}

/// 설비 배치는 둘 중 하나다 (ADR-062 ③): **개체 참조**(`equipment_id` = 기준정보
/// `equipments.id`, 한 오버레이에 같은 개체는 한 번) 또는 **옛 오버레이**(IR 유래 —
/// 종류 문자열 `equipment_type` 만 든다). 참조가 실제로 있는 개체인지는 DB 를
/// 봐야 하므로 핸들러(`upsert`)가 따로 확인한다 — 이 함수는 순수하다(승격 게이트도
/// 같은 함수를 쓴다).
/// 검증을 통과한 설비 배치 id 목록을 돌려준다 — 포트 소유 검사의 입력이다.
fn validate_equipments(obj: &serde_json::Map<String, Value>) -> Result<Vec<String>, ApiError> {
    let equipments = collection(obj, "equipments")?;
    let mut seen: Vec<&str> = Vec::with_capacity(equipments.len());
    let mut seen_refs: Vec<Uuid> = Vec::new();
    for (i, equipment) in equipments.iter().enumerate() {
        let ctx = format!("equipment[{i}]");
        let (e, _) = item_object(equipment, &ctx, &mut seen)?;
        match e.get("equipment_id") {
            Some(Value::String(raw)) => {
                let id = Uuid::parse_str(raw).map_err(|_| {
                    ApiError::Validation(format!("{ctx}.equipment_id must be a UUID"))
                })?;
                if seen_refs.contains(&id) {
                    return Err(ApiError::Validation(format!(
                        "{ctx}.equipment_id `{id}` is placed twice — one unit stands in one place"
                    )));
                }
                seen_refs.push(id);
            }
            Some(Value::Null) | None => {
                if e.get("equipment_type")
                    .and_then(Value::as_str)
                    .is_none_or(|s| s.trim().is_empty())
                {
                    return Err(ApiError::Validation(format!(
                        "{ctx} needs `equipment_id` (registered unit) or a non-empty `equipment_type`"
                    )));
                }
            }
            Some(_) => {
                return Err(ApiError::Validation(format!(
                    "{ctx}.equipment_id must be a UUID string"
                )));
            }
        }
        validate_pose(e, "pose", &ctx)?;
        validate_direct_comm(e, &ctx)?;
    }
    Ok(seen.into_iter().map(str::to_owned).collect())
}

/// `direct_comm` (ADR-063 결정 5) — 있으면 `protocol_id` 는 UUID 문자열, 선택인
/// `timeout_overrides` 는 `{ "<단계 인덱스>": 초 }` 다. 규약이 실제로 있는지 · 조직이
/// 맞는지 · 인덱스가 단계 수 안인지는 DB 를 봐야 하므로 `check_protocol_refs` 가 본다.
fn validate_direct_comm(e: &serde_json::Map<String, Value>, ctx: &str) -> Result<(), ApiError> {
    let Some(dc) = e.get("direct_comm") else {
        return Ok(());
    };
    if dc.is_null() {
        return Ok(());
    }
    let dc = dc.as_object().ok_or_else(|| {
        ApiError::Validation(format!("{ctx}.direct_comm must be an object or null"))
    })?;
    let raw = dc
        .get("protocol_id")
        .and_then(Value::as_str)
        .ok_or_else(|| {
            ApiError::Validation(format!(
                "{ctx}.direct_comm.protocol_id must be a UUID string"
            ))
        })?;
    Uuid::parse_str(raw).map_err(|_| {
        ApiError::Validation(format!("{ctx}.direct_comm.protocol_id must be a UUID"))
    })?;
    match dc.get("timeout_overrides") {
        None | Some(Value::Null) => {}
        Some(Value::Object(overrides)) => {
            for (stage, seconds) in overrides {
                if stage.parse::<u32>().is_err() {
                    return Err(ApiError::Validation(format!(
                        "{ctx}.direct_comm.timeout_overrides: `{stage}` is not a stage index"
                    )));
                }
                if seconds.as_u64().is_none_or(|s| s < 1) {
                    return Err(ApiError::Validation(format!(
                        "{ctx}.direct_comm.timeout_overrides[{stage}] must be a positive integer (seconds)"
                    )));
                }
            }
        }
        Some(_) => {
            return Err(ApiError::Validation(format!(
                "{ctx}.direct_comm.timeout_overrides must be an object"
            )));
        }
    }
    Ok(())
}

/// 파생 키 — 개체·타입이 소유하고 GET 이 채워 주는 값. 저장 봉투에서 벗긴다.
const DERIVED_EQUIPMENT_KEYS: [&str; 6] = [
    "label",
    "equipment_type",
    "properties",
    "type_name",
    "manufacturer_id",
    "type_is_system",
];

/// `direct_comm` 안의 파생 키 — 규약이 소유하고 GET 이 채워 주는 값 (ADR-063 결정 5:
/// 편집기는 규약 본문을 못 고친다). 저장 봉투에서 벗긴다.
const DERIVED_PROTOCOL_KEYS: [&str; 5] = [
    "protocol_name",
    "protocol_medium",
    "protocol_version",
    "protocol_stage_count",
    "protocol_is_system",
];

/// 이 오버레이가 참조하는 규약 id (중복 제거 · 정렬) — 승격이 핀을 만드는 재료
/// (ADR-063 결정 6, `solutions::protocol_pins_for`).
pub(crate) fn referenced_protocol_ids(data: &Value) -> Vec<Uuid> {
    let mut ids: Vec<Uuid> = protocol_refs(data)
        .into_iter()
        .map(|(_, id, _)| id)
        .collect();
    ids.sort_unstable();
    ids.dedup();
    ids
}

/// 규약 참조 목록 — `(배치 index, protocol_id, 오버라이드 최대 단계 인덱스)`. 검증 뒤라
/// 전부 UUID 다.
fn protocol_refs(data: &Value) -> Vec<(usize, Uuid, Option<u32>)> {
    data.get("equipments")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .enumerate()
                .filter_map(|(i, e)| {
                    let dc = e.get("direct_comm")?.as_object()?;
                    let id = Uuid::parse_str(dc.get("protocol_id")?.as_str()?).ok()?;
                    let max_stage = dc
                        .get("timeout_overrides")
                        .and_then(Value::as_object)
                        .and_then(|o| o.keys().filter_map(|k| k.parse::<u32>().ok()).max());
                    Some((i, id, max_stage))
                })
                .collect()
        })
        .unwrap_or_default()
}

/// 개체 참조 배치의 id 목록 (검증 뒤라 전부 UUID 다). 승격의 IR 조립도 쓴다
/// (`solutions::assemble_pack`, ADR-067).
pub(crate) fn equipment_refs(data: &Value) -> Vec<Uuid> {
    data.get("equipments")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|e| e.get("equipment_id").and_then(Value::as_str))
                .filter_map(|s| Uuid::parse_str(s).ok())
                .collect()
        })
        .unwrap_or_default()
}

/// 저장 전: 개체 참조 배치는 참조·포즈·배치 속성만 남긴다 — 오버레이가 이름·타입을
/// 복제하면 기준정보와 어긋난 채로 살아남는다(ADR-062 결정 3).
fn strip_derived(data: &mut Value) {
    let Some(items) = data.get_mut("equipments").and_then(Value::as_array_mut) else {
        return;
    };
    for item in items.iter_mut() {
        let Some(obj) = item.as_object_mut() else {
            continue;
        };
        if obj.get("equipment_id").and_then(Value::as_str).is_some() {
            for key in DERIVED_EQUIPMENT_KEYS {
                obj.remove(key);
            }
        }
        if let Some(Value::Object(dc)) = obj.get_mut("direct_comm") {
            for key in DERIVED_PROTOCOL_KEYS {
                dc.remove(key);
            }
        }
    }
}

#[derive(FromRow)]
struct ProtocolFacts {
    id: Uuid,
    name: String,
    organization_id: Option<Uuid>,
    is_system: bool,
    medium: String,
    version: i32,
    stage_count: i32,
}

async fn protocol_facts(pool: &sqlx::PgPool, ids: &[Uuid]) -> ApiResult<Vec<ProtocolFacts>> {
    Ok(sqlx::query_as::<_, ProtocolFacts>(
        "SELECT id, name, organization_id, is_system, medium, version,
                jsonb_array_length(body->'stages') AS stage_count
         FROM protocols WHERE id = ANY($1)",
    )
    .bind(ids)
    .fetch_all(pool)
    .await?)
}

/// 읽기 후: 규약 참조에 규약의 사실(이름·매체·head 버전·단계 수·표준 여부)을 채운다 —
/// 편집기가 요약을 보여 주되 본문은 기준정보에서만 고친다.
async fn enrich_protocols(pool: &sqlx::PgPool, data: &mut Value) -> ApiResult<()> {
    let refs = protocol_refs(data);
    if refs.is_empty() {
        return Ok(());
    }
    let ids: Vec<Uuid> = refs.iter().map(|(_, id, _)| *id).collect();
    let facts = protocol_facts(pool, &ids).await?;
    let Some(items) = data.get_mut("equipments").and_then(Value::as_array_mut) else {
        return Ok(());
    };
    for (i, id, _) in refs {
        let Some(f) = facts.iter().find(|f| f.id == id) else {
            continue;
        };
        let Some(Value::Object(dc)) = items.get_mut(i).and_then(|e| e.get_mut("direct_comm"))
        else {
            continue;
        };
        dc.insert("protocol_name".into(), Value::String(f.name.clone()));
        dc.insert("protocol_medium".into(), Value::String(f.medium.clone()));
        dc.insert("protocol_version".into(), json!(f.version));
        dc.insert("protocol_stage_count".into(), json!(f.stage_count));
        dc.insert("protocol_is_system".into(), Value::Bool(f.is_system));
    }
    Ok(())
}

/// 쓰기 전 (ADR-063 결정 1·3·5): 참조한 규약이 있어야 하고, 표준 템플릿이 아니면 **이
/// 솔루션의 조직이 소유**해야 하며(다른 조직의 규약은 이 솔루션에 없는 것과 같다),
/// 타임아웃 오버라이드는 그 규약의 단계 인덱스 안이어야 한다.
async fn check_protocol_refs(
    pool: &sqlx::PgPool,
    solution_id: Uuid,
    data: &Value,
) -> ApiResult<()> {
    let refs = protocol_refs(data);
    if refs.is_empty() {
        return Ok(());
    }
    let ids: Vec<Uuid> = refs.iter().map(|(_, id, _)| *id).collect();
    let facts = protocol_facts(pool, &ids).await?;
    let solution_org: Option<Uuid> =
        sqlx::query_scalar("SELECT organization_id FROM solutions WHERE id = $1")
            .bind(solution_id)
            .fetch_optional(pool)
            .await?
            .flatten();
    for (i, id, max_stage) in refs {
        let ctx = format!("equipment[{i}].direct_comm");
        let Some(f) = facts.iter().find(|f| f.id == id) else {
            return Err(ApiError::Validation(format!(
                "{ctx}.protocol_id `{id}` is not a registered protocol"
            )));
        };
        if !f.is_system && f.organization_id != solution_org {
            return Err(ApiError::Validation(format!(
                "{ctx}: protocol `{}` belongs to another organization — only standard templates and this solution's organization's protocols can be referenced",
                f.name
            )));
        }
        if let Some(stage) = max_stage
            && i64::from(stage) >= i64::from(f.stage_count)
        {
            return Err(ApiError::Validation(format!(
                "{ctx}.timeout_overrides: stage {stage} is out of range — protocol `{}` has {} stage(s)",
                f.name, f.stage_count
            )));
        }
    }
    Ok(())
}

#[derive(FromRow)]
struct EquipmentFacts {
    id: Uuid,
    name: String,
    type_name: String,
    equipment_type: String,
    manufacturer_id: Option<Uuid>,
    type_is_system: bool,
    properties: Value,
}

/// 읽기 후: 개체 참조 배치에 개체·타입의 사실을 채운다. `properties` 는 개체
/// 속성이다(공유 제원은 타입이 든다 — 필요해지면 그때 실어 나른다). 지워진 개체를
/// 가리키는 배치는 그대로 두되 채우지 않는다(삭제는 배치가 있으면 409 라 정상
/// 경로에선 생기지 않는다).
async fn enrich(pool: &sqlx::PgPool, data: &mut Value) -> ApiResult<()> {
    enrich_protocols(pool, data).await?;
    let refs = equipment_refs(data);
    if refs.is_empty() {
        return Ok(());
    }
    let facts = sqlx::query_as::<_, EquipmentFacts>(
        "SELECT id, name, type_name, equipment_type, manufacturer_id, type_is_system, properties
         FROM equipment_rows WHERE id = ANY($1)",
    )
    .bind(&refs)
    .fetch_all(pool)
    .await?;
    let Some(items) = data.get_mut("equipments").and_then(Value::as_array_mut) else {
        return Ok(());
    };
    for item in items.iter_mut() {
        let Some(obj) = item.as_object_mut() else {
            continue;
        };
        let Some(id) = obj
            .get("equipment_id")
            .and_then(Value::as_str)
            .and_then(|s| Uuid::parse_str(s).ok())
        else {
            continue;
        };
        let Some(f) = facts.iter().find(|f| f.id == id) else {
            continue;
        };
        obj.insert("label".into(), Value::String(f.name.clone()));
        obj.insert(
            "equipment_type".into(),
            Value::String(f.equipment_type.clone()),
        );
        obj.insert("properties".into(), f.properties.clone());
        obj.insert("type_name".into(), Value::String(f.type_name.clone()));
        obj.insert("manufacturer_id".into(), json!(f.manufacturer_id));
        obj.insert("type_is_system".into(), Value::Bool(f.type_is_system));
    }
    Ok(())
}

/// 쓰기 전: 참조한 개체가 전부 기준정보에 있어야 한다.
async fn check_refs_exist(pool: &sqlx::PgPool, data: &Value) -> ApiResult<()> {
    let refs = equipment_refs(data);
    if refs.is_empty() {
        return Ok(());
    }
    let found: Vec<Uuid> = sqlx::query_scalar("SELECT id FROM equipments WHERE id = ANY($1)")
        .bind(&refs)
        .fetch_all(pool)
        .await?;
    let missing: Vec<String> = refs
        .iter()
        .filter(|id| !found.contains(id))
        .map(ToString::to_string)
        .collect();
    if missing.is_empty() {
        Ok(())
    } else {
        Err(ApiError::Validation(format!(
            "equipment_id not registered in master data: {}",
            missing.join(", ")
        )))
    }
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

    fn graph(nodes: &[&str], links: &[(&str, &str, &str)]) -> serde_json::Value {
        serde_json::json!({
            "nodes": nodes
                .iter()
                .map(|id| serde_json::json!({ "id": id, "position": { "x": 0.0, "y": 0.0, "theta": 0.0 } }))
                .collect::<Vec<_>>(),
            "links": links
                .iter()
                .enumerate()
                .map(|(i, (from, to, direction))| serde_json::json!({
                    "id": format!("l{i}"), "from": from, "to": to, "direction": direction
                }))
                .collect::<Vec<_>>(),
        })
    }

    #[test]
    fn a_layout_with_no_route_graph_is_not_a_reachability_failure() {
        // Zone-only layouts are a legitimate product of this milestone; a gate
        // that rejected them would be a feature restriction, not a check.
        assert!(super::route_graph_defect(&serde_json::json!({ "zones": [] })).is_none());
        assert!(super::route_graph_defect(&graph(&[], &[])).is_none());
        assert!(super::route_graph_defect(&graph(&["a"], &[])).is_none());
    }

    #[test]
    fn a_connected_graph_passes_in_both_link_directions() {
        assert!(
            super::route_graph_defect(&graph(&["a", "b"], &[("a", "b", "Bidirectional")]))
                .is_none()
        );
        // A one-way loop is legitimate: every node still reaches every other.
        assert!(
            super::route_graph_defect(&graph(
                &["a", "b", "c"],
                &[
                    ("a", "b", "Forward"),
                    ("b", "c", "Forward"),
                    ("a", "c", "Backward")
                ],
            ))
            .is_none(),
            "c -> a via a Backward link closes the loop"
        );
    }

    #[test]
    fn an_isolated_node_is_reported_by_id() {
        let defect = super::route_graph_defect(&graph(
            &["a", "b", "orphan"],
            &[("a", "b", "Bidirectional")],
        ))
        .expect("an unlinked node cannot be reached");
        assert!(defect.contains("orphan"), "{defect}");
    }

    #[test]
    fn a_one_way_trap_fails_even_though_every_node_is_linked() {
        // `sink` has an inbound arc and no outbound one: structurally valid,
        // every link points at a real node, and a robot that enters is stuck.
        // Weak connectivity would call this fine — which is the whole reason
        // the check is directed.
        let defect = super::route_graph_defect(&graph(
            &["a", "b", "sink"],
            &[("a", "b", "Bidirectional"), ("b", "sink", "Forward")],
        ))
        .expect("a node with no way out is a defect");
        assert!(defect.contains("sink"), "{defect}");
    }

    #[test]
    fn a_port_direction_must_be_a_known_side() {
        let nodes = vec!["N-100".to_owned()];
        // A declared side must be one of the three; an absent one is fine
        // (it reads as `Both`), matching `probe_world::PortDirection`.
        let ok = serde_json::json!({ "ports": [
            { "id": "P-1", "node_id": "N-100", "direction": "Out" },
            { "id": "P-2", "node_id": "N-100" },
        ]});
        assert!(super::validate_ports(ok.as_object().unwrap(), &nodes, &[]).is_ok());

        let bad = serde_json::json!({ "ports": [
            { "id": "P-3", "node_id": "N-100", "direction": "inbound" },
        ]});
        let err = super::validate_ports(bad.as_object().unwrap(), &nodes, &[])
            .expect_err("`inbound` is not a known side");
        assert!(format!("{err:?}").contains("direction"), "{err:?}");
    }

    #[test]
    fn a_port_owner_must_be_a_placement_in_the_same_overlay() {
        let nodes = vec!["N-100".to_owned()];
        let equipments = vec!["E-1".to_owned()];
        // Owned by a placement that exists, or unowned (physical only): both fine.
        let ok = serde_json::json!({ "ports": [
            { "id": "P-1", "node_id": "N-100", "equip_id": "E-1" },
            { "id": "P-2", "node_id": "N-100" },
            { "id": "P-3", "node_id": "N-100", "equip_id": null },
        ]});
        assert!(super::validate_ports(ok.as_object().unwrap(), &nodes, &equipments).is_ok());

        // A dangling owner is rejected at write time — a job template would
        // later name "port N of equipment X" and find no X.
        let dangling = serde_json::json!({ "ports": [
            { "id": "P-4", "node_id": "N-100", "equip_id": "E-GONE" },
        ]});
        let err = super::validate_ports(dangling.as_object().unwrap(), &nodes, &equipments)
            .expect_err("`E-GONE` is not placed in this overlay");
        assert!(format!("{err:?}").contains("equip_id"), "{err:?}");

        let wrong_shape = serde_json::json!({ "ports": [
            { "id": "P-5", "node_id": "N-100", "equip_id": 7 },
        ]});
        assert!(
            super::validate_ports(wrong_shape.as_object().unwrap(), &nodes, &equipments).is_err()
        );
    }

    #[test]
    fn a_port_comm_id_is_a_non_empty_string_or_absent() {
        let nodes = vec!["N-100".to_owned()];
        let equipments = vec!["E-1".to_owned()];
        // An RF address, none, or an explicit null: all fine — a missing one
        // on an RF port is the editor's warning, not a write refusal.
        let ok = serde_json::json!({ "ports": [
            { "id": "P-1", "node_id": "N-100", "equip_id": "E-1", "comm_id": "STK02-A" },
            { "id": "P-2", "node_id": "N-100", "equip_id": "E-1" },
            { "id": "P-3", "node_id": "N-100", "comm_id": null },
        ]});
        assert!(super::validate_ports(ok.as_object().unwrap(), &nodes, &equipments).is_ok());

        for bad in [
            serde_json::json!(""),
            serde_json::json!("  "),
            serde_json::json!(12),
        ] {
            let doc = serde_json::json!({ "ports": [
                { "id": "P-4", "node_id": "N-100", "comm_id": bad },
            ]});
            let err = super::validate_ports(doc.as_object().unwrap(), &nodes, &equipments)
                .expect_err("blank or non-string comm_id");
            assert!(format!("{err:?}").contains("comm_id"), "{err:?}");
        }
    }
}
