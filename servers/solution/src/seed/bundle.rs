//! A seed as what goes into Solution: master data by name, the overlay that
//! places it, the background and how its layers import, and where each robot
//! starts.
//!
//! Names are the keys. The loader finds a row by its name before making it,
//! so putting a seed in twice changes nothing, and it swaps each placement's
//! stand-in unit id for the row it found or made. A port's protocol is named
//! by what a standard protocol is (template and medium), since protocol ids
//! are the server's. See ADR-100.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use probe_fleet_interface::capability;
use serde::Serialize;
use serde_json::{Value, json};

use super::background::{Background, SEMANTICS};
use super::knowledge::{KnowledgePack, PackIssue, issue};
use super::layout::{PlacedKind, Site, number, top};
use super::net::{NodeRole, xy};
use super::orders::{Orders, exit_loads};
use super::overlay::{model_stand_in, stand_in};
use super::site::Handover;
use super::spec::SiteSpec;

/// The bundle format this build writes.
pub const BUNDLE_SCHEMA: u32 = 2;

/// Everything a seed puts in, by name.
#[derive(Debug, Serialize)]
pub struct Bundle {
    pub schema: u32,
    /// The spec's name; every row the seed makes starts with it.
    pub seed: String,
    pub solution: String,
    pub map: String,
    pub background: BackgroundFile,
    /// The overlay file; its placements carry stand-in unit ids.
    pub overlay: String,
    /// The payloads the solution declares, made before the robot models whose
    /// slots take them.
    pub payloads: Vec<Named>,
    pub robot_models: Vec<ModelRow>,
    pub robots: Vec<Robot>,
    pub equipment_types: Vec<Named>,
    pub equipment: Vec<Unit>,
    /// The solution's policy, every key written out. See
    /// [`SiteSpec::policy`](super::spec::SiteSpec::policy).
    pub policy: probe_fleet_interface::policy::PolicyDocument,
}

/// The background drawing and how the import wizard maps its layers.
#[derive(Debug, Serialize)]
pub struct BackgroundFile {
    pub file: String,
    pub layers: BTreeMap<&'static str, &'static str>,
    /// Metres per drawing unit.
    pub unit_scale: f64,
}

/// A row made from a request body as the REST API takes it.
#[derive(Debug, Serialize)]
pub struct Named {
    pub name: String,
    pub body: Value,
}

/// A robot model's row, and the payloads its slot takes by name: payload ids
/// are the server's, so the loader sets them into the slot once it has the rows.
#[derive(Debug, Serialize)]
pub struct ModelRow {
    pub name: String,
    /// The id the overlay's wait spots name the model by until the loader
    /// swaps in the id Solution gives it. See [`super::overlay::model_stand_in`].
    pub stand_in: String,
    pub body: Value,
    pub payloads: Vec<String>,
}

/// A robot: its serial, its model's name, and where it starts.
#[derive(Debug, Serialize)]
pub struct Robot {
    pub serial: String,
    pub model: String,
    /// The drive simulator's model it runs, when the spec names one; the loader
    /// writes it into the simulator's roster beside the id Solution gave the robot.
    pub sim_model: Option<String>,
    /// The wait spot it starts on.
    pub node: String,
    /// `[x, y, theta]`, metres and radians.
    pub pose: [f64; 3],
}

/// A unit of equipment and the overlay placement that stands it on the floor.
#[derive(Debug, Serialize)]
pub struct Unit {
    /// Its tag (`EL-CTR-01`). Unit names are unique only by a site's
    /// convention, so the loader finds a seed's unit by its tag and its type,
    /// whose name carries the seed's.
    pub name: String,
    /// What it is, in the pack's words, for the report.
    pub description: String,
    pub placement: String,
    /// The id the overlay holds until the unit is made.
    pub stand_in: String,
    pub equipment_type: String,
    pub ports: Vec<UnitPort>,
}

/// A port of a unit, with the standard protocol it runs.
#[derive(Debug, Serialize)]
pub struct UnitPort {
    pub id: String,
    /// `{template, medium}` of a standard protocol.
    pub protocol: ProtocolRef,
    /// mm from the contact node to the load surface.
    pub contact_offset: Value,
}

/// A standard protocol by what it is.
#[derive(Debug, Clone, Copy, Serialize)]
pub struct ProtocolRef {
    pub template: &'static str,
    pub medium: &'static str,
}

/// Rollers on both sides: one protocol whichever way the payload goes.
const CONVEYOR: ProtocolRef = ProtocolRef {
    template: "bidirectional",
    medium: "IR",
};
/// A lift sets down or lifts off: no signal, the robot's sensing is the evidence.
const LIFT: ProtocolRef = ProtocolRef {
    template: "custom",
    medium: "NONE",
};
const CHARGER: ProtocolRef = ProtocolRef {
    template: "charger",
    medium: "IR",
};

/// How far the site's robots' fields reach past the body the way they come in
/// to stand on a node, m: the spec's `field_front_margin`, `None` when it gives
/// none and the side margin stands for it. See ADR-105.
#[must_use]
pub fn field_front_margin(spec: &SiteSpec) -> Option<f64> {
    spec.values.get("field_front_margin").and_then(number)
}

/// The normal deceleration the site tunes its robots to stand on a node with,
/// m/s²: the spec's `stand_decel`, `None` when it gives none and each robot keeps
/// its hardware's. It bounds how far the fields of a robot slowing to stand reach
/// past its body, so it is chosen to keep that reach within
/// [`field_front_margin`]. See ADR-099 and ADR-105.
#[must_use]
pub fn stand_decel(spec: &SiteSpec) -> Option<f64> {
    spec.values.get("stand_decel").and_then(number)
}

/// The jerk the site tunes its empty robots to speed up and slow down under, m/s³:
/// the spec's `drive_jerk`, `None` when it gives none and each robot keeps its
/// hardware's. The robot's warning fields must be drawn for it, or the robot is held
/// to slower speeds than they were drawn for. See ADR-099.
#[must_use]
pub fn drive_jerk(spec: &SiteSpec) -> Option<f64> {
    spec.values.get("drive_jerk").and_then(number)
}

/// The bundle of a laid-out site. `name` is the spec's.
///
/// # Errors
/// A spec value the bundle reads is missing.
#[allow(
    clippy::too_many_lines,
    reason = "each kind of row is made once, in the order the loader puts them in"
)]
pub fn bundle(
    name: &str,
    spec: &SiteSpec,
    pack: &KnowledgePack,
    site: &Site,
    files: (&str, &str),
) -> Result<Bundle, Vec<PackIssue>> {
    let mut issues = Vec::new();
    let mut read = |key: &str| {
        let v = spec.values.get(key).and_then(number);
        if v.is_none() {
            issues.push(issue(
                format!("values.{key}"),
                "the bundle needs this value",
            ));
        }
        v.unwrap_or_default()
    };
    let path_deviation = read("path_deviation");
    let heading_deviation = read("heading_deviation");
    let support_width_ratio = read("support_width_ratio");
    let body_cog_height = read("body_cog_height");
    let front_margin = field_front_margin(spec);
    // Tuned axes only: the others stay the hardware's.
    let mut tuned = serde_json::Map::new();
    if let Some(decel) = stand_decel(spec) {
        tuned.insert("decel_mps2".into(), json!(decel));
    }
    if let Some(jerk) = drive_jerk(spec) {
        tuned.insert("jerk_mps3".into(), json!(jerk));
    }
    let drive_profile = serde_json::Value::Object(tuned);
    if !issues.is_empty() {
        return Err(issues);
    }

    // Payloads and robot models go by their pack id, with no seed in it: they
    // are the site's physical kinds, shared by every seed, and a model shared
    // by seeds names the same payloads in its slot whichever seed loaded last.
    let payload_name = |id: &str| id.to_owned();
    let mut payloads = Vec::new();
    for p in &spec.payloads {
        let mut measured = |key: &str, v| {
            let n = number(v);
            if n.is_none() {
                issues.push(issue(
                    format!("payload.{}.{key}", p.id),
                    "the bundle needs one number here",
                ));
            }
            n.unwrap_or_default()
        };
        let (weight, length, width, height) = (
            measured("weight", &p.weight),
            measured("length", &p.length),
            measured("width", &p.width),
            measured("height", &p.height),
        );
        payloads.push(Named {
            name: payload_name(&p.id),
            body: json!({
                "name": payload_name(&p.id),
                "weight_kg": weight,
                "length_mm": millimetres(length),
                "width_mm": millimetres(width),
                "height_mm": millimetres(height),
                "handling": "standard_single",
            }),
        });
    }
    if !issues.is_empty() {
        return Err(issues);
    }

    let robot_models: Vec<ModelRow> = site
        .models
        .iter()
        .enumerate()
        .map(|(i, m)| {
            let payload = pack
                .robots
                .get(&m.robot)
                .and_then(|r| r.values.get("payload"))
                .and_then(top);
            // Every model charges at an IR charger over its PIO; a conveyor
            // model trades its handshake over the same PIO. The robots run
            // Probe's robot server, so the fleet reaches them over conduit.
            let mut caps = vec![
                capability::CONDUIT,
                capability::NAVIGATION,
                capability::LOAD_HANDLING,
                capability::PAYLOAD_PRESENCE_DETECTION,
                capability::PIO_IR,
                capability::CHARGE_CONTACTOR,
            ];
            caps.sort_unstable();
            // The stance the tipping limit is worked out from: the track as a
            // share of the body's width, the deck at the ports it works, and the
            // empty body's centre of gravity.
            let deck = spec
                .fleet
                .iter()
                .find(|f| f.robot == m.robot)
                .and_then(|f| f.deck_height.as_ref())
                .and_then(number);
            ModelRow {
                stand_in: model_stand_in(i).to_string(),
                payloads: spec
                    .payloads
                    .iter()
                    .filter(|p| p.robots.contains(&m.robot))
                    .map(|p| payload_name(&p.id))
                    .collect(),
                name: m.robot.clone(),
                body: json!({
                    "name": m.robot,
                    "robot_kind": "amr",
                    "drive": "differential",
                    "capabilities": caps,
                    "width_mm": millimetres(m.width),
                    "depth_mm": millimetres(m.length),
                    "max_payload_kg": payload,
                    "payload_slots": {
                        "rows": 1, "cols": 1, "levels": 1,
                        "cells": [{ "id": "A1", "row": 0, "col": 0, "level": 0 }]
                    },
                    "path_deviation_mm": rounded(path_deviation),
                    "heading_deviation_deg": rounded(heading_deviation),
                    "support_width_mm": millimetres(m.width * support_width_ratio),
                    "deck_height_mm": deck.map(millimetres),
                    "body_cog_height_mm": millimetres(body_cog_height),
                    "field_front_margin_mm": front_margin.map(millimetres),
                    "drive_profile": drive_profile.clone(),
                }),
            }
        })
        .collect();

    let robots = starts(pack, spec, site);

    let mut types: BTreeMap<String, Named> = BTreeMap::new();
    let mut equipment = Vec::new();
    for (i, e) in site.equipment.iter().enumerate() {
        let [x0, y0, x1, y1] = e.rect;
        let (w, d) = (millimetres(x1 - x0), millimetres(y1 - y0));
        let (kind, base, protocol) = match e.kind {
            PlacedKind::Charger => ("Charger", "charger".to_owned(), CHARGER),
            PlacedKind::Process | PlacedKind::Stocker | PlacedKind::Exit => {
                let handover = spec
                    .equipment
                    .get(&e.archetype)
                    .map_or(Handover::Lift, |u| u.handover);
                let protocol = match handover {
                    Handover::Conveyor => CONVEYOR,
                    Handover::Lift => LIFT,
                };
                ("Workstation", e.archetype.clone(), protocol)
            }
        };
        let keys: Vec<String> = if e.kind == PlacedKind::Charger {
            vec!["C1".to_owned()]
        } else {
            (1..=e.ports.len()).map(|k| format!("P{k}")).collect()
        };
        let type_name = format!("{name}-{base}-{w}x{d}-{}", keys.len());
        types.entry(type_name.clone()).or_insert_with(|| {
            let mut body = json!({
                "name": type_name,
                "kind": kind,
                "width_mm": w,
                "depth_mm": d,
                "ports": {
                    "rows": 1, "cols": keys.len(), "levels": 1,
                    "cells": keys.iter().enumerate()
                        .map(|(c, k)| json!({ "id": k, "row": 0, "col": c, "level": 0 }))
                        .collect::<Vec<_>>()
                }
            });
            // Every model of the site charges at its chargers, each named by its
            // stand-in until the loader has its id.
            if e.kind == PlacedKind::Charger {
                let models: Vec<&str> = robot_models.iter().map(|m| m.stand_in.as_str()).collect();
                body["spec"] = json!({ "charge_models": models });
            }
            Named {
                name: type_name.clone(),
                body,
            }
        });
        equipment.push(Unit {
            name: e.id.clone(),
            description: e.name.clone(),
            placement: e.id.clone(),
            stand_in: stand_in(i).to_string(),
            equipment_type: type_name,
            ports: keys
                .iter()
                .map(|k| UnitPort {
                    id: k.clone(),
                    protocol,
                    contact_offset: json!({ "x": 0, "y": 0, "z": millimetres(e.transfer_height) }),
                })
                .collect(),
        });
    }
    Ok(Bundle {
        schema: BUNDLE_SCHEMA,
        seed: name.to_owned(),
        solution: name.to_owned(),
        map: name.to_owned(),
        background: BackgroundFile {
            file: files.1.to_owned(),
            layers: SEMANTICS
                .iter()
                .map(|(layer, s)| (*layer, semantic_word(*s)))
                .collect(),
            unit_scale: 1.0,
        },
        overlay: files.0.to_owned(),
        payloads,
        robot_models,
        robots,
        equipment_types: types.into_values().collect(),
        equipment,
        policy: spec.policy.clone(),
    })
}

/// The serial of the `n`th robot of model `robot`: its archetype's code and
/// the number (`RL-001`), the same in every seed. Seeds share the site's
/// robots, as a site's runs share its physical fleet, and a larger seed adds
/// robots to the ones a smaller one ran.
fn serial(pack: &KnowledgePack, robot: &str, n: usize) -> String {
    let code = pack.robots.get(robot).map_or(robot, |r| r.code.as_str());
    format!("{code}-{n:03}")
}

/// Every robot on a wait spot, facing the way it drove in: each model takes
/// the spots in its zones first, in the order the layout numbered them, then
/// any left.
fn starts(pack: &KnowledgePack, spec: &SiteSpec, site: &Site) -> Vec<Robot> {
    let waits: Vec<(String, [f64; 3])> = site
        .graph
        .nodes
        .iter()
        .filter_map(|(p, role)| match role {
            NodeRole::Wait(id) => {
                let [x, y] = xy(*p);
                let heading =
                    site.graph
                        .links
                        .keys()
                        .find(|(_, to)| to == p)
                        .map_or(0.0, |(from, _)| {
                            let f = xy(*from);
                            (y - f[1]).atan2(x - f[0])
                        });
                Some((id.clone(), [x, y, heading]))
            }
            _ => None,
        })
        .collect();
    let mut sorted = waits;
    sorted.sort_by(|a, b| a.0.cmp(&b.0));
    let bay_of_spot = |i: usize| site.wait_bays.get(&sorted[i].0).copied().unwrap_or(0);
    // One entry per robot, by model in order: the spots in the zones its model
    // works, in the bay the robot belongs to. Each takes the first free one; a
    // robot left without moves robots already seated along to others of their
    // own (an augmenting path), so as many robots as can start in their own
    // zone, where the fleet would send them to wait anyway, and the others keep
    // the spots they took. The rest take any spot left in their bay, then any.
    let mut bay_of_robot = Vec::new();
    let mut wanted: Vec<(usize, usize, Vec<usize>)> = Vec::new();
    for (mi, m) in site.models.iter().enumerate() {
        let in_zones: Vec<usize> = (0..sorted.len())
            .filter(|&i| {
                m.zones.is_empty()
                    || site
                        .strips
                        .iter()
                        .filter(|s| m.zones.contains(&s.id))
                        .any(|s| sorted[i].0.starts_with(&format!("{}-", s.code)))
            })
            .collect();
        let robot_bays = m
            .bays
            .iter()
            .enumerate()
            .flat_map(|(bay, &count)| std::iter::repeat_n(bay, count));
        for (k, bay) in robot_bays.enumerate() {
            let own = in_zones
                .iter()
                .copied()
                .filter(|&i| bay_of_spot(i) == bay)
                .collect();
            wanted.push((mi, k, own));
            bay_of_robot.push(bay);
        }
    }
    let mut spot_of: Vec<Option<usize>> = vec![None; wanted.len()];
    let mut robot_on: Vec<Option<usize>> = vec![None; sorted.len()];
    for (r, (_, _, own)) in wanted.iter().enumerate() {
        if let Some(&i) = own.iter().find(|&&i| robot_on[i].is_none()) {
            spot_of[r] = Some(i);
            robot_on[i] = Some(r);
        }
    }
    for r in 0..wanted.len() {
        if spot_of[r].is_none() {
            let mut seen = vec![false; sorted.len()];
            seat(r, &wanted, &mut seen, &mut spot_of, &mut robot_on);
        }
    }
    for same_bay in [true, false] {
        for (r, spot) in spot_of.iter_mut().enumerate() {
            if spot.is_none()
                && let Some(i) = (0..sorted.len()).find(|&i| {
                    robot_on[i].is_none() && (!same_bay || bay_of_spot(i) == bay_of_robot[r])
                })
            {
                *spot = Some(i);
                robot_on[i] = Some(r);
            }
        }
    }
    wanted
        .iter()
        .zip(&spot_of)
        .filter_map(|((mi, k, _), spot)| {
            let m = &site.models[*mi];
            let (node, pose) = &sorted[(*spot)?];
            Some(Robot {
                serial: serial(pack, &m.robot, k + 1),
                model: m.robot.clone(),
                sim_model: spec
                    .fleet
                    .iter()
                    .find(|f| f.robot == m.robot)
                    .and_then(|f| f.sim_model.clone()),
                node: node.clone(),
                pose: *pose,
            })
        })
        .collect()
}

/// Seats robot `r` on one of its own spots, moving a robot already seated to
/// another of its own where that frees one (an augmenting path). Returns
/// whether it found one.
fn seat(
    r: usize,
    wanted: &[(usize, usize, Vec<usize>)],
    seen: &mut [bool],
    spot_of: &mut [Option<usize>],
    robot_on: &mut [Option<usize>],
) -> bool {
    for &i in &wanted[r].2 {
        if seen[i] {
            continue;
        }
        seen[i] = true;
        if robot_on[i].is_none_or(|other| seat(other, wanted, seen, spot_of, robot_on)) {
            spot_of[r] = Some(i);
            robot_on[i] = Some(r);
            return true;
        }
    }
    false
}

#[allow(
    clippy::cast_possible_truncation,
    reason = "site lengths of a few hundred metres"
)]
fn millimetres(m: f64) -> i64 {
    (m * 1000.0).round() as i64
}

#[allow(
    clippy::cast_possible_truncation,
    reason = "deviation limits of a few hundred units"
)]
fn rounded(v: f64) -> i64 {
    v.round() as i64
}

const fn semantic_word(s: crate::cad::LayerSemantic) -> &'static str {
    match s {
        crate::cad::LayerSemantic::Structure => "structure",
        crate::cad::LayerSemantic::Excluded => "excluded",
        _ => "drawing",
    }
}

/// The report of a seed: what it rests on, what it holds, what the layout
/// and gate checks said, the orders it publishes, and what the generator
/// adjusted or could not do.
#[must_use]
pub fn report(
    name: &str,
    by_basis: &str,
    site: &Site,
    background: &Background,
    checks: &[(String, String)],
    orders: &Orders,
) -> String {
    let mut out = format!("# Reference seed `{name}`\n\n");
    let robots: usize = site.models.iter().map(|m| m.count).sum();
    let ports: usize = site.equipment.iter().map(|e| e.ports.len()).sum();
    #[allow(
        clippy::cast_precision_loss,
        reason = "a fleet of a few hundred robots"
    )]
    let per_robot = site.width * site.height / robots.max(1) as f64;
    let _ = write!(
        out,
        "- building {} × {} m · {per_robot:.0} m2 per robot\n- robots {robots}: {}\n- equipment {} · ports {ports} · chargers {} · wait spots {} · U-turns {}\n- nodes {} · links {} · shortest link {:.1} m\n- columns {} (left out {})\n",
        site.width,
        site.height,
        site.models
            .iter()
            .map(|m| format!("{} {}", m.robot, m.count))
            .collect::<Vec<_>>()
            .join(" · "),
        site.equipment
            .iter()
            .filter(|e| e.kind != PlacedKind::Charger)
            .count(),
        site.chargers,
        site.waits,
        site.uturns,
        site.graph.nodes.len(),
        site.graph.links.len(),
        site.min_link,
        background.columns,
        background.columns_left_out,
    );
    if site.bays > 1 {
        let per_bay: Vec<String> = (0..site.bays)
            .map(|bay| {
                site.models
                    .iter()
                    .map(|m| m.bays[bay])
                    .sum::<usize>()
                    .to_string()
            })
            .collect();
        let _ = writeln!(
            out,
            "- bays {} every {} m: robots {}",
            site.bays,
            site.pitch,
            per_bay.join(" · ")
        );
    }
    if let Some(port) = site.exit_port {
        let loads = exit_loads(site, &orders.rules, port.time);
        if let Some(busiest) = loads
            .iter()
            .max_by(|a, b| a.utilization.total_cmp(&b.utilization))
        {
            let _ = writeln!(
                out,
                "- exits {}: the busiest, {}, takes {:.1} an hour, its port held {:.0} % of the time (at most {:.0} %)",
                loads.len(),
                busiest.exit,
                busiest.per_hour,
                busiest.utilization * 100.0,
                port.utilization * 100.0
            );
        }
    }
    out.push_str("\n## What the values rest on\n\n");
    out.push_str(by_basis);
    out.push_str("\n## Layout checks in this process\n\n");
    for (key, status) in checks {
        let _ = writeln!(out, "- {key}: {status}");
    }
    out.push_str("\n## Orders\n\n");
    let _ = writeln!(out, "- rules {}", orders.rules.len());
    for load in &orders.loads {
        let _ = writeln!(
            out,
            "- {}: {} robots · {} rules · every {} s",
            load.robot, load.robots, load.rules, load.period_secs
        );
    }
    out.push_str("\n## Adjusted\n\n");
    for note in &site.notes {
        let _ = writeln!(out, "- {note}");
    }
    out.push_str("\n## Could not\n\n");
    if site.warnings.is_empty() && orders.left_out.is_empty() {
        out.push_str("- nothing\n");
    }
    for warning in site.warnings.iter().chain(&orders.left_out) {
        let _ = writeln!(out, "- {warning}");
    }
    out
}
