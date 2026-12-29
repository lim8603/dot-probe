//! A laid-out site as the overlay a person would save in the editor, and the
//! promotion gate's layout checks run on it in this process.
//!
//! Nodes a reader points at keep the layout's meaningful ids (a port's
//! contact node is the port, a wait spot its own); nodes along a lane are
//! numbered. A placement names its unit by a stand-in id until the seed is
//! put in, when the server's id replaces it. The ports carry their contact
//! offset as the enriched overlay the gate reads does: the unit's port holds
//! it once the seed is in. See ADR-100.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use serde_json::{Value, json};
use uuid::Uuid;

use super::layout::{Model, PlacedKind, Site, number};
use super::net::{EdgeKind, NodeRole, Pt, xy};
use super::site::PayloadSpec;
use crate::entities::gate_catalog::{self as cat, CheckResult, CheckStatus};
use crate::entities::gate_checks::{self, AssignedModel, DeclaredPayload};
use crate::entities::gate_geometry::{self, RobotEnvelope};
use crate::entities::overlays;
use crate::entities::robot_models::DEFAULT_FIELD_SIDE_MARGIN_MM;

/// Stand-in unit ids count up from here, so none is a real row's.
const STAND_IN_BASE: u128 = 0x5eed_0000_0000_4000_8000_0000_0000_0000;

/// The stand-in unit id of the `i`th placement.
#[must_use]
pub fn stand_in(i: usize) -> Uuid {
    Uuid::from_u128(STAND_IN_BASE + i as u128)
}

/// Robot model stand-ins count up from here, apart from the placements'.
const MODEL_STAND_IN_BASE: u128 = 0x5eed_0000_0000_4000_9000_0000_0000_0000;

/// The stand-in model id of the site's `i`th model, which the wait spots' model
/// lists name until the loader swaps in the id Solution gives the model.
#[must_use]
pub fn model_stand_in(i: usize) -> Uuid {
    Uuid::from_u128(MODEL_STAND_IN_BASE + i as u128)
}

/// The stand-in ids of the models that work the zone wait spot `spot` stands
/// in (its id starts with the zone's code); a model that works every zone is
/// among them. A robot done with its work then waits by work of its kind. See
/// ADR-104.
fn spot_models(site: &Site, spot: &str) -> Vec<String> {
    let Some(strip) = site
        .strips
        .iter()
        .find(|s| spot.starts_with(&format!("{}-", s.code)))
    else {
        return Vec::new();
    };
    site.models
        .iter()
        .enumerate()
        .filter(|(_, m)| m.zones.is_empty() || m.zones.contains(&strip.id))
        .map(|(i, _)| model_stand_in(i).to_string())
        .collect()
}

/// The overlay document of `site`.
#[must_use]
pub fn overlay(site: &Site) -> Value {
    let ids = node_ids(site);
    let id = |p: &Pt| ids[p].clone();
    let nodes: Vec<Value> = site
        .graph
        .nodes
        .iter()
        .map(|(p, role)| {
            let [x, y] = xy(*p);
            let mut node = json!({ "id": id(p), "position": { "x": x, "y": y, "theta": 0.0 } });
            match role {
                NodeRole::Path => {}
                NodeRole::Contact(_) | NodeRole::Charger(_) => {
                    node["constraints"] = json!(["dock", "no-rotation"]);
                    node["position"]["theta"] = json!(dock_heading(site, *p));
                }
                NodeRole::Wait(spot) => {
                    node["service_point"] = json!(true);
                    let models = spot_models(site, spot);
                    if !models.is_empty() {
                        node["wait_models"] = json!(models);
                    }
                }
            }
            node
        })
        .collect();
    let links: Vec<Value> = site
        .graph
        .links
        .iter()
        .enumerate()
        .map(|(i, ((a, b), edge))| {
            let mut link = json!({ "id": format!("l{:05}", i + 1), "from": id(a), "to": id(b) });
            match edge.kind {
                EdgeKind::DockIn => link["drive"] = json!({ "precise": true }),
                EdgeKind::DockOut => {
                    link["drive"] = json!({ "orientation": std::f64::consts::PI, "precise": true });
                }
                _ => {}
            }
            if let Some(curve) = &edge.curve {
                link["trajectory"] = serde_json::to_value(curve).unwrap_or(Value::Null);
            }
            if let Some(w) = edge.width {
                link["width"] = json!(w);
            }
            link
        })
        .collect();
    let mut ports = Vec::new();
    let mut equipments = Vec::new();
    for (i, e) in site.equipment.iter().enumerate() {
        let [x0, y0, x1, y1] = e.rect;
        equipments.push(json!({
            "id": e.id,
            "equipment_id": stand_in(i).to_string(),
            "pose": { "x": f64::midpoint(x0, x1), "y": f64::midpoint(y0, y1), "theta": 0.0 },
        }));
        for (k, port) in e.ports.iter().enumerate() {
            let key = if e.kind == PlacedKind::Charger {
                "C1".to_owned()
            } else {
                format!("P{}", k + 1)
            };
            ports.push(json!({
                "id": port.id,
                "equip_id": e.id,
                "equipment_port_id": key,
                "node_id": id(&port.node),
                "contact_offset": { "x": 0, "y": 0, "z": millimetres(e.transfer_height) },
            }));
        }
    }
    let zones: Vec<Value> = site
        .zones
        .iter()
        .map(|z| {
            let [x0, y0, x1, y1] = z.rect;
            json!({
                "id": z.id,
                "name": z.name,
                "taxonomy": z.taxonomy,
                "polygon": [[x0, y0], [x1, y0], [x1, y1], [x0, y1]],
            })
        })
        .collect();
    json!({ "zones": zones, "nodes": nodes, "links": links, "ports": ports, "equipments": equipments })
}

#[allow(
    clippy::cast_possible_truncation,
    reason = "a transfer height of a few metres"
)]
fn millimetres(m: f64) -> i64 {
    (m * 1000.0).round() as i64
}

/// The heading a robot faces at a dock's contact node: along its way in.
fn dock_heading(site: &Site, contact: Pt) -> f64 {
    site.equipment
        .iter()
        .flat_map(|e| &e.ports)
        .find(|p| p.node == contact)
        .map_or(0.0, |p| p.heading)
}

/// Every node's id: the meaningful one for a node others point at, a
/// number for a node along a lane.
fn node_ids(site: &Site) -> BTreeMap<Pt, String> {
    let mut n = 0;
    site.graph
        .nodes
        .iter()
        .map(|(p, role)| {
            let id = match role {
                NodeRole::Contact(id) | NodeRole::Charger(id) | NodeRole::Wait(id) => id.clone(),
                NodeRole::Path => {
                    n += 1;
                    format!("n{n:05}")
                }
            };
            (*p, id)
        })
        .collect()
}

/// The gate checks that judge the layout alone; the rest read master data
/// the seed puts in later.
pub const LAYOUT_CHECKS: [&str; 14] = [
    cat::ROBOTS_FIT_NODES,
    cat::CHARGERS_ENOUGH,
    cat::LINKS_UNIQUE,
    cat::LINK_SPEED_POSITIVE,
    cat::LINKS_NOT_CROSSING,
    cat::PORT_REACHABLE,
    cat::DOCK_SHAPE,
    cat::WAIT_NODES_ENOUGH,
    cat::NODE_PAIRS_SETTLED,
    cat::PARALLEL_LINKS_SPACED,
    cat::TWO_WAY_LINK_WIDE,
    cat::TURNING_RADIUS_FITS,
    cat::CURVES_ABOVE_RADIUS_FLOOR,
    cat::LINKS_AVOID_WALLS,
];

/// What the save and the gate say of a layout.
#[derive(Debug)]
pub struct Verdict {
    /// The editor's save: `Err` with its refusal.
    pub saved: Result<(), String>,
    /// The route graph's defect, if it is not one strongly connected body.
    pub route: Option<String>,
    /// The layout checks of [`LAYOUT_CHECKS`], in that order.
    pub checks: Vec<CheckResult>,
}

impl Verdict {
    /// The defects: a refused save, a broken graph, every failed check.
    #[must_use]
    pub fn defects(&self) -> Vec<String> {
        let mut out = Vec::new();
        if let Err(why) = &self.saved {
            out.push(format!("save: {why}"));
        }
        if let Some(why) = &self.route {
            out.push(format!("{}: {why}", cat::ROUTE_CONNECTED));
        }
        out.extend(
            self.checks
                .iter()
                .filter(|c| c.status == CheckStatus::Failed)
                .map(|c| format!("{}: {}", c.key, c.detail.as_deref().unwrap_or(""))),
        );
        out
    }
}

/// Runs the save's structural validation and the gate's layout checks on
/// `doc`, for the robots `site` was laid out for, each loaded with the
/// `payloads` its slots take as the server's gate loads them, against the
/// background's `walls` (unknown when `None`, and the wall check is skipped).
/// Each model's fields reach `front_margin_m` past its body the way it comes
/// in to stand, the side margin when `None` (see [`field_front_margin`](super::bundle::field_front_margin)).
#[must_use]
pub fn judge(
    site: &Site,
    doc: &Value,
    charger_ratio: f64,
    walls: Option<&[[[f64; 2]; 2]]>,
    payloads: &[PayloadSpec],
    front_margin_m: Option<f64>,
) -> Verdict {
    let saved = overlays::validate(doc).map_err(|e| e.to_string());
    let route = overlays::route_graph_defect(doc).map(|why| why.text);
    let assignments = Value::Array(
        site.models
            .iter()
            .map(|m| json!({ "model_id": m.robot, "instances": vec![Value::Null; m.count] }))
            .collect(),
    );
    let assigned: Vec<AssignedModel> = site
        .models
        .iter()
        .enumerate()
        .map(|(i, m)| assigned(i, m))
        .collect();
    let charger_count = site
        .equipment
        .iter()
        .filter(|e| e.kind == PlacedKind::Charger && !e.ports.is_empty())
        .count();
    let overlay = saved.is_ok().then_some(doc);
    let mut checks = gate_checks::evaluate(&gate_checks::Inputs {
        assignments: &assignments,
        overlay,
        charger_count,
        charger_ratio,
        skeletons: &[],
        payloads: &[],
        payloads_missing: 0,
        templates_undeclared: &[],
        models: &assigned,
        swap_stations: &[],
        labels_name_ports: true,
    });
    let declared: Vec<DeclaredPayload> = payloads
        .iter()
        .zip(1u128..)
        .map(|(p, n)| DeclaredPayload {
            id: Uuid::from_u128(n),
            name: p.id.clone(),
            handling: Some("standard_single".to_owned()),
            length_m: number(&p.length),
            width_m: number(&p.width),
            weight_kg: number(&p.weight),
            height_m: number(&p.height),
            cog_height_m: None,
            on_mismatch: None,
            is_read: false,
        })
        .collect();
    let envelopes: Vec<RobotEnvelope> = site
        .models
        .iter()
        .map(|m| RobotEnvelope {
            accepts: (!payloads.is_empty()).then(|| {
                payloads
                    .iter()
                    .zip(&declared)
                    .filter(|(p, _)| p.robots.contains(&m.robot))
                    .map(|(_, d)| d.id)
                    .collect()
            }),
            ..envelope(m, front_margin_m)
        })
        .collect();
    let envelopes = gate_geometry::loaded(envelopes, &declared);
    checks.extend(gate_geometry::evaluate(&gate_geometry::Inputs {
        overlay,
        robots: &envelopes,
        walls,
        sizes: &HashMap::new(),
    }));
    let checks = LAYOUT_CHECKS
        .iter()
        .filter_map(|key| checks.iter().find(|c| c.key == *key).cloned())
        .collect();
    Verdict {
        saved,
        route,
        checks,
    }
}

fn assigned(i: usize, m: &Model) -> AssignedModel {
    AssignedModel {
        id: model_stand_in(i).to_string(),
        name: m.name.clone(),
        kind: "amr".to_owned(),
        slots: 1,
        accepts: None,
        max_payload_kg: None,
        units: m.count,
        runtime_min: None,
        charge_time_min: None,
        path_deviation_mm: None,
        heading_deviation_deg: None,
        senses_payload: false,
        support_width_mm: None,
        deck_height_mm: None,
        body_cog_height_mm: None,
    }
}

/// The catalogue's AMR archetypes turn in place; a forklift archetype would
/// bring its own drive and radius. A front margin not given is the side
/// margin.
fn envelope(m: &Model, front_margin_m: Option<f64>) -> RobotEnvelope {
    let side = f64::from(DEFAULT_FIELD_SIDE_MARGIN_MM) / 1000.0;
    RobotEnvelope {
        name: m.name.clone().into(),
        width_m: Some(m.width),
        depth_m: Some(m.length),
        drive: Some("differential".to_owned()),
        turning_radius_m: None,
        curve_radius_floor_m: 0.05,
        kind: "amr".to_owned(),
        slot_rows: 1,
        slot_cols: 1,
        accepts: None,
        pio: BTreeSet::new(),
        side_margin_m: side,
        front_margin_m: front_margin_m.unwrap_or(side),
    }
}
