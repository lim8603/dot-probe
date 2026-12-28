//! `overlays`: the overlay geometry a solution owns. See ADR-020.
//!
//! The background (`maps`) is global, immutable master data; the zones, nodes,
//! links, ports and equipment placements drawn on top of it belong to the
//! solution. A **layout** is the composition of the two, and the layout editor
//! edits this row.
//!
//! There is one overlay per solution (1:1), so the API is a **single document
//! GET/PUT**, not collection CRUD. A solution with no row yet reads as an empty
//! overlay at `version: 0`, and the first PUT creates the row, so a read never
//! causes a write.
//!
//! Writes are **draft only**: live and retired bundles are immutable and must be
//! cloned to change. The guard rides in the SQL predicate, so it is as atomic as
//! the version check.
//!
//! **Ports are owned by the equipment unit** (ADR-066). Saving a placement that
//! references a unit stands up one overlay port per entry in the unit's port
//! list (`equipments.ports`), each referencing it through `equipment_port_id`
//! (`reconcile_unit_ports`); the placement decides only the contact node and
//! the port's `enabled` override. Label, level, communication ID, direction,
//! contact offset and protocol are stripped on save and filled from the unit on read,
//! the same rule as a placement's name and type. The contact node is
//! **optional**: an enabled port without one is caught by the promotion gate
//! (`world_ir`). All five collections carry `enabled` (design value, default
//! true; ADR-068).

use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use axum::routing::get;
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sqlx::prelude::FromRow;
use utoipa::ToSchema;
use uuid::Uuid;

use super::gate_catalog::detail_codes as code;
use crate::app::AppState;
use crate::error::{ApiError, ApiResult};
use crate::message_codes::{self as codes, Message, listed};
use crate::page::{expected_version, json_with_version_etag};

/// Zone taxonomy: the six operational-use values. Mirrors `probe_world::ZoneTaxonomy`.
const ZONE_TAXONOMY: [&str; 6] = ["work", "route", "restricted", "charge", "wait", "safety"];

/// Minimum polygon vertices: two points or fewer enclose no area and cannot be a zone.
const MIN_POLYGON_VERTICES: usize = 3;

/// A solution's overlay document and its optimistic-lock version.
///
/// `version` is 0 for a solution that has never saved one.
#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct Overlay {
    pub solution_id: Uuid,
    /// The overlay document:
    ///
    /// `{ "zones": [ { id, name, taxonomy, polygon: [[x, y], ...], wait_models?,
    ///                 enabled? } ],
    ///    "nodes": [ { id, label?, position: { x, y, theta }, constraints?, service_point?,
    ///                 wait_models?, enabled? } ],
    ///    "links": [ { id, from, to, speed_limit?, cost?, width?, enabled? } ],
    ///    "ports": [ { id, equip_id?, equipment_port_id?, node_id?, workspace?,
    ///                 label?, level?, comm_id?, direction?, contact_offset?, senses_payload?,
    ///                 direct_comm?, enabled?, equipment_enabled? } ],
    ///    "equipments": [ { id, equipment_id?, label?, equipment_type?, pose, properties?,
    ///                      enabled? } ] }`
    ///
    /// `wait_models` lists the robot model ids that may wait on a wait node or in a wait
    /// zone; a node's list comes before its zone's, and none means every model (ADR-104).
    /// Coordinates are site metres and `theta` is radians; a link's `speed_limit` is
    /// m/s and `width` metres; a port's `contact_offset` is mm from its contact node.
    /// A port has no position of its own: it sits at its contact node (ADR-094).
    /// Node, link, port and equipment shapes follow `probe_world::entity`. A link goes
    /// one way, `from` -> `to` (ADR-072). Unknown top-level keys are kept.
    ///
    /// A port with `equipment_port_id` references a port of the placed unit: `label`,
    /// `level`, `comm_id`, `direction`, `contact_offset`, `senses_payload` and `direct_comm` are **filled from
    /// the unit on read** and stripped on save (ADR-066, ADR-063). Without it the port
    /// is physical only and carries its own values. A placement writes only the
    /// contact node and `enabled`.
    ///
    /// A port's `enabled` has two layers: `enabled` is **this placement's override**
    /// (stored, applies only when present) and `equipment_enabled` is the unit's
    /// design value, a **read-only derived** field. The effective value is the
    /// override, else the design value, else true. The other four collections'
    /// `enabled` is the design value (absent = true).
    ///
    /// An equipment placement with `equipment_id` references a master-data unit
    /// (ADR-062): `label`, `equipment_type`, `properties`, `type_name`,
    /// `manufacturer_id` and `type_is_system` are filled on read and stripped on
    /// save. Without it the placement is a legacy one that carries its own
    /// `equipment_type` string.
    ///
    /// `direct_comm` is the protocol reference the **port** carries (read-only on a
    /// placement): on read it gains `protocol_name`, `protocol_medium`,
    /// `protocol_template`, `protocol_version`, `protocol_stage_count` and
    /// `protocol_is_system`, which are stripped on save.
    pub data: Value,
    pub version: i32,
}

/// Body of `PUT /solutions/{id}/overlay`: the whole document, replacing the stored one.
#[derive(Debug, Deserialize, ToSchema)]
pub struct UpsertOverlay {
    pub data: Value,
}

/// `/solutions/{id}/overlay`: single-document GET/PUT.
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

    // A solution with no row has drawn nothing yet. Answer with an empty overlay
    // at version 0 instead of 404, so the editor need not tell "missing" from
    // "empty".
    let mut row = row.unwrap_or(Overlay {
        solution_id: id,
        data: json!({ "zones": [] }),
        version: 0,
    });
    // Placements that reference a unit are dressed in the unit's and type's facts on read.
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
    // The unit's port list is authoritative for a referencing placement: stand up
    // missing references and drop vanished ones (idempotent), then strip the values
    // that come from the unit before saving.
    let units = unit_ports(&state.pool, &equipment_refs(&data)).await?;
    reconcile_unit_ports(&mut data, &units)?;
    strip_derived(&mut data);

    // The SELECT over `solutions` carries the draft guard; the ON CONFLICT
    // WHERE carries the version check.
    //
    // The guard locks the solution row for share, which orders a save against a
    // promotion's update of that row: a save waits for a promotion in flight and
    // then finds the solution no longer a draft, and a promotion that waited for a
    // save sees its new version and refuses. Without the lock a save judged "draft"
    // a moment before the switch could land on a live overlay.
    //
    // The last clause of the SELECT is subtle: if `INSERT ... SELECT` proposes
    // **no** row, there is no conflict and `DO UPDATE` never fires. So when a row
    // already exists (EXISTS) the row is proposed regardless of the expected
    // version, and the verdict is left to ON CONFLICT. Only when no row exists is
    // the If-Match narrowed to "assumes the empty overlay" (absent or 0), so a
    // stale expectation cannot create a new row.
    let row = sqlx::query_as::<_, Overlay>(
        "INSERT INTO overlays (solution_id, data)
         SELECT $1, $2 FROM solutions s
          WHERE s.id = $1 AND s.lifecycle = 'draft'
            AND ($3::integer IS NULL OR $3 = 0
                 OR EXISTS (SELECT 1 FROM overlays o WHERE o.solution_id = $1))
         FOR SHARE OF s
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

/// Why a guarded upsert matched zero rows. The non-retryable conditions
/// (missing solution, not a draft) take precedence over a retryable stale version.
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
        Some(lc) if lc != "draft" => {
            let code = if lc == "live" {
                codes::OVERLAY_LIVE_SOLUTION
            } else {
                codes::OVERLAY_RETIRED_SOLUTION
            };
            ApiError::coded(
                StatusCode::CONFLICT,
                code,
                [],
                format!("a {lc} solution refuses overlay edits — clone it to modify"),
            )
        }
        // A draft that still matched zero rows has only a version mismatch left. An
        // If-Match other than 0 with no row lands here too, and is equally retryable.
        Some(_) => {
            let _ = expected;
            ApiError::PreconditionFailed
        }
    }
}

/// Structural validation of an overlay (422). The editor sends this geometry, so
/// a server that did not check its shape would only find it broken at render time.
///
/// Only the five known collections (zones, nodes, links, ports, equipments) are
/// checked; any other key passes: the envelope is open, and the client keeps
/// keys it does not know.
///
/// Shared with the promotion gate, which re-validates the stored overlay just
/// before a solution goes live: one definition keeps the write path and the gate
/// from drifting apart when a rule is tightened.
pub(crate) fn validate(data: &Value) -> Result<(), ApiError> {
    let obj = data
        .as_object()
        .ok_or_else(|| ApiError::Validation("overlay data must be an object".to_owned()))?;

    validate_zones(obj)?;
    if let Some(radius) = obj.get(super::world_ir::NODE_ARRIVAL_RADIUS) {
        validate_radius(radius, super::world_ir::NODE_ARRIVAL_RADIUS)?;
    }
    let node_ids = validate_nodes(obj)?;
    validate_links(obj, &node_ids)?;
    // Equipment before ports: checking that a port's owner (`equip_id`) is a
    // placement in the same overlay needs that list first.
    let equipment_ids = validate_equipments(obj)?;
    validate_ports(obj, &node_ids, &equipment_ids)?;
    Ok(())
}

/// Checks the stored overlay's **route graph reachability** and returns the
/// reason when it fails. See ADR-020.
///
/// Kept **deliberately apart** from [`validate`]. Structural validation also runs
/// on every save (PUT), and the editor places nodes one at a time, so a graph
/// under construction is almost always disconnected; enforcing reachability on
/// save would make editing impossible. Reachability is therefore checked **only
/// at the promotion gate**, the point where someone declares "robots will run on
/// this layout".
///
/// The criterion is **strong connectivity** (every node reaches every node). Weak
/// connectivity misses the one-way trap: a robot that enters a node with an
/// inbound link and no outbound one is stuck there. A node nothing reaches, in
/// turn, is an area drawn but unusable. Both are the same class of defect: the
/// drawing looks fine and the site stops.
///
/// Zero or one node passes: there is no route to check. In particular **zero
/// nodes is normal**: a zone-only layout is a valid product, and rejecting it
/// here would be a feature restriction, not a gate.
///
/// **Only the enabled graph counts** (ADR-068): a disabled node is a place no
/// robot stands and leaves the set, and a disabled link is impassable and adds
/// no edge. Reporting what was drawn and switched off as unreachable would make
/// switching off impossible.
pub(crate) fn route_graph_defect(data: &Value) -> Option<Message> {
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
        // One link is one edge (ADR-072).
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
    let groups: Vec<Message> = [
        (code::NODES_ISOLATED, "isolated", &isolated),
        (code::NODES_NO_EXIT, "no way out", &no_exit),
        (code::NODES_NO_ENTRY, "no way in", &no_entry),
        (code::NODES_CUT_OFF, "cut off from the rest", &cut_off),
    ]
    .into_iter()
    .filter(|(.., nodes)| !nodes.is_empty())
    .map(|(why, words, nodes)| {
        let named = listed(nodes);
        Message::new(
            why,
            json!({ "nodes": named.value }),
            format!("{words} ({})", named.text),
        )
    })
    .collect();
    let named = listed(&groups);
    Some(Message::new(
        code::ROUTE_DISCONNECTED,
        json!({ "body": body_size, "count": outside, "groups": named.value }),
        format!(
            "the route graph is not connected: {outside} node(s) outside the main body of \
             {body_size}: {} — check the links and their direction",
            named.text
        ),
    ))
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

/// Reads `key` as an array. Absent reads as empty; a non-array value is a 422.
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

/// Common item skeleton: an object with a non-empty, unique `id`.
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

/// The design value `enabled`: a bool when present, enabled when absent
/// (ADR-066, ADR-068). Letting a string such as `"false"` through would read as
/// enabled in the IR and drift silently.
/// A node arrival radius: metres, more than zero. Zero would mean no robot ever
/// reaches the node.
fn validate_radius(value: &Value, ctx: &str) -> Result<(), ApiError> {
    if value.as_f64().is_some_and(|v| v.is_finite() && v > 0.0) {
        Ok(())
    } else {
        Err(ApiError::Validation(format!(
            "{ctx} must be a positive number of metres"
        )))
    }
}

fn validate_enabled(o: &serde_json::Map<String, Value>, ctx: &str) -> Result<(), ApiError> {
    match o.get("enabled") {
        None | Some(Value::Bool(_)) => Ok(()),
        Some(_) => Err(ApiError::Validation(format!(
            "{ctx}.enabled must be a boolean"
        ))),
    }
}

/// A port's effective `enabled`: **placement override, else the unit's design
/// value, else enabled**. This inserts the placement layer into the ADR-068
/// ladder. See ADR-066.
///
/// The two names are why this works: sending the derived value down under the
/// same name `enabled` would turn it into an override the moment the screen sent
/// back what it received. So the unit's value travels as `equipment_enabled` and
/// is stripped on save.
///
/// The live operational override layer (ADR-068) is not applied here.
#[must_use]
pub(crate) fn port_enabled(port: &Value) -> bool {
    port.get("enabled")
        .or_else(|| port.get("equipment_enabled"))
        .and_then(Value::as_bool)
        .unwrap_or(true)
}

/// Reads the design value; absent means enabled.
fn is_enabled(item: &Value) -> bool {
    item.get("enabled").and_then(Value::as_bool).unwrap_or(true)
}

/// Validates a probe-world `Pose`: `{ x, y, theta }`, three numbers.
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
        validate_enabled(z, &format!("zone[{i}]"))?;

        let taxonomy = z
            .get("taxonomy")
            .and_then(Value::as_str)
            .ok_or_else(|| ApiError::Validation(format!("zone[{i}].taxonomy must be a string")))?;
        if !ZONE_TAXONOMY.contains(&taxonomy) {
            return Err(ApiError::Validation(format!(
                "zone[{i}].taxonomy `{taxonomy}` is not one of {ZONE_TAXONOMY:?}"
            )));
        }
        if let Some(models) = z.get("wait_models") {
            if taxonomy != "wait" {
                return Err(ApiError::coded(
                    StatusCode::UNPROCESSABLE_ENTITY,
                    codes::OVERLAY_WAIT_MODELS_ON_OTHER_ZONE,
                    [("zone", id.to_owned())],
                    format!("zone[{i}].wait_models is only for a wait zone"),
                ));
            }
            validate_wait_models(models, &format!("zone[{i}].wait_models"))?;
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

/// Validates a wait node's or wait zone's list of the robot models that may
/// wait there: distinct `robot_models.id` UUIDs. Whether each names a model in
/// the master data is the promotion gate's to judge, as models can be removed
/// after the overlay is saved. See ADR-104.
fn validate_wait_models(models: &Value, ctx: &str) -> Result<(), ApiError> {
    let ids = models
        .as_array()
        .ok_or_else(|| ApiError::Validation(format!("{ctx} must be an array of model ids")))?;
    let mut seen: Vec<&str> = Vec::with_capacity(ids.len());
    for id in ids {
        let id = id
            .as_str()
            .filter(|s| uuid::Uuid::parse_str(s).is_ok())
            .ok_or_else(|| ApiError::Validation(format!("{ctx} must hold model ids (UUIDs)")))?;
        if seen.contains(&id) {
            return Err(ApiError::Validation(format!("{ctx} names `{id}` twice")));
        }
        seen.push(id);
    }
    Ok(())
}

/// Validates nodes and returns their ids for the link cross-reference.
fn validate_nodes(obj: &serde_json::Map<String, Value>) -> Result<Vec<String>, ApiError> {
    let nodes = collection(obj, "nodes")?;
    let mut seen: Vec<&str> = Vec::with_capacity(nodes.len());
    for (i, node) in nodes.iter().enumerate() {
        let ctx = format!("node[{i}]");
        let (n, _) = item_object(node, &ctx, &mut seen)?;
        validate_pose(n, "position", &ctx)?;
        validate_enabled(n, &ctx)?;
        // Service and waiting point flag (probe-world `RouteNode.service_point`):
        // a bool when present.
        if let Some(flag) = n.get("service_point")
            && !flag.is_boolean()
        {
            return Err(ApiError::Validation(format!(
                "{ctx}.service_point must be a boolean"
            )));
        }
        if let Some(models) = n.get("wait_models") {
            validate_wait_models(models, &format!("{ctx}.wait_models"))?;
        }
        if let Some(radius) = n.get("arrival_radius") {
            validate_radius(radius, &format!("{ctx}.arrival_radius"))?;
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

/// Validates links: `from` / `to` must name **nodes in the same document**. A
/// dangling link can be neither rendered nor routed, so the save is refused.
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

        // A link has one direction (ADR-072): `from` -> `to` is the direction. Silently
        // dropping a legacy `direction` would shrink a two-way link to one way, so the
        // save refuses it.
        if l.contains_key("direction") {
            return Err(ApiError::Validation(format!(
                "{ctx}.direction is retired — a link goes from → to only; \
                 draw the way back as its own link"
            )));
        }

        // Read with the world's own type, so a drive the save accepts is one the
        // promoted world can read. See ADR-094.
        if let Some(drive) = l.get("drive") {
            let parsed = serde_json::from_value::<probe_world::LinkDrive>(drive.clone())
                .map_err(|e| ApiError::Validation(format!("{ctx}.drive: {e}")))?;
            if !parsed.orientation.is_finite() {
                return Err(ApiError::Validation(format!(
                    "{ctx}.drive.orientation must be a finite number of radians"
                )));
            }
        }

        if let Some(trajectory) = l.get("trajectory") {
            validate_trajectory(obj, l, trajectory, &ctx)?;
        }

        // probe-world `RouteLink`: `speed_limit` (m/s) and `cost` are optional but
        // non-negative. `width` (m) is the measured lane width, which the promotion gate
        // reads instead of the background walls.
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

/// Validates a link's curve with the kernel every reader of the world uses, so
/// a curve the save accepts is one the promoted world can drive: a curve a link
/// may have, starting on `from` and ending on `to`, that does not cross itself.
/// The link's endpoints were checked already. See ADR-096.
fn validate_trajectory(
    obj: &serde_json::Map<String, Value>,
    link: &serde_json::Map<String, Value>,
    trajectory: &Value,
    ctx: &str,
) -> Result<(), ApiError> {
    use probe_world::nurbs::{DEFAULT_POLYLINE_TOLERANCE_M, Nurbs};

    let refuse = |why: String| ApiError::Validation(format!("{ctx}.trajectory: {why}"));
    // A curve the editor can draw wrong answers with a code naming its link; a
    // shape the editor cannot make is refused in English.
    let id = link.get("id").and_then(Value::as_str).unwrap_or_default();
    let curve =
        serde_json::from_value::<Nurbs>(trajectory.clone()).map_err(|e| refuse(e.to_string()))?;
    curve.validate().map_err(|e| {
        ApiError::coded(
            StatusCode::UNPROCESSABLE_ENTITY,
            codes::OVERLAY_CURVE_INVALID,
            [("link", id.to_owned()), ("reason", e.to_string())],
            format!("{ctx}.trajectory: {e}"),
        )
    })?;
    for (endpoint, end) in [("from", curve.start()), ("to", curve.end())] {
        let node = link
            .get(endpoint)
            .and_then(Value::as_str)
            .unwrap_or_default();
        let at = node_position(obj, node)
            .ok_or_else(|| refuse(format!("node `{node}` has no position")))?;
        let gap = (end[0] - at[0]).hypot(end[1] - at[1]);
        if gap > probe_world::entity::TRAJECTORY_END_TOLERANCE_M {
            return Err(ApiError::coded(
                StatusCode::UNPROCESSABLE_ENTITY,
                codes::OVERLAY_CURVE_DETACHED,
                [
                    ("link", id.to_owned()),
                    ("node", node.to_owned()),
                    ("gap", format!("{gap:.3}")),
                ],
                format!(
                    "{ctx}.trajectory: the curve's {endpoint} end lies {gap:.3} m from node \
                     `{node}` — it must start on `from` and end on `to`"
                ),
            ));
        }
    }
    if curve.crosses_itself(DEFAULT_POLYLINE_TOLERANCE_M) {
        return Err(ApiError::coded(
            StatusCode::UNPROCESSABLE_ENTITY,
            codes::OVERLAY_CURVE_CROSSES_ITSELF,
            [("link", id.to_owned())],
            format!("{ctx}.trajectory: the curve crosses itself"),
        ));
    }
    Ok(())
}

/// Where node `id` of the overlay stands, `[x, y]` in metres.
fn node_position(obj: &serde_json::Map<String, Value>, id: &str) -> Option<[f64; 2]> {
    let node = obj
        .get("nodes")?
        .as_array()?
        .iter()
        .find(|n| n.get("id").and_then(Value::as_str) == Some(id))?;
    let position = node.get("position")?;
    Some([position.get("x")?.as_f64()?, position.get("y")?.as_f64()?])
}

/// Validates ports. The contact node is **optional**, but when present it must
/// exist. See ADR-066.
///
/// A port naming a missing node is refused at save because a port is the
/// destination an order names, and that defect stays **silent at save and
/// surfaces only when an order is issued, as `DestinationUnavailable`**: the
/// point furthest from its cause, the layout. A port with **no** contact node
/// yet is normal: placing a unit brings its ports along without nodes (the tray)
/// and a person assigns the contact in the editor. An enabled port without a
/// contact node is caught by the promotion gate (`world_ir`).
///
/// Several ports on the same node is **normal** (levels 1 and 2 of a multi-level
/// rack share x and y, and nodes have no z). So a duplicate `node_id` is not
/// refused, and `level` gives the order within that stack.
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

        // `level` is a stack order, so it must be an integer. Absent means the node's only port.
        if let Some(level) = p.get("level")
            && !level.is_i64()
        {
            return Err(ApiError::Validation(format!("{ctx}.level must be integer")));
        }

        // A direction, when present, is one of In / Out / Both; absent reads as Both
        // (`probe_world::PortDirection`). Typos are refused at save. A referenced port
        // has its direction stripped on save (the unit carries it), so this check
        // matters for physical ports. See ADR-066.
        if let Some(direction) = p.get("direction")
            && !direction
                .as_str()
                .is_some_and(|s| matches!(s, "In" | "Out" | "Both"))
        {
            return Err(ApiError::Validation(format!(
                "{ctx}.direction must be one of In | Out | Both"
            )));
        }

        // The owner, when present, is an equipment placement id in the same overlay.
        // Absent means a physical-only port: not a gap but "no direct-communication
        // target". See ADR-060.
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

        // A communication ID (the RF address), when present, is a non-empty string.
        // An RF port without one is an editor warning, not a save refusal: drawing
        // before wiring is normal. The promotion gate (`world_ir`) refuses an enabled RF
        // port without one.
        match p.get("comm_id") {
            None | Some(Value::Null) => {}
            Some(Value::String(comm))
                if !comm.trim().is_empty()
                    && comm.len() <= super::equipments::COMM_ID_MAX_BYTES => {}
            Some(Value::String(comm)) if !comm.trim().is_empty() => {
                return Err(ApiError::coded(
                    StatusCode::UNPROCESSABLE_ENTITY,
                    codes::OVERLAY_COMM_ID_TOO_LONG,
                    [
                        (
                            "port",
                            p.get("label")
                                .and_then(Value::as_str)
                                .or_else(|| p.get("id").and_then(Value::as_str))
                                .unwrap_or_default()
                                .to_owned(),
                        ),
                        ("max", super::equipments::COMM_ID_MAX_BYTES.to_string()),
                    ],
                    format!(
                        "{ctx}.comm_id must be a non-empty string of at most {} bytes, or null",
                        super::equipments::COMM_ID_MAX_BYTES
                    ),
                ));
            }
            Some(_) => {
                return Err(ApiError::Validation(format!(
                    "{ctx}.comm_id must be a non-empty string of at most {} bytes, or null",
                    super::equipments::COMM_ID_MAX_BYTES
                )));
            }
        }

        // A unit port reference (ADR-066) comes with its owning placement, which says
        // whose port it is. Whether the unit really has that key needs the database, so
        // [`reconcile_unit_ports`] checks it.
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

/// Validates equipment placements and returns their ids, the input to the port
/// owner check.
///
/// A placement is one of two kinds (ADR-062): a **unit reference**
/// (`equipment_id` = master-data `equipments.id`; one unit appears at most once
/// per overlay) or a **legacy placement** (IR-derived, carrying only an
/// `equipment_type` string). Whether a referenced unit exists needs the database,
/// so the handler (`upsert`) checks that separately and this function stays pure.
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

/// Derived keys: values the unit and its type own and GET fills in. Stripped on save.
const DERIVED_EQUIPMENT_KEYS: [&str; 6] = [
    "label",
    "equipment_type",
    "properties",
    "type_name",
    "manufacturer_id",
    "type_is_system",
];

/// The protocol ids this overlay references (deduplicated, sorted): the input
/// promotion builds its protocol pins from. See ADR-063.
///
/// **Pass the enriched document.** Protocols are carried by the unit's ports and
/// are absent from the stored overlay, so counting the stored copy always yields
/// an empty list, and the promotion pins silently disappear.
pub(crate) fn referenced_protocol_ids(data: &Value) -> Vec<Uuid> {
    let mut ids: Vec<Uuid> = protocol_refs(data)
        .into_iter()
        .map(|(_, id, _)| id)
        .collect();
    ids.sort_unstable();
    ids.dedup();
    ids
}

/// Protocol references as `(port index, protocol_id, highest overridden stage
/// index)`. The values come from the unit's ports during enrichment, so every id
/// is a UUID.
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

/// Ids of the placements that reference a unit. Runs after validation, so all are UUIDs.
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

/// Keys that come from the unit's port: stripped from a referenced port
/// (`equipment_port_id`) on save and filled on read. `enabled` is **not** here:
/// a port's `enabled` is the placement's override (ADR-066), and the unit's value
/// travels separately as `equipment_enabled`.
///
/// A placement writes only two things on a referenced port: the contact node
/// (`node_id`) and `enabled`.
const DERIVED_PORT_KEYS: [&str; 8] = [
    "label",
    "level",
    "comm_id",
    "direction",
    "contact_offset",
    "senses_payload",
    "direct_comm",
    "equipment_enabled",
];

/// Before saving: a placement that references a unit keeps only its reference,
/// pose and placement attributes. An overlay that copied the name and type would
/// keep them after the master data changed (ADR-062). A unit port reference is
/// the same: label, level, communication ID, direction, contact offset, payload
/// sensing and protocol are facts of the unit (ADR-066, ADR-063). **`enabled` is the exception**: it is
/// the placement's own value and is saved, and only the unit's
/// `equipment_enabled` is stripped.
///
/// The protocol is stripped from **every** port: a physical-only port that
/// references no unit has no place to carry one (the unit's port owns it), and a
/// legacy placement's `direct_comm` goes too, so nothing an older editor sends
/// survives in the stored copy.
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
            // Only an equipment type says which models a charger takes.
            obj.remove(super::equipment_types::CHARGE_MODELS);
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

/// One unit's port list: the input to reconciliation and enrichment.
#[derive(Debug, Clone, FromRow)]
pub(crate) struct UnitPorts {
    pub id: Uuid,
    pub ports: Value,
}

/// The port lists of the referenced units.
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

/// `(placement id, unit id)` for placements that reference a unit.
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

/// Before saving: every placement that references a unit gets **exactly one**
/// overlay port per port of that unit ("place it and its ports follow"). See
/// ADR-066.
///
/// - A row pointing at unit port P (`equip_id` = the placement,
///   `equipment_port_id` = P) stays as it is (its contact node and enabled
///   override are what a person set). Otherwise a new row `{placement}-{P}` stands up
///   without a contact node (the tray).
/// - A row pointing at a port the unit no longer has is dropped (removing the
///   port also releases the placement's contact). A port reference on a
///   placement that references no unit is a 422.
///
/// Saving the same document again changes nothing (idempotent).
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

    // Drop rows whose reference no longer points at anything. A reference on a
    // placement that carries no unit is a 422.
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

    // Stand up one unit port per placement.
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
            let base_id = format!("{placement}-{}", unit_port.id);
            let mut id = base_id.clone();
            let mut n = 1;
            while ports
                .iter()
                .any(|p| p.get("id").and_then(Value::as_str) == Some(id.as_str()))
            {
                n += 1;
                id = format!("{base_id}-{n}");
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
    template: String,
    version: i32,
    stage_count: i32,
}

async fn protocol_facts(pool: &sqlx::PgPool, ids: &[Uuid]) -> ApiResult<Vec<ProtocolFacts>> {
    Ok(sqlx::query_as::<_, ProtocolFacts>(
        "SELECT id, name, is_system, medium, template, version,
                protocol_stage_count(body) AS stage_count
         FROM protocols WHERE id = ANY($1)",
    )
    .bind(ids)
    .fetch_all(pool)
    .await?)
}

/// After reading: fills each protocol reference with the protocol's facts (name,
/// medium, template, head version, stage count, whether it is a system
/// protocol), so the editor can show a summary while the body is edited only in
/// master data, and the promotion gate can tell a door's ports from a dock's.
/// `apply_unit_ports` must first put the unit ports' `direct_comm` in place, or
/// there is nothing to fill.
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
        dc.insert(
            "protocol_template".into(),
            Value::String(f.template.clone()),
        );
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
    charge_models: Option<Value>,
}

/// After reading: fills each unit-referencing placement with the unit's and its
/// type's facts. `properties` are the unit's own attributes; shared
/// specifications live on the type and are not carried, but for the robot models
/// a charger takes, which the fleet judges by. A placement whose unit
/// was deleted stays but is not filled (deleting a placed unit is refused with
/// 409, so the normal path never produces one). Unit port references get their
/// label, level, communication ID, direction, contact offset, protocol and
/// `equipment_enabled` from the unit, and rows pointing at a port the unit no
/// longer has are dropped.
///
/// Everything that reads a stored overlay for its meaning must read it
/// **enriched**: a stored referenced port carries neither `equipment_enabled` nor
/// a protocol, so an unenriched read assembles a switched-off port as enabled and
/// pins no protocols.
pub(crate) async fn enrich(pool: &sqlx::PgPool, data: &mut Value) -> ApiResult<()> {
    let refs = equipment_refs(data);
    if refs.is_empty() {
        // An overlay that references no unit has no unit ports and no protocols.
        return Ok(());
    }
    let facts = sqlx::query_as::<_, EquipmentFacts>(
        "SELECT id, name, type_name, equipment_type, manufacturer_id, type_is_system, properties, ports,
                (SELECT t.spec -> 'charge_models'
                   FROM equipments u JOIN equipment_types t ON t.id = u.type_id
                  WHERE u.id = equipment_rows.id AND lower(t.kind) = 'charger') AS charge_models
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
        match &f.charge_models {
            Some(models) => {
                obj.insert(super::equipment_types::CHARGE_MODELS.into(), models.clone())
            }
            None => obj.remove(super::equipment_types::CHARGE_MODELS),
        };
    }
    Ok(())
}

/// After reading: fills unit port references with the unit's facts, the read-side
/// counterpart of [`reconcile_unit_ports`]. Rows pointing at a key the unit no
/// longer has are dropped: the next save would reach the same conclusion, so the
/// read shows it first. The protocol reference (`direct_comm`) is put in place
/// here too; `enrich_protocols` then fills in the protocol's facts.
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
            if let Some(offset) = &fact.contact_offset {
                obj.insert("contact_offset".into(), json!(offset));
            }
            if fact.senses_payload {
                obj.insert("senses_payload".into(), Value::Bool(true));
            }
            if let Some(dc) = &fact.direct_comm {
                obj.insert("direct_comm".into(), json!(dc));
            }
            // The unit's design value is a read-only derived field; the placement's
            // `enabled` is left alone, because that is the override. See ADR-066.
            obj.insert("equipment_enabled".into(), Value::Bool(fact.enabled));
        }
        true
    });
}

/// Before writing: every referenced unit must exist in master data.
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
        let units = missing.join(", ");
        Err(ApiError::coded(
            StatusCode::UNPROCESSABLE_ENTITY,
            codes::OVERLAY_UNIT_NOT_REGISTERED,
            [("units", units.clone())],
            format!("equipment_id not registered in master data: {units}"),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::ZONE_TAXONOMY;

    /// The taxonomy is defined in three places (the probe-world enum, this server
    /// array, the client's `overlayTypes.ZONE_TAXONOMY`); this pins the two Rust
    /// definitions to each other so they cannot drift silently. Nothing pins the
    /// client copy.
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

    /// Nodes at the origin and at (2, 2) and a link between them with `trajectory`.
    fn curved(trajectory: &serde_json::Value) -> serde_json::Value {
        serde_json::json!({
            "nodes": [
                { "id": "a", "position": { "x": 0.0, "y": 0.0, "theta": 0.0 } },
                { "id": "b", "position": { "x": 2.0, "y": 2.0, "theta": 0.0 } },
            ],
            "links": [{ "id": "l", "from": "a", "to": "b", "trajectory": trajectory }],
        })
    }

    /// A curve the kernel draws between the link's nodes is saved; one that is
    /// malformed, ends off its node, starts elsewhere than its first control
    /// point, turns a corner, turns back on itself inside one knot span or
    /// crosses itself is refused. See ADR-096.
    #[test]
    fn a_curved_link_is_saved_only_on_its_nodes() {
        use probe_world::nurbs::{ControlPoint, Nurbs};

        let arc = Nurbs::arc([0.0, 0.0], 0.0, [2.0, 2.0]).expect("an arc");
        let wire = |c: &Nurbs| serde_json::to_value(c).expect("serialises");
        assert!(super::validate(&curved(&wire(&arc))).is_ok());

        let mut off = arc.clone();
        if let Some(last) = off.control_points.last_mut() {
            last.x += 0.01;
        }
        let looped = Nurbs {
            degree: 3,
            knot_vector: vec![0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0],
            control_points: vec![
                ControlPoint::new(0.0, 0.0),
                ControlPoint::new(0.0, 4.0),
                ControlPoint::new(-2.0, 1.0),
                ControlPoint::new(2.0, 2.0),
            ],
        };
        let polyline = |knot_vector: Vec<f64>, points: [(f64, f64); 3]| Nurbs {
            degree: 1,
            knot_vector,
            control_points: points
                .iter()
                .map(|&(x, y)| ControlPoint::new(x, y))
                .collect(),
        };
        // Its end control points lie on the nodes, but the curve starts at (0, 2).
        let starts_elsewhere = polyline(
            vec![0.0, 0.0, 0.0, 1.0, 1.0],
            [(0.0, 0.0), (0.0, 2.0), (2.0, 2.0)],
        );
        let cornered = polyline(
            vec![0.0, 0.0, 0.5, 1.0, 1.0],
            [(0.0, 0.0), (2.0, 0.0), (2.0, 2.0)],
        );
        let cusp = Nurbs {
            degree: 3,
            knot_vector: vec![0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0],
            control_points: vec![
                ControlPoint::new(3.0, -1.0),
                ControlPoint::new(-1.0, 1.0),
                ControlPoint::new(-1.0, -1.0),
                ControlPoint::new(3.0, 1.0),
            ],
        }
        .with_ends([0.0, 0.0], [2.0, 2.0])
        .expect("distinct ends");
        // Back 50 mm along its own chord and on again (review 2026-10-19 004 R1).
        let retraced = Nurbs {
            degree: 3,
            knot_vector: vec![0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0],
            control_points: vec![
                ControlPoint::new(0.0, 0.0),
                ControlPoint::new(2.0, -0.0002),
                ControlPoint::new(-11.0, 0.0006),
                ControlPoint::new(61.0, 0.0024),
            ],
        }
        .with_ends([0.0, 0.0], [2.0, 2.0])
        .expect("distinct ends");
        let refused = [
            ("ends off its node", wire(&off)),
            ("turns back inside a span", wire(&cusp)),
            ("goes back along its chord", wire(&retraced)),
            ("drawn backwards", wire(&arc.reversed())),
            ("crosses itself", wire(&looped)),
            ("starts elsewhere", wire(&starts_elsewhere)),
            ("turns a corner", wire(&cornered)),
            ("not a curve", serde_json::json!({ "degree": 2 })),
            (
                "degree out of range",
                serde_json::json!({ "degree": 5, "knot_vector": [0.0, 1.0],
                                    "control_points": [{ "x": 0.0, "y": 0.0 }, { "x": 2.0, "y": 2.0 }] }),
            ),
        ];
        for (label, trajectory) in refused {
            let err = super::validate(&curved(&trajectory)).expect_err(label);
            assert!(
                err.to_string().contains("link[0].trajectory"),
                "{label}: {err}"
            );
        }
    }

    /// One link is one direction (ADR-072); a two-way connection is written as a pair.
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

    /// A disabled link is not an edge and a disabled node is outside the set
    /// (ADR-068). Disabling one link makes what lies beyond it unreachable;
    /// disabling the node beyond it too makes the check pass again.
    #[test]
    fn disabled_links_and_nodes_leave_the_checked_graph() {
        let mut doc = graph(
            &["a", "b", "c"],
            &[("a", "b"), ("b", "a"), ("b", "c"), ("c", "b")],
        );
        assert!(super::route_graph_defect(&doc).is_none());
        doc["links"][2]["enabled"] = serde_json::json!(false);
        assert!(super::route_graph_defect(&doc).is_some_and(|why| why.text.contains('c')));
        doc["nodes"][2]["enabled"] = serde_json::json!(false);
        assert!(super::route_graph_defect(&doc).is_none());
    }

    /// A named way to make a valid overlay invalid.
    type Spoil = (&'static str, fn(&mut serde_json::Value));

    /// A link's drive is read with the world's own type, and every arrival
    /// radius is a positive number of metres. See ADR-094.
    #[test]
    fn a_drive_and_an_arrival_radius_are_checked_on_save() {
        let good = || {
            let mut doc = graph(&["a", "b"], &[("a", "b"), ("b", "a")]);
            doc["links"][0]["drive"] = serde_json::json!({
                "orientation": std::f64::consts::PI,
                "orientation_type": "tangential",
                "rotation_allowed": false,
                "precise": true
            });
            doc["nodes"][1]["arrival_radius"] = serde_json::json!(0.05);
            doc["node_arrival_radius"] = serde_json::json!(0.2);
            doc
        };
        assert!(super::validate(&good()).is_ok());

        let refused: [Spoil; 5] = [
            ("unknown frame", |d| {
                d["links"][0]["drive"]["orientation_type"] = serde_json::json!("sideways");
            }),
            ("orientation not a number", |d| {
                d["links"][0]["drive"]["orientation"] = serde_json::json!("pi");
            }),
            ("precise not a bool", |d| {
                d["links"][0]["drive"]["precise"] = serde_json::json!(1);
            }),
            ("zero node radius", |d| {
                d["nodes"][1]["arrival_radius"] = serde_json::json!(0.0);
            }),
            ("negative network radius", |d| {
                d["node_arrival_radius"] = serde_json::json!(-0.2);
            }),
        ];
        for (what, spoil) in refused {
            let mut doc = good();
            spoil(&mut doc);
            assert!(super::validate(&doc).is_err(), "{what}");
        }
    }

    /// A wait node's and a wait zone's model lists hold distinct model ids, and
    /// only a wait zone carries one. See ADR-104.
    #[test]
    fn the_models_that_may_wait_are_checked_on_save() {
        const MODEL: &str = "00000000-0000-0000-0000-000000000001";
        let good = || {
            let mut doc = graph(&["a", "b"], &[("a", "b"), ("b", "a")]);
            doc["nodes"][0]["service_point"] = serde_json::json!(true);
            doc["nodes"][0]["wait_models"] = serde_json::json!([MODEL]);
            doc["zones"] = serde_json::json!([{
                "id": "bank", "name": "bank", "taxonomy": "wait",
                "polygon": [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0]],
                "wait_models": [MODEL]
            }]);
            doc
        };
        assert!(super::validate(&good()).is_ok());

        let refused: [Spoil; 4] = [
            ("not an array", |d| {
                d["nodes"][0]["wait_models"] = serde_json::json!(MODEL);
            }),
            ("not a model id", |d| {
                d["nodes"][0]["wait_models"] = serde_json::json!(["small lift"]);
            }),
            ("named twice", |d| {
                d["zones"][0]["wait_models"] = serde_json::json!([MODEL, MODEL]);
            }),
            ("on a zone that is not a wait zone", |d| {
                d["zones"][0]["taxonomy"] = serde_json::json!("work");
            }),
        ];
        for (what, spoil) in refused {
            let mut doc = good();
            spoil(&mut doc);
            assert!(super::validate(&doc).is_err(), "{what}");
        }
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

    /// A port that already wears the id a stand-up row would take is left alone and
    /// the new row takes the next free suffix, so ids stay unique.
    #[test]
    fn a_stand_up_row_takes_a_free_id_when_the_obvious_one_is_taken() {
        let unit_id = uuid::Uuid::from_u128(7);
        let mut doc = serde_json::json!({
            "nodes": [{ "id": "N1", "position": { "x": 0.0, "y": 0.0, "theta": 0.0 } }],
            "equipments": [{ "id": "pl-1", "equipment_id": unit_id, "pose": { "x": 0.0, "y": 0.0, "theta": 0.0 } }],
            "ports": [
                { "id": "pl-1-A1", "node_id": "N1" }
            ]
        });
        super::reconcile_unit_ports(&mut doc, &[unit(7, &["A1"])]).unwrap();
        let ports = doc["ports"].as_array().unwrap();
        assert_eq!(ports.len(), 2, "{ports:?}");
        assert_eq!(ports[0]["id"], "pl-1-A1");
        assert!(ports[0].get("equipment_port_id").is_none());
        assert_eq!(ports[1]["id"], "pl-1-A1-2");
        assert_eq!(ports[1]["equipment_port_id"], "A1");
        assert!(ports[1].get("node_id").is_none());
    }

    /// Placing a unit stands its ports up as references (node-less), a re-save
    /// changes nothing, and a port the unit no longer has is dropped. See ADR-066.
    #[test]
    fn unit_ports_follow_the_placement_and_nothing_else_moves() {
        let unit_id = uuid::Uuid::from_u128(7);
        let mut doc = serde_json::json!({
            "nodes": [{ "id": "N1", "position": { "x": 0.0, "y": 0.0, "theta": 0.0 } }],
            "equipments": [{ "id": "pl-1", "equipment_id": unit_id, "pose": { "x": 0.0, "y": 0.0, "theta": 0.0 } }],
            "ports": [
                { "id": "free", "node_id": "N1" }
            ]
        });
        let units = [unit(7, &["A1", "A2"])];
        super::reconcile_unit_ports(&mut doc, &units).unwrap();
        let ports = doc["ports"].as_array().unwrap();
        assert_eq!(ports.len(), 3, "{ports:?}");
        // The free port is untouched; A1 and A2 stand up node-less.
        assert!(ports[0].get("equipment_port_id").is_none());
        assert_eq!(ports[1]["id"], "pl-1-A1");
        assert_eq!(ports[1]["equipment_port_id"], "A1");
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
        assert_eq!(ids, ["free", "pl-1-A1"]);

        // A reference on a placement that carries no unit is a 422, not a guess.
        let mut bad = serde_json::json!({
            "equipments": [{ "id": "old", "equipment_type": "door", "pose": { "x": 0.0, "y": 0.0, "theta": 0.0 } }],
            "ports": [{ "id": "p", "equip_id": "old", "equipment_port_id": "A1" }]
        });
        assert!(super::reconcile_unit_ports(&mut bad, &[]).is_err());
    }

    #[test]
    fn a_layout_with_no_route_graph_is_not_a_reachability_failure() {
        // Zone-only layouts are a legitimate product; a gate that rejected them would
        // be a feature restriction, not a check.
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
        assert_eq!(defect.code, super::code::ROUTE_DISCONNECTED, "{defect}");
        assert_eq!(defect.params["body"], 2);
        assert_eq!(defect.params["count"], 1);
        assert_eq!(
            defect.params["groups"][0]["code"],
            super::code::NODES_ISOLATED
        );
        assert_eq!(
            defect.params["groups"][0]["params"],
            serde_json::json!({ "nodes": ["orphan"] })
        );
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
        assert_eq!(
            defect.params["groups"][0]["code"],
            super::code::NODES_NO_EXIT
        );
        assert_eq!(
            defect.params["groups"][0]["params"],
            serde_json::json!({ "nodes": ["sink"] })
        );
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
            { "id": "P-5", "node_id": "N-100", "comm_id": "ABCDEFGHIJKLMNOP" },
        ]});
        assert!(super::validate_ports(ok.as_object().unwrap(), &nodes, &equipments).is_ok());

        for bad in [
            serde_json::json!(""),
            serde_json::json!("  "),
            serde_json::json!(12),
            // A PIO module dials at most 16 bytes; Hangul takes three each.
            serde_json::json!("ABCDEFGHIJKLMNOPQ"),
            serde_json::json!("설비통신아이디"),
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
