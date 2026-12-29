//! Overlay + pinned background version -> World IR -> world pack. See ADR-067.
//!
//! Promotion is the only producer of a world pack. This module is the pure half
//! of that: given the facts promotion already holds (the pinned `map_versions`
//! row, the solution's enriched overlay, the master-data units the overlay
//! places), it builds the `probe_world::WorldModel` JSON, validates it through
//! the shared crate, and computes the reproducible content hash. No I/O here:
//! the caller (`solutions::assemble_pack`) reads and writes.
//!
//! Shape mapping is deliberately thin. The overlay already uses the canonical
//! `probe_world::entity` field names for nodes, links, ports and equipment (see
//! `overlays::Overlay`), so those collections pass through with only the keys
//! the IR does not know stripped. Zones differ (`name` / `taxonomy` / `[[x, y]]`
//! vs `label` / `tags` / `{vertices}`) and are re-shaped. The geometry and
//! operational layers stay empty: background linework is a display asset, and
//! the fleet reads the IR for topology, not walls.
//!
//! `enabled` rides through on every object when the overlay carries it: the IR
//! keeps the design value, and disabling is never a deletion (ADR-066, ADR-068).
//! The port rules are enforced here because only the IR can enforce them: an
//! **enabled** port must know its contact node (`node_id`), or the fleet has
//! nowhere to send a robot, and an enabled RF port must carry its address. A
//! disabled port without a node is dropped from the IR: the type cannot express
//! it and nothing may route to it anyway.

use probe_world::{PinnedProtocol, WorldModel, WorldPack, WorldPackManifest};
use serde_json::{Map, Value, json};
use uuid::Uuid;

use super::equipment_types::CHARGE_MODELS;
use super::gate_catalog::detail_codes as code;
use super::gate_doors::DOOR_TEMPLATE;
use crate::message_codes::{Item, Message, listed};

/// The pinned background version, as promotion reads it from `map_versions`.
///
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

/// A placed unit's master-data facts (`equipment_rows`).
///
/// Needed because the stored overlay strips `label` / `equipment_type` from
/// referenced placements, and the IR `Equipment` requires an `equipment_type`.
/// See ADR-062.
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

/// Assembles the pack and hashes it.
///
/// `Err` carries the reason the promotion gate records for its
/// `background_assembles` check.
///
/// # Errors
///
/// The gate detail: a non-object overlay, a placement whose unit is gone, an
/// enabled port without a contact node, an enabled RF port without a
/// communication ID, a port whose protocol has no pinned body in `protocols`,
/// or a World IR the shared crate refuses to validate.
///
/// `protocols` are the versions this promotion pins. They travel inside the IR,
/// so the Fleet runs the body the solution was promoted with and a rollback
/// restores it with the pack. See ADR-085.
pub fn assemble(
    background: &Background,
    overlay: &Value,
    units: &[UnitFact],
    protocols: &[PinnedProtocol],
) -> Result<Assembled, Message> {
    let obj = overlay.as_object().ok_or_else(|| {
        Message::new(
            code::OVERLAY_NOT_OBJECT,
            json!({}),
            "the overlay is not an object",
        )
    })?;
    let zones = zones_of(obj);
    let equipments = equipments_of(obj, units)?;
    let ports = ports_of(obj, protocols)?;
    let pinned = protocols_of(&ports, protocols)?;
    let route_nodes = pass_through(obj, "nodes", &NODE_KEYS);
    let route_links = pass_through(obj, "links", &LINK_KEYS);

    let mut world_ir = json!({
        "geometry": { "structures": [], "obstacles": [], "walkable_areas": [] },
        "semantic": { "zones": zones, "equipments": equipments, "ports": ports },
        "operational": { "state_variables": {}, "initial_state": {}, "reservations": [] },
        "navigation": { "route_nodes": route_nodes, "route_links": route_links },
    });
    // Written only when the overlay sets it, so a pack without one hashes as it
    // did before the radius travelled. See ADR-094.
    if let Some(radius) = obj.get(NODE_ARRIVAL_RADIUS) {
        world_ir["navigation"][NODE_ARRIVAL_RADIUS] = radius.clone();
    }
    // Written only when a port runs a protocol, so a pack without one hashes as
    // it did before protocols travelled.
    if !pinned.is_empty() {
        world_ir["protocols"] = serde_json::to_value(&pinned)
            .map_err(|e| invalid_world_ir(&format!("protocol serialization: {e}")))?;
    }
    // `serde_json::Value` objects are sorted-key maps, so `to_string` is the
    // canonical form the hash keys on.
    let world_ir_json = world_ir.to_string();
    WorldModel::from_json(&world_ir_json).map_err(|e| invalid_world_ir(&e.to_string()))?;

    let meta_mapping = json!({
        "map_version_id": background.version_id,
        "version_no": background.version_no,
        "content_hash": background.content_hash,
        "crs": background.crs,
        "extent": background.extent,
        "layer_mapping": background.layer_mapping,
    });
    // `created_at` stays empty on purpose: the hash keys on content, not on
    // wall-clock time (the DB row records when it was stored).
    let manifest = WorldPackManifest {
        version: "1.0".to_owned(),
        layout_id: background.map_id.to_string(),
        created_at: String::new(),
        description: Some(format!(
            "background v{} @{}",
            background.version_no, background.content_hash
        )),
    };
    let manifest_value = serde_json::to_value(&manifest)
        .map_err(|e| invalid_world_ir(&format!("manifest serialization: {e}")))?;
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

fn invalid_world_ir(reason: &str) -> Message {
    Message::new(
        code::WORLD_IR_INVALID,
        json!({ "reason": reason }),
        format!("the world IR does not assemble: {reason}"),
    )
}

const NODE_KEYS: [&str; 8] = [
    "id",
    "label",
    "position",
    "constraints",
    "service_point",
    "wait_models",
    "arrival_radius",
    "enabled",
];
const LINK_KEYS: [&str; 8] = [
    "id",
    "from",
    "to",
    "speed_limit",
    "cost",
    "drive",
    "trajectory",
    "enabled",
];
/// The overlay's top-level key for the network's node arrival radius (metres),
/// carried to the world's navigation layer under the same name.
pub(crate) const NODE_ARRIVAL_RADIUS: &str = "node_arrival_radius";
/// The key of a port's own payload sensor, the same in the overlay and the World IR.
const SENSES_PAYLOAD: &str = "senses_payload";
const PORT_KEYS: [&str; 12] = [
    "id",
    "label",
    "node_id",
    "level",
    "direction",
    "equip_id",
    "comm_id",
    SENSES_PAYLOAD,
    // The protocol reference and the offset travel on the port; they come from
    // the enriched overlay. See ADR-063, ADR-066 and ADR-094.
    "direct_comm",
    "contact_offset",
    "workspace",
    "enabled",
];
const EQUIPMENT_KEYS: [&str; 5] = ["id", "pose", "properties", "charge_models", "enabled"];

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

/// Overlay zone `{id, name, taxonomy, polygon: [[x, y], ...]}` -> IR `Zone`.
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
            if let Some(models) = z.get("wait_models") {
                out.insert("wait_models".into(), models.clone());
            }
            if let Some(enabled) = z.get("enabled") {
                out.insert("enabled".into(), enabled.clone());
            }
            Value::Object(out)
        })
        .collect()
}

/// Placement -> IR `Equipment`. A referenced placement takes `label` and
/// `equipment_type` from its unit; a legacy placement keeps its own strings.
fn equipments_of(obj: &Map<String, Value>, units: &[UnitFact]) -> Result<Vec<Value>, Message> {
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
        let ids = listed(&missing);
        Err(Message::new(
            code::PLACEMENT_UNITS_MISSING,
            json!({ "count": missing.len(), "ids": ids.value }),
            format!(
                "the equipment referenced by placement(s) {} is not in the master data",
                ids.text
            ),
        ))
    }
}

/// The protocol reference as the IR carries it: `protocol_id`,
/// `timeout_overrides`, a non-default `executor`, non-zero `retries` and a set
/// `pause_limit_s`, nothing else (the body
/// travels once, in the IR's `protocols`). The facts a read fills in
/// (`protocol_name`, `protocol_medium`, ...) are stripped here: leaving them in
/// would move the pack hash whenever someone renames a protocol. See ADR-063.
fn protocol_ref(port: &Value) -> Option<Value> {
    let dc = port.get("direct_comm")?.as_object()?;
    let mut out = Map::new();
    out.insert("protocol_id".into(), dc.get("protocol_id")?.clone());
    if let Some(overrides) = dc.get("timeout_overrides").filter(|v| !v.is_null()) {
        out.insert("timeout_overrides".into(), overrides.clone());
    }
    // The robot is the default and is never written, as `DirectComm` writes it.
    if let Some(executor) = dc
        .get("executor")
        .filter(|v| v.as_str().is_some_and(|e| e != "robot"))
    {
        out.insert("executor".into(), executor.clone());
    }
    if let Some(retries) = dc
        .get("retries")
        .filter(|v| v.as_u64().is_some_and(|n| n > 0))
    {
        out.insert("retries".into(), retries.clone());
    }
    if let Some(limit) = dc.get("pause_limit_s").filter(|v| v.as_u64().is_some()) {
        out.insert("pause_limit_s".into(), limit.clone());
    }
    Some(Value::Object(out))
}

/// The pinned versions the IR's ports reference, sorted by id so the pack hash
/// does not depend on the order the pins were read in. Every port that names a
/// protocol needs its body, a switched-off one too: a live override can switch
/// it on without a new pack.
fn protocols_of(
    ports: &[Value],
    protocols: &[PinnedProtocol],
) -> Result<Vec<PinnedProtocol>, Message> {
    let mut missing = Vec::new();
    let mut out: Vec<PinnedProtocol> = Vec::new();
    for port in ports {
        let Some(id) = port
            .get("direct_comm")
            .and_then(|dc| dc.get("protocol_id"))
            .and_then(Value::as_str)
        else {
            continue;
        };
        match protocols.iter().find(|p| p.id == id) {
            Some(pin) if !out.iter().any(|p| p.id == id) => out.push(pin.clone()),
            Some(_) => {}
            None => missing.push(
                port.get("id")
                    .and_then(Value::as_str)
                    .unwrap_or("?")
                    .to_owned(),
            ),
        }
    }
    if !missing.is_empty() {
        let ports = listed(&missing);
        return Err(Message::new(
            code::PROTOCOL_BODIES_MISSING,
            json!({ "count": missing.len(), "ports": ports.value }),
            format!(
                "{} port(s) whose protocol has no pinned body: {}",
                missing.len(),
                ports.text
            ),
        ));
    }
    out.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(out)
}

/// Ports -> IR ports, enforcing the two per-port gate rules.
///
/// An enabled port must have a contact node: the overlay may leave the node
/// unset while it is being drawn, and this gate is where that gets enforced
/// (ADR-066). An enabled port whose protocol talks over RF must carry the
/// address a robot names it by; the medium lives on the port's protocol, so the
/// judgement is per port (ADR-063). The medium judged is the one in `protocols`,
/// the version the pack carries, not the copy the overlay was given when it was
/// read: the protocol may have been saved over between the two reads. Disabled
/// node-less ports are dropped: the IR cannot hold them.
///
/// "Enabled" here is the **effective** value, the placement override over the
/// unit's design value (`overlays::port_enabled`). The IR
/// knows one value per port, so the two layers are folded into `enabled` on the
/// way out.
fn ports_of(obj: &Map<String, Value>, protocols: &[PinnedProtocol]) -> Result<Vec<Value>, Message> {
    let mut no_node = Vec::new();
    let mut no_address = Vec::new();
    let mut out = Vec::new();
    for p in items(obj, "ports") {
        let enabled = super::overlays::port_enabled(p);
        let has_node = p
            .get("node_id")
            .and_then(Value::as_str)
            .is_some_and(|s| !s.trim().is_empty());
        if !has_node {
            if enabled {
                no_node.push(
                    p.get("id")
                        .and_then(Value::as_str)
                        .unwrap_or("?")
                        .to_owned(),
                );
            }
            continue;
        }
        // An RF link addresses a port by name; an IR one uses line of sight and
        // carries none. A switched-off port is not on the air, so it is not asked.
        let rf = p
            .get("direct_comm")
            .and_then(|dc| dc.get("protocol_id"))
            .and_then(Value::as_str)
            .and_then(|id| protocols.iter().find(|pin| pin.id == id))
            .is_some_and(|pin| pin.medium == "RF");
        let addressed = p
            .get("comm_id")
            .and_then(Value::as_str)
            .is_some_and(|s| !s.trim().is_empty());
        if enabled && rf && !addressed {
            no_address.push(
                p.get("id")
                    .and_then(Value::as_str)
                    .unwrap_or("?")
                    .to_owned(),
            );
        }
        out.push(Value::Object(ir_port(p)));
    }
    if !no_address.is_empty() {
        let ports = listed(&no_address);
        return Err(Message::new(
            code::RF_PORTS_UNADDRESSED,
            json!({ "count": no_address.len(), "ports": ports.value }),
            format!(
                "{} RF port(s) without a communication ID: {} — an RF protocol needs an \
                 address the robot calls",
                no_address.len(),
                ports.text
            ),
        ));
    }
    if no_node.is_empty() {
        Ok(out)
    } else {
        let ports = listed(&no_node);
        Err(Message::new(
            code::PORTS_WITHOUT_NODE,
            json!({ "count": no_node.len(), "ports": ports.value }),
            format!(
                "{} port(s) without a contact node: {} — an enabled port needs the node the \
                 robot stands on",
                no_node.len(),
                ports.text
            ),
        ))
    }
}

/// One enriched overlay port as the IR carries it: the runtime keys only, the
/// effective `enabled`, and the protocol as a bare reference.
fn ir_port(p: &Value) -> Map<String, Value> {
    let mut port = pick(p, &PORT_KEYS);
    port.insert(
        "enabled".into(),
        Value::Bool(super::overlays::port_enabled(p)),
    );
    match protocol_ref(p) {
        Some(dc) => port.insert("direct_comm".into(), dc),
        None => port.remove("direct_comm"),
    };
    port
}

/// The overlay a rollback's gate judges: `today`'s enriched overlay with its ports
/// replaced by the ports of the recorded pack's World IR, and each charger taking the
/// robot models the pack lists for it.
///
/// A rollback runs the recorded pack, and its ports carry the unit facts as they
/// were at promotion (label, level, communication ID, protocol, effective
/// `enabled`), while an enriched overlay carries today's. The IR's port keys are the
/// overlay's own names, so the IR ports stand in as they are. Nodes, links and
/// zones are left as stored: a retired overlay cannot be edited, so they are the
/// pack's. A port whose payload sensor the pack is silent on takes today's: the unit
/// has the sensor whichever pack runs, and older packs did not carry it. A door's port,
/// which the pack knows only by the protocol it carries, is marked as one again. See ADR-020.
pub(crate) fn as_ran_overlay(today: &Value, pack_ir: &Value) -> Value {
    let mut out = today.clone();
    let protocols = pack_ir.get("protocols").and_then(Value::as_array);
    let protocols: Vec<PinnedProtocol> = protocols
        .into_iter()
        .flatten()
        .filter_map(|protocol| serde_json::from_value(protocol.clone()).ok())
        .collect();
    if let Some(obj) = out.as_object_mut() {
        let mut ports = pack_ir
            .pointer("/semantic/ports")
            .cloned()
            .unwrap_or_else(|| json!([]));
        for port in ports.as_array_mut().into_iter().flatten() {
            let senses = port.get(SENSES_PAYLOAD).is_none() && senses_today(today, port);
            if let Some(port) = port.as_object_mut().filter(|_| senses) {
                port.insert(SENSES_PAYLOAD.into(), Value::Bool(true));
            }
            mark_door(port, &protocols);
        }
        obj.insert("ports".into(), ports);
    }
    let ran = pack_ir
        .pointer("/semantic/equipments")
        .and_then(Value::as_array)
        .map_or(&[][..], Vec::as_slice);
    let placed = out.get_mut("equipments").and_then(Value::as_array_mut);
    for equipment in placed.into_iter().flatten() {
        let Some(before) = ran.iter().find(|e| e.get("id") == equipment.get("id")) else {
            continue;
        };
        let Some(obj) = equipment.as_object_mut() else {
            continue;
        };
        match before.get(CHARGE_MODELS) {
            Some(models) => obj.insert(CHARGE_MODELS.into(), models.clone()),
            None => obj.remove(CHARGE_MODELS),
        };
    }
    out
}

/// Gives `port`, as a pack carries it, what an enriched overlay says of a door's port, where
/// the one of `protocols` it runs takes robots through a door: the checks tell such a port
/// from a dock's by the template, and the robots that pass it by the medium.
fn mark_door(port: &mut Value, protocols: &[PinnedProtocol]) {
    let Some(Value::Object(dc)) = port.get_mut("direct_comm") else {
        return;
    };
    let id = dc.get("protocol_id").and_then(Value::as_str);
    let runs = protocols.iter().find(|p| Some(p.id.as_str()) == id);
    if let Some(runs) = runs.filter(|p| p.body.passes_door()) {
        dc.insert("protocol_template".into(), json!(DOOR_TEMPLATE));
        dc.insert("protocol_medium".into(), json!(runs.medium));
    }
}

/// Whether `port`'s unit has a payload sensor there in `today`'s enriched overlay.
fn senses_today(today: &Value, port: &Value) -> bool {
    let ports = today.as_object().map_or(&[][..], |obj| items(obj, "ports"));
    ports
        .iter()
        .filter(|now| now.get("id") == port.get("id"))
        .any(|now| now.get(SENSES_PAYLOAD).and_then(Value::as_bool) == Some(true))
}

/// Ports of the recorded pack whose runtime facts differ from `today`'s enriched
/// overlay, each named with the keys that differ (`removed` when the unit no longer
/// has the port), in pack order.
///
/// A rollback runs the pack regardless; the list tells the operator which ports
/// the site has changed since, in case a change was physical. Compared through
/// [`ir_port`], the very encoding the pack was assembled with, so a key the IR does
/// not carry never reads as a difference. Nor does a payload sensor the pack is
/// silent on: packs assembled before they carried it say nothing either way.
pub(crate) fn port_drift(pack_ir: &Value, today: &Value) -> Vec<Item> {
    let recorded = pack_ir
        .pointer("/semantic/ports")
        .and_then(Value::as_array)
        .map_or(&[][..], Vec::as_slice);
    let current = today
        .get("ports")
        .and_then(Value::as_array)
        .map_or(&[][..], Vec::as_slice);
    let mut out = Vec::new();
    for ran in recorded {
        let Some(id) = ran.get("id").and_then(Value::as_str) else {
            continue;
        };
        let name = ran.get("label").and_then(Value::as_str).unwrap_or(id);
        let Some(now) = current
            .iter()
            .find(|p| p.get("id").and_then(Value::as_str) == Some(id))
        else {
            out.push(Item::Message(Message::new(
                code::PORT_REMOVED,
                json!({ "port": name }),
                format!("{name} (removed)"),
            )));
            continue;
        };
        let now = ir_port(now);
        let differs: Vec<&str> = PORT_KEYS
            .iter()
            .filter(|key| **key != "id" && ran.get(**key) != now.get(**key))
            .filter(|key| **key != SENSES_PAYLOAD || ran.get(**key).is_some())
            .copied()
            .collect();
        if !differs.is_empty() {
            out.push(format!("{name} ({})", differs.join(", ")).into());
        }
    }
    out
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
            "links": [{ "id": "L1", "from": "N1", "to": "N2" }],
            "equipments": [{ "id": "pl-1", "equipment_id": Uuid::from_u128(7),
                             "pose": { "x": 0.0, "y": 0.0, "theta": 0.0 },
                             "label": "stale-derived", "type_name": "stale" }],
            "ports": [{ "id": "pl-1-A1", "node_id": "N1", "equip_id": "pl-1", "level": 0 }]
        })
    }

    fn pinned(id: &str) -> PinnedProtocol {
        pinned_over(id, "RF")
    }

    fn pinned_over(id: &str, medium: &str) -> PinnedProtocol {
        PinnedProtocol::new(
            id.into(),
            2,
            medium.into(),
            false,
            probe_world::ProtocolBody::default(),
        )
    }

    /// A link's drive, a node's arrival radius and the network's reach the
    /// world as drawn, and an overlay that sets none of them assembles the
    /// same navigation layer as before they existed. See ADR-094.
    #[test]
    fn the_way_links_are_driven_reaches_the_world() {
        let plain = assemble(&background(), &overlay(), &[unit()], &[]).unwrap();
        assert!(
            plain.world_ir["navigation"]
                .get(NODE_ARRIVAL_RADIUS)
                .is_none()
        );
        assert!(
            plain.world_ir["navigation"]["route_links"][0]
                .get("drive")
                .is_none()
        );

        let mut drawn = overlay();
        drawn["links"][0]["drive"] =
            json!({ "orientation": std::f64::consts::PI, "precise": true });
        drawn["nodes"][1]["arrival_radius"] = json!(0.05);
        drawn[NODE_ARRIVAL_RADIUS] = json!(0.3);
        let a = assemble(&background(), &drawn, &[unit()], &[]).unwrap();
        assert_ne!(a.hash, plain.hash);

        let world = WorldModel::from_json(&a.world_ir.to_string()).unwrap();
        assert_eq!(world.navigation.node_arrival_radius, Some(0.3));
        let n2 = world
            .navigation
            .route_nodes
            .iter()
            .find(|n| n.id == "N2")
            .unwrap();
        assert_eq!(n2.arrival_radius, Some(0.05));
        let drive = world.navigation.route_links[0].drive.unwrap();
        assert!((drive.orientation - std::f64::consts::PI).abs() < 1e-12);
        assert!(drive.precise && drive.rotation_allowed);
    }

    /// A link's curve reaches the world as drawn, and a straight link carries
    /// none. See ADR-096.
    #[test]
    fn a_links_curve_reaches_the_world() {
        let plain = assemble(&background(), &overlay(), &[unit()], &[]).unwrap();
        assert!(
            plain.world_ir["navigation"]["route_links"][0]
                .get("trajectory")
                .is_none()
        );

        let curve = probe_world::nurbs::Nurbs::arc([0.0, 0.0], 0.5, [1.0, 0.0]).unwrap();
        let mut drawn = overlay();
        drawn["links"][0]["trajectory"] = serde_json::to_value(&curve).unwrap();
        let a = assemble(&background(), &drawn, &[unit()], &[]).unwrap();
        assert_ne!(a.hash, plain.hash);
        let world = WorldModel::from_json(&a.world_ir.to_string()).unwrap();
        assert_eq!(world.navigation.route_links[0].trajectory, Some(curve));
    }

    /// The models that may wait on a wait node or in a wait zone reach the
    /// world the fleet picks wait nodes from. See ADR-104.
    #[test]
    fn the_models_that_may_wait_reach_the_world() {
        let mut drawn = overlay();
        drawn["nodes"][0]["service_point"] = json!(true);
        drawn["nodes"][0]["wait_models"] = json!(["model-a"]);
        drawn["zones"][0]["taxonomy"] = json!("wait");
        drawn["zones"][0]["wait_models"] = json!(["model-b"]);
        let a = assemble(&background(), &drawn, &[unit()], &[]).unwrap();
        let world = WorldModel::from_json(&a.world_ir.to_string()).unwrap();
        assert_eq!(world.navigation.route_nodes[0].wait_models, ["model-a"]);
        assert_eq!(world.semantic.zones[0].wait_models, ["model-b"]);
    }

    #[test]
    fn assembles_a_valid_ir_and_a_stable_hash() {
        let a = assemble(&background(), &overlay(), &[unit()], &[]).unwrap();
        let b = assemble(&background(), &overlay(), &[unit()], &[]).unwrap();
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
        let a = assemble(&background(), &overlay(), &[unit()], &[]).unwrap();
        let mut other = background();
        other.version_no = 4;
        other.content_hash = "def".into();
        let b = assemble(&other, &overlay(), &[unit()], &[]).unwrap();
        assert_ne!(a.hash, b.hash);
    }

    #[test]
    fn an_enabled_port_without_a_node_fails_the_gate() {
        let mut ov = overlay();
        ov["ports"] = json!([{ "id": "p-tray", "equip_id": "pl-1" }]);
        let err = assemble(&background(), &ov, &[unit()], &[]).unwrap_err();
        assert_eq!(err.code, code::PORTS_WITHOUT_NODE, "{err}");
        assert_eq!(err.params, json!({ "count": 1, "ports": ["p-tray"] }));
    }

    /// The gate counts the **effective** value: a port the unit switched off is
    /// not asked for a contact node, and a placement override can switch it back on
    /// (and then it is asked). See ADR-066.
    #[test]
    fn the_gate_reads_the_effective_enabled() {
        let mut ov = overlay();
        ov["ports"] = json!([{ "id": "p-tray", "equip_id": "pl-1", "equipment_enabled": false }]);
        assert!(
            assemble(&background(), &ov, &[unit()], &[]).is_ok(),
            "a switched-off port needs no node"
        );

        ov["ports"] = json!([{ "id": "p-tray", "equip_id": "pl-1",
                               "equipment_enabled": false, "enabled": true }]);
        let err = assemble(&background(), &ov, &[unit()], &[]).unwrap_err();
        assert_eq!(err.code, code::PORTS_WITHOUT_NODE, "{err}");

        // The one value the IR carries is the effective one, and the derived key does
        // not travel.
        ov["ports"] = json!([{ "id": "pl-1-A1", "node_id": "N1", "equip_id": "pl-1",
                               "equipment_enabled": true, "enabled": false }]);
        let port = &assemble(&background(), &ov, &[unit()], &[])
            .unwrap()
            .world_ir["semantic"]["ports"][0];
        assert_eq!(port["enabled"], false, "{port}");
        assert!(port.get("equipment_enabled").is_none(), "{port}");
    }

    /// An enabled RF port must carry the address a robot names it by. An IR one
    /// carries none, and a switched-off port is not on the air. Only the reference
    /// travels into the pack, so a protocol's name cannot move the hash. See ADR-063.
    #[test]
    fn an_rf_port_without_an_address_fails_the_gate() {
        let rf = |extra: Value| {
            let mut ov = overlay();
            let mut port = json!({ "id": "pl-1-A1", "node_id": "N1", "equip_id": "pl-1",
                                   "direct_comm": { "protocol_id": "p-1",
                                                    "timeout_overrides": { "2": 240 },
                                                    "protocol_name": "Probe standard transfer RF",
                                                    "protocol_medium": "RF" } });
            for (key, value) in extra.as_object().unwrap() {
                port[key] = value.clone();
            }
            ov["ports"] = json!([port]);
            ov
        };

        let err = assemble(&background(), &rf(json!({})), &[unit()], &[pinned("p-1")]).unwrap_err();
        assert_eq!(err.code, code::RF_PORTS_UNADDRESSED, "{err}");
        assert_eq!(err.params, json!({ "count": 1, "ports": ["pl-1-A1"] }));

        assert!(
            assemble(
                &background(),
                &rf(json!({ "enabled": false })),
                &[unit()],
                &[pinned("p-1")]
            )
            .is_ok(),
            "a switched-off port is not on the air"
        );

        let ok = assemble(
            &background(),
            &rf(json!({ "comm_id": "STK02-A" })),
            &[unit()],
            &[pinned("p-1")],
        )
        .unwrap();
        let dc = &ok.world_ir["semantic"]["ports"][0]["direct_comm"];
        assert_eq!(dc["protocol_id"], "p-1");
        assert_eq!(dc["timeout_overrides"]["2"], 240);
        assert!(
            dc.get("protocol_name").is_none() && dc.get("protocol_medium").is_none(),
            "the pack carries the reference only: {dc}"
        );

        // An IR protocol addresses by line of sight, so no comm ID is needed.
        assert!(
            assemble(
                &background(),
                &rf(json!({})),
                &[unit()],
                &[pinned_over("p-1", "IR")]
            )
            .is_ok()
        );
    }

    /// The medium judged is the pinned version's, which the pack carries: an
    /// overlay read while the protocol was IR, pinned after it was saved as RF,
    /// still needs the address, and the other way round does not.
    #[test]
    fn the_address_rule_follows_the_pinned_medium_not_the_overlays_copy() {
        let port = |medium: &str| {
            let mut ov = overlay();
            ov["ports"] = json!([{
                "id": "pl-1-A1", "node_id": "N1", "equip_id": "pl-1",
                "direct_comm": { "protocol_id": "p-1", "protocol_medium": medium }
            }]);
            ov
        };
        let err = assemble(&background(), &port("IR"), &[unit()], &[pinned("p-1")]).unwrap_err();
        assert_eq!(err.code, code::RF_PORTS_UNADDRESSED, "{err}");
        assert!(
            assemble(
                &background(),
                &port("RF"),
                &[unit()],
                &[pinned_over("p-1", "IR")]
            )
            .is_ok()
        );
    }

    /// A port's protocol travels with its pinned body, once however many ports run
    /// it; a port whose protocol has no body fails the gate; a pack without
    /// protocols writes no key, so its hash is what it was. See ADR-085.
    #[test]
    fn pinned_bodies_travel_in_the_ir_and_a_missing_one_fails_the_gate() {
        let mut ov = overlay();
        ov["ports"] = json!([
            { "id": "A", "node_id": "N1", "equip_id": "pl-1", "comm_id": "STK02-A",
              "direct_comm": { "protocol_id": "p-1" } },
            { "id": "B", "node_id": "N1", "equip_id": "pl-1", "comm_id": "STK02-B", "level": 1,
              "direct_comm": { "protocol_id": "p-1", "executor": "fleet" } },
            { "id": "C", "node_id": "N1", "equip_id": "pl-1", "comm_id": "STK02-C", "level": 2,
              "direct_comm": { "protocol_id": "p-1", "executor": "robot", "retries": 2, "pause_limit_s": 90 } }
        ]);
        let ir = assemble(
            &background(),
            &ov,
            &[unit()],
            &[pinned("p-1"), pinned("p-9")],
        )
        .unwrap()
        .world_ir;
        let protocols = ir["protocols"].as_array().unwrap();
        assert_eq!(protocols.len(), 1, "only what a port runs, once");
        assert_eq!(protocols[0]["id"], "p-1");
        assert_eq!(protocols[0]["version"], 2);
        assert_eq!(protocols[0]["digest"].as_str().unwrap().len(), 64);
        let ports = ir["semantic"]["ports"].as_array().unwrap();
        assert!(ports[0]["direct_comm"].get("executor").is_none());
        assert_eq!(ports[1]["direct_comm"]["executor"], "fleet");
        assert!(
            ports[2]["direct_comm"].get("executor").is_none(),
            "the default is never written"
        );
        assert_eq!(
            ports[2]["direct_comm"]["retries"], 2,
            "a port's retries travel"
        );
        assert!(ports[0]["direct_comm"].get("retries").is_none());
        assert_eq!(
            ports[2]["direct_comm"]["pause_limit_s"], 90,
            "a port's pause limit travels"
        );
        assert!(ports[0]["direct_comm"].get("pause_limit_s").is_none());

        let err = assemble(&background(), &ov, &[unit()], &[pinned("p-9")]).unwrap_err();
        assert_eq!(err.code, code::PROTOCOL_BODIES_MISSING, "{err}");
        assert_eq!(err.params, json!({ "count": 3, "ports": ["A", "B", "C"] }));

        let plain = assemble(&background(), &overlay(), &[unit()], &[pinned("p-1")]).unwrap();
        assert!(plain.world_ir.get("protocols").is_none());
        assert_eq!(
            plain.hash,
            assemble(&background(), &overlay(), &[unit()], &[])
                .unwrap()
                .hash
        );
    }

    /// The offset from the contact node travels into the pack: it is the height
    /// a robot lifts to. A port's pose and the retired offset from the equipment
    /// origin do not, so an overlay that still carries them cannot bring them
    /// back. See ADR-094.
    #[test]
    fn a_ports_offset_travels_into_the_pack() {
        let mut ov = overlay();
        ov["ports"] = json!([{ "id": "pl-1-A1", "node_id": "N1", "equip_id": "pl-1",
                               "pose": { "x": 5.0, "y": 5.0, "theta": 1.0 },
                               "offset": { "x": 250, "y": 0, "z": 1200 },
                               "contact_offset": { "x": 0, "y": -40, "z": 1250 } }]);
        let port = &assemble(&background(), &ov, &[unit()], &[])
            .unwrap()
            .world_ir["semantic"]["ports"][0];
        assert!(
            port.get("offset").is_none() && port.get("pose").is_none(),
            "{port}"
        );
        assert_eq!(
            port["contact_offset"],
            json!({ "x": 0, "y": -40, "z": 1250 }),
            "{port}"
        );
    }

    #[test]
    fn a_disabled_port_without_a_node_is_dropped_not_fatal() {
        let mut ov = overlay();
        ov["ports"] = json!([{ "id": "p-off", "equip_id": "pl-1", "enabled": false }]);
        let a = assemble(&background(), &ov, &[unit()], &[]).unwrap();
        assert!(
            a.world_ir["semantic"]["ports"]
                .as_array()
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn a_placement_whose_unit_is_gone_fails_the_gate() {
        let err = assemble(&background(), &overlay(), &[], &[]).unwrap_err();
        assert_eq!(err.code, code::PLACEMENT_UNITS_MISSING, "{err}");
        assert_eq!(err.params, json!({ "count": 1, "ids": ["pl-1"] }));
    }

    #[test]
    fn ir_validation_errors_surface_as_the_detail() {
        let mut ov = overlay();
        ov["links"] = json!([{ "id": "L1", "from": "N1", "to": "ghost" }]);
        let err = assemble(&background(), &ov, &[unit()], &[]).unwrap_err();
        assert_eq!(err.code, code::WORLD_IR_INVALID, "{err}");
    }

    /// A rollback sees which recorded ports the site changed since, by the keys the
    /// pack carries: a renamed label and a port the unit no longer has are listed,
    /// a fact the IR does not carry is not.
    #[test]
    fn port_drift_names_what_the_site_changed_since_the_pack() {
        let mut ran = overlay();
        ran["ports"] = json!([
            { "id": "pl-1-A1", "node_id": "N1", "equip_id": "pl-1", "label": "inbound" },
            { "id": "pl-1-A2", "node_id": "N1", "equip_id": "pl-1", "label": "outbound" }
        ]);
        let ir = assemble(&background(), &ran, &[unit()], &[])
            .unwrap()
            .world_ir;

        let mut today = ran.clone();
        today["ports"][0]["protocol_name"] = json!("display only");
        assert!(port_drift(&ir, &today).is_empty());

        today["ports"][0]["label"] = json!("renamed");
        today["ports"][0]["equipment_enabled"] = json!(false);
        today["ports"].as_array_mut().unwrap().pop();
        assert_eq!(
            port_drift(&ir, &today),
            vec![
                Item::from("inbound (label, enabled)"),
                Item::from(Message::new(
                    code::PORT_REMOVED,
                    json!({ "port": "outbound" }),
                    "outbound (removed)",
                )),
            ]
        );

        // The judged overlay carries the pack's ports, today's for nothing else.
        let judged = as_ran_overlay(&today, &ir);
        assert_eq!(judged["ports"][0]["label"], "inbound");
        assert_eq!(judged["ports"].as_array().unwrap().len(), 2);
        assert_eq!(judged["nodes"], today["nodes"]);
    }

    /// The pack carries a port's payload sensor, so the fleet knows of it and a rollback is
    /// judged with it. One that has none writes nothing.
    #[test]
    fn a_ports_payload_sensor_travels_in_the_pack() {
        let mut ran = overlay();
        ran["ports"] = json!([
            { "id": "pl-1-A1", "node_id": "N1", "equip_id": "pl-1", "senses_payload": true },
            { "id": "pl-1-A2", "node_id": "N1", "equip_id": "pl-1" }
        ]);
        let ir = assemble(&background(), &ran, &[unit()], &[])
            .unwrap()
            .world_ir;
        let ports = &ir["semantic"]["ports"];
        assert_eq!(ports[0]["senses_payload"], true);
        assert!(ports[1].get("senses_payload").is_none());
        let port: probe_world::Port = serde_json::from_value(ports[0].clone()).unwrap();
        assert!(port.senses_payload);
        assert_eq!(
            as_ran_overlay(&ran, &ir)["ports"][0]["senses_payload"],
            true
        );

        // A sensor the unit no longer has is a change since the pack.
        let mut today = ran.clone();
        today["ports"][0]
            .as_object_mut()
            .unwrap()
            .remove("senses_payload");
        assert_eq!(
            port_drift(&ir, &today),
            vec![Item::from("pl-1-A1 (senses_payload)")]
        );
    }

    /// A pack that says nothing of a port's sensor may have been assembled before packs
    /// carried it, so a unit that senses today reads as no change and is judged as sensing.
    #[test]
    fn a_pack_without_the_sensor_does_not_read_as_drifted() {
        let mut ran = overlay();
        let ir = assemble(&background(), &ran, &[unit()], &[])
            .unwrap()
            .world_ir;
        let judged = as_ran_overlay(&ran, &ir);
        assert!(judged["ports"][0].get("senses_payload").is_none());
        ran["ports"][0]["senses_payload"] = json!(true);
        assert!(port_drift(&ir, &ran).is_empty());
        let judged = as_ran_overlay(&ran, &ir);
        assert_eq!(judged["ports"][0]["senses_payload"], true);
    }

    /// The pack says of a port which protocol it runs and not what kind that is: a rollback
    /// tells a door's port from a dock's by the body the pack carries.
    #[test]
    fn a_rollback_knows_a_doors_port_by_the_protocol_the_pack_carries() {
        let body = serde_json::from_value(json!({
            "signals": { "robot_to_equipment": [], "equipment_to_robot": [] },
            "stages": [{ "name": "through", "timeout_s": 5, "action": "pass" }]
        }));
        let door = PinnedProtocol::new("door-1".into(), 1, "IR".into(), false, body.unwrap());
        let port = |id: &str, protocol: &str, template: &str| {
            json!({ "id": id, "node_id": "N1", "equip_id": "pl-1",
                    "direct_comm": { "protocol_id": protocol, "protocol_medium": "IR",
                                     "protocol_template": template } })
        };
        let mut today = overlay();
        today["ports"] = json!([
            port("D-1", "door-1", "door"),
            port("P-1", "p-1", "transfer")
        ]);
        let pins = [door, pinned_over("p-1", "IR")];
        let ir = assemble(&background(), &today, &[unit()], &pins)
            .unwrap()
            .world_ir;
        let judged = as_ran_overlay(&today, &ir);
        let doors = |overlay: &Value| {
            let ports = overlay["ports"].as_array().unwrap();
            let ports = ports.iter().map(super::super::gate_doors::runs_door);
            ports.collect::<Vec<_>>()
        };
        assert_eq!(doors(&today), [true, false]);
        assert_eq!(doors(&judged), [true, false]);
        // Which robots pass it is told by the medium.
        assert_eq!(
            judged["ports"][0]["direct_comm"]["protocol_medium"],
            json!("IR")
        );
        assert!(port_drift(&ir, &today).is_empty());
    }

    /// A rollback runs the chargers with the models the pack lists: a list its type took
    /// since is not judged, nor is one it lost.
    #[test]
    fn a_rollback_is_judged_by_the_models_the_packs_chargers_take() {
        for (ran_list, today_list) in [
            (None, Some(json!(["m-2"]))),
            (Some(json!(["m-1"])), Some(json!(["m-2"]))),
            (Some(json!([])), None),
        ] {
            let placed = |list: &Option<Value>| {
                let mut placed = json!({ "id": "C1", "equipment_type": "Charger",
                    "pose": { "x": 0.0, "y": 0.0, "theta": 0.0 } });
                if let Some(list) = list {
                    placed["charge_models"] = list.clone();
                }
                json!([placed])
            };
            let ir = json!({ "semantic": { "ports": [], "equipments": placed(&ran_list) } });
            let judged = as_ran_overlay(&json!({ "equipments": placed(&today_list) }), &ir);
            assert_eq!(judged["equipments"], placed(&ran_list));
        }
    }
}
