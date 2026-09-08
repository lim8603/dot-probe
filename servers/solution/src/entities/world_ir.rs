//! Overlay + pinned background version → World IR → world pack (ADR-067).
//!
//! Promotion is the only producer of a world pack now. This module is the pure
//! half of that: given the facts promotion already holds (the pinned
//! `map_versions` row, the solution's stored overlay, the master-data units the
//! overlay places), it builds the `probe_world::WorldModel` JSON, validates it
//! through the shared crate, and computes the reproducible content hash. No I/O
//! here — the caller (`solutions::promote`) reads and writes.
//!
//! Shape mapping is deliberately thin. The overlay already uses the canonical
//! `probe_world::entity` field names for nodes · links · ports · equipment
//! (`overlays::Overlay` doc), so those collections pass through with only the
//! keys the IR does not know stripped. Zones differ (`name`/`taxonomy`/`[[x,y]]`
//! vs `label`/`tags`/`{vertices}`) and are re-shaped. The geometry and
//! operational layers stay empty: background linework is a display asset, and
//! the fleet reads the IR for topology, not walls (#182).
//!
//! `enabled` (ADR-066 Amendment 2 / ADR-068) rides through on every object when
//! the overlay carries it — the IR keeps the design value; disabling is never a
//! deletion. Only one rule is enforced here because only the IR can enforce it:
//! an **enabled** port must know its contact node (`node_id`), or the fleet has
//! nowhere to send a robot. A disabled port without a node is dropped from the
//! IR — the type cannot express it and nothing may route to it anyway.

use probe_world::{WorldModel, WorldPack, WorldPackManifest};
use serde_json::{Map, Value, json};
use uuid::Uuid;

/// The pinned background version, as promotion reads it from `map_version_rows`.
/// Everything that identifies the drawing a solution was promoted on goes into
/// `meta_mapping`, so a re-pin to another version yields another hash.
#[derive(Debug, Clone)]
pub struct Background {
    pub map_id: Uuid,
    pub version_id: Uuid,
    pub version_no: i32,
    pub content_hash: String,
    pub crs: Value,
    pub extent: Value,
    pub layer_mapping: Value,
}

/// A placed unit's master-data facts (`equipment_rows`), needed because the
/// stored overlay strips `label`/`equipment_type` for referenced placements
/// (ADR-062 결정 3) and the IR `Equipment` requires an `equipment_type`.
#[derive(Debug, Clone)]
pub struct UnitFact {
    pub id: Uuid,
    pub name: String,
    pub kind: String,
}

/// What promotion stores: the hash plus the three pack members.
#[derive(Debug, Clone)]
pub struct Assembled {
    pub hash: String,
    pub manifest: Value,
    pub world_ir: Value,
    pub meta_mapping: Value,
}

/// How many offending ids a failure detail names before it summarises.
const IDS_SHOWN: usize = 5;

/// Assemble and hash. `Err` carries the human-readable gate detail
/// (`layout_integrity_detail`), in the same register as
/// `overlays::route_graph_defect`.
///
/// # Errors
///
/// The gate detail: a placement whose unit is gone, an enabled port without a
/// contact node, or a World IR the shared crate refuses to validate.
pub fn assemble(
    background: &Background,
    overlay: &Value,
    units: &[UnitFact],
) -> Result<Assembled, String> {
    let obj = overlay
        .as_object()
        .ok_or_else(|| "오버레이가 객체가 아닙니다".to_owned())?;
    let zones = zones_of(obj);
    let equipments = equipments_of(obj, units)?;
    let ports = ports_of(obj)?;
    let route_nodes = pass_through(obj, "nodes", &NODE_KEYS);
    let route_links = pass_through(obj, "links", &LINK_KEYS);

    let world_ir = json!({
        "geometry": { "structures": [], "obstacles": [], "walkable_areas": [] },
        "semantic": { "zones": zones, "equipments": equipments, "ports": ports },
        "operational": { "state_variables": {}, "initial_state": {}, "reservations": [] },
        "navigation": { "route_nodes": route_nodes, "route_links": route_links },
    });
    // `serde_json::Value` objects are sorted-key maps, so `to_string` is the
    // canonical form the hash keys on (same rule as the old generate route).
    let world_ir_json = world_ir.to_string();
    WorldModel::from_json(&world_ir_json).map_err(|e| format!("월드 IR 조립 실패: {e}"))?;

    let meta_mapping = json!({
        "map_version_id": background.version_id,
        "version_no": background.version_no,
        "content_hash": background.content_hash,
        "crs": background.crs,
        "extent": background.extent,
        "layer_mapping": background.layer_mapping,
    });
    // `created_at` stays empty on purpose: the hash keys on content, not on
    // wall-clock time (the DB row records when it was generated).
    let manifest = WorldPackManifest {
        version: "1.0".to_owned(),
        layout_id: background.map_id.to_string(),
        created_at: String::new(),
        description: Some(format!(
            "background v{} @{}",
            background.version_no, background.content_hash
        )),
    };
    let manifest_value =
        serde_json::to_value(&manifest).map_err(|e| format!("manifest serialization: {e}"))?;
    let pack = WorldPack {
        manifest,
        world_ir_json,
        meta_mapping_json: Some(meta_mapping.to_string()),
    };
    Ok(Assembled {
        hash: pack.compute_hash().0,
        manifest: manifest_value,
        world_ir,
        meta_mapping,
    })
}

const NODE_KEYS: [&str; 6] = [
    "id",
    "label",
    "position",
    "constraints",
    "service_point",
    "enabled",
];
const LINK_KEYS: [&str; 7] = [
    "id",
    "from",
    "to",
    "direction",
    "speed_limit",
    "cost",
    "enabled",
];
const PORT_KEYS: [&str; 10] = [
    "id",
    "label",
    "node_id",
    "level",
    "pose",
    "direction",
    "equip_id",
    "comm_id",
    "workspace",
    "enabled",
];
const EQUIPMENT_KEYS: [&str; 5] = ["id", "pose", "properties", "direct_comm", "enabled"];

fn items<'a>(obj: &'a Map<String, Value>, key: &str) -> &'a [Value] {
    obj.get(key)
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice)
}

fn pick(item: &Value, keys: &[&str]) -> Map<String, Value> {
    let mut out = Map::new();
    if let Some(o) = item.as_object() {
        for key in keys {
            if let Some(v) = o.get(*key) {
                out.insert((*key).to_owned(), v.clone());
            }
        }
    }
    out
}

fn pass_through(obj: &Map<String, Value>, key: &str, keys: &[&str]) -> Vec<Value> {
    items(obj, key)
        .iter()
        .map(|item| Value::Object(pick(item, keys)))
        .collect()
}

fn is_enabled(item: &Value) -> bool {
    item.get("enabled").and_then(Value::as_bool).unwrap_or(true)
}

/// Overlay zone `{id, name, taxonomy, polygon: [[x,y]…]}` → IR `Zone`.
fn zones_of(obj: &Map<String, Value>) -> Vec<Value> {
    items(obj, "zones")
        .iter()
        .map(|z| {
            let mut out = Map::new();
            out.insert("id".into(), z.get("id").cloned().unwrap_or(Value::Null));
            if let Some(name) = z.get("name") {
                out.insert("label".into(), name.clone());
            }
            out.insert(
                "polygon".into(),
                json!({ "vertices": z.get("polygon").cloned().unwrap_or_else(|| json!([])) }),
            );
            out.insert(
                "tags".into(),
                json!(
                    z.get("taxonomy")
                        .map(|t| vec![t.clone()])
                        .unwrap_or_default()
                ),
            );
            if let Some(enabled) = z.get("enabled") {
                out.insert("enabled".into(), enabled.clone());
            }
            Value::Object(out)
        })
        .collect()
}

/// Placement → IR `Equipment`. A referenced placement takes `label` and
/// `equipment_type` from its unit; a legacy placement keeps its own strings.
fn equipments_of(obj: &Map<String, Value>, units: &[UnitFact]) -> Result<Vec<Value>, String> {
    let mut missing = Vec::new();
    let out = items(obj, "equipments")
        .iter()
        .map(|e| {
            let mut out = pick(e, &EQUIPMENT_KEYS);
            let unit = e
                .get("equipment_id")
                .and_then(Value::as_str)
                .and_then(|s| Uuid::parse_str(s).ok());
            match unit {
                Some(unit_id) => match units.iter().find(|u| u.id == unit_id) {
                    Some(u) => {
                        out.insert("equipment_id".into(), json!(u.id));
                        out.insert("label".into(), json!(u.name));
                        out.insert("equipment_type".into(), json!(u.kind));
                    }
                    None => missing.push(
                        e.get("id")
                            .and_then(Value::as_str)
                            .unwrap_or("?")
                            .to_owned(),
                    ),
                },
                None => {
                    for key in ["label", "equipment_type"] {
                        if let Some(v) = e.get(key) {
                            out.insert(key.into(), v.clone());
                        }
                    }
                }
            }
            Value::Object(out)
        })
        .collect();
    if missing.is_empty() {
        Ok(out)
    } else {
        Err(format!(
            "배치 {} 가 참조하는 설비 개체가 기준정보에 없습니다",
            summarise(&missing)
        ))
    }
}

/// Ports: an enabled port must have a contact node (ADR-066 Amendment 2
/// 결정 11 — the gate is where "node optional in the overlay" gets enforced).
/// Disabled node-less ports are dropped: the IR cannot hold them.
fn ports_of(obj: &Map<String, Value>) -> Result<Vec<Value>, String> {
    let mut no_node = Vec::new();
    let mut out = Vec::new();
    for p in items(obj, "ports") {
        let has_node = p
            .get("node_id")
            .and_then(Value::as_str)
            .is_some_and(|s| !s.trim().is_empty());
        if !has_node {
            if is_enabled(p) {
                no_node.push(
                    p.get("id")
                        .and_then(Value::as_str)
                        .unwrap_or("?")
                        .to_owned(),
                );
            }
            continue;
        }
        out.push(Value::Object(pick(p, &PORT_KEYS)));
    }
    if no_node.is_empty() {
        Ok(out)
    } else {
        Err(format!(
            "접점 없는 포트 {} — 켜진 포트는 로봇이 서는 노드를 알아야 합니다 (포트 {})",
            no_node.len(),
            summarise(&no_node)
        ))
    }
}

fn summarise(ids: &[String]) -> String {
    let head = ids
        .iter()
        .take(IDS_SHOWN)
        .cloned()
        .collect::<Vec<_>>()
        .join(", ");
    if ids.len() > IDS_SHOWN {
        format!("{head} 외 {}개", ids.len() - IDS_SHOWN)
    } else {
        head
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn background() -> Background {
        Background {
            map_id: Uuid::nil(),
            version_id: Uuid::nil(),
            version_no: 3,
            content_hash: "abc".into(),
            crs: json!({ "unit_scale": 1 }),
            extent: json!({ "min_x": 0, "min_y": 0, "max_x": 10, "max_y": 10 }),
            layer_mapping: json!([]),
        }
    }

    fn unit() -> UnitFact {
        UnitFact {
            id: Uuid::from_u128(7),
            name: "STK-02".into(),
            kind: "Conveyor".into(),
        }
    }

    fn overlay() -> Value {
        json!({
            "zones": [{ "id": "z1", "name": "work", "taxonomy": "work",
                        "polygon": [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0]] }],
            "nodes": [{ "id": "N1", "position": { "x": 0.0, "y": 0.0, "theta": 0.0 } },
                      { "id": "N2", "position": { "x": 1.0, "y": 0.0, "theta": 0.0 }, "enabled": false }],
            "links": [{ "id": "L1", "from": "N1", "to": "N2", "direction": "Bidirectional" }],
            "equipments": [{ "id": "pl-1", "equipment_id": Uuid::from_u128(7),
                             "pose": { "x": 0.0, "y": 0.0, "theta": 0.0 },
                             "label": "stale-derived", "type_name": "stale" }],
            "ports": [{ "id": "pl-1-A1", "node_id": "N1", "equip_id": "pl-1", "level": 0 }]
        })
    }

    #[test]
    fn assembles_a_valid_ir_and_a_stable_hash() {
        let a = assemble(&background(), &overlay(), &[unit()]).unwrap();
        let b = assemble(&background(), &overlay(), &[unit()]).unwrap();
        assert_eq!(a.hash, b.hash);
        assert_eq!(a.hash.len(), 64);
        let zone = &a.world_ir["semantic"]["zones"][0];
        assert_eq!(zone["label"], "work");
        assert_eq!(zone["tags"], json!(["work"]));
        assert_eq!(zone["polygon"]["vertices"].as_array().unwrap().len(), 3);
        let eq = &a.world_ir["semantic"]["equipments"][0];
        assert_eq!(eq["label"], "STK-02");
        assert_eq!(eq["equipment_type"], "Conveyor");
        assert!(
            eq.get("type_name").is_none(),
            "derived keys do not enter the IR"
        );
        assert_eq!(a.world_ir["navigation"]["route_nodes"][1]["enabled"], false);
        assert_eq!(a.meta_mapping["version_no"], 3);
    }

    #[test]
    fn another_background_version_is_another_hash() {
        let a = assemble(&background(), &overlay(), &[unit()]).unwrap();
        let mut other = background();
        other.version_no = 4;
        other.content_hash = "def".into();
        let b = assemble(&other, &overlay(), &[unit()]).unwrap();
        assert_ne!(a.hash, b.hash);
    }

    #[test]
    fn an_enabled_port_without_a_node_fails_the_gate() {
        let mut ov = overlay();
        ov["ports"] = json!([{ "id": "p-tray", "equip_id": "pl-1" }]);
        let err = assemble(&background(), &ov, &[unit()]).unwrap_err();
        assert!(err.contains("접점 없는 포트 1"), "{err}");
        assert!(err.contains("p-tray"), "{err}");
    }

    #[test]
    fn a_disabled_port_without_a_node_is_dropped_not_fatal() {
        let mut ov = overlay();
        ov["ports"] = json!([{ "id": "p-off", "equip_id": "pl-1", "enabled": false }]);
        let a = assemble(&background(), &ov, &[unit()]).unwrap();
        assert!(
            a.world_ir["semantic"]["ports"]
                .as_array()
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn a_placement_whose_unit_is_gone_fails_the_gate() {
        let err = assemble(&background(), &overlay(), &[]).unwrap_err();
        assert!(err.contains("pl-1"), "{err}");
    }

    #[test]
    fn ir_validation_errors_surface_as_the_detail() {
        let mut ov = overlay();
        ov["links"] = json!([{ "id": "L1", "from": "N1", "to": "ghost", "direction": "Forward" }]);
        let err = assemble(&background(), &ov, &[unit()]).unwrap_err();
        assert!(err.starts_with("월드 IR 조립 실패"), "{err}");
    }
}
