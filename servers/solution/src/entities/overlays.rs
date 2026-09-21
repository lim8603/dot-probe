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
//!
//! **포트는 설비 개체가 소유한다**(ADR-066 Amendment 2). 개체 참조 배치를 저장하면
//! 그 개체의 포트 목록(`equipments.ports`)이 오버레이 포트로 **하나씩 서고**
//! (`equipment_port_id` 참조 · [`reconcile_unit_ports`]), 배치가 정하는 것은 접점
//! 노드 · 방향 · 위치뿐이다. 별칭 · 단 · 통신 ID · `enabled` 는 저장 때 벗기고 읽을 때
//! 개체에서 채운다(배치의 이름 · 타입과 같은 규칙). 접점 노드는 **선택**이다 —
//! 켜진 포트의 접점 누락은 승격 게이트(`world_ir`)가 거른다. 다섯 컬렉션 전부
//! `enabled`(설계값 · 기본 true · ADR-068)를 가진다.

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
    ///    "links": [ { id, from, to, speed_limit?, cost? } ],   — 한 방향 from → to (ADR-072)
    ///    "ports": [ { id, equip_id?, equipment_port_id?, node_id?, pose?, workspace?,
    ///                 label?, level?, comm_id?, direction?, offset?, direct_comm?,
    ///                 enabled?, equipment_enabled? } ],
    ///    "equipments": [ { id, equipment_id?, label?, equipment_type?, pose, properties?,
    ///                       enabled? } ] }`
    /// — 노드·링크·포트·설비 형태는 `probe_world::entity` 캐노니컬을 따른다. 포트가
    /// `equipment_port_id` 로 개체 포트를 가리키면 `label`·`level`·`comm_id`·`direction`·
    /// `offset`·`direct_comm` 은 **읽을 때 개체에서 채우고** 저장할 때 벗긴다
    /// (ADR-066 Amendment 2 · **Amendment 4** · ADR-063 Amendment 1); 없으면 물리만
    /// 있는 포트로 제 값을 든다. **배치가 쓰는 것은 접점 노드와 「사용」 둘뿐이다**
    /// (Amendment 4 결정 22). 포트의 「사용」만 두 층이다(ADR-066 Amendment 3): `enabled` = **이 배치의 오버라이드**(있을 때만
    /// 덮는다 · 저장된다) · `equipment_enabled` = 개체 설계값의 **읽기 전용 파생**.
    /// 실효값은 `port_enabled` 가 정한다. 나머지 네 컬렉션의 `enabled` 는 설계값
    /// (없으면 true). 설비는 `equipment_id`(기준정보 개체 참조,
    /// ADR-062)가 있으면 `label`·`equipment_type`·`properties`·`type_name`·
    /// `manufacturer_id`·`type_is_system` 을 **읽을 때 채워 주고** 저장할 때 벗긴다;
    /// 없으면 옛 오버레이(종류 문자열)다. `direct_comm` 은 그 **포트**가 든 규약
    /// 참조(ADR-063 Amendment 1 결정 8 — 배치는 읽기 전용)로, 읽을 때
    /// `protocol_name`·`protocol_medium`·`protocol_version`·`protocol_stage_count`·
    /// `protocol_is_system` 을 채워 주고 저장할 때 벗긴다.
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
    let mut data = body.data;
    // 개체 참조 배치의 포트는 개체 목록이 정본이다 — 빠진 참조를 세우고 사라진
    // 참조를 걷은 뒤(멱등), 개체에서 오는 값을 벗기고 저장한다.
    let units = unit_ports(&state.pool, &equipment_refs(&data)).await?;
    reconcile_unit_ports(&mut data, &units)?;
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
///
/// **켜진 그래프만 본다**(ADR-068 결정 4): 꺼진 노드는 로봇이 서지 못하는 자리라
/// 집합에서 빠지고, 꺼진 링크는 통행 불가라 간선이 되지 않는다. 그려 두고 끈 것을
/// 도달 불가라고 되묻으면 「끄는 것」이 불가능해진다.
pub(crate) fn route_graph_defect(data: &Value) -> Option<String> {
    let obj = data.as_object()?;
    let nodes = obj.get("nodes")?.as_array()?;
    let ids: Vec<&str> = nodes
        .iter()
        .filter(|n| is_enabled(n))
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
        if !is_enabled(link) {
            continue;
        }
        let (Some(from), Some(to)) = (
            link.get("from").and_then(Value::as_str).and_then(index),
            link.get("to").and_then(Value::as_str).and_then(index),
        ) else {
            continue;
        };
        // 링크 하나 = 간선 하나(ADR-072).
        forward[from].push(to);
        backward[to].push(from);
    }

    // Kosaraju: the largest strongly connected component is the body of the
    // site; every node outside it is the defect, named by *why* it is outside
    // (no way out · no way in · isolated · cut off) so the fix is readable.
    let component = strongly_connected_components(&forward, &backward);
    let mut sizes = vec![0usize; ids.len()];
    for &c in &component {
        sizes[c] += 1;
    }
    let (body, body_size) = sizes
        .iter()
        .enumerate()
        .max_by_key(|(_, size)| **size)
        .map(|(c, size)| (c, *size))?;
    if body_size == ids.len() {
        return None;
    }
    let mut isolated = Vec::new();
    let mut no_exit = Vec::new();
    let mut no_entry = Vec::new();
    let mut cut_off = Vec::new();
    for (i, id) in ids.iter().enumerate() {
        if component[i] == body {
            continue;
        }
        match (forward[i].is_empty(), backward[i].is_empty()) {
            (true, true) => isolated.push(*id),
            (true, false) => no_exit.push(*id),
            (false, true) => no_entry.push(*id),
            (false, false) => cut_off.push(*id),
        }
    }
    let outside = ids.len() - body_size;
    let parts: Vec<String> = [
        ("고립", &isolated),
        ("출구 없음", &no_exit),
        ("진입 없음", &no_entry),
        ("본체와 오가지 못함", &cut_off),
    ]
    .into_iter()
    .filter(|(_, nodes)| !nodes.is_empty())
    .map(|(why, nodes)| format!("{why} {}", list_nodes(nodes)))
    .collect();
    Some(format!(
        "경로 그래프가 이어져 있지 않습니다 — 본체(노드 {body_size}개) 밖 노드 {outside}개: {} — 링크 연결과 방향을 확인하세요.",
        parts.join(" · ")
    ))
}

/// Up to [`UNREACHABLE_SHOWN`] ids, then a count.
fn list_nodes(ids: &[&str]) -> String {
    let head = ids
        .iter()
        .take(UNREACHABLE_SHOWN)
        .copied()
        .collect::<Vec<_>>()
        .join(", ");
    if ids.len() > UNREACHABLE_SHOWN {
        format!("{head} 외 {}개", ids.len() - UNREACHABLE_SHOWN)
    } else {
        head
    }
}

/// Kosaraju's two passes, iterative — component index per node.
fn strongly_connected_components(forward: &[Vec<usize>], backward: &[Vec<usize>]) -> Vec<usize> {
    let n = forward.len();
    // Pass 1: finishing order on the forward graph.
    let mut seen = vec![false; n];
    let mut order = Vec::with_capacity(n);
    for start in 0..n {
        if seen[start] {
            continue;
        }
        seen[start] = true;
        let mut stack = vec![(start, 0usize)];
        while let Some(&(at, next)) = stack.last() {
            if let Some(&to) = forward[at].get(next) {
                if let Some(top) = stack.last_mut() {
                    top.1 = next + 1;
                }
                if !seen[to] {
                    seen[to] = true;
                    stack.push((to, 0));
                }
            } else {
                order.push(at);
                stack.pop();
            }
        }
    }
    // Pass 2: sweep the backward graph in reverse finishing order.
    let mut component = vec![usize::MAX; n];
    let mut count = 0;
    for &start in order.iter().rev() {
        if component[start] != usize::MAX {
            continue;
        }
        component[start] = count;
        let mut stack = vec![start];
        while let Some(at) = stack.pop() {
            for &to in &backward[at] {
                if component[to] == usize::MAX {
                    component[to] = count;
                    stack.push(to);
                }
            }
        }
        count += 1;
    }
    component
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

/// 설계값 `enabled`(ADR-066 Amendment 2 · ADR-068) — 있으면 bool. 없으면 켜짐이다.
/// 문자열 `"false"` 같은 값을 통과시키면 IR 에서 켜짐으로 읽혀 조용히 어긋난다.
fn validate_enabled(o: &serde_json::Map<String, Value>, ctx: &str) -> Result<(), ApiError> {
    match o.get("enabled") {
        None | Some(Value::Bool(_)) => Ok(()),
        Some(_) => Err(ApiError::Validation(format!(
            "{ctx}.enabled must be a boolean"
        ))),
    }
}

/// 포트의 「사용」 실효값 — **배치 오버라이드 ?? 개체 설계값 ?? 켜짐**
/// (ADR-066 Amendment 3 결정 16 · ADR-068 사다리에 배치 층을 끼운 것).
///
/// 두 이름을 가르는 이유가 여기 있다(결정 18): 파생을 `enabled` 라는 같은 이름으로
/// 내려보내면 화면이 받은 값을 되돌려 보내는 순간 **파생이 오버라이드로 굳는다.**
/// 그래서 개체 값은 `equipment_enabled` 로 따로 가고, 저장에서 벗긴다.
///
/// 운영 오버라이드 층(ADR-068 · TASK-179)이 서면 그 층이 이 위에 얹힌다.
#[must_use]
pub(crate) fn port_enabled(port: &Value) -> bool {
    port.get("enabled")
        .or_else(|| port.get("equipment_enabled"))
        .and_then(Value::as_bool)
        .unwrap_or(true)
}

/// 설계값 읽기 — 없으면 켜짐 (`world_ir::is_enabled` 와 같은 규칙).
fn is_enabled(item: &Value) -> bool {
    item.get("enabled").and_then(Value::as_bool).unwrap_or(true)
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
        validate_enabled(n, &ctx)?;
        // 정비 · 대기 지점 플래그 (probe-world `RouteNode.service_point`) — 있으면 bool.
        if let Some(flag) = n.get("service_point")
            && !flag.is_boolean()
        {
            return Err(ApiError::Validation(format!(
                "{ctx}.service_point must be a boolean"
            )));
        }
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
        validate_enabled(l, &ctx)?;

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

        // 링크는 방향 하나다(ADR-072) — from → to 가 곧 방향이다. 옛 `direction` 을
        // 조용히 버리면 양방향 링크가 한 방향으로 줄어드니 저장에서 막는다.
        if l.contains_key("direction") {
            return Err(ApiError::Validation(format!(
                "{ctx}.direction is retired — a link goes from → to only; \
                 draw the way back as its own link (ADR-072)"
            )));
        }

        // probe-world RouteLink: speed_limit(m/s)·cost 는 선택이되 음수 금지.
        // width(m) 는 사람이 잰 차선 폭 — 게이트가 배경 벽 대신 읽는다(TASK-165 S2).
        for field in ["speed_limit", "cost", "width"] {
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

/// 포트 검증 — 접점 노드는 **선택**이되, 있으면 그 노드가 실재해야 한다
/// (ADR-066 Amendment 2 결정 11).
///
/// 없는 노드를 가리키는 포트를 저장에서 막는 이유: 포트는 주문이 지목하는
/// 목적지이고, 그것은 **저장 시점에는 조용하다가 주문 발행 때
/// `DestinationUnavailable` 로** 드러난다 — 원인(레이아웃)에서 가장 먼 자리다.
/// 반면 접점이 **아직 없는** 포트는 정상이다 — 개체를 놓으면 그 개체의 포트가
/// 노드 없이 따라오고(트레이), 사람이 편집기에서 접점을 준다. 켜진 포트의 접점
/// 누락은 승격 게이트(`world_ir`)가 거른다.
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

        match p.get("node_id") {
            None | Some(Value::Null) => {}
            Some(Value::String(node)) if !node.trim().is_empty() => {
                if !node_ids.iter().any(|id| id == node) {
                    return Err(ApiError::Validation(format!(
                        "{ctx}.node_id references unknown node `{node}`"
                    )));
                }
            }
            Some(_) => {
                return Err(ApiError::Validation(format!(
                    "{ctx}.node_id must be a non-empty string or null"
                )));
            }
        }
        validate_enabled(p, &ctx)?;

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
        // (`probe_world::PortDirection`). 오타를 저장 시점에 막는다. 참조 포트에서는
        // 개체가 드는 값이라 저장에서 벗겨지므로, 이 검증이 남는 자리는 물리 포트다
        // (ADR-066 Amendment 4 결정 22).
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

        // 개체 포트 참조(ADR-066 Amendment 2)는 소유 배치와 함께 온다 — 어느 개체의
        // 포트인지는 배치가 말한다. 그 개체에 실제로 있는 키인지는 DB 를 봐야 하므로
        // `reconcile_unit_ports` 가 본다.
        match p.get("equipment_port_id") {
            None | Some(Value::Null) => {}
            Some(Value::String(key)) if !key.trim().is_empty() => {
                if p.get("equip_id").and_then(Value::as_str).is_none() {
                    return Err(ApiError::Validation(format!(
                        "{ctx}.equipment_port_id needs equip_id — the placement that carries the unit"
                    )));
                }
            }
            Some(_) => {
                return Err(ApiError::Validation(format!(
                    "{ctx}.equipment_port_id must be a non-empty string or null"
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
        validate_enabled(e, &ctx)?;
    }
    Ok(seen.into_iter().map(str::to_owned).collect())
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

// `direct_comm` 안의 파생 키(`protocol_name` · `protocol_medium` ·
// `protocol_version` · `protocol_stage_count` · `protocol_is_system`)는
// `enrich_protocols` 가 읽기에서 채운다. 저장에서는 따로 벗기지 않는다 —
// `strip_derived` 가 `direct_comm` 을 통째로 걷기 때문이다(규약의 소유자는 개체
// 포트다, ADR-063 Amendment 1 결정 8).

/// 이 오버레이가 참조하는 규약 id (중복 제거 · 정렬) — 승격이 핀을 만드는 재료
/// (ADR-063 결정 6, `solutions::protocol_pins_for`).
///
/// ⚠ **보강된 문서를 넘겨야 한다.** 규약은 개체 포트가 들고(Amendment 1 결정 8)
/// 저장본에는 없으므로, 저장본을 그대로 세면 언제나 빈 목록이 나온다 —
/// 승격 핀이 조용히 사라지는 자리다.
pub(crate) fn referenced_protocol_ids(data: &Value) -> Vec<Uuid> {
    let mut ids: Vec<Uuid> = protocol_refs(data)
        .into_iter()
        .map(|(_, id, _)| id)
        .collect();
    ids.sort_unstable();
    ids.dedup();
    ids
}

/// 규약 참조 목록 — `(포트 index, protocol_id, 오버라이드 최대 단계 인덱스)`. 개체
/// 포트에서 보강된 값이라 전부 UUID 다.
fn protocol_refs(data: &Value) -> Vec<(usize, Uuid, Option<u32>)> {
    data.get("ports")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .enumerate()
                .filter_map(|(i, p)| {
                    let dc = p.get("direct_comm")?.as_object()?;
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

/// 개체 포트에서 오는 키 — 참조 포트(`equipment_port_id`)는 저장 때 벗기고 읽을 때
/// 채운다. `enabled` 는 **여기 없다**: 포트의 「사용」은 배치가 드는 오버라이드이고
/// (ADR-066 Amendment 3 결정 16) 개체 값은 `equipment_enabled` 로 따로 내려간다.
///
/// 방향과 오프셋이 합류한 것은 Amendment 4 결정 20·21 이다 — 배치가 쓰는 것은
/// 접점 노드(`node_id`)와 「사용」(`enabled`) 둘뿐이다.
const DERIVED_PORT_KEYS: [&str; 7] = [
    "label",
    "level",
    "comm_id",
    "direction",
    "offset",
    "direct_comm",
    "equipment_enabled",
];

/// 저장 전: 개체 참조 배치는 참조·포즈·배치 속성만 남긴다 — 오버레이가 이름·타입을
/// 복제하면 기준정보와 어긋난 채로 살아남는다(ADR-062 결정 3). 개체 포트 참조도
/// 같다 — 별칭 · 단 · 통신 ID · 규약은 개체의 사실이다(ADR-066 Amendment 2 ·
/// ADR-063 Amendment 1). **「사용」은 예외다**: `enabled` 는 이 배치가 든 값이라
/// 그대로 저장하고, 개체 값인 `equipment_enabled` 만 벗긴다(Amendment 3 결정 16).
///
/// 규약은 **어느 포트에서든** 벗긴다: 개체를 가리키지 않는 물리 전용 포트는 규약을
/// 들 자리가 없고(소유자가 개체 포트다), 은퇴한 설비 배치의 `direct_comm` 도 같이
/// 걷는다 — 옛 편집기가 보내 오더라도 저장본에 남지 않는다.
fn strip_derived(data: &mut Value) {
    if let Some(items) = data.get_mut("equipments").and_then(Value::as_array_mut) {
        for item in items.iter_mut() {
            let Some(obj) = item.as_object_mut() else {
                continue;
            };
            if obj.get("equipment_id").and_then(Value::as_str).is_some() {
                for key in DERIVED_EQUIPMENT_KEYS {
                    obj.remove(key);
                }
            }
            obj.remove("direct_comm");
        }
    }
    if let Some(items) = data.get_mut("ports").and_then(Value::as_array_mut) {
        for item in items.iter_mut() {
            let Some(obj) = item.as_object_mut() else {
                continue;
            };
            if obj
                .get("equipment_port_id")
                .and_then(Value::as_str)
                .is_some()
            {
                for key in DERIVED_PORT_KEYS {
                    obj.remove(key);
                }
            } else {
                obj.remove("direct_comm");
            }
        }
    }
}

/// 한 개체의 포트 목록 — 정합과 보강의 입력.
#[derive(Debug, Clone, FromRow)]
pub(crate) struct UnitPorts {
    pub id: Uuid,
    pub ports: Value,
}

/// 참조된 개체들의 포트 목록.
async fn unit_ports(pool: &sqlx::PgPool, refs: &[Uuid]) -> ApiResult<Vec<UnitPorts>> {
    if refs.is_empty() {
        return Ok(Vec::new());
    }
    Ok(
        sqlx::query_as::<_, UnitPorts>("SELECT id, ports FROM equipments WHERE id = ANY($1)")
            .bind(refs)
            .fetch_all(pool)
            .await?,
    )
}

/// `(배치 id, 개체 id)` — 개체 참조 배치만.
fn unit_placements(data: &Value) -> Vec<(String, Uuid)> {
    data.get("equipments")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|e| {
                    let id = e.get("id")?.as_str()?;
                    let unit = Uuid::parse_str(e.get("equipment_id")?.as_str()?).ok()?;
                    Some((id.to_owned(), unit))
                })
                .collect()
        })
        .unwrap_or_default()
}

/// 저장 전: 개체 참조 배치마다 그 개체의 포트가 오버레이 포트로 **하나씩** 서게
/// 한다(ADR-066 Amendment 2 결정 10 — 「놓으면 그 개체의 포트가 따라온다」).
///
/// - 개체 포트 P 를 가리키는 행(`equip_id` = 배치 · `equipment_port_id` = P)이 있으면
///   그대로(접점 · 방향 · 위치는 사람이 정한 값). 없으면 `{배치}-{P}` 로 새로 선다 —
///   접점 없이(트레이). 옛 이름 규칙으로 이미 있던 물리 포트 `{배치}-{P}` 는 참조로
///   **승격**한다(이행 · 손으로 준 접점을 잃지 않는다).
/// - 개체에서 사라진 포트를 가리키는 행은 걷는다(「지우면 배치의 접점도 함께
///   풀린다」 — 시안 문구). 개체가 없는 배치의 포트 참조는 422.
///
/// 같은 문서를 다시 저장하면 아무것도 바뀌지 않는다(멱등).
pub(crate) fn reconcile_unit_ports(data: &mut Value, units: &[UnitPorts]) -> Result<(), ApiError> {
    let placements = unit_placements(data);
    let placement_of = |equip: &str| placements.iter().find(|(id, _)| id == equip);
    let ports_of = |unit: Uuid| {
        units
            .iter()
            .find(|u| u.id == unit)
            .map(|u| super::equipments::parse_ports(&u.ports))
            .unwrap_or_default()
    };

    let Some(obj) = data.as_object_mut() else {
        return Ok(());
    };
    let needs_ports = !placements.is_empty();
    if !obj.contains_key("ports") && needs_ports {
        obj.insert("ports".into(), Value::Array(Vec::new()));
    }
    let Some(ports) = obj.get_mut("ports").and_then(Value::as_array_mut) else {
        return Ok(());
    };

    // 걷기 — 참조가 더는 가리킬 것이 없는 행. 배치가 개체를 참조하지 않으면 422.
    let mut orphan = None;
    let mut keep = Vec::with_capacity(ports.len());
    for (i, port) in ports.iter().enumerate() {
        let key = port.get("equipment_port_id").and_then(Value::as_str);
        let Some(key) = key else {
            keep.push(true);
            continue;
        };
        let equip = port.get("equip_id").and_then(Value::as_str).unwrap_or("");
        match placement_of(equip) {
            None => {
                orphan = Some(format!(
                    "port[{i}].equipment_port_id needs a placement that references a registered unit"
                ));
                keep.push(false);
            }
            Some((_, unit)) => keep.push(ports_of(*unit).iter().any(|p| p.id == key)),
        }
    }
    if let Some(reason) = orphan {
        return Err(ApiError::Validation(reason));
    }
    let mut kept = keep.into_iter();
    ports.retain(|_| kept.next().unwrap_or(true));

    // 세우기 — 배치마다 개체 포트 하나씩.
    for (placement, unit) in &placements {
        for unit_port in ports_of(*unit) {
            let referenced = ports.iter().any(|p| {
                p.get("equip_id").and_then(Value::as_str) == Some(placement.as_str())
                    && p.get("equipment_port_id").and_then(Value::as_str)
                        == Some(unit_port.id.as_str())
            });
            if referenced {
                continue;
            }
            let legacy_id = format!("{placement}-{}", unit_port.id);
            let adoptable = ports.iter_mut().find(|p| {
                p.get("id").and_then(Value::as_str) == Some(legacy_id.as_str())
                    && p.get("equipment_port_id").is_none_or(Value::is_null)
                    && p.get("equip_id")
                        .and_then(Value::as_str)
                        .is_none_or(|e| e == placement)
            });
            if let Some(Value::Object(existing)) = adoptable {
                existing.insert("equip_id".into(), json!(placement));
                existing.insert("equipment_port_id".into(), json!(unit_port.id));
                continue;
            }
            let mut id = legacy_id.clone();
            let mut n = 1;
            while ports
                .iter()
                .any(|p| p.get("id").and_then(Value::as_str) == Some(id.as_str()))
            {
                n += 1;
                id = format!("{legacy_id}-{n}");
            }
            ports.push(json!({
                "id": id,
                "equip_id": placement,
                "equipment_port_id": unit_port.id,
            }));
        }
    }
    Ok(())
}

#[derive(FromRow)]
struct ProtocolFacts {
    id: Uuid,
    name: String,
    is_system: bool,
    medium: String,
    version: i32,
    stage_count: i32,
}

async fn protocol_facts(pool: &sqlx::PgPool, ids: &[Uuid]) -> ApiResult<Vec<ProtocolFacts>> {
    Ok(sqlx::query_as::<_, ProtocolFacts>(
        "SELECT id, name, is_system, medium, version,
                protocol_stage_count(body) AS stage_count
         FROM protocols WHERE id = ANY($1)",
    )
    .bind(ids)
    .fetch_all(pool)
    .await?)
}

/// 읽기 후: 규약 참조에 규약의 사실(이름·매체·head 버전·단계 수·표준 여부)을 채운다 —
/// 편집기가 요약을 보여 주되 본문은 기준정보에서만 고친다. `apply_unit_ports` 가
/// 개체 포트의 `direct_comm` 을 먼저 얹어 두어야 셀 것이 있다.
async fn enrich_protocols(pool: &sqlx::PgPool, data: &mut Value) -> ApiResult<()> {
    let refs = protocol_refs(data);
    if refs.is_empty() {
        return Ok(());
    }
    let ids: Vec<Uuid> = refs.iter().map(|(_, id, _)| *id).collect();
    let facts = protocol_facts(pool, &ids).await?;
    let Some(items) = data.get_mut("ports").and_then(Value::as_array_mut) else {
        return Ok(());
    };
    for (i, id, _) in refs {
        let Some(f) = facts.iter().find(|f| f.id == id) else {
            continue;
        };
        let Some(Value::Object(dc)) = items.get_mut(i).and_then(|p| p.get_mut("direct_comm"))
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

#[derive(FromRow)]
struct EquipmentFacts {
    id: Uuid,
    name: String,
    type_name: String,
    equipment_type: String,
    manufacturer_id: Option<Uuid>,
    type_is_system: bool,
    properties: Value,
    ports: Value,
}

/// 읽기 후: 개체 참조 배치에 개체·타입의 사실을 채운다. `properties` 는 개체
/// 속성이다(공유 제원은 타입이 든다 — 필요해지면 그때 실어 나른다). 지워진 개체를
/// 가리키는 배치는 그대로 두되 채우지 않는다(삭제는 배치가 있으면 409 라 정상
/// 경로에선 생기지 않는다). 개체 포트 참조는 별칭 · 단 · 통신 ID · `enabled` 를
/// 개체에서 채우고, 개체에 더는 없는 포트를 가리키는 행은 걷는다.
///
/// `pub(crate)`: 승격 게이트 · 참조표 · 승격 핀도 **보강된** 오버레이를 읽어야 한다 —
/// 저장본의 참조 포트에는 `enabled` 도 규약도 없어, 그대로 읽으면 꺼진 포트가 켜진
/// 것으로 조립되고 규약 핀이 빈 채로 선다.
pub(crate) async fn enrich(pool: &sqlx::PgPool, data: &mut Value) -> ApiResult<()> {
    let refs = equipment_refs(data);
    if refs.is_empty() {
        // 개체를 참조하지 않는 오버레이에는 개체 포트도 규약도 없다.
        return Ok(());
    }
    let facts = sqlx::query_as::<_, EquipmentFacts>(
        "SELECT id, name, type_name, equipment_type, manufacturer_id, type_is_system, properties, ports
         FROM equipment_rows WHERE id = ANY($1)",
    )
    .bind(&refs)
    .fetch_all(pool)
    .await?;
    let units: Vec<UnitPorts> = facts
        .iter()
        .map(|f| UnitPorts {
            id: f.id,
            ports: f.ports.clone(),
        })
        .collect();
    apply_unit_ports(data, &units);
    enrich_protocols(pool, data).await?;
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

/// 읽기 후: 개체 포트 참조에 개체의 사실을 채운다(`reconcile_unit_ports` 의 읽기 짝).
/// 개체에 없는 키를 가리키는 행은 걷는다 — 다음 저장이 같은 결론을 내므로 읽기가
/// 먼저 그 모습을 보여 준다. 규약 참조(`direct_comm`)도 여기서 얹는다; 그 규약의
/// 사실은 `enrich_protocols` 가 이어서 채운다.
fn apply_unit_ports(data: &mut Value, units: &[UnitPorts]) {
    let placements = unit_placements(data);
    let unit_ports: Vec<(Uuid, Vec<super::equipments::EquipmentPort>)> = units
        .iter()
        .map(|u| (u.id, super::equipments::parse_ports(&u.ports)))
        .collect();
    let Some(ports) = data.get_mut("ports").and_then(Value::as_array_mut) else {
        return;
    };
    ports.retain_mut(|port| {
        let Some(key) = port
            .get("equipment_port_id")
            .and_then(Value::as_str)
            .map(str::to_owned)
        else {
            return true;
        };
        let equip = port.get("equip_id").and_then(Value::as_str).unwrap_or("");
        let unit = placements
            .iter()
            .find(|(id, _)| id == equip)
            .map(|(_, u)| *u);
        let fact = unit.and_then(|u| {
            unit_ports
                .iter()
                .find(|(id, _)| *id == u)
                .and_then(|(_, list)| list.iter().find(|p| p.id == key))
        });
        let Some(fact) = fact else {
            return false;
        };
        if let Some(obj) = port.as_object_mut() {
            for key in DERIVED_PORT_KEYS {
                obj.remove(key);
            }
            if let Some(label) = &fact.label {
                obj.insert("label".into(), json!(label));
            }
            if let Some(level) = fact.level {
                obj.insert("level".into(), json!(level));
            }
            if let Some(comm) = &fact.comm_id {
                obj.insert("comm_id".into(), json!(comm));
            }
            if let Some(direction) = &fact.direction {
                obj.insert("direction".into(), json!(direction));
            }
            if let Some(offset) = &fact.offset {
                obj.insert("offset".into(), json!(offset));
            }
            if let Some(dc) = &fact.direct_comm {
                obj.insert("direct_comm".into(), json!(dc));
            }
            // 개체 설계값은 읽기 전용 파생이다 — 배치가 든 `enabled` 는 건드리지
            // 않는다(그것이 오버라이드다, Amendment 3 결정 16·18).
            obj.insert("equipment_enabled".into(), Value::Bool(fact.enabled));
        }
        true
    });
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

    /// 링크 하나 = 한 방향(ADR-072) — 양방향은 쌍으로 적는다.
    fn graph(nodes: &[&str], links: &[(&str, &str)]) -> serde_json::Value {
        serde_json::json!({
            "nodes": nodes
                .iter()
                .map(|id| serde_json::json!({ "id": id, "position": { "x": 0.0, "y": 0.0, "theta": 0.0 } }))
                .collect::<Vec<_>>(),
            "links": links
                .iter()
                .enumerate()
                .map(|(i, (from, to))| serde_json::json!({ "id": format!("l{i}"), "from": from, "to": to }))
                .collect::<Vec<_>>(),
        })
    }

    /// ADR-068 결정 4 — 꺼진 링크는 간선이 아니고 꺼진 노드는 집합 밖이다. 링크
    /// 하나를 끄면 그 너머가 도달 불가가 되고, 그 너머의 노드까지 끄면 다시 통과한다.
    #[test]
    fn disabled_links_and_nodes_leave_the_checked_graph() {
        let mut doc = graph(
            &["a", "b", "c"],
            &[("a", "b"), ("b", "a"), ("b", "c"), ("c", "b")],
        );
        assert!(super::route_graph_defect(&doc).is_none());
        doc["links"][2]["enabled"] = serde_json::json!(false);
        assert!(super::route_graph_defect(&doc).is_some_and(|s| s.contains('c')));
        doc["nodes"][2]["enabled"] = serde_json::json!(false);
        assert!(super::route_graph_defect(&doc).is_none());
    }

    fn unit(id: u128, ports: &[&str]) -> super::UnitPorts {
        super::UnitPorts {
            id: uuid::Uuid::from_u128(id),
            ports: serde_json::json!(
                ports
                    .iter()
                    .map(|p| serde_json::json!({ "id": p }))
                    .collect::<Vec<_>>()
            ),
        }
    }

    /// ADR-066 Amendment 2 — placing a unit stands its ports up as references
    /// (node-less), a re-save changes nothing, a legacy `{placement}-{key}` port
    /// is adopted instead of duplicated, and a port the unit no longer has is
    /// dropped.
    #[test]
    fn unit_ports_follow_the_placement_and_nothing_else_moves() {
        let unit_id = uuid::Uuid::from_u128(7);
        let mut doc = serde_json::json!({
            "nodes": [{ "id": "N1", "position": { "x": 0.0, "y": 0.0, "theta": 0.0 } }],
            "equipments": [{ "id": "pl-1", "equipment_id": unit_id, "pose": { "x": 0.0, "y": 0.0, "theta": 0.0 } }],
            "ports": [
                { "id": "pl-1-A1", "node_id": "N1", "equip_id": "pl-1", "direction": "In" },
                { "id": "free", "node_id": "N1" }
            ]
        });
        let units = [unit(7, &["A1", "A2"])];
        super::reconcile_unit_ports(&mut doc, &units).unwrap();
        let ports = doc["ports"].as_array().unwrap();
        assert_eq!(ports.len(), 3, "{ports:?}");
        // The legacy port was adopted — its contact node and direction survive.
        assert_eq!(ports[0]["equipment_port_id"], "A1");
        assert_eq!(ports[0]["node_id"], "N1");
        assert_eq!(ports[0]["direction"], "In");
        // The free port is untouched; A2 stands up node-less.
        assert!(ports[1].get("equipment_port_id").is_none());
        assert_eq!(ports[2]["id"], "pl-1-A2");
        assert_eq!(ports[2]["equip_id"], "pl-1");
        assert!(ports[2].get("node_id").is_none());

        let before = doc.clone();
        super::reconcile_unit_ports(&mut doc, &units).unwrap();
        assert_eq!(doc, before, "idempotent");

        // A2 removed from the unit: its reference goes, the rest stays.
        super::reconcile_unit_ports(&mut doc, &[unit(7, &["A1"])]).unwrap();
        let ids: Vec<&str> = doc["ports"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| p["id"].as_str().unwrap())
            .collect();
        assert_eq!(ids, ["pl-1-A1", "free"]);

        // A reference on a placement that carries no unit is a 422, not a guess.
        let mut bad = serde_json::json!({
            "equipments": [{ "id": "old", "equipment_type": "door", "pose": { "x": 0.0, "y": 0.0, "theta": 0.0 } }],
            "ports": [{ "id": "p", "equip_id": "old", "equipment_port_id": "A1" }]
        });
        assert!(super::reconcile_unit_ports(&mut bad, &[]).is_err());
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
    fn a_connected_graph_passes() {
        assert!(
            super::route_graph_defect(&graph(&["a", "b"], &[("a", "b"), ("b", "a")])).is_none()
        );
        // A one-way loop is legitimate: every node still reaches every other.
        assert!(
            super::route_graph_defect(&graph(
                &["a", "b", "c"],
                &[("a", "b"), ("b", "c"), ("c", "a")],
            ))
            .is_none(),
            "c -> a closes the loop"
        );
    }

    #[test]
    fn an_isolated_node_is_reported_by_id() {
        let defect =
            super::route_graph_defect(&graph(&["a", "b", "orphan"], &[("a", "b"), ("b", "a")]))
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
            &[("a", "b"), ("b", "a"), ("b", "sink")],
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
