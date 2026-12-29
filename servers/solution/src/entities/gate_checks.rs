//! Promotion gate: the checks the server can judge from what a solution
//! already holds.
//!
//! Every function here is pure over the **enriched** overlay (the stored copy has
//! its unit ports' facts stripped, so reading it would treat a switched-off port as
//! live), the roster, and a few counts the caller reads from the database. A check
//! with nothing to judge records `skipped` with the reason, never `passed`.
//! See ADR-075.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use probe_fleet_interface::policy::{OnMismatch, PolicyDocument};
use probe_world::nurbs::{DEFAULT_POLYLINE_TOLERANCE_M, Nurbs};
use probe_world::{LinkDrive, OrientationType, PinnedProtocol, node_constraint};
use serde_json::{Value, json};
use uuid::Uuid;

use super::gate_catalog::{self as cat, CheckResult, detail_codes as code};
use super::gate_doors::runs_door;
use super::overlays::port_enabled;
use crate::message_codes::{Item, Message, listed};

/// What the field checks read. `overlay` is `None` when there is no saved
/// overlay or it failed structural validation — the layout checks say so, and
/// everything that reads the layout records `skipped`.
pub(crate) struct Inputs<'a> {
    pub assignments: &'a Value,
    pub overlay: Option<&'a Value>,
    /// Enabled charger placements in the overlay (a `Charger`-kind unit, or a
    /// generic placement of that type).
    pub charger_count: usize,
    /// Chargers required per assigned robot (`gate.charger_ratio`).
    pub charger_ratio: f64,
    /// The declared job templates: `(name, mission_skeleton)`.
    pub skeletons: &'a [(String, Value)],
    /// The declared payload types (`solutions.payload_ids`) that exist.
    pub payloads: &'a [DeclaredPayload],
    /// Declared payload ids that no longer resolve to a row.
    pub payloads_missing: usize,
    /// The names of the declared job templates whose orders carry a payload type
    /// that is not declared.
    pub templates_undeclared: &'a [String],
    /// The roster's models — how each one carries, and its battery cycle.
    pub models: &'a [AssignedModel],
    /// Enabled swap-station placements in the overlay.
    pub swap_stations: &'a [SwapStation],
    /// Whether an order may name a port by its label: the site's
    /// `order_targets` option is not `id`.
    pub labels_name_ports: bool,
}

/// One declared payload type, in metres (`payloads` row).
#[derive(Debug, Clone)]
pub(crate) struct DeclaredPayload {
    pub id: Uuid,
    pub name: String,
    /// `HandlingKind` code (`standard_single` · `standard_stacked` ·
    /// `fork_stacked`); `None` = not entered.
    pub handling: Option<String>,
    pub length_m: Option<f64>,
    pub width_m: Option<f64>,
    /// `None` = not entered.
    pub weight_kg: Option<f64>,
    pub height_m: Option<f64>,
    /// Centre of gravity above the payload's base; `None` = half its height.
    pub cog_height_m: Option<f64>,
    /// What becomes of one that is not its order's; `None` = by the policy.
    pub on_mismatch: Option<OnMismatch>,
    /// Whether the fleet reads its identifier: it is tracked by instance, with a way to read
    /// it.
    pub is_read: bool,
}

/// One assigned robot model's handling facts and battery cycle.
#[derive(Debug, Clone)]
pub(crate) struct AssignedModel {
    /// The model's id as a wait node's or wait zone's `wait_models` names it.
    pub id: String,
    pub name: String,
    /// `robot_kind` (`forklift` carries pallets on its forks).
    pub kind: String,
    /// Enabled `payload_slots` cells — zero = carries nothing on board.
    pub slots: usize,
    /// The payload types its slots take between them; `None` = any.
    pub accepts: Option<BTreeSet<Uuid>>,
    /// Its rated payload, kg; `None` = not entered.
    pub max_payload_kg: Option<f64>,
    /// Assigned units of this model.
    pub units: usize,
    /// Working minutes on a full battery; `None` = not entered.
    pub runtime_min: Option<i32>,
    /// Minutes to fill an empty battery; `None` = not entered.
    pub charge_time_min: Option<i32>,
    /// Path deviation limit, mm; `None` = not entered.
    pub path_deviation_mm: Option<i32>,
    /// Heading deviation limit, degrees; `None` = not entered.
    pub heading_deviation_deg: Option<i32>,
    /// Whether an assigned unit of this model declares
    /// `payload_presence_detection` — its own override, else the model's list,
    /// as the fleet reads it.
    pub senses_payload: bool,
    /// What the robot and its load stand on sideways, mm; `None` = not
    /// entered. Tipping over sideways needs all three.
    pub support_width_mm: Option<i32>,
    pub deck_height_mm: Option<i32>,
    pub body_cog_height_mm: Option<i32>,
}

/// One enabled battery swap station in the overlay.
#[derive(Debug, Clone)]
pub(crate) struct SwapStation {
    pub name: Item,
    /// `spare_batteries` of its type spec (a unit's `properties` may override);
    /// `None` = not entered, or a generic placement with no type yet.
    pub spares: Option<u32>,
}

pub(crate) const FORKLIFT: &str = "forklift";
pub(crate) const FORK_STACKED: &str = "fork_stacked";

/// Why a check that reads the layout records `skipped` without one.
pub(crate) fn overlay_unchecked() -> Message {
    Message::new(
        code::OVERLAY_UNCHECKED,
        json!({}),
        "the overlay has to pass its structure check first",
    )
}

/// The field checks, in no particular order; the caller sorts by catalogue.
pub(crate) fn evaluate(inputs: &Inputs<'_>) -> Vec<CheckResult> {
    let robots = robot_count(inputs.assignments);
    let mut out = vec![
        robots_assigned(robots),
        payload_handling_covered(
            inputs.payloads,
            inputs.payloads_missing,
            inputs.templates_undeclared,
            inputs.models,
        ),
        payload_weight_set(inputs.payloads),
        payload_tipping_computable(inputs.payloads),
        model_tipping_computable(inputs.payloads, inputs.models),
        job_templates_have_steps(inputs.skeletons),
        deviation_limits_set(inputs.models),
    ];
    match inputs.overlay.and_then(Value::as_object) {
        None => {
            for key in [
                cat::ROBOTS_FIT_NODES,
                cat::CHARGERS_ENOUGH,
                cat::CHARGERS_TAKE_MODELS,
                cat::BATTERY_SWAP_ENOUGH,
                cat::LINKS_UNIQUE,
                cat::LINK_SPEED_POSITIVE,
                cat::LINKS_NOT_CROSSING,
                cat::PORT_REACHABLE,
                cat::DOCK_SHAPE,
                cat::WAIT_NODES_ENOUGH,
                cat::RF_PORT_HAS_PROTOCOL,
                cat::SIGNAL_LESS_PORT_EVIDENCE,
                cat::PORTS_TOLD_APART,
                cat::INSTRUCTION_TARGETS_RESOLVE,
            ] {
                out.push(CheckResult::skipped_as(key, overlay_unchecked()));
            }
        }
        Some(obj) => {
            let layout = Layout::read(obj);
            out.push(robots_fit_nodes(robots, layout.nodes.len()));
            out.push(chargers_enough(
                robots,
                inputs.charger_count,
                inputs.charger_ratio,
            ));
            out.push(chargers_take_models(obj, inputs.models));
            out.push(battery_swap_enough(inputs.models, inputs.swap_stations));
            out.push(links_unique(&layout));
            out.push(link_speed_positive(&layout));
            out.push(links_not_crossing(&layout));
            out.push(port_reachable(&layout));
            out.push(dock_shape(&layout));
            out.push(wait_nodes_enough(&layout, robots, inputs.models));
            out.push(rf_port_has_protocol(&layout));
            out.push(signal_less_port_evidence(&layout, inputs.models));
            out.push(ports_told_apart(&layout));
            out.push(instruction_targets_resolve(
                &layout,
                inputs.skeletons,
                inputs.labels_name_ports,
            ));
        }
    }
    out
}

/// The solution's policy read as the fleet takes it over: a value outside its
/// key's vocabulary or range fails [`cat::POLICY_VALID`], as the fleet would
/// refuse the hand-over; keys no option has fail [`cat::POLICY_KEYS_KNOWN`],
/// which only advises, as the fleet takes the policy and acts on none of them.
/// A policy saved since Solution checks on saving has neither; one saved before
/// may.
pub(crate) fn policy_checks(policy: Option<&Value>) -> [CheckResult; 2] {
    let Some(policy) = policy else {
        return [
            CheckResult::passed(cat::POLICY_VALID),
            CheckResult::passed(cat::POLICY_KEYS_KNOWN),
        ];
    };
    match PolicyDocument::from_value_lenient(policy) {
        Err(e) => {
            let reason = e.to_string();
            [
                CheckResult::failed_with_code(
                    cat::POLICY_VALID,
                    code::POLICY_INVALID,
                    json!({ "reason": reason }),
                    format!("the fleet refuses this policy: {reason}"),
                ),
                CheckResult::skipped_with_code(
                    cat::POLICY_KEYS_KNOWN,
                    code::POLICY_UNREAD,
                    json!({}),
                    "the policy does not read",
                ),
            ]
        }
        Ok((_, unknown)) if unknown.is_empty() => [
            CheckResult::passed(cat::POLICY_VALID),
            CheckResult::passed(cat::POLICY_KEYS_KNOWN),
        ],
        Ok((_, unknown)) => {
            let keys = listed(&unknown);
            [
                CheckResult::passed(cat::POLICY_VALID),
                CheckResult::failed_with_code(
                    cat::POLICY_KEYS_KNOWN,
                    code::POLICY_UNKNOWN_KEYS,
                    json!({ "keys": keys.value }),
                    format!("keys no fleet option has, left unread: {}", keys.text),
                ),
            ]
        }
    }
}

/// Where the policy, or a declared payload type above it, has a payload that is not its
/// order's put away, the site needs a port for that: one the policy names by its id, switched
/// on, whose protocol takes payloads from a robot (`protocols` are the bodies this promotion
/// pins; a rollback pins none, and the way of its ports is not judged). Only a type whose
/// identifier is read counts, as no other is ever found to be another payload. Advisory, as
/// the robot waits with the payload where the fleet cannot send it there.
pub(crate) fn put_away_check(
    policy: Option<&Value>,
    payloads: &[DeclaredPayload],
    overlay: Option<&Value>,
    protocols: &[PinnedProtocol],
) -> CheckResult {
    const KEY: &str = cat::PUT_AWAY_PORT_USABLE;
    let read = policy.map_or_else(
        || Ok(PolicyDocument::default()),
        |policy| PolicyDocument::from_value_lenient(policy).map(|(read, _)| read),
    );
    let Ok(PolicyDocument { payload_hold, .. }) = read else {
        return CheckResult::skipped_with_code(
            KEY,
            code::POLICY_UNREAD,
            json!({}),
            "the policy does not read",
        );
    };
    let read = payloads.iter().filter(|payload| payload.is_read);
    let by_type = read.map(|payload| payload.on_mismatch);
    let mut says = by_type.map(|of_type| of_type.unwrap_or(payload_hold.on_mismatch));
    if !says.any(|says| says == OnMismatch::PutAway) {
        return CheckResult::skipped_with_code(
            KEY,
            code::NOTHING_PUT_AWAY,
            json!({}),
            "no declared payload type whose identifier is read is put away",
        );
    }
    let Some(port) = payload_hold.put_away_at else {
        return CheckResult::failed_with_code(
            KEY,
            code::PUT_AWAY_PORT_UNNAMED,
            json!({}),
            "a payload that is not its order's is to be put away, and the policy names no port \
             (payload_hold.put_away_at): its robot waits with it",
        );
    };
    let Some(design) = overlay.and_then(Value::as_object) else {
        return CheckResult::skipped_as(KEY, overlay_unchecked());
    };
    let layout = Layout::read(design);
    let mut ports = layout.ports.iter();
    let Some(found) = ports.find(|p| p.get("id").and_then(Value::as_str) == Some(&port)) else {
        return CheckResult::failed_with_code(
            KEY,
            code::PUT_AWAY_PORT_ABSENT,
            json!({ "port": port }),
            format!(
                "the port payloads are put away at (payload_hold.put_away_at), {port}, is no \
                 port of the layout that is switched on: the robot waits with the payload"
            ),
        );
    };
    if takes_payloads(&layout, found, protocols) {
        return CheckResult::passed(KEY);
    }
    CheckResult::failed_with_code(
        KEY,
        code::PUT_AWAY_PORT_TAKES_NONE,
        json!({ "port": port }),
        format!(
            "no robot can put a payload down at {port}, the port payloads are put away at \
             (payload_hold.put_away_at): the robot waits with the payload"
        ),
    )
}

/// Whether a robot can put a payload down at `port`, as the fleet judges a drop: it may stand
/// at the contact node, which no `safety` zone holds, and the protocol the port has it run
/// moves payloads to the equipment. A protocol that does not say its way refuses nothing, and
/// a door's hands nothing over.
fn takes_payloads(layout: &Layout<'_>, port: &Value, protocols: &[PinnedProtocol]) -> bool {
    let node = port.get("node_id").and_then(Value::as_str);
    let stands = node.is_some_and(|node| {
        let safe = |at: [f64; 2]| !layout.safety_zones.iter().any(|ring| inside(at, ring));
        layout.nodes.get(node).is_some_and(|at| at.is_none_or(safe))
            && !layout.no_stand.contains(node)
    });
    let runs = port.get("direct_comm");
    let protocol = runs.and_then(|runs| runs.get("protocol_id")?.as_str());
    let body = protocols.iter().find(|p| Some(p.id.as_str()) == protocol);
    let is_door = body.map_or_else(|| runs_door(port), |p| p.body.passes_door());
    let by = runs.and_then(|runs| runs.get("executor")?.as_str());
    let by_robot = body.filter(|_| by.is_none_or(|by| by == "robot"));
    stands && !is_door && by_robot.is_none_or(|p| p.body.payload_ways().allows(false))
}

/// Assigned units across every roster row (`{ model_id, instances: [...] }`).
fn robot_count(assignments: &Value) -> usize {
    assignments.as_array().map_or(0, |rows| {
        rows.iter()
            .filter_map(|row| row.get("instances").and_then(Value::as_array))
            .map(Vec::len)
            .sum()
    })
}

fn robots_assigned(robots: usize) -> CheckResult {
    if robots == 0 {
        CheckResult::failed_with_code(
            cat::ROBOTS_ASSIGNED,
            code::NO_ROBOTS,
            json!({}),
            "no robot is assigned — assign at least one on the robots tab to go live",
        )
    } else {
        CheckResult::passed(cat::ROBOTS_ASSIGNED)
    }
}

fn robots_fit_nodes(robots: usize, enabled_nodes: usize) -> CheckResult {
    if robots > enabled_nodes {
        CheckResult::failed_with_code(
            cat::ROBOTS_FIT_NODES,
            code::TOO_FEW_NODES,
            json!({ "robots": robots, "nodes": enabled_nodes }),
            format!(
                "{robots} assigned robot(s) > {enabled_nodes} enabled node(s) — every robot needs \
                 a node to stand on"
            ),
        )
    } else {
        CheckResult::passed(cat::ROBOTS_FIT_NODES)
    }
}

/// About 70% of the robots stay at work, so the chargers must take the other
/// 30% at once: `ceil(ratio × robots)`, with the ratio from the
/// `gate.charger_ratio` setting.
fn chargers_enough(robots: usize, chargers: usize, ratio: f64) -> CheckResult {
    // RATIONALE: robots is a roster count (tens, not 2^53) — the conversion is exact.
    #[allow(clippy::cast_precision_loss)]
    let need = (ratio * robots as f64).ceil();
    // RATIONALE: `need` is non-negative and bounded by the roster; the cast is total.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let need = need.max(0.0) as usize;
    if chargers < need {
        // RATIONALE: display only — a whole-percent rounding of a 0..=1 ratio.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let percent = (ratio * 100.0).round() as u32;
        CheckResult::failed_with_code(
            cat::CHARGERS_ENOUGH,
            code::TOO_FEW_CHARGERS,
            json!({ "chargers": chargers, "need": need, "robots": robots, "percent": percent }),
            format!(
                "{chargers} charger(s) < {need} needed ({robots} robot(s) × {percent}%) — the \
                 ratio is the setting `gate.charger_ratio`"
            ),
        )
    } else {
        CheckResult::passed(cat::CHARGERS_ENOUGH)
    }
}

/// Every assigned model that drives must have a charger that takes it: an
/// enabled charger placement whose type lists the model, or lists none. The
/// fleet sends a robot to no other. A solution with no charger placed is not
/// asked, as it may swap batteries.
fn chargers_take_models(
    obj: &serde_json::Map<String, Value>,
    models: &[AssignedModel],
) -> CheckResult {
    let chargers: Vec<Option<&Vec<Value>>> = items(obj, "equipments")
        .iter()
        .filter(|e| is_enabled(e))
        .filter(|e| {
            e.get("equipment_type")
                .and_then(Value::as_str)
                .is_some_and(|kind| kind.eq_ignore_ascii_case("charger"))
        })
        .map(|e| {
            e.get(super::equipment_types::CHARGE_MODELS)
                .and_then(Value::as_array)
        })
        .collect();
    if chargers.is_empty() {
        return CheckResult::skipped_with_code(
            cat::CHARGERS_TAKE_MODELS,
            code::NO_CHARGER_PLACED,
            json!({}),
            "no charger is placed",
        );
    }
    let without: Vec<&str> = models
        .iter()
        .filter(|m| {
            m.units > 0
                && super::robot_models::family_of(&m.kind)
                    != super::robot_models::RobotFamily::Fixed
        })
        .filter(|m| {
            !chargers.iter().any(|listed| {
                let named =
                    |id: &Value| id.as_str().is_some_and(|id| id.eq_ignore_ascii_case(&m.id));
                listed.is_none_or(|ids| ids.iter().any(named))
            })
        })
        .map(|m| m.name.as_str())
        .collect();
    if without.is_empty() {
        return CheckResult::passed(cat::CHARGERS_TAKE_MODELS);
    }
    let names = listed(&without);
    CheckResult::failed_with_code(
        cat::CHARGERS_TAKE_MODELS,
        code::MODELS_WITHOUT_CHARGER,
        json!({ "count": without.len(), "names": names.value }),
        format!(
            "{} robot model(s) no placed charger takes: {} — add them to the robot models a \
             charger type charges, in the equipment type master data",
            without.len(),
            names.text
        ),
    )
}

/// Every assigned model that drives must say how far its robots may stray from
/// a leg before they stop: the robot has nothing to watch its drive against
/// otherwise. Fixed kinds (arms) do not drive and are not asked.
fn deviation_limits_set(models: &[AssignedModel]) -> CheckResult {
    let driving: Vec<&AssignedModel> = models
        .iter()
        .filter(|m| {
            m.units > 0
                && super::robot_models::family_of(&m.kind)
                    != super::robot_models::RobotFamily::Fixed
        })
        .collect();
    if driving.is_empty() {
        return CheckResult::skipped_with_code(
            cat::DEVIATION_LIMITS_SET,
            code::NO_DRIVING_MODEL,
            json!({}),
            "no robot model that drives is assigned",
        );
    }
    let missing: Vec<&str> = driving
        .iter()
        .filter(|m| m.path_deviation_mm.is_none() || m.heading_deviation_deg.is_none())
        .map(|m| m.name.as_str())
        .collect();
    if missing.is_empty() {
        CheckResult::passed(cat::DEVIATION_LIMITS_SET)
    } else {
        let names = listed(&missing);
        CheckResult::failed_with_code(
            cat::DEVIATION_LIMITS_SET,
            code::DEVIATION_LIMITS_MISSING,
            json!({ "count": missing.len(), "names": names.value }),
            format!(
                "{} robot model(s) without deviation limits: {} — enter the path deviation \
                 distance and heading error in the robot model master data",
                missing.len(),
                names.text
            ),
        )
    }
}

/// The enabled route graph plus the ports on it, read once so the field and
/// geometry checks judge the same graph.
pub(crate) struct Layout<'a> {
    /// Enabled node id → position `[x, y]` (absent when not numeric).
    pub nodes: HashMap<&'a str, Option<[f64; 2]>>,
    /// Enabled links whose endpoints are enabled nodes.
    pub links: Vec<Link<'a>>,
    /// Enabled ports of equipment that is switched on: the fleet works no other.
    pub ports: Vec<&'a Value>,
    /// Enabled nodes flagged `service_point` (parking · maintenance spot).
    pub service_points: Vec<&'a str>,
    /// Enabled nodes inside a dock (the `dock` constraint).
    pub docks: HashSet<&'a str>,
    /// Enabled nodes a robot may not turn on (the `no-rotation` constraint).
    pub no_rotation: HashSet<&'a str>,
    /// Enabled nodes no move other than a charge may end on (the `no-stop` and
    /// `charging-only` constraints).
    pub no_stand: HashSet<&'a str>,
    /// Enabled nodes no robot stands on at all (the `no-stop` constraint).
    pub no_stop: HashSet<&'a str>,
    /// Polygons of enabled `wait` zones.
    pub wait_zones: Vec<Vec<[f64; 2]>>,
    /// The `wait_models` of each of [`wait_zones`](Self::wait_zones), in the
    /// same order; empty = every model.
    pub wait_zone_models: Vec<Vec<&'a str>>,
    /// Enabled node id → its own `wait_models`, for the nodes that list any.
    pub node_wait_models: HashMap<&'a str, Vec<&'a str>>,
    /// Polygons of enabled `restricted` and `safety` zones: routes keep out of
    /// them and no robot is left waiting inside.
    pub keep_out_zones: Vec<Vec<[f64; 2]>>,
    /// Polygons of the enabled `safety` zones alone: no move ends inside one.
    pub safety_zones: Vec<Vec<[f64; 2]>>,
    /// The whole overlay, switched-off items included: the fleet reads a step's
    /// target against every node and port it was given, then asks whether the
    /// one it names is on.
    design: &'a serde_json::Map<String, Value>,
}

pub(crate) struct Link<'a> {
    pub id: &'a str,
    pub from: &'a str,
    pub to: &'a str,
    pub speed_limit: Option<f64>,
    /// The lane width someone measured on the link card, in metres.
    pub width: Option<f64>,
    /// How a robot drives the link; `None` = the defaults. A drive the world
    /// could not read is refused on save, so it reads as `None` only if absent.
    pub drive: Option<LinkDrive>,
    /// Whether either end is the contact node of a dock drawn as one: marked,
    /// a dead end, driven in and out precisely with one heading (see
    /// [`dock_defect`]). The geometry checks excuse such a link, so a `dock`
    /// mark alone on a node robots drive through must not count.
    pub touches_dock: bool,
    /// The link's curve (ADR-096); `None` = straight. A curve the kernel refuses
    /// never gets here: the overlay fails structural validation first and the
    /// checks that read links are skipped.
    pub curve: Option<Nurbs>,
}

impl Link<'_> {
    /// The link as a robot drives it, from `a` (its `from` node) to `b` (its `to`
    /// node): the two nodes, or its curve's polyline.
    pub fn points(&self, a: [f64; 2], b: [f64; 2]) -> Vec<[f64; 2]> {
        self.curve.as_ref().map_or_else(
            || vec![a, b],
            |curve| {
                curve
                    .polyline(DEFAULT_POLYLINE_TOLERANCE_M)
                    .iter()
                    .map(|s| [s.x, s.y])
                    .collect()
            },
        )
    }
}

impl<'a> Layout<'a> {
    pub(crate) fn read(obj: &'a serde_json::Map<String, Value>) -> Self {
        let marked = |mark: &str| -> HashSet<&'a str> {
            items(obj, "nodes")
                .iter()
                .filter(|n| is_enabled(n))
                .filter(|n| {
                    n.get("constraints")
                        .and_then(Value::as_array)
                        .is_some_and(|c| c.iter().any(|c| c.as_str() == Some(mark)))
                })
                .filter_map(|n| n.get("id").and_then(Value::as_str))
                .collect()
        };
        let docks = marked(node_constraint::DOCK);
        let no_rotation = marked(node_constraint::NO_ROTATION);
        let no_stop = marked(node_constraint::NO_STOP);
        let mut no_stand = no_stop.clone();
        no_stand.extend(marked(node_constraint::CHARGING_ONLY));
        let nodes: HashMap<&str, Option<[f64; 2]>> = items(obj, "nodes")
            .iter()
            .filter(|n| is_enabled(n))
            .filter_map(|n| {
                let id = n.get("id").and_then(Value::as_str)?;
                let pos = n
                    .get("position")
                    .and_then(|p| Some([p.get("x")?.as_f64()?, p.get("y")?.as_f64()?]));
                Some((id, pos))
            })
            .collect();
        let links = links_of(obj, &nodes);
        let ports = ports_in_use(obj);
        let service_points = items(obj, "nodes")
            .iter()
            .filter(|n| is_enabled(n))
            .filter(|n| n.get("service_point").and_then(Value::as_bool) == Some(true))
            .filter_map(|n| n.get("id").and_then(Value::as_str))
            .collect();
        let rings = |taxonomies: &[&str]| -> Vec<Vec<[f64; 2]>> {
            items(obj, "zones")
                .iter()
                .filter(|z| is_enabled(z))
                .filter(|z| {
                    z.get("taxonomy")
                        .and_then(Value::as_str)
                        .is_some_and(|t| taxonomies.contains(&t))
                })
                .filter_map(|z| z.get("polygon").and_then(Value::as_array))
                .map(|ring| {
                    ring.iter()
                        .filter_map(|p| Some([p.get(0)?.as_f64()?, p.get(1)?.as_f64()?]))
                        .collect()
                })
                .collect()
        };
        let wait_zones = rings(&["wait"]);
        let wait_zone_models = items(obj, "zones")
            .iter()
            .filter(|z| is_enabled(z))
            .filter(|z| z.get("taxonomy").and_then(Value::as_str) == Some("wait"))
            .filter(|z| z.get("polygon").and_then(Value::as_array).is_some())
            .map(|z| model_ids(z))
            .collect();
        let node_wait_models = items(obj, "nodes")
            .iter()
            .filter(|n| is_enabled(n))
            .filter_map(|n| Some((n.get("id").and_then(Value::as_str)?, model_ids(n))))
            .filter(|(_, models)| !models.is_empty())
            .collect();
        let keep_out_zones = rings(&["restricted", "safety"]);
        let safety_zones = rings(&["safety"]);
        let mut layout = Self {
            nodes,
            links,
            ports,
            service_points,
            docks,
            no_rotation,
            no_stand,
            no_stop,
            wait_zones,
            wait_zone_models,
            node_wait_models,
            keep_out_zones,
            safety_zones,
            design: obj,
        };
        let drawn: HashSet<&str> = layout
            .docks
            .iter()
            .copied()
            .filter(|contact| dock_defect(&layout, contact).is_none())
            .collect();
        for link in &mut layout.links {
            link.touches_dock = drawn.contains(link.from) || drawn.contains(link.to);
        }
        layout
    }
}

/// The enabled ports, less those of equipment that is switched off.
fn ports_in_use(obj: &serde_json::Map<String, Value>) -> Vec<&Value> {
    let off: HashSet<&str> = items(obj, "equipments")
        .iter()
        .filter(|e| !is_enabled(e))
        .filter_map(|e| e.get("id").and_then(Value::as_str))
        .collect();
    let on = |port: &&Value| {
        let unit = port.get("equip_id").and_then(Value::as_str);
        port_enabled(port) && unit.is_none_or(|unit| !off.contains(unit))
    };
    items(obj, "ports").iter().filter(on).collect()
}

/// The enabled links between enabled nodes.
fn links_of<'a>(
    obj: &'a serde_json::Map<String, Value>,
    nodes: &HashMap<&str, Option<[f64; 2]>>,
) -> Vec<Link<'a>> {
    items(obj, "links")
        .iter()
        .filter(|l| is_enabled(l))
        .filter_map(|l| {
            let from = l.get("from").and_then(Value::as_str)?;
            let to = l.get("to").and_then(Value::as_str)?;
            if !nodes.contains_key(from) || !nodes.contains_key(to) {
                return None;
            }
            Some(Link {
                id: l.get("id").and_then(Value::as_str).unwrap_or("?"),
                from,
                to,
                speed_limit: l.get("speed_limit").and_then(Value::as_f64),
                width: l.get("width").and_then(Value::as_f64),
                drive: l
                    .get("drive")
                    .and_then(|d| serde_json::from_value(d.clone()).ok()),
                touches_dock: false,
                curve: l
                    .get("trajectory")
                    .and_then(|t| serde_json::from_value::<Nurbs>(t.clone()).ok())
                    .filter(|c| c.validate().is_ok()),
            })
        })
        .collect()
}

/// `key` as a slice; a missing or non-array member reads as empty.
fn items<'a>(obj: &'a serde_json::Map<String, Value>, key: &str) -> &'a [Value] {
    obj.get(key)
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice)
}

fn is_enabled(item: &Value) -> bool {
    item.get("enabled").and_then(Value::as_bool).unwrap_or(true)
}

fn port_name(port: &Value) -> String {
    port.get("label")
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
        .or_else(|| port.get("id").and_then(Value::as_str))
        .unwrap_or("?")
        .to_owned()
}

/// Steady-state spare batteries: every robot keeps `charge_time / runtime`
/// batteries on the charger for each one it carries, so the stations must hold
/// `⌈Σ units × charge_time ÷ runtime⌉` spares.
///
/// No station means a charging solution, and `chargers_enough` speaks for it.
/// A model without both times, or a station without a spare count, makes the
/// check `skipped` rather than guessed.
fn battery_swap_enough(models: &[AssignedModel], stations: &[SwapStation]) -> CheckResult {
    if stations.is_empty() {
        return CheckResult::skipped_with_code(
            cat::BATTERY_SWAP_ENOUGH,
            code::NO_SWAP_STATION,
            json!({}),
            "no battery swap station is placed — for a charging solution the charger check \
             stands for this one",
        );
    }
    let no_cycle: Vec<&str> = models
        .iter()
        .filter(|m| m.units > 0 && (m.runtime_min.is_none() || m.charge_time_min.is_none()))
        .map(|m| m.name.as_str())
        .collect();
    if !no_cycle.is_empty() {
        let names = listed(&no_cycle);
        return CheckResult::skipped_with_code(
            cat::BATTERY_SWAP_ENOUGH,
            code::MODEL_CYCLE_MISSING,
            json!({ "count": no_cycle.len(), "names": names.value }),
            format!(
                "{} robot model(s) without working and charging times: {} — enter the working \
                 time on a full battery and the charging time in the robot model master data",
                no_cycle.len(),
                names.text
            ),
        );
    }
    let no_spares: Vec<Item> = stations
        .iter()
        .filter(|s| s.spares.is_none())
        .map(|s| s.name.clone())
        .collect();
    if !no_spares.is_empty() {
        let names = listed(&no_spares);
        return CheckResult::skipped_with_code(
            cat::BATTERY_SWAP_ENOUGH,
            code::STATION_SPARES_MISSING,
            json!({ "count": no_spares.len(), "names": names.value }),
            format!(
                "{} swap station(s) without a spare battery count: {} — enter it in the \
                 equipment type's specification",
                no_spares.len(),
                names.text
            ),
        );
    }
    let charging: f64 = models
        .iter()
        .filter(|m| m.units > 0)
        .map(|m| {
            // Both present — checked above; the fallbacks keep the arithmetic total.
            let runtime = f64::from(m.runtime_min.unwrap_or(1).max(1));
            let charge = f64::from(m.charge_time_min.unwrap_or(0));
            f64::from(u32::try_from(m.units).unwrap_or(u32::MAX)) * charge / runtime
        })
        .sum();
    // An exact multiple stays put; anything within 1e-9 over it is float noise.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let need = (charging - 1e-9).ceil().max(0.0) as u32;
    let spares: u32 = stations.iter().filter_map(|s| s.spares).sum();
    let units: usize = models.iter().map(|m| m.units).sum();
    if spares < need {
        CheckResult::failed_with_code(
            cat::BATTERY_SWAP_ENOUGH,
            code::TOO_FEW_SPARE_BATTERIES,
            json!({ "spares": spares, "need": need, "units": units }),
            format!(
                "{spares} spare battery(ies) < {need} needed (charging time ÷ working time, \
                 summed over {units} robot(s)) — raise the swap stations' spare count or check \
                 the robot models' times"
            ),
        )
    } else {
        CheckResult::passed(cat::BATTERY_SWAP_ENOUGH)
    }
}

/// Every declared payload must have a weight. A robot drives a load by its
/// gross mass, and the rated-payload refusal reads the same weight; an
/// unweighed load would only fall back to the rated payload on the robot, which
/// is a second line, not a setting. See ADR-099.
///
/// No declaration means nothing to judge and records `skipped`. Declared ids
/// that no longer resolve are `payload_handling_covered`'s to fail.
fn payload_weight_set(payloads: &[DeclaredPayload]) -> CheckResult {
    if payloads.is_empty() {
        return CheckResult::skipped_as(cat::PAYLOAD_WEIGHT_SET, no_payloads_declared());
    }
    let unweighed: Vec<&str> = payloads
        .iter()
        .filter(|p| p.weight_kg.is_none())
        .map(|p| p.name.as_str())
        .collect();
    if unweighed.is_empty() {
        return CheckResult::passed(cat::PAYLOAD_WEIGHT_SET);
    }
    let names = listed(&unweighed);
    CheckResult::failed_with_code(
        cat::PAYLOAD_WEIGHT_SET,
        code::PAYLOAD_WEIGHT_MISSING,
        json!({ "count": unweighed.len(), "names": names.value }),
        format!(
            "{} payload(s) without a weight: {} — enter the weight in the payload master data",
            unweighed.len(),
            names.text
        ),
    )
}

fn no_payloads_declared() -> Message {
    Message::new(
        code::PAYLOADS_NOT_DECLARED,
        json!({}),
        "This solution declares no payloads it carries — choose them on the composition tab",
    )
}

/// Every declared payload should give what its tipping is worked out from: a
/// length and width (the narrower is the base it stands on) and a height or a
/// centre of gravity. Without them the robot drives the load with no tipping
/// limit of its own, and the vehicle's sideways tipping leaves it out too.
/// Advisory: a payload that cannot tip, such as a fixed jig, may lack them on
/// purpose. The inputs mirror `probe_motion`'s tipping rules. See ADR-099.
fn payload_tipping_computable(payloads: &[DeclaredPayload]) -> CheckResult {
    if payloads.is_empty() {
        return CheckResult::skipped_as(cat::PAYLOAD_TIPPING_COMPUTABLE, no_payloads_declared());
    }
    let unmeasured: Vec<&str> = payloads
        .iter()
        .filter(|p| {
            p.length_m.is_none()
                || p.width_m.is_none()
                || (p.height_m.is_none() && p.cog_height_m.is_none())
        })
        .map(|p| p.name.as_str())
        .collect();
    if unmeasured.is_empty() {
        return CheckResult::passed(cat::PAYLOAD_TIPPING_COMPUTABLE);
    }
    let names = listed(&unmeasured);
    CheckResult::failed_with_code(
        cat::PAYLOAD_TIPPING_COMPUTABLE,
        code::PAYLOAD_SIZE_MISSING,
        json!({ "count": unmeasured.len(), "names": names.value }),
        format!(
            "{} payload(s) whose tipping limit cannot be worked out: {} — enter the length, width and height in the payload master data",
            unmeasured.len(),
            names.text
        ),
    )
}

/// Every assigned model that carries a load on board (slots, or forks) should
/// give its support width, deck height and body centre of gravity; without
/// any of them the robot works out no sideways tipping limit for its loads.
/// Advisory, as the robot still drives by its other limits. See ADR-099.
fn model_tipping_computable(payloads: &[DeclaredPayload], models: &[AssignedModel]) -> CheckResult {
    if payloads.is_empty() {
        return CheckResult::skipped_as(cat::MODEL_TIPPING_COMPUTABLE, no_payloads_declared());
    }
    let carrying: Vec<&AssignedModel> = models
        .iter()
        .filter(|m| m.units > 0 && (m.kind == FORKLIFT || m.slots > 0))
        .collect();
    if carrying.is_empty() {
        return CheckResult::skipped_with_code(
            cat::MODEL_TIPPING_COMPUTABLE,
            code::NO_CARRYING_MODEL,
            json!({}),
            "No assigned robot carries a load on board",
        );
    }
    let missing: Vec<&str> = carrying
        .iter()
        .filter(|m| {
            m.support_width_mm.is_none()
                || m.deck_height_mm.is_none()
                || m.body_cog_height_mm.is_none()
        })
        .map(|m| m.name.as_str())
        .collect();
    if missing.is_empty() {
        return CheckResult::passed(cat::MODEL_TIPPING_COMPUTABLE);
    }
    let names = listed(&missing);
    CheckResult::failed_with_code(
        cat::MODEL_TIPPING_COMPUTABLE,
        code::MODEL_STANCE_MISSING,
        json!({ "count": missing.len(), "names": names.value }),
        format!(
            "{} robot model(s) whose tipping limit cannot be worked out: {} — enter the support width, deck height and body centre of gravity in the robot model master data",
            missing.len(),
            names.text
        ),
    )
}

/// Every declared payload must have a robot in the roster that can carry it: one
/// whose kind handles it (a `fork_stacked` payload needs a forklift, anything else
/// an enabled payload slot), whose slot takes its type and which bears its weight.
/// One robot must do all three, as the fleet judges every order (`NoCapableRobot`),
/// which is why the check blocks. A weight or a rating not entered is not judged.
///
/// A job template whose orders carry a type that is not declared fails first, as the
/// fleet refuses each of them (`UnknownPayloadType`). So does a declared id that no
/// longer resolves. No declaration means nothing to judge and records `skipped` (the
/// declaration lives on the composition tab); a payload without a handling code that
/// nothing else rules out is unknown, not fine, and also `skipped`. See ADR-086.
fn payload_handling_covered(
    payloads: &[DeclaredPayload],
    missing: usize,
    templates_undeclared: &[String],
    models: &[AssignedModel],
) -> CheckResult {
    if !templates_undeclared.is_empty() {
        let names = listed(templates_undeclared);
        return CheckResult::failed_with_code(
            cat::PAYLOAD_HANDLING_COVERED,
            code::JOB_TEMPLATE_PAYLOAD_UNDECLARED,
            json!({ "count": templates_undeclared.len(), "names": names.value }),
            format!(
                "{} job template(s) carry a payload this solution does not declare: {} — declare \
                 it under the composition tab's payloads or change the template",
                templates_undeclared.len(),
                names.text
            ),
        );
    }
    if missing > 0 {
        return CheckResult::failed_with_code(
            cat::PAYLOAD_HANDLING_COVERED,
            code::PAYLOADS_GONE,
            json!({ "count": missing }),
            format!(
                "{missing} declared payload(s) are not in the master data — fix the declaration \
                 under the composition tab's payloads"
            ),
        );
    }
    if payloads.is_empty() {
        return CheckResult::skipped_as(cat::PAYLOAD_HANDLING_COVERED, no_payloads_declared());
    }
    let mut uncovered: Vec<(Item, String)> = Vec::new();
    let mut unknown = Vec::new();
    for p in payloads {
        match why_uncarried(p, models) {
            Some(why) => uncovered.push(why),
            None if p.handling.is_none() => unknown.push(p.name.clone()),
            None => {}
        }
    }
    if !uncovered.is_empty() {
        let (items, words): (Vec<Item>, Vec<String>) = uncovered.into_iter().unzip();
        CheckResult::failed_with_code(
            cat::PAYLOAD_HANDLING_COVERED,
            code::PAYLOADS_UNCARRIED,
            json!({ "count": items.len(), "payloads": listed(&items).value }),
            format!(
                "{} payload(s) no assigned robot can carry: {} — assign a robot model that \
                 takes them or leave them out of the declaration",
                items.len(),
                listed(&words).text
            ),
        )
    } else if !unknown.is_empty() {
        let names = listed(&unknown);
        CheckResult::skipped_with_code(
            cat::PAYLOAD_HANDLING_COVERED,
            code::PAYLOAD_HANDLING_MISSING,
            json!({ "count": unknown.len(), "names": names.value }),
            format!(
                "{} payload(s) without a handling: {} — enter the handling in the payload \
                 master data",
                unknown.len(),
                names.text
            ),
        )
    } else {
        CheckResult::passed(cat::PAYLOAD_HANDLING_COVERED)
    }
}

/// Why no assigned robot carries `p`, as the message names it and as its English
/// sentence does; `None` when one does, or when only its missing handling code keeps
/// that from being known.
fn why_uncarried(p: &DeclaredPayload, models: &[AssignedModel]) -> Option<(Item, String)> {
    let because = |code: &'static str, params: Value, why: &str| {
        let message = Message::new(code, params, format!("{} ({why})", p.name));
        let words = message.to_string();
        Some((message.into(), words))
    };
    let handling = p.handling.as_deref();
    let handles = |m: &&AssignedModel| match handling {
        Some(FORK_STACKED) => m.kind == FORKLIFT,
        Some(_) => m.slots > 0,
        None => m.kind == FORKLIFT || m.slots > 0,
    };
    let able: Vec<&AssignedModel> = models
        .iter()
        .filter(|m| m.units > 0)
        .filter(handles)
        .collect();
    if able.is_empty() {
        let (code, why) = match handling {
            Some(FORK_STACKED) => (code::PAYLOAD_NO_FORKLIFT, "a pallet, no forklift"),
            Some(_) => (code::PAYLOAD_NO_SLOT, "no robot with a load slot"),
            None => return None,
        };
        return because(code, json!({ "name": p.name }), why);
    }
    let mut takers = able
        .iter()
        .filter(|m| m.accepts.as_ref().is_none_or(|ids| ids.contains(&p.id)))
        .peekable();
    if takers.peek().is_none() {
        return because(
            code::PAYLOAD_NO_SLOT_TAKES,
            json!({ "name": p.name }),
            "no slot takes it",
        );
    }
    let weight = p.weight_kg?;
    if takers.any(|m| m.max_payload_kg.is_none_or(|rated| weight <= rated)) {
        return None;
    }
    because(
        code::PAYLOAD_TOO_HEAVY,
        json!({ "name": p.name, "weight": weight }),
        &format!("too heavy at {weight} kg for the robots whose slot takes it"),
    )
}

/// An idle robot needs somewhere to stand that is not a lane.
///
/// Wait-capable nodes are enabled nodes flagged `service_point`, plus enabled
/// nodes inside an enabled `wait` zone, leaving out the nodes the fleet never
/// sends an idle robot to: a dock's contact node, a no-stop node, one kept for
/// charging and one inside an enabled `restricted` or `safety` zone. Advisory: a site may park on chargers or work nodes on purpose.
///
/// Each model's robots are counted against the wait nodes that model may use:
/// a node's own `wait_models`, else the union of the wait zones it stands in,
/// and none means every model. A node open to every model counts for each, so
/// enough per model does not prove a seat for every robot at once (ADR-104).
fn wait_nodes_enough(layout: &Layout<'_>, robots: usize, models: &[AssignedModel]) -> CheckResult {
    let capable: Vec<(&str, Option<[f64; 2]>)> = layout
        .nodes
        .iter()
        .filter(|(id, _)| !layout.docks.contains(*id) && !layout.no_stand.contains(*id))
        .filter(|(_, pos)| {
            !pos.is_some_and(|p| layout.keep_out_zones.iter().any(|ring| inside(p, ring)))
        })
        .filter(|(id, pos)| {
            layout.service_points.contains(id)
                || pos.is_some_and(|p| layout.wait_zones.iter().any(|ring| inside(p, ring)))
        })
        .map(|(id, pos)| (*id, *pos))
        .collect();
    if capable.len() < robots {
        return CheckResult::failed_with_code(
            cat::WAIT_NODES_ENOUGH,
            code::TOO_FEW_WAIT_NODES,
            json!({ "nodes": capable.len(), "robots": robots }),
            format!(
                "{} node(s) a robot may wait on < {robots} assigned robot(s) — switch on the \
                 service point on node cards or draw a wait zone",
                capable.len()
            ),
        );
    }
    let lists: Vec<Vec<&str>> = capable
        .iter()
        .map(|(id, pos)| match layout.node_wait_models.get(id) {
            Some(own) => own.clone(),
            None => layout
                .wait_zones
                .iter()
                .zip(&layout.wait_zone_models)
                .filter(|(ring, _)| pos.is_some_and(|p| inside(p, ring)))
                .flat_map(|(_, models)| models.iter().copied())
                .collect(),
        })
        .collect();
    let short: Vec<String> = models
        .iter()
        .filter(|m| m.units > 0)
        .filter_map(|m| {
            let seats = lists
                .iter()
                .filter(|list| list.is_empty() || list.contains(&m.id.as_str()))
                .count();
            (seats < m.units).then(|| format!("{} {seats}/{}", m.name, m.units))
        })
        .collect();
    if short.is_empty() {
        return CheckResult::passed(cat::WAIT_NODES_ENOUGH);
    }
    let names = listed(&short);
    CheckResult::failed_with_code(
        cat::WAIT_NODES_ENOUGH,
        code::WAIT_NODES_SHORT_FOR_MODEL,
        json!({ "count": short.len(), "names": names.value }),
        format!(
            "{} robot model(s) with fewer wait nodes they may use than robots (wait nodes/robots): {} — list the model on more wait nodes or wait zones",
            short.len(),
            names.text
        ),
    )
}

/// The `wait_models` an overlay node or zone lists.
fn model_ids(item: &Value) -> Vec<&str> {
    item.get("wait_models")
        .and_then(Value::as_array)
        .map(|ids| ids.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default()
}

/// Ray casting; the boundary is not worth a rule of its own here.
fn inside(point: [f64; 2], ring: &[[f64; 2]]) -> bool {
    let mut hit = false;
    let count = ring.len();
    if count < 3 {
        return false;
    }
    let mut prev = count - 1;
    for (idx, &here) in ring.iter().enumerate() {
        let before = ring[prev];
        if (here[1] > point[1]) != (before[1] > point[1]) {
            let cross_x =
                (before[0] - here[0]) * (point[1] - here[1]) / (before[1] - here[1]) + here[0];
            if point[0] < cross_x {
                hit = !hit;
            }
        }
        prev = idx;
    }
    hit
}

/// Two enabled links from the same node to the same node draw on top of each
/// other: the second is invisible in the editor and doubles the edge. The
/// reverse link (`b→a` beside `a→b`) is its own lane, not a duplicate.
fn links_unique(layout: &Layout<'_>) -> CheckResult {
    let mut seen: HashMap<(&str, &str), &str> = HashMap::new();
    let mut dupes = Vec::new();
    for link in &layout.links {
        match seen.get(&(link.from, link.to)) {
            Some(first) => dupes.push(format!(
                "{} = {} ({}→{})",
                link.id, first, link.from, link.to
            )),
            None => {
                seen.insert((link.from, link.to), link.id);
            }
        }
    }
    if dupes.is_empty() {
        CheckResult::passed(cat::LINKS_UNIQUE)
    } else {
        let links = listed(&dupes);
        CheckResult::failed_with_code(
            cat::LINKS_UNIQUE,
            code::LINKS_DUPLICATED,
            json!({ "count": dupes.len(), "links": links.value }),
            format!(
                "{} link(s) repeat a pair of nodes: {} — keep one of each",
                dupes.len(),
                links.text
            ),
        )
    }
}

/// `speed_limit` absent = unspecified = fine; `0` = a link nothing can drive.
fn link_speed_positive(layout: &Layout<'_>) -> CheckResult {
    let zero: Vec<String> = layout
        .links
        .iter()
        .filter(|l| l.speed_limit.is_some_and(|v| v <= 0.0))
        .map(|l| l.id.to_owned())
        .collect();
    if zero.is_empty() {
        CheckResult::passed(cat::LINK_SPEED_POSITIVE)
    } else {
        let links = listed(&zero);
        CheckResult::failed_with_code(
            cat::LINK_SPEED_POSITIVE,
            code::LINKS_ZERO_SPEED,
            json!({ "count": zero.len(), "links": links.value }),
            format!(
                "{} link(s) with a speed limit of 0: {} — 0 means no passage; leave it empty \
                 where there is no limit",
                zero.len(),
                links.text
            ),
        )
    }
}

/// Two links that cross or overlap without a node at the meeting point: robots
/// on them meet where nothing routes them. Reverse pairs (`a→b` · `b→a`) share
/// both nodes and are one lane, not a crossing.
///
/// A link is read as it is driven, a curve along its polyline (ADR-096 D7).
/// Where two links share a node, the pieces that touch that node may meet there
/// and only an overlap along them counts; every other piece must stay clear.
fn links_not_crossing(layout: &Layout<'_>) -> CheckResult {
    struct Drawn<'a> {
        link: &'a Link<'a>,
        points: Vec<[f64; 2]>,
        bounds: [f64; 4],
    }
    let drawn: Vec<Drawn<'_>> = layout
        .links
        .iter()
        .filter_map(|link| {
            let a = (*layout.nodes.get(link.from)?)?;
            let b = (*layout.nodes.get(link.to)?)?;
            let points = link.points(a, b);
            let bounds = bounds_of(&points);
            Some(Drawn {
                link,
                points,
                bounds,
            })
        })
        .collect();
    let mut crossings = Vec::new();
    for (i, first) in drawn.iter().enumerate() {
        for second in &drawn[i + 1..] {
            let (l1, p1, box1) = (first.link, &first.points, &first.bounds);
            let (l2, p2, box2) = (second.link, &second.points, &second.bounds);
            let shared = [l1.from, l1.to]
                .into_iter()
                .filter(|n| *n == l2.from || *n == l2.to)
                .collect::<Vec<_>>();
            if shared.len() == 2 || !boxes_touch(box1, box2) {
                continue;
            }
            // The piece of a link that ends at the shared node: its first when the
            // link leaves the node, its last when it arrives there.
            let at_shared = |link: &Link<'_>, count: usize, piece: usize| {
                shared.first().is_some_and(|node| {
                    (*node == link.from && piece == 0) || (*node == link.to && piece + 2 == count)
                })
            };
            let meets = p1.windows(2).enumerate().any(|(i1, a)| {
                p2.windows(2).enumerate().any(|(i2, b)| {
                    let share = at_shared(l1, p1.len(), i1) && at_shared(l2, p2.len(), i2);
                    segments_meet(a[0], a[1], b[0], b[1], share)
                })
            });
            if meets {
                crossings.push(format!("{} × {}", l1.id, l2.id));
            }
        }
    }
    if crossings.is_empty() {
        CheckResult::passed(cat::LINKS_NOT_CROSSING)
    } else {
        let pairs = listed(&crossings);
        CheckResult::failed_with_code(
            cat::LINKS_NOT_CROSSING,
            code::LINKS_CROSSING,
            json!({ "count": crossings.len(), "pairs": pairs.value }),
            format!(
                "{} pair(s) of links cross or overlap without a node: {} — put a node where \
                 they meet or move a link",
                crossings.len(),
                pairs.text
            ),
        )
    }
}

/// The box `[min x, min y, max x, max y]` around `points`.
fn bounds_of(points: &[[f64; 2]]) -> [f64; 4] {
    points.iter().fold(
        [
            f64::INFINITY,
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::NEG_INFINITY,
        ],
        |b, p| {
            [
                b[0].min(p[0]),
                b[1].min(p[1]),
                b[2].max(p[0]),
                b[3].max(p[1]),
            ]
        },
    )
}

/// Whether two boxes overlap or touch: links whose boxes are apart cannot meet.
fn boxes_touch(a: &[f64; 4], b: &[f64; 4]) -> bool {
    a[0] <= b[2] && b[0] <= a[2] && a[1] <= b[3] && b[1] <= a[3]
}

fn cross(o: [f64; 2], a: [f64; 2], b: [f64; 2]) -> f64 {
    (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0])
}

/// Whether `r` lies in the closed bounding box of `p`–`q` (collinearity assumed).
fn within(p: [f64; 2], q: [f64; 2], r: [f64; 2]) -> bool {
    r[0] >= p[0].min(q[0])
        && r[0] <= p[0].max(q[0])
        && r[1] >= p[1].min(q[1])
        && r[1] <= p[1].max(q[1])
}

/// Segment intersection for the gate. `share_node` = the two links have one
/// node in common: then only a collinear overlap counts (they legitimately touch
/// at that node); otherwise a proper crossing, a T-junction or an overlap all do.
fn segments_meet(a1: [f64; 2], a2: [f64; 2], b1: [f64; 2], b2: [f64; 2], share_node: bool) -> bool {
    const EPS: f64 = 1e-9;
    let d1 = cross(a1, a2, b1);
    let d2 = cross(a1, a2, b2);
    let d3 = cross(b1, b2, a1);
    let d4 = cross(b1, b2, a2);
    let collinear = d1.abs() < EPS && d2.abs() < EPS;
    if collinear {
        // Overlap of positive length: some endpoint of one lies inside the other
        // and it is not merely the shared node.
        let inside = |r: [f64; 2], p: [f64; 2], q: [f64; 2]| {
            within(p, q, r)
                && (r[0] - p[0]).abs() + (r[1] - p[1]).abs() > EPS
                && (r[0] - q[0]).abs() + (r[1] - q[1]).abs() > EPS
        };
        return inside(b1, a1, a2)
            || inside(b2, a1, a2)
            || inside(a1, b1, b2)
            || inside(a2, b1, b2);
    }
    if share_node {
        return false;
    }
    let straddle = |x: f64, y: f64| (x > EPS && y < -EPS) || (x < -EPS && y > EPS);
    if straddle(d1, d2) && straddle(d3, d4) {
        return true;
    }
    // T-junction: an endpoint of one lies on the other segment.
    (d1.abs() < EPS && within(a1, a2, b1))
        || (d2.abs() < EPS && within(a1, a2, b2))
        || (d3.abs() < EPS && within(b1, b2, a1))
        || (d4.abs() < EPS && within(b1, b2, a2))
}

/// A port an order can name must stand on a node a robot can drive to: the
/// node is enabled and, when the graph has more than one node, some enabled link
/// arrives there. Node-less ports are the assembly's finding (`world_ir::ports_of`)
/// and are not repeated here.
fn port_reachable(layout: &Layout<'_>) -> CheckResult {
    let mut inbound: HashMap<&str, usize> = HashMap::new();
    for l in &layout.links {
        *inbound.entry(l.to).or_default() += 1;
    }
    let lone_node = layout.nodes.len() < 2;
    let stranded: Vec<Message> = layout
        .ports
        .iter()
        .filter_map(|p| {
            let node = p.get("node_id").and_then(Value::as_str)?;
            if node.trim().is_empty() {
                return None;
            }
            let (why, words) = if !layout.nodes.contains_key(node) {
                (code::PORT_NODE_OFF, "the node is switched off")
            } else if !lone_node && inbound.get(node).copied().unwrap_or(0) == 0 {
                (code::PORT_NO_INBOUND, "no link arrives")
            } else {
                return None;
            };
            let port = port_name(p);
            let text = format!("{port} @ {node} ({words})");
            Some(Message::new(
                why,
                json!({ "port": port, "node": node }),
                text,
            ))
        })
        .collect();
    if stranded.is_empty() {
        CheckResult::passed(cat::PORT_REACHABLE)
    } else {
        let ports = listed(&stranded);
        CheckResult::failed_with_code(
            cat::PORT_REACHABLE,
            code::PORTS_UNREACHABLE,
            json!({ "count": stranded.len(), "ports": ports.value }),
            format!(
                "{} port(s) no robot can reach: {} — check the direction of the links into \
                 the contact node",
                stranded.len(),
                ports.text
            ),
        )
    }
}

/// How far apart the heading a robot arrives on a contact node with and the one
/// it leaves with may be: the alignment a robot keeps before it drives into a
/// dock. See ADR-094.
const DOCK_HEADING_TOLERANCE_DEG: f64 = 0.5;

/// Every enabled port of an equipment placement stands in a dock: its contact
/// node is marked `dock` and `no-rotation` and is a dead end whose one
/// neighbour, the entry node, leads both in and back out; both links are driven
/// in precise mode, the entry link sets the heading, and the robot leaves with
/// the heading it arrived with, since it does not turn in the dock. Each such
/// port says where its load surface sits from the contact node
/// (`contact_offset`): the robot lifts and reaches by it, and an absent value is
/// never measured, not zero. A port with no equipment is a floor spot, not a
/// dock, and is not asked; nor is one that runs a door's protocol, which
/// stands beside a door on the route and is judged by the door checks. See
/// ADR-094 and ADR-102.
fn dock_shape(layout: &Layout<'_>) -> CheckResult {
    // Contact node → (every port on it, the ports without an offset).
    let mut by_contact: Vec<(&str, Vec<String>, Vec<String>)> = Vec::new();
    for port in &layout.ports {
        let owned = port
            .get("equip_id")
            .and_then(Value::as_str)
            .is_some_and(|e| !e.trim().is_empty());
        let Some(node) = port.get("node_id").and_then(Value::as_str) else {
            continue;
        };
        if !owned || runs_door(port) || !layout.nodes.contains_key(node) {
            continue;
        }
        let measured = port.get("contact_offset").is_some_and(Value::is_object);
        let i = by_contact
            .iter()
            .position(|(c, _, _)| *c == node)
            .unwrap_or_else(|| {
                by_contact.push((node, Vec::new(), Vec::new()));
                by_contact.len() - 1
            });
        let entry = &mut by_contact[i];
        entry.1.push(port_name(port));
        if !measured {
            entry.2.push(port_name(port));
        }
    }
    let mut wrong: Vec<Message> = Vec::new();
    for (contact, names, unmeasured) in &by_contact {
        if let Some(why) = dock_defect(layout, contact) {
            wrong.push(dock_wrong(names, contact, &why));
        }
        if !unmeasured.is_empty() {
            let why = [Message::new(
                code::DOCK_OFFSET_MISSING,
                json!({}),
                "no offset from the contact node",
            )];
            wrong.push(dock_wrong(unmeasured, contact, &why));
        }
    }
    if wrong.is_empty() {
        return CheckResult::passed(cat::DOCK_SHAPE);
    }
    wrong.sort_by(|a, b| a.text.cmp(&b.text));
    let ports = listed(&wrong);
    CheckResult::failed_with_code(
        cat::DOCK_SHAPE,
        code::DOCKS_WRONG,
        json!({ "count": wrong.len(), "ports": ports.value }),
        format!(
            "{} dock fault(s): {} — mark the contact node dock and no-rotation, draw the way \
             in and back from one entry node only, both in precise drive and with one heading, \
             and measure every equipment port's offset from the contact node",
            wrong.len(),
            ports.text
        ),
    )
}

/// One entry of `dock_shape`'s list: the ports on `contact` and why they fail.
fn dock_wrong(ports: &[String], contact: &str, why: &[Message]) -> Message {
    let ports = ports.join(" · ");
    let reasons = why
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join(", ");
    let text = format!("{ports} @ {contact} ({reasons})");
    Message::new(
        code::DOCK_WRONG,
        json!({ "ports": ports, "contact": contact, "why": why }),
        text,
    )
}

/// What is wrong with the dock around `contact`, if anything.
fn dock_defect(layout: &Layout<'_>, contact: &str) -> Option<Vec<Message>> {
    let mut missing = Vec::new();
    if !layout.docks.contains(contact) {
        missing.push(Message::new(
            code::DOCK_NOT_MARKED,
            json!({}),
            "not marked dock",
        ));
    }
    if !layout.no_rotation.contains(contact) {
        missing.push(Message::new(
            code::DOCK_ROTATION_ALLOWED,
            json!({}),
            "not marked no-rotation",
        ));
    }
    if !missing.is_empty() {
        return Some(missing);
    }
    approach_fault(layout, contact).map(|fault| vec![fault])
}

/// The first fault of the way into and out of a marked contact node.
fn approach_fault(layout: &Layout<'_>, contact: &str) -> Option<Message> {
    let ins: Vec<&Link<'_>> = layout.links.iter().filter(|l| l.to == contact).collect();
    let outs: Vec<&Link<'_>> = layout.links.iter().filter(|l| l.from == contact).collect();
    let (entry, back) = match (ins.as_slice(), outs.as_slice()) {
        ([entry], [back]) if entry.from == back.to => (*entry, *back),
        _ => {
            return Some(Message::new(
                code::DOCK_NOT_DEAD_END,
                json!({ "ins": ins.len(), "outs": outs.len() }),
                format!(
                    "not a dead end: {} link(s) in, {} link(s) out",
                    ins.len(),
                    outs.len()
                ),
            ));
        }
    };
    let precise = |l: &Link<'_>| l.drive.is_some_and(|d| d.precise);
    if !precise(entry) || !precise(back) {
        return Some(Message::new(
            code::DOCK_NOT_PRECISE,
            json!({}),
            "the way in and back are not both in precise drive".to_owned(),
        ));
    }
    // Docking aligns and drives precisely along a straight line. See ADR-096 D7.
    if entry.curve.is_some() || back.curve.is_some() {
        return Some(Message::new(
            code::DOCK_CURVED,
            json!({}),
            "the way in or back is a curve; a dock is entered on straight links only".to_owned(),
        ));
    }
    let (Some(e), Some(c)) = (
        layout.nodes.get(entry.from).copied().flatten(),
        layout.nodes.get(contact).copied().flatten(),
    ) else {
        return None;
    };
    // A robot at the entry node already within the contact's arrival radius
    // counts as arrived before it drives in: its lift has no time to reach the
    // port's height and the run fails on the lift, blaming the hardware.
    let length = (c[0] - e[0]).hypot(c[1] - e[1]);
    let radius = layout.arrival_radius(contact);
    if length <= radius {
        return Some(Message::new(
            code::DOCK_ENTRY_SHORT,
            json!({ "length": format!("{length:.2}"), "radius": format!("{radius:.2}") }),
            format!(
                "the {length:.2} m entry link is no longer than the {radius:.2} m arrival radius \
                 of the contact: a robot on the entry node counts as at the contact"
            ),
        ));
    }
    // A robot counts as in the dock once it is past the entry node's arrival
    // radius along the link. Unless both radii fit in the link, one at the
    // contact reads as outside and may start work meant for outside the dock.
    let entry_radius = layout.arrival_radius(entry.from);
    if entry_radius + radius >= length {
        return Some(Message::new(
            code::DOCK_RADII_OVERLAP,
            json!({
                "entry_radius": format!("{entry_radius:.2}"),
                "radius": format!("{radius:.2}"),
                "length": format!("{length:.2}"),
            }),
            format!(
                "the arrival radii of the entry node ({entry_radius:.2} m) and the contact \
                 ({radius:.2} m) fill the {length:.2} m entry link: a robot on the contact \
                 counts as outside the dock"
            ),
        ));
    }
    let along = (c[1] - e[1]).atan2(c[0] - e[0]);
    let heading = |drive: LinkDrive, travel: f64| match drive.orientation_type {
        OrientationType::Tangential => travel + drive.orientation,
        OrientationType::Global => drive.orientation,
    };
    let arrive = heading(entry.drive.unwrap_or_default(), along);
    let leave = heading(back.drive.unwrap_or_default(), along + std::f64::consts::PI);
    let gap = (arrive - leave).sin().atan2((arrive - leave).cos()).abs();
    if gap <= DOCK_HEADING_TOLERANCE_DEG.to_radians() {
        return None;
    }
    let degrees = format!("{:.1}", gap.to_degrees());
    Some(Message::new(
        code::DOCK_HEADING_DIFFERS,
        json!({ "degrees": degrees }),
        format!(
            "the arrival and departure headings differ by {degrees}°; they must match, as a \
             robot does not turn at the contact"
        ),
    ))
}

/// A port that carries an RF address is meant to be talked to, and without a
/// protocol nobody knows how. Without the address the port is physical-only and
/// there is nothing to ask. The reverse (an RF protocol without an address) is
/// the assembly's finding.
fn rf_port_has_protocol(layout: &Layout<'_>) -> CheckResult {
    let silent: Vec<String> = layout
        .ports
        .iter()
        .filter(|p| {
            let addressed = p
                .get("comm_id")
                .and_then(Value::as_str)
                .is_some_and(|s| !s.trim().is_empty());
            let has_protocol = p
                .get("direct_comm")
                .and_then(|dc| dc.get("protocol_id"))
                .and_then(Value::as_str)
                .is_some_and(|s| !s.trim().is_empty());
            addressed && !has_protocol
        })
        .map(|p| port_name(p))
        .collect();
    if silent.is_empty() {
        CheckResult::passed(cat::RF_PORT_HAS_PROTOCOL)
    } else {
        let names = listed(&silent);
        CheckResult::failed_with_code(
            cat::RF_PORT_HAS_PROTOCOL,
            code::PORTS_WITHOUT_PROTOCOL,
            json!({ "count": silent.len(), "names": names.value }),
            format!(
                "{} port(s) with a communication ID and no protocol: {} — set the protocol on \
                 the equipment type's port",
                silent.len(),
                names.text
            ),
        )
    }
}

/// A transfer at equipment that trades no signals rests on someone's word that
/// the payload is where it should be: a sensor at the port, or one the robot
/// carries (ADR-085). A port over medium `NONE` passes when its unit senses
/// there or an assigned robot senses payloads. A site that runs on the
/// upstream's word alone waives this check, and the waiver records who chose so.
fn signal_less_port_evidence(layout: &Layout<'_>, models: &[AssignedModel]) -> CheckResult {
    let robot_senses = models.iter().any(|m| m.senses_payload);
    let bare: Vec<String> = layout
        .ports
        .iter()
        .filter(|p| {
            p.get("direct_comm")
                .and_then(|dc| dc.get("protocol_medium"))
                .and_then(Value::as_str)
                == Some("NONE")
        })
        .filter(|p| p.get("senses_payload").and_then(Value::as_bool) != Some(true))
        .map(|p| port_name(p))
        .collect();
    if bare.is_empty() || robot_senses {
        CheckResult::passed(cat::SIGNAL_LESS_PORT_EVIDENCE)
    } else {
        let names = listed(&bare);
        CheckResult::failed_with_code(
            cat::SIGNAL_LESS_PORT_EVIDENCE,
            code::PORTS_UNWITNESSED,
            json!({ "count": bare.len(), "names": names.value }),
            format!(
                "{} signal-less transfer port(s) with nothing to confirm the payload: {} — mark \
                 payload sensing on the port or assign a robot with a payload sensor. A site that \
                 runs on the upstream report alone waives this check",
                bare.len(),
                names.text
            ),
        )
    }
}

/// Equipment ports that share a contact node differ in `level`. The fleet reads a
/// port without one as the only port of its node, so a robot that takes no port
/// name in its orders is sent there without being told which to work.
///
/// Advisory: a robot that takes the port's name works each of them all the same.
/// A door's port moves no payload, so it is not asked.
fn ports_told_apart(layout: &Layout<'_>) -> CheckResult {
    let mut at_node: BTreeMap<&str, Vec<(Option<i64>, String)>> = BTreeMap::new();
    for port in &layout.ports {
        let owned = port
            .get("equip_id")
            .and_then(Value::as_str)
            .is_some_and(|e| !e.trim().is_empty());
        let Some(node) = port.get("node_id").and_then(Value::as_str) else {
            continue;
        };
        if !owned || runs_door(port) || !layout.nodes.contains_key(node) {
            continue;
        }
        let level = port.get("level").and_then(Value::as_i64);
        at_node
            .entry(node)
            .or_default()
            .push((level, port_name(port)));
    }
    let alike: Vec<Message> = at_node
        .into_iter()
        .filter(|(_, ports)| ports.len() > 1)
        .filter_map(|(node, ports)| {
            let mut names: Vec<String> = ports
                .iter()
                .filter(|(level, _)| {
                    level.is_none() || ports.iter().filter(|(l, _)| l == level).count() > 1
                })
                .map(|(_, name)| name.clone())
                .collect();
            if names.is_empty() {
                return None;
            }
            names.sort();
            let ports = listed(&names);
            Some(Message::new(
                code::NODE_PORTS_ALIKE,
                json!({ "node": node, "ports": ports.value }),
                format!("{node} ({})", ports.text),
            ))
        })
        .collect();
    if alike.is_empty() {
        return CheckResult::passed(cat::PORTS_TOLD_APART);
    }
    let nodes = listed(&alike);
    CheckResult::failed_with_code(
        cat::PORTS_TOLD_APART,
        code::PORTS_ALIKE,
        json!({ "count": alike.len(), "nodes": nodes.value }),
        format!(
            "{} contact node(s) with ports no level tells apart: {} — a robot that takes no \
             port name in its orders may work the wrong one. Give each port a contact node of \
             its own, or make them levels of one equipment type",
            alike.len(),
            nodes.text
        ),
    )
}

/// A declared job template must reach the fleet as a template it installs:
/// steps are read the way delivery reads them (`skeleton_steps`), and the fleet
/// installs only a template with at least one step whose every step has a known
/// kind and a target. Anything else it drops, refusing every order naming it.
/// A template with no step is reported first; one with a step the fleet cannot
/// run (a row saved before actions were checked, a pack with no target) next.
fn job_templates_have_steps(skeletons: &[(String, Value)]) -> CheckResult {
    use probe_proto::order::StepKind;
    let mut empty = Vec::new();
    let mut unusable = Vec::new();
    for (name, skeleton) in skeletons {
        let steps = crate::fleet_client::skeleton_steps(skeleton);
        if steps.is_empty() {
            empty.push(name.as_str());
        } else if steps
            .iter()
            .any(|s| s.kind == StepKind::Unspecified as i32 || s.target.is_empty())
        {
            unusable.push(name.as_str());
        }
    }
    if !empty.is_empty() {
        let names = listed(&empty);
        return CheckResult::failed_with_code(
            cat::JOB_TEMPLATES_HAVE_STEPS,
            code::JOB_TEMPLATES_WITHOUT_STEPS,
            json!({ "count": empty.len(), "names": names.value }),
            format!(
                "{} job template(s) without a step the fleet can run: {} — add at least one step",
                empty.len(),
                names.text
            ),
        );
    }
    if !unusable.is_empty() {
        let names = listed(&unusable);
        return CheckResult::failed_with_code(
            cat::JOB_TEMPLATES_HAVE_STEPS,
            code::JOB_TEMPLATES_UNUSABLE_STEPS,
            json!({ "count": unusable.len(), "names": names.value }),
            format!(
                "{} job template(s) with a step the fleet cannot run: {} — every step needs a \
                known action and a target",
                unusable.len(),
                names.text
            ),
        );
    }
    CheckResult::passed(cat::JOB_TEMPLATES_HAVE_STEPS)
}

/// A job template step's literal `target` has to be something in this layout:
/// a node id, a port id or a port alias. `{placeholder}` targets are filled by the
/// order and are not judged here.
fn instruction_targets_resolve(
    layout: &Layout<'_>,
    skeletons: &[(String, Value)],
    labels: bool,
) -> CheckResult {
    let mut unresolved = Vec::new();
    for (name, skeleton) in skeletons {
        let Some(steps) = skeleton.as_array() else {
            continue;
        };
        for (i, step) in steps.iter().enumerate() {
            let Some(target) = step.get("target").and_then(Value::as_str) else {
                continue;
            };
            let target = target.trim();
            if target.is_empty() || target.contains('{') {
                continue;
            }
            if !layout.names(target, labels) {
                unresolved.push(Message::new(
                    code::JOB_TEMPLATE_STEP,
                    json!({ "name": name, "step": i + 1, "target": target }),
                    format!("{name} step {} → {target}", i + 1),
                ));
            }
        }
    }
    if unresolved.is_empty() {
        CheckResult::passed(cat::INSTRUCTION_TARGETS_RESOLVE)
    } else {
        let steps = listed(&unresolved);
        let (why, must_be) = if labels {
            (
                code::TARGETS_UNRESOLVED,
                "a target is a node id, a port id or a port alias",
            )
        } else {
            (
                code::TARGETS_UNRESOLVED_IDS,
                "a target is a node id or a port id (the site option order_targets = id)",
            )
        };
        CheckResult::failed_with_code(
            cat::INSTRUCTION_TARGETS_RESOLVE,
            why,
            json!({ "count": unresolved.len(), "steps": steps.value }),
            format!(
                "{} job template step(s) target nothing in the layout: {} — {must_be}",
                unresolved.len(),
                steps.text
            ),
        )
    }
}

impl<'a> Layout<'a> {
    /// How near a robot must come to `node` to count as there, in metres: the
    /// node's own radius, else the layout's, else the world default. See ADR-094.
    pub(crate) fn arrival_radius(&self, node: &str) -> f64 {
        let positive = |v: Option<&Value>| v.and_then(Value::as_f64).filter(|r| *r > 0.0);
        items(self.design, "nodes")
            .iter()
            .find(|n| n.get("id").and_then(Value::as_str) == Some(node))
            .and_then(|n| positive(n.get("arrival_radius")))
            .or_else(|| positive(self.design.get("node_arrival_radius")))
            .unwrap_or(probe_world::DEFAULT_NODE_ARRIVAL_RADIUS_M)
    }

    /// Whether `target` names an enabled node or an enabled port, read the way
    /// the fleet reads it (`canonical`).
    fn names(&self, target: &str, labels: bool) -> bool {
        let place = self.canonical(target, labels);
        self.nodes.contains_key(place)
            || self
                .ports
                .iter()
                .any(|p| p.get("id").and_then(Value::as_str) == Some(place))
    }

    /// The id `target` stands for, mirroring the fleet: an id of any node or
    /// port, switched on or not, stays as written; otherwise, when `labels` is
    /// set, a label exactly one port carries (switched on or not) becomes that
    /// port's id. A label two ports carry says nothing and stays as written.
    /// A port with no contact node never reaches the fleet (`world_ir`), so it
    /// is not counted.
    fn canonical<'t>(&self, target: &'t str, labels: bool) -> &'t str
    where
        'a: 't,
    {
        let id_of = |item: &'a Value| item.get("id").and_then(Value::as_str);
        let delivered_ports = || {
            items(self.design, "ports").iter().filter(|p| {
                p.get("node_id")
                    .and_then(Value::as_str)
                    .is_some_and(|s| !s.trim().is_empty())
            })
        };
        let is_id = items(self.design, "nodes")
            .iter()
            .chain(delivered_ports())
            .any(|item| id_of(item) == Some(target));
        if is_id || !labels {
            return target;
        }
        let mut carrying =
            delivered_ports().filter(|p| p.get("label").and_then(Value::as_str) == Some(target));
        match (carrying.next(), carrying.next()) {
            (Some(port), None) => id_of(port).unwrap_or(target),
            _ => target,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::entities::gate_catalog::CheckStatus;
    use serde_json::json;

    fn node(id: &str, x: f64, y: f64) -> Value {
        json!({ "id": id, "position": { "x": x, "y": y, "theta": 0.0 } })
    }

    #[test]
    fn every_declared_payload_needs_a_weight() {
        assert_eq!(payload_weight_set(&[]).status, CheckStatus::Skipped);
        let weighed = payload("tote", Some("standard_single"));
        assert_eq!(
            payload_weight_set(std::slice::from_ref(&weighed)).status,
            CheckStatus::Passed
        );
        let unweighed = DeclaredPayload {
            weight_kg: None,
            ..payload("tank", Some("standard_single"))
        };
        let verdict = payload_weight_set(&[weighed, unweighed]);
        assert_eq!(verdict.status, CheckStatus::Failed);
        assert_eq!(
            verdict.detail_code.as_deref(),
            Some(cat::detail_codes::PAYLOAD_WEIGHT_MISSING)
        );
        assert_eq!(
            verdict.detail_params,
            Some(json!({ "count": 1, "names": ["tank"] }))
        );
    }

    /// A payload needs a length, a width, and a height or a centre of gravity;
    /// either of the last two will do. The check warns and never blocks.
    #[test]
    fn a_payload_without_its_size_cannot_have_its_tipping_worked_out() {
        assert_eq!(payload_tipping_computable(&[]).status, CheckStatus::Skipped);
        let sized = payload("tote", Some("standard_single"));
        let by_cog = DeclaredPayload {
            height_m: None,
            cog_height_m: Some(0.4),
            ..payload("drum", Some("standard_single"))
        };
        assert_eq!(
            payload_tipping_computable(&[sized.clone(), by_cog]).status,
            CheckStatus::Passed
        );
        for unmeasured in [
            DeclaredPayload {
                length_m: None,
                ..payload("tank", Some("standard_single"))
            },
            DeclaredPayload {
                width_m: None,
                ..payload("tank", Some("standard_single"))
            },
            DeclaredPayload {
                height_m: None,
                ..payload("tank", Some("standard_single"))
            },
        ] {
            let verdict = payload_tipping_computable(&[sized.clone(), unmeasured]);
            assert_eq!(verdict.status, CheckStatus::Failed);
            assert_eq!(
                verdict.detail_code.as_deref(),
                Some(cat::detail_codes::PAYLOAD_SIZE_MISSING)
            );
            assert_eq!(
                verdict.detail_params,
                Some(json!({ "count": 1, "names": ["tank"] }))
            );
        }
        assert_eq!(
            cat::spec(cat::PAYLOAD_TIPPING_COMPUTABLE).unwrap().severity,
            cat::GateSeverity::Advisory
        );
    }

    /// A carrying model needs all three of its stance figures. A model that
    /// carries nothing on board, or has no unit assigned, is not asked.
    #[test]
    fn a_carrying_model_without_its_stance_cannot_have_its_tipping_worked_out() {
        let declared = [payload("tote", Some("standard_single"))];
        assert_eq!(
            model_tipping_computable(&[], &[model("amr", 1)]).status,
            CheckStatus::Skipped
        );
        assert_eq!(
            model_tipping_computable(&declared, &[model("amr", 1), model("forklift", 0)]).status,
            CheckStatus::Passed
        );
        let towing = AssignedModel {
            support_width_mm: None,
            ..model("tugger", 0)
        };
        let unassigned = AssignedModel {
            units: 0,
            deck_height_mm: None,
            ..model("amr", 1)
        };
        let idle = model_tipping_computable(&declared, &[towing, unassigned]);
        assert_eq!(idle.status, CheckStatus::Skipped);
        assert_eq!(
            idle.detail_code.as_deref(),
            Some(cat::detail_codes::NO_CARRYING_MODEL)
        );
        for missing in [
            AssignedModel {
                support_width_mm: None,
                ..model("amr", 1)
            },
            AssignedModel {
                deck_height_mm: None,
                ..model("forklift", 0)
            },
            AssignedModel {
                body_cog_height_mm: None,
                ..model("amr", 2)
            },
        ] {
            let name = missing.name.clone();
            let verdict = model_tipping_computable(&declared, &[model("agv", 1), missing]);
            assert_eq!(verdict.status, CheckStatus::Failed);
            assert_eq!(
                verdict.detail_code.as_deref(),
                Some(cat::detail_codes::MODEL_STANCE_MISSING)
            );
            assert_eq!(
                verdict.detail_params,
                Some(json!({ "count": 1, "names": [name] }))
            );
        }
        assert_eq!(
            cat::spec(cat::MODEL_TIPPING_COMPUTABLE).unwrap().severity,
            cat::GateSeverity::Advisory
        );
    }

    fn link(id: &str, from: &str, to: &str) -> Value {
        json!({ "id": id, "from": from, "to": to })
    }

    fn roster(units: usize) -> Value {
        json!([{ "model_id": "m", "instances": (0..units).map(|i| format!("u{i}")).collect::<Vec<_>>() }])
    }

    /// A square loop with a port on `b` and a wait spot on `a`: everything passes.
    fn square() -> Value {
        json!({
            "nodes": [
                { "id": "a", "position": { "x": 0.0, "y": 0.0, "theta": 0.0 }, "service_point": true },
                node("b", 1.0, 0.0), node("c", 1.0, 1.0), node("d", 0.0, 1.0)
            ],
            "links": [link("ab", "a", "b"), link("bc", "b", "c"), link("cd", "c", "d"), link("da", "d", "a")],
            "ports": [{ "id": "P1", "label": "inbound", "node_id": "b" }]
        })
    }

    /// A loop `a → e → a` with a dock off `e`: the robot backs into contact `c`
    /// (heading π along `e → c`) and drives out forwards, keeping that heading.
    /// Two levels of a rack share the contact.
    fn docked() -> Value {
        json!({
            "nodes": [
                node("a", 0.0, 0.0),
                node("e", 5.0, 0.0),
                { "id": "c", "position": { "x": 7.0, "y": 0.0, "theta": 0.0 },
                  "constraints": ["dock", "no-rotation"] }
            ],
            "links": [
                link("ae", "a", "e"),
                link("ea", "e", "a"),
                { "id": "in", "from": "e", "to": "c",
                  "drive": { "orientation": std::f64::consts::PI, "precise": true } },
                { "id": "out", "from": "c", "to": "e", "drive": { "precise": true } }
            ],
            "ports": [
                { "id": "R-1", "node_id": "c", "equip_id": "pl-1", "level": 0,
                  "contact_offset": { "x": 400, "y": 0, "z": 300 } },
                { "id": "R-2", "node_id": "c", "equip_id": "pl-1", "level": 1,
                  "contact_offset": { "x": 400, "y": 0, "z": 1300 } },
                { "id": "spot", "node_id": "a" }
            ]
        })
    }

    /// A quarter turn left of radius 10 from (0, 0) heading +x to (10, 10), as
    /// a link's `trajectory`: it passes (7.07, 2.93), its chord (5, 5).
    fn quarter() -> Value {
        serde_json::to_value(
            probe_world::nurbs::Nurbs::arc([0.0, 0.0], 0.0, [10.0, 10.0]).expect("an arc"),
        )
        .unwrap()
    }

    /// Links cross where their curves do, not their chords: the quarter turn
    /// crosses a link its chord misses and misses one its chord crosses. A link
    /// leaving the curve's start node along the curve's own heading meets it
    /// only there.
    #[test]
    fn links_cross_where_their_curves_do() {
        let crossing = |c: [f64; 2], d: [f64; 2], from_start: bool| {
            let mut links = vec![
                json!({ "id": "arc", "from": "a", "to": "b", "trajectory": quarter() }),
                link("cd", "c", "d"),
            ];
            if from_start {
                links.push(link("ae", "a", "e"));
            }
            let overlay = json!({
                "nodes": [node("a", 0.0, 0.0), node("b", 10.0, 10.0), node("c", c[0], c[1]),
                          node("d", d[0], d[1]), node("e", 5.0, 0.0)],
                "links": links,
            });
            links_not_crossing(&Layout::read(overlay.as_object().unwrap()))
        };
        let across_the_bow = crossing([6.0, 0.5], [6.0, 4.0], false);
        assert_eq!(
            across_the_bow.status,
            CheckStatus::Failed,
            "{across_the_bow:?}"
        );
        assert!(
            across_the_bow
                .detail
                .as_deref()
                .unwrap_or("")
                .contains("arc × cd")
        );
        let across_the_chord = crossing([2.0, 6.0], [5.5, 2.5], false);
        assert_eq!(
            across_the_chord.status,
            CheckStatus::Passed,
            "{across_the_chord:?}"
        );
        let along_its_start = crossing([20.0, 0.0], [20.0, 5.0], true);
        assert_eq!(
            along_its_start.status,
            CheckStatus::Passed,
            "{along_its_start:?}"
        );
    }

    /// The dock reason a way of drawing it wrong gives, and that way.
    type Spoil = (&'static str, fn(&mut Value));

    fn dock_check(overlay: &Value) -> CheckResult {
        dock_shape(&Layout::read(overlay.as_object().unwrap()))
    }

    /// A dock drawn as ADR-094 asks passes; each way of drawing it wrong fails
    /// and says why. A floor spot with no equipment is not a dock and is not
    /// asked.
    #[test]
    fn a_port_of_an_equipment_stands_in_a_dock() {
        assert_eq!(dock_check(&docked()).status, CheckStatus::Passed);

        let spoiled: [Spoil; 11] = [
            (code::DOCK_CURVED, |o| {
                let arc = probe_world::nurbs::Nurbs::arc([5.0, 0.0], 0.5, [7.0, 0.0]).unwrap();
                o["links"][2]["trajectory"] = serde_json::to_value(arc).unwrap();
            }),
            (code::DOCK_ENTRY_SHORT, |o| {
                o["nodes"][2]["arrival_radius"] = json!(2.5);
            }),
            (code::DOCK_RADII_OVERLAP, |o| {
                o["nodes"][1]["arrival_radius"] = json!(1.9);
            }),
            (code::DOCK_ENTRY_SHORT, |o| {
                o["node_arrival_radius"] = json!(2.0);
            }),
            (code::DOCK_ENTRY_SHORT, |o| {
                o["nodes"][2]["position"]["x"] = json!(5.0);
            }),
            (code::DOCK_ROTATION_ALLOWED, |o| {
                o["nodes"][2]["constraints"] = json!(["dock"]);
            }),
            (code::DOCK_NOT_DEAD_END, |o| {
                o["links"]
                    .as_array_mut()
                    .unwrap()
                    .push(link("ac", "a", "c"));
            }),
            (code::DOCK_NOT_DEAD_END, |o| {
                o["links"].as_array_mut().unwrap().remove(3);
            }),
            (code::DOCK_NOT_PRECISE, |o| {
                o["links"][2]["drive"]["precise"] = json!(false);
            }),
            (code::DOCK_HEADING_DIFFERS, |o| {
                o["links"][3]["drive"]["orientation"] = json!(std::f64::consts::PI);
            }),
            (code::DOCK_HEADING_DIFFERS, |o| {
                o["links"][2]["drive"] = json!({ "precise": true });
            }),
        ];
        for (why, spoil) in spoiled {
            let mut overlay = docked();
            spoil(&mut overlay);
            let check = dock_check(&overlay);
            assert_eq!(check.status, CheckStatus::Failed, "{why}");
            assert_eq!(entry_codes(&check, "ports"), [code::DOCK_WRONG, why]);
            let params = check.detail_params.expect("params");
            assert_eq!(params["ports"][0]["params"]["ports"], "R-1 · R-2");
            assert_eq!(params["ports"][0]["params"]["contact"], "c");
        }

        // A port nobody measured from its contact node: the robot would not know
        // where the load surface is. Only that port is named.
        let mut unmeasured = docked();
        unmeasured["ports"][0]
            .as_object_mut()
            .unwrap()
            .remove("contact_offset");
        let check = dock_check(&unmeasured);
        assert_eq!(check.status, CheckStatus::Failed);
        assert_eq!(
            entry_codes(&check, "ports"),
            [code::DOCK_WRONG, code::DOCK_OFFSET_MISSING]
        );
        let params = check.detail_params.expect("params");
        assert_eq!(params["ports"][0]["params"]["ports"], "R-1");

        // A map-fixed heading that keeps the robot facing back into the dock.
        let mut global = docked();
        global["links"][2]["drive"] = json!({ "orientation": std::f64::consts::PI, "orientation_type": "global", "precise": true });
        global["links"][3]["drive"] = json!({ "orientation": std::f64::consts::PI, "orientation_type": "global", "precise": true });
        assert_eq!(dock_check(&global).status, CheckStatus::Passed);

        // A door's two sides stand on the route, not in a dock: their nodes are
        // driven through and carry no dock marks, and the dock check leaves them
        // to the door checks.
        let mut door = docked();
        for (port, node) in [("D-W", "a"), ("D-E", "e")] {
            door["ports"].as_array_mut().unwrap().push(json!({
                "id": port, "node_id": node, "equip_id": "pl-door",
                "direct_comm": { "protocol_id": "p", "protocol_medium": "RF",
                                 "protocol_template": "door" }
            }));
        }
        assert_eq!(dock_check(&door).status, CheckStatus::Passed);
    }

    /// One box declared and one slotted AMR in the roster, so the handling check
    /// has something to pass on.
    fn run(assignments: &Value, overlay: Option<&Value>) -> Vec<CheckResult> {
        evaluate(&Inputs {
            assignments,
            overlay,
            charger_count: 1,
            charger_ratio: 0.3,
            skeletons: &[],
            payloads: &[payload("box", Some("standard_single"))],
            payloads_missing: 0,
            templates_undeclared: &[],
            models: &[model("amr", 1)],
            swap_stations: &[station(Some(1))],
            labels_name_ports: true,
        })
    }

    fn payload(name: &str, handling: Option<&str>) -> DeclaredPayload {
        DeclaredPayload {
            id: Uuid::nil(),
            name: name.to_owned(),
            handling: handling.map(str::to_owned),
            length_m: Some(1.2),
            width_m: Some(1.0),
            weight_kg: Some(40.0),
            height_m: Some(0.15),
            cog_height_m: None,
            on_mismatch: None,
            is_read: true,
        }
    }

    /// One unit of `kind` with `slots` cells, a 480 / 120 minute battery cycle,
    /// 500 mm / 45° deviation limits and a 500 mm stance under a 300 mm deck.
    fn model(kind: &str, slots: usize) -> AssignedModel {
        AssignedModel {
            id: kind.to_owned(),
            name: kind.to_owned(),
            kind: kind.to_owned(),
            slots,
            accepts: None,
            max_payload_kg: None,
            units: 1,
            runtime_min: Some(480),
            charge_time_min: Some(120),
            path_deviation_mm: Some(500),
            heading_deviation_deg: Some(45),
            senses_payload: false,
            support_width_mm: Some(500),
            deck_height_mm: Some(300),
            body_cog_height_mm: Some(250),
        }
    }

    /// `units` robots of one model that run `runtime` minutes and charge in
    /// `charge` minutes.
    fn cycle(units: usize, runtime: i32, charge: i32) -> AssignedModel {
        AssignedModel {
            id: "amr".to_owned(),
            name: "amr".to_owned(),
            kind: "amr".to_owned(),
            slots: 0,
            accepts: None,
            max_payload_kg: None,
            units,
            runtime_min: Some(runtime),
            charge_time_min: Some(charge),
            path_deviation_mm: Some(500),
            heading_deviation_deg: Some(45),
            senses_payload: false,
            support_width_mm: Some(500),
            deck_height_mm: Some(300),
            body_cog_height_mm: Some(250),
        }
    }

    fn station(spares: Option<u32>) -> SwapStation {
        SwapStation {
            name: "swapper".into(),
            spares,
        }
    }

    fn run_swap(models: &[AssignedModel], stations: &[SwapStation]) -> CheckResult {
        let overlay = square();
        evaluate(&Inputs {
            assignments: &roster(1),
            overlay: Some(&overlay),
            charger_count: 1,
            charger_ratio: 0.3,
            skeletons: &[],
            payloads: &[],
            payloads_missing: 0,
            templates_undeclared: &[],
            models,
            swap_stations: stations,
            labels_name_ports: true,
        })
        .into_iter()
        .find(|c| c.key == cat::BATTERY_SWAP_ENOUGH)
        .expect("swap check")
    }

    #[test]
    fn spare_batteries_are_the_ceiling_of_the_charging_share() {
        // No station: a charging solution, nothing to judge.
        let none = run_swap(&[cycle(4, 480, 120)], &[]);
        assert_eq!(none.status, CheckStatus::Skipped);
        // 4 robots × 120 ÷ 480 = 1.0 → 1 spare is enough; 5 robots → 1.25 → 2.
        assert_eq!(
            run_swap(&[cycle(4, 480, 120)], &[station(Some(1))]).status,
            CheckStatus::Passed
        );
        let short = run_swap(&[cycle(5, 480, 120)], &[station(Some(1))]);
        assert_eq!(short.status, CheckStatus::Failed);
        assert_eq!(
            coded(&short),
            (
                Some(code::TOO_FEW_SPARE_BATTERIES),
                Some(&json!({ "spares": 1, "need": 2, "units": 5 }))
            )
        );
        // Spares add up across stations.
        assert_eq!(
            run_swap(&[cycle(5, 480, 120)], &[station(Some(1)), station(Some(1))]).status,
            CheckStatus::Passed
        );
        assert_eq!(
            cat::spec(cat::BATTERY_SWAP_ENOUGH).unwrap().severity,
            cat::GateSeverity::Advisory
        );
    }

    #[test]
    fn swap_check_skips_and_names_what_is_missing() {
        let no_cycle = run_swap(
            &[AssignedModel {
                runtime_min: None,
                ..model("amr", 0)
            }],
            &[station(Some(2))],
        );
        assert_eq!(no_cycle.status, CheckStatus::Skipped);
        assert_eq!(
            coded(&no_cycle),
            (
                Some(code::MODEL_CYCLE_MISSING),
                Some(&json!({ "count": 1, "names": ["amr"] }))
            )
        );
        let no_spares = run_swap(&[cycle(1, 480, 120)], &[station(None)]);
        assert_eq!(no_spares.status, CheckStatus::Skipped);
        assert_eq!(
            coded(&no_spares),
            (
                Some(code::STATION_SPARES_MISSING),
                Some(&json!({ "count": 1, "names": ["swapper"] }))
            )
        );
    }

    fn coded(check: &CheckResult) -> (Option<&str>, Option<&Value>) {
        (check.detail_code.as_deref(), check.detail_params.as_ref())
    }

    fn coded_of<'a>(checks: &'a [CheckResult], key: &str) -> (Option<&'a str>, Option<&'a Value>) {
        coded(checks.iter().find(|c| c.key == key).expect(key))
    }

    /// The codes of the entries under `list` of a check's params, each followed by
    /// those of its reasons (`why`).
    fn entry_codes(check: &CheckResult, list: &str) -> Vec<String> {
        let entries = check
            .detail_params
            .as_ref()
            .and_then(|p| p[list].as_array());
        entries
            .into_iter()
            .flatten()
            .flat_map(|e| {
                let why = e["params"]["why"].as_array().into_iter().flatten();
                std::iter::once(&e["code"]).chain(why.map(|w| &w["code"]))
            })
            .filter_map(|c| c.as_str().map(str::to_owned))
            .collect()
    }

    fn run_deviation(models: &[AssignedModel]) -> CheckResult {
        evaluate(&Inputs {
            assignments: &roster(1),
            overlay: None,
            charger_count: 1,
            charger_ratio: 0.3,
            skeletons: &[],
            payloads: &[],
            payloads_missing: 0,
            templates_undeclared: &[],
            models,
            swap_stations: &[],
            labels_name_ports: true,
        })
        .into_iter()
        .find(|c| c.key == cat::DEVIATION_LIMITS_SET)
        .expect("deviation check")
    }

    /// A driving model without either limit blocks and is named; an arm is not
    /// asked, nor is a model with no unit assigned. The check needs no layout.
    #[test]
    fn a_driving_model_without_deviation_limits_blocks() {
        assert_eq!(
            run_deviation(&[model("amr", 0)]).status,
            CheckStatus::Passed
        );
        for missing in [
            AssignedModel {
                path_deviation_mm: None,
                ..model("amr", 0)
            },
            AssignedModel {
                heading_deviation_deg: None,
                ..model("forklift", 1)
            },
        ] {
            let name = missing.name.clone();
            let failed = run_deviation(&[model("agv", 0), missing]);
            assert_eq!(failed.status, CheckStatus::Failed);
            assert_eq!(
                coded(&failed),
                (
                    Some(code::DEVIATION_LIMITS_MISSING),
                    Some(&json!({ "count": 1, "names": [name] }))
                )
            );
        }
        let arm = AssignedModel {
            path_deviation_mm: None,
            heading_deviation_deg: None,
            ..model("manipulator", 0)
        };
        assert_eq!(run_deviation(&[arm]).status, CheckStatus::Skipped);
        let unassigned = AssignedModel {
            units: 0,
            path_deviation_mm: None,
            ..model("amr", 0)
        };
        assert_eq!(run_deviation(&[unassigned]).status, CheckStatus::Skipped);
        assert_eq!(
            cat::spec(cat::DEVIATION_LIMITS_SET).unwrap().severity,
            cat::GateSeverity::Blocking
        );
    }

    fn run_handling(payloads: &[DeclaredPayload], models: &[AssignedModel]) -> CheckResult {
        let overlay = square();
        let checks = evaluate(&Inputs {
            assignments: &roster(1),
            overlay: Some(&overlay),
            charger_count: 1,
            charger_ratio: 0.3,
            skeletons: &[],
            payloads,
            payloads_missing: 0,
            templates_undeclared: &[],
            models,
            swap_stations: &[],
            labels_name_ports: true,
        });
        checks
            .into_iter()
            .find(|c| c.key == cat::PAYLOAD_HANDLING_COVERED)
            .expect("handling check")
    }

    /// A policy saved before Solution checked on saving: a value the fleet
    /// would refuse blocks the promotion, keys no option has only advise.
    #[test]
    fn the_policy_is_read_as_the_fleet_takes_it_over() {
        let none = policy_checks(None);
        assert_eq!(status(&none, cat::POLICY_VALID), CheckStatus::Passed);
        assert_eq!(status(&none, cat::POLICY_KEYS_KNOWN), CheckStatus::Passed);

        let bad = policy_checks(Some(&json!({ "traffic": { "laden": "never" } })));
        assert_eq!(status(&bad, cat::POLICY_VALID), CheckStatus::Failed);
        assert_eq!(status(&bad, cat::POLICY_KEYS_KNOWN), CheckStatus::Skipped);

        let typo = policy_checks(Some(&json!({ "charge": { "lowsoc": 0.2 } })));
        assert_eq!(status(&typo, cat::POLICY_VALID), CheckStatus::Passed);
        assert_eq!(status(&typo, cat::POLICY_KEYS_KNOWN), CheckStatus::Failed);
        assert!(detail(&typo, cat::POLICY_KEYS_KNOWN).contains("charge.lowsoc"));
    }

    /// A port of its own is asked for only where a payload is put away, by the policy or by a
    /// type above it; it is a port of the layout that is on and takes payloads. Nothing of it
    /// blocks a promotion.
    #[test]
    fn a_payload_is_put_away_at_a_port_that_takes_it() {
        let seeded = |name: &str| -> probe_world::ProtocolBody {
            let body = match name {
                "gives" => json!([{ "name": "1", "timeout_s": 5, "expect": ["READY"] }]),
                _ => json!([{ "name": "1", "timeout_s": 5, "expect_off": ["READY"] }]),
            };
            serde_json::from_value(json!({
                "signals": {
                    "robot_to_equipment": [],
                    "equipment_to_robot": [{ "bit": 0, "name": "READY", "behavior": "STATE_MIRROR", "role": "material" }]
                },
                "stages": body
            }))
            .expect("a body")
        };
        let pinned = |id: &str| PinnedProtocol::new(id.into(), 1, "IR".into(), false, seeded(id));
        let protocols = [pinned("gives"), pinned("takes")];
        let mut overlay = square();
        let runs = |protocol: &str| json!({ "protocol_id": protocol });
        overlay["ports"] = json!([
            { "id": "P-OK", "node_id": "a" },
            { "id": "P-TAKES", "node_id": "a", "direct_comm": runs("takes") },
            { "id": "P-GIVES", "node_id": "a", "direct_comm": runs("gives") },
            { "id": "P-OFF", "node_id": "a", "enabled": false },
            { "id": "P-NOWHERE", "node_id": "gone" },
        ]);
        let judge = |policy: Value, of_type: Option<OnMismatch>, overlay: Option<&Value>| {
            let typed = DeclaredPayload {
                on_mismatch: of_type,
                ..payload("box", None)
            };
            put_away_check(Some(&policy), &[typed], overlay, &protocols)
        };
        let at = |port: &str| json!({ "payload_hold": { "on_mismatch": "put_away", "put_away_at": port } });
        for (port, code) in [
            ("P-OK", None),
            ("P-TAKES", None),
            ("P-GIVES", Some(code::PUT_AWAY_PORT_TAKES_NONE)),
            ("P-NOWHERE", Some(code::PUT_AWAY_PORT_TAKES_NONE)),
            ("P-OFF", Some(code::PUT_AWAY_PORT_ABSENT)),
            ("P-GONE", Some(code::PUT_AWAY_PORT_ABSENT)),
        ] {
            let check = judge(at(port), None, Some(&overlay));
            assert_eq!(check.detail_code.as_deref(), code, "{port}");
            let failed = check.status == CheckStatus::Failed;
            assert_eq!(failed, code.is_some(), "{port}");
        }

        let unnamed = json!({ "payload_hold": { "on_mismatch": "put_away" } });
        let nothing = Some(code::NOTHING_PUT_AWAY);
        let none_named = Some(code::PUT_AWAY_PORT_UNNAMED);
        for (policy, of_type, code) in [
            (unnamed.clone(), None, none_named),
            (json!({}), Some(OnMismatch::PutAway), none_named),
            (json!({}), None, nothing),
            (unnamed, Some(OnMismatch::Wait), nothing),
            (json!({ "work": 1 }), None, Some(code::POLICY_UNREAD)),
        ] {
            let check = judge(policy.clone(), of_type, Some(&overlay));
            assert_eq!(check.detail_code.as_deref(), code, "{policy} {of_type:?}");
        }

        // A type nobody reads is never found to be another payload, whatever it says.
        let unread = |of_type| DeclaredPayload {
            on_mismatch: of_type,
            is_read: false,
            ..payload("bin", None)
        };
        let says = json!({ "payload_hold": { "on_mismatch": "put_away" } });
        for types in [
            vec![],
            vec![unread(None), unread(Some(OnMismatch::PutAway))],
        ] {
            let check = put_away_check(Some(&says), &types, Some(&overlay), &protocols);
            assert_eq!(check.status, CheckStatus::Skipped);
            assert_eq!(check.detail_code.as_deref(), nothing);
        }
        let undrawn = judge(at("P-OK"), None, None);
        assert_eq!(undrawn.status, CheckStatus::Skipped);
        assert_eq!(
            cat::spec(cat::PUT_AWAY_PORT_USABLE).unwrap().severity,
            cat::GateSeverity::Advisory
        );
    }

    /// A port the fleet would send no robot to is none to put payloads away at: one inside a
    /// `safety` zone, one of equipment that is off, and a door's, which nothing but the body
    /// of its protocol may tell. A `restricted` zone is one a robot may end in.
    #[test]
    fn a_payload_is_put_away_only_where_the_fleet_sends_a_robot() {
        let through = serde_json::from_value(json!({
            "signals": { "robot_to_equipment": [], "equipment_to_robot": [] },
            "stages": [{ "name": "1", "timeout_s": 5, "action": "pass" }]
        }));
        let through = through.expect("a body");
        let door = PinnedProtocol::new("door".into(), 1, "IR".into(), false, through);
        let around = |x: f64, y: f64| {
            let (w, e, s, n) = (x - 0.2, x + 0.2, y - 0.2, y + 0.2);
            json!([[w, s], [e, s], [e, n], [w, n]])
        };
        let mut overlay = square();
        overlay["zones"] = json!([
            { "id": "Z-S", "taxonomy": "safety", "polygon": around(1.0, 1.0) },
            { "id": "Z-R", "taxonomy": "restricted", "polygon": around(0.0, 1.0) },
        ]);
        overlay["equipments"] = json!([{ "id": "E-ON" }, { "id": "E-OFF", "enabled": false }]);
        overlay["ports"] = json!([
            { "id": "P-SAFETY", "node_id": "c" },
            { "id": "P-RESTRICTED", "node_id": "d" },
            { "id": "P-UNIT-ON", "node_id": "a", "equip_id": "E-ON" },
            { "id": "P-UNIT-OFF", "node_id": "a", "equip_id": "E-OFF" },
            { "id": "P-DOOR", "node_id": "a", "direct_comm": { "protocol_id": "door" } },
            { "id": "P-FLEET-DOOR", "node_id": "a",
              "direct_comm": { "protocol_id": "door", "executor": "fleet" } },
        ]);
        for (port, code) in [
            ("P-SAFETY", Some(code::PUT_AWAY_PORT_TAKES_NONE)),
            ("P-RESTRICTED", None),
            ("P-UNIT-ON", None),
            ("P-UNIT-OFF", Some(code::PUT_AWAY_PORT_ABSENT)),
            ("P-DOOR", Some(code::PUT_AWAY_PORT_TAKES_NONE)),
            ("P-FLEET-DOOR", Some(code::PUT_AWAY_PORT_TAKES_NONE)),
        ] {
            let policy =
                json!({ "payload_hold": { "on_mismatch": "put_away", "put_away_at": port } });
            let types = [payload("box", None)];
            let doors = std::slice::from_ref(&door);
            let check = put_away_check(Some(&policy), &types, Some(&overlay), doors);
            assert_eq!(check.detail_code.as_deref(), code, "{port}");
        }
    }

    fn status(checks: &[CheckResult], key: &str) -> CheckStatus {
        checks.iter().find(|c| c.key == key).expect(key).status
    }

    fn detail(checks: &[CheckResult], key: &str) -> String {
        checks
            .iter()
            .find(|c| c.key == key)
            .expect(key)
            .detail
            .clone()
            .unwrap_or_default()
    }

    #[test]
    fn a_clean_layout_with_a_robot_passes_every_field_check() {
        let mut overlay = square();
        overlay["equipments"] = json!([{ "equipment_type": "Charger" }]);
        let checks = run(&roster(1), Some(&overlay));
        for c in &checks {
            assert_eq!(c.status, CheckStatus::Passed, "{} — {:?}", c.key, c.detail);
        }
    }

    #[test]
    fn no_overlay_skips_the_layout_checks_but_still_judges_the_roster() {
        let checks = run(&json!([]), None);
        assert_eq!(status(&checks, cat::ROBOTS_ASSIGNED), CheckStatus::Failed);
        assert_eq!(status(&checks, cat::ROBOTS_FIT_NODES), CheckStatus::Skipped);
        assert_eq!(status(&checks, cat::LINKS_UNIQUE), CheckStatus::Skipped);
        assert_eq!(
            status(&checks, cat::INSTRUCTION_TARGETS_RESOLVE),
            CheckStatus::Skipped
        );
    }

    #[test]
    fn an_empty_roster_fails_and_an_oversized_one_fails_the_node_fit() {
        let overlay = square();
        let checks = run(&json!([]), Some(&overlay));
        assert_eq!(status(&checks, cat::ROBOTS_ASSIGNED), CheckStatus::Failed);
        let checks = run(&roster(5), Some(&overlay));
        assert_eq!(status(&checks, cat::ROBOTS_FIT_NODES), CheckStatus::Failed);
        assert_eq!(
            coded_of(&checks, cat::ROBOTS_FIT_NODES),
            (
                Some(code::TOO_FEW_NODES),
                Some(&json!({ "robots": 5, "nodes": 4 }))
            )
        );
        // A disabled node is not a place to stand.
        let mut off = square();
        off["nodes"][3]["enabled"] = json!(false);
        let checks = run(&roster(4), Some(&off));
        assert_eq!(status(&checks, cat::ROBOTS_FIT_NODES), CheckStatus::Failed);
    }

    /// A model needs one charger that takes it: a list that names it, or no list.
    /// A switched-off charger takes nothing, and no charger at all is not asked.
    #[test]
    fn each_assigned_model_needs_a_charger_that_takes_it() {
        let verdict = |equipments: Value| {
            let mut overlay = square();
            overlay["equipments"] = equipments;
            chargers_take_models(overlay.as_object().unwrap(), &[model("amr", 1)])
        };
        let charger = |list: Value| json!({ "equipment_type": "Charger", "charge_models": list });
        let failed = verdict(json!([charger(json!(["other"])), charger(json!([]))]));
        assert_eq!(failed.status, CheckStatus::Failed, "{failed:?}");
        assert_eq!(
            failed.detail_code.as_deref(),
            Some(code::MODELS_WITHOUT_CHARGER)
        );
        for passing in [
            json!([charger(json!(["other"])), charger(json!(["amr"]))]),
            json!([charger(json!([])), { "equipment_type": "charger" }]),
        ] {
            assert_eq!(verdict(passing).status, CheckStatus::Passed);
        }
        let mut off = charger(json!(["amr"]));
        off["enabled"] = json!(false);
        let failed = verdict(json!([charger(json!([])), off]));
        assert_eq!(failed.status, CheckStatus::Failed, "{failed:?}");
        for none in [json!([]), json!([{ "equipment_type": "Conveyor" }])] {
            assert_eq!(verdict(none).status, CheckStatus::Skipped);
        }
    }

    #[test]
    fn chargers_are_ceil_of_ratio_times_robots() {
        // 4 robots × 0.3 = 1.2 → 2 chargers needed; one is short, two is enough.
        let overlay = square();
        let short = evaluate(&Inputs {
            assignments: &roster(4),
            overlay: Some(&overlay),
            charger_count: 1,
            charger_ratio: 0.3,
            skeletons: &[],
            payloads: &[],
            payloads_missing: 0,
            templates_undeclared: &[],
            models: &[],
            swap_stations: &[],
            labels_name_ports: true,
        });
        assert_eq!(status(&short, cat::CHARGERS_ENOUGH), CheckStatus::Failed);
        assert_eq!(
            coded_of(&short, cat::CHARGERS_ENOUGH),
            (
                Some(code::TOO_FEW_CHARGERS),
                Some(&json!({ "chargers": 1, "need": 2, "robots": 4, "percent": 30 }))
            )
        );
        let enough = evaluate(&Inputs {
            assignments: &roster(4),
            overlay: Some(&overlay),
            charger_count: 2,
            charger_ratio: 0.3,
            skeletons: &[],
            payloads: &[],
            payloads_missing: 0,
            templates_undeclared: &[],
            models: &[],
            swap_stations: &[],
            labels_name_ports: true,
        });
        assert_eq!(status(&enough, cat::CHARGERS_ENOUGH), CheckStatus::Passed);
        assert_eq!(
            cat::spec(cat::CHARGERS_ENOUGH).unwrap().severity,
            cat::GateSeverity::Advisory
        );
    }

    #[test]
    fn a_second_link_on_the_same_pair_is_named_with_its_twin() {
        let mut overlay = square();
        overlay["links"]
            .as_array_mut()
            .unwrap()
            .push(link("ab2", "a", "b"));
        let checks = run(&roster(1), Some(&overlay));
        assert_eq!(status(&checks, cat::LINKS_UNIQUE), CheckStatus::Failed);
        assert!(detail(&checks, cat::LINKS_UNIQUE).contains("ab2 = ab (a→b)"));
        // The way back is its own lane, not a duplicate.
        let mut back = square();
        back["links"]
            .as_array_mut()
            .unwrap()
            .push(link("ba", "b", "a"));
        assert_eq!(
            status(&run(&roster(1), Some(&back)), cat::LINKS_UNIQUE),
            CheckStatus::Passed
        );
    }

    #[test]
    fn zero_speed_fails_and_unspecified_speed_passes() {
        let mut overlay = square();
        overlay["links"][0]["speed_limit"] = json!(0);
        overlay["links"][1]["speed_limit"] = json!(1.5);
        let checks = run(&roster(1), Some(&overlay));
        assert_eq!(
            status(&checks, cat::LINK_SPEED_POSITIVE),
            CheckStatus::Failed
        );
        assert!(detail(&checks, cat::LINK_SPEED_POSITIVE).contains("ab"));
        assert!(!detail(&checks, cat::LINK_SPEED_POSITIVE).contains("bc"));
    }

    #[test]
    fn crossing_links_are_reported_and_a_shared_node_is_not_a_crossing() {
        // Diagonals of the square cross at the centre where there is no node.
        let mut overlay = square();
        overlay["links"]
            .as_array_mut()
            .unwrap()
            .push(link("ac", "a", "c"));
        overlay["links"]
            .as_array_mut()
            .unwrap()
            .push(link("bd", "b", "d"));
        let checks = run(&roster(1), Some(&overlay));
        assert_eq!(
            status(&checks, cat::LINKS_NOT_CROSSING),
            CheckStatus::Failed
        );
        assert!(detail(&checks, cat::LINKS_NOT_CROSSING).contains("ac × bd"));
        // Two links meeting at a node, and a link lying on top of a shorter
        // collinear one from the same node.
        let mut lane = json!({
            "nodes": [node("a", 0.0, 0.0), node("b", 1.0, 0.0), node("c", 2.0, 0.0)],
            "links": [link("ab", "a", "b"), link("bc", "b", "c"), link("cb", "c", "b"), link("ba", "b", "a")]
        });
        assert_eq!(
            status(&run(&roster(1), Some(&lane)), cat::LINKS_NOT_CROSSING),
            CheckStatus::Passed
        );
        lane["links"]
            .as_array_mut()
            .unwrap()
            .push(link("ac", "a", "c"));
        let checks = run(&roster(1), Some(&lane));
        assert_eq!(
            status(&checks, cat::LINKS_NOT_CROSSING),
            CheckStatus::Failed
        );
        assert!(
            detail(&checks, cat::LINKS_NOT_CROSSING).contains("ab × ac"),
            "{}",
            detail(&checks, cat::LINKS_NOT_CROSSING)
        );
    }

    #[test]
    fn a_port_on_a_node_nothing_drives_into_is_unreachable() {
        // `e` is enabled and linked only outward, so a port there cannot be served.
        let mut overlay = square();
        overlay["nodes"]
            .as_array_mut()
            .unwrap()
            .push(node("e", 2.0, 0.0));
        overlay["links"]
            .as_array_mut()
            .unwrap()
            .push(link("eb", "e", "b"));
        overlay["ports"]
            .as_array_mut()
            .unwrap()
            .push(json!({ "id": "P2", "node_id": "e" }));
        let checks = run(&roster(1), Some(&overlay));
        assert_eq!(status(&checks, cat::PORT_REACHABLE), CheckStatus::Failed);
        let params = coded_of(&checks, cat::PORT_REACHABLE).1.expect("params");
        assert_eq!(params["ports"][0]["code"], code::PORT_NO_INBOUND);
        assert_eq!(
            params["ports"][0]["params"],
            json!({ "port": "P2", "node": "e" })
        );
        // A port on a switched-off node, and a switched-off port on it (ignored).
        let mut off = square();
        off["nodes"][1]["enabled"] = json!(false);
        off["ports"]
            .as_array_mut()
            .unwrap()
            .push(json!({ "id": "P3", "node_id": "b", "enabled": false }));
        let checks = run(&roster(1), Some(&off));
        let params = coded_of(&checks, cat::PORT_REACHABLE).1.expect("params");
        assert_eq!(params["count"], 1);
        assert_eq!(params["ports"][0]["code"], code::PORT_NODE_OFF);
        assert_eq!(
            params["ports"][0]["params"],
            json!({ "port": "inbound", "node": "b" })
        );
        // A lone node is its own destination.
        let lone =
            json!({ "nodes": [node("a", 0.0, 0.0)], "ports": [{ "id": "P", "node_id": "a" }] });
        assert_eq!(
            status(&run(&roster(1), Some(&lone)), cat::PORT_REACHABLE),
            CheckStatus::Passed
        );
    }

    #[test]
    fn an_addressed_port_without_a_protocol_is_silent() {
        let mut overlay = square();
        overlay["ports"] = json!([
            { "id": "P1", "node_id": "b", "comm_id": "RF-01" },
            { "id": "P2", "node_id": "b", "comm_id": "RF-02", "direct_comm": { "protocol_id": "p" } },
            { "id": "P3", "node_id": "b" },
            { "id": "P4", "node_id": "b", "comm_id": "RF-04", "enabled": false }
        ]);
        let checks = run(&roster(1), Some(&overlay));
        assert_eq!(
            status(&checks, cat::RF_PORT_HAS_PROTOCOL),
            CheckStatus::Failed
        );
        assert_eq!(
            coded_of(&checks, cat::RF_PORT_HAS_PROTOCOL),
            (
                Some(code::PORTS_WITHOUT_PROTOCOL),
                Some(&json!({ "count": 1, "names": ["P1"] }))
            )
        );
    }

    /// Named: two units with one port each at one node, a level a stack has twice,
    /// and a port without a level in a stack. Not named: the levels of a rack, a
    /// floor spot, and a port switched off.
    #[test]
    fn equipment_ports_of_one_node_differ_in_level() {
        let told_apart = |ports: Value| {
            let mut overlay = square();
            overlay["ports"] = ports;
            let checks = run(&roster(1), Some(&overlay));
            let (code, params) = coded_of(&checks, cat::PORTS_TOLD_APART);
            (
                status(&checks, cat::PORTS_TOLD_APART),
                code.map(str::to_owned),
                params.cloned(),
            )
        };
        let port = |id: &str, node: &str, level: Option<i32>| {
            let mut port = json!({ "id": id, "node_id": node, "equip_id": format!("eq-{id}") });
            if let Some(level) = level {
                port["level"] = json!(level);
            }
            port
        };
        let (failed, code, params) = told_apart(json!([
            port("P1", "b", None),
            port("P2", "b", None),
            port("R1", "c", Some(0)),
            port("R2", "c", Some(1)),
            port("R3", "c", Some(1)),
            port("S1", "d", Some(0)),
            port("S2", "d", None),
        ]));
        assert_eq!(failed, CheckStatus::Failed);
        assert_eq!(code.as_deref(), Some(code::PORTS_ALIKE));
        let params = params.expect("params");
        assert_eq!(params["count"], 3);
        let named: Vec<_> = params["nodes"]
            .as_array()
            .expect("nodes")
            .iter()
            .map(|n| (n["params"]["node"].clone(), n["params"]["ports"].clone()))
            .collect();
        assert_eq!(
            named,
            [
                (json!("b"), json!(["P1", "P2"])),
                (json!("c"), json!(["R2", "R3"])),
                (json!("d"), json!(["S2"])),
            ]
        );

        let mut off = port("P2", "b", None);
        off["enabled"] = json!(false);
        let fine = told_apart(json!([
            port("P1", "b", None),
            off,
            { "id": "spot", "node_id": "b" },
            port("R1", "c", Some(0)),
            port("R2", "c", Some(1)),
        ]));
        assert_eq!(fine, (CheckStatus::Passed, None, None));
    }

    #[test]
    fn a_signal_less_port_needs_a_sensor_at_the_port_or_on_a_robot() {
        let none = |id: &str, senses: bool| {
            let mut port = json!({ "id": id, "node_id": "b",
                                   "direct_comm": { "protocol_id": "p", "protocol_medium": "NONE" } });
            if senses {
                port["senses_payload"] = json!(true);
            }
            port
        };
        let mut overlay = square();
        overlay["ports"] = json!([
            none("bare", false),
            none("sensed", true),
            { "id": "radio", "node_id": "b", "comm_id": "RF-01",
              "direct_comm": { "protocol_id": "q", "protocol_medium": "RF" } },
            { "id": "off", "node_id": "b", "enabled": false,
              "direct_comm": { "protocol_id": "p", "protocol_medium": "NONE" } }
        ]);
        let check = |overlay: &Value, models: &[AssignedModel]| {
            let checks = evaluate(&Inputs {
                assignments: &roster(1),
                overlay: Some(overlay),
                charger_count: 1,
                charger_ratio: 0.3,
                skeletons: &[],
                payloads: &[],
                payloads_missing: 0,
                templates_undeclared: &[],
                models,
                swap_stations: &[],
                labels_name_ports: true,
            });
            let result = checks
                .into_iter()
                .find(|c| c.key == cat::SIGNAL_LESS_PORT_EVIDENCE)
                .unwrap();
            (result.status, result.detail_params)
        };
        // Only the port with neither a sensor of its own nor a sensing robot is named.
        let (status, params) = check(&overlay, &[model("amr", 1)]);
        assert_eq!(status, CheckStatus::Failed);
        assert_eq!(params, Some(json!({ "count": 1, "names": ["bare"] })));
        // A robot that senses payloads covers every port it may work.
        let mut sensing = model("amr", 1);
        sensing.senses_payload = true;
        assert_eq!(check(&overlay, &[sensing]).0, CheckStatus::Passed);
        // No port over NONE, nothing to ask.
        overlay["ports"] = json!([none("sensed", true)]);
        assert_eq!(check(&overlay, &[model("amr", 1)]).0, CheckStatus::Passed);
    }

    #[test]
    fn literal_targets_must_name_a_node_or_a_port_and_placeholders_are_not_judged() {
        let overlay = square();
        let skeletons = vec![(
            "inbound".to_owned(),
            json!([
                { "kind": "Primitive", "action": "move", "target": "{from}" },
                { "kind": "Primitive", "action": "move", "target": "a" },
                { "kind": "Primitive", "action": "pick", "target": "inbound" },
                { "kind": "Primitive", "action": "drop", "target": "N-99" }
            ]),
        )];
        let checks = evaluate(&Inputs {
            assignments: &roster(1),
            overlay: Some(&overlay),
            charger_count: 1,
            charger_ratio: 0.3,
            skeletons: &skeletons,
            payloads: &[],
            payloads_missing: 0,
            templates_undeclared: &[],
            models: &[],
            swap_stations: &[],
            labels_name_ports: true,
        });
        assert_eq!(
            status(&checks, cat::INSTRUCTION_TARGETS_RESOLVE),
            CheckStatus::Failed
        );
        let (why, params) = coded_of(&checks, cat::INSTRUCTION_TARGETS_RESOLVE);
        assert_eq!(why, Some(code::TARGETS_UNRESOLVED));
        let params = params.expect("params");
        assert_eq!(params["count"], 1);
        assert_eq!(
            params["steps"][0]["params"],
            json!({ "name": "inbound", "step": 4, "target": "N-99" })
        );
    }

    /// A port's label stands for it only where the site lets an order use
    /// labels, and only when one port carries it — the fleet reads it the same way.
    #[test]
    fn a_port_label_resolves_only_under_label_naming_and_only_when_unique() {
        let judge = |overlay: &Value, labels: bool| {
            let skeletons = vec![(
                "inbound".to_owned(),
                json!([{ "kind": "Primitive", "action": "pick", "target": "inbound" }]),
            )];
            let checks = evaluate(&Inputs {
                assignments: &roster(1),
                overlay: Some(overlay),
                charger_count: 1,
                charger_ratio: 0.3,
                skeletons: &skeletons,
                payloads: &[],
                payloads_missing: 0,
                templates_undeclared: &[],
                models: &[],
                swap_stations: &[],
                labels_name_ports: labels,
            });
            status(&checks, cat::INSTRUCTION_TARGETS_RESOLVE)
        };
        let overlay = square();
        assert_eq!(judge(&overlay, true), CheckStatus::Passed);
        assert_eq!(judge(&overlay, false), CheckStatus::Failed);
        let mut twice = square();
        twice["ports"] = json!([
            { "id": "P1", "label": "inbound", "node_id": "b" },
            { "id": "P2", "label": "inbound", "node_id": "b" }
        ]);
        assert_eq!(judge(&twice, true), CheckStatus::Failed);
        // A port switched off still carries its label: the fleet counts it.
        twice["ports"][1]["enabled"] = json!(false);
        assert_eq!(judge(&twice, true), CheckStatus::Failed);
        // An id the site has, even switched off, is read as that id, not as
        // another port's label.
        let mut shadowed = square();
        shadowed["ports"] = json!([
            { "id": "P1", "label": "inbound", "node_id": "b" },
            { "id": "inbound", "node_id": "b", "enabled": false }
        ]);
        assert_eq!(judge(&shadowed, true), CheckStatus::Failed);
    }

    /// A template with a step the fleet cannot run is not installed at all, so
    /// the gate counts it with the templates that have no step.
    #[test]
    fn a_template_with_a_step_the_fleet_cannot_run_fails_the_gate() {
        let judge = |skeleton: Value| {
            let skeletons = vec![("legacy".to_owned(), skeleton)];
            let checks = evaluate(&Inputs {
                assignments: &roster(1),
                overlay: Some(&square()),
                charger_count: 1,
                charger_ratio: 0.3,
                skeletons: &skeletons,
                payloads: &[],
                payloads_missing: 0,
                templates_undeclared: &[],
                models: &[],
                swap_stations: &[],
                labels_name_ports: true,
            });
            status(&checks, cat::JOB_TEMPLATES_HAVE_STEPS)
        };
        let ok = json!([{ "kind": "Primitive", "action": "pick", "target": "a" }]);
        assert_eq!(judge(ok), CheckStatus::Passed);
        let unknown_action = json!([
            { "kind": "Primitive", "action": "pick", "target": "a" },
            { "kind": "Primitive", "action": "place", "target": "a" }
        ]);
        assert_eq!(judge(unknown_action), CheckStatus::Failed);
        let pack_nowhere = json!([{ "kind": "PackRef", "pack_id": uuid::Uuid::nil() }]);
        assert_eq!(judge(pack_nowhere), CheckStatus::Failed);
    }

    #[test]
    fn a_pallet_needs_a_forklift_and_a_box_needs_a_slot_and_no_declaration_is_skipped() {
        assert_eq!(run_handling(&[], &[]).status, CheckStatus::Skipped);
        let pallet = [payload("pallet", Some("fork_stacked"))];
        let amr = [model("amr", 1)];
        let c = run_handling(&pallet, &amr);
        assert_eq!(c.status, CheckStatus::Failed);
        assert_eq!(coded(&c).0, Some(code::PAYLOADS_UNCARRIED));
        assert_eq!(entry_codes(&c, "payloads"), [code::PAYLOAD_NO_FORKLIFT]);
        let fork = [model("forklift", 0)];
        assert_eq!(run_handling(&pallet, &fork).status, CheckStatus::Passed);
        // A box on a forklift with no slots: nothing on board to put it in.
        let boxed = [payload("box", Some("standard_single"))];
        assert_eq!(run_handling(&boxed, &fork).status, CheckStatus::Failed);
        assert_eq!(run_handling(&boxed, &amr).status, CheckStatus::Passed);
        // A model no unit of which is assigned carries nothing.
        let idle = [AssignedModel {
            units: 0,
            ..model("amr", 1)
        }];
        assert_eq!(run_handling(&boxed, &idle).status, CheckStatus::Failed);
        // No handling code = unknown, never a pass.
        let blank = [payload("unnamed", None)];
        let c = run_handling(&blank, &amr);
        assert_eq!(c.status, CheckStatus::Skipped);
        assert_eq!(
            coded(&c),
            (
                Some(code::PAYLOAD_HANDLING_MISSING),
                Some(&json!({ "count": 1, "names": ["unnamed"] }))
            )
        );
    }

    /// One robot must do all of it, as the fleet judges its orders: carry the way the
    /// payload is handled, have a slot that takes it, and bear its weight. What is not
    /// entered is not judged.
    #[test]
    fn a_payload_needs_one_robot_whose_slot_takes_it_and_that_bears_it() {
        let roll = DeclaredPayload {
            id: Uuid::from_u128(7),
            weight_kg: Some(800.0),
            ..payload("roll", Some("standard_single"))
        };
        let robot = |accepts: Option<Uuid>, rated: Option<f64>| AssignedModel {
            accepts: accepts.map(|id| BTreeSet::from([id])),
            max_payload_kg: rated,
            ..model("amr", 1)
        };
        let (takes, other) = (Some(roll.id), Some(Uuid::from_u128(8)));
        let too_heavy = Some((code::PAYLOAD_TOO_HEAVY, "too heavy at 800 kg"));
        for (robots, why) in [
            (vec![robot(None, None)], None),
            (vec![robot(takes, Some(800.0))], None),
            (
                vec![
                    robot(other, None),
                    robot(None, Some(799.0)),
                    robot(takes, None),
                ],
                None,
            ),
            (
                vec![robot(other, Some(1500.0))],
                Some((code::PAYLOAD_NO_SLOT_TAKES, "no slot takes it")),
            ),
            (vec![robot(takes, Some(600.0))], too_heavy),
            // One takes it and another bears it: neither carries it.
            (
                vec![robot(takes, Some(600.0)), robot(other, Some(1500.0))],
                too_heavy,
            ),
        ] {
            let c = run_handling(std::slice::from_ref(&roll), &robots);
            let Some((reason, why)) = why else {
                assert_eq!(c.status, CheckStatus::Passed, "{robots:?}: {c:?}");
                continue;
            };
            assert_eq!(c.status, CheckStatus::Failed, "{robots:?}: {c:?}");
            assert_eq!(coded(&c).0, Some(code::PAYLOADS_UNCARRIED));
            assert_eq!(entry_codes(&c, "payloads"), [reason], "{robots:?}");
            assert!(c.detail.as_deref().unwrap().contains(why), "{c:?}");
        }

        // How it is handled is not entered; that nobody bears it is known all the same.
        let blank = DeclaredPayload {
            handling: None,
            ..roll
        };
        let c = run_handling(&[blank], &[robot(None, Some(600.0))]);
        assert_eq!(c.status, CheckStatus::Failed, "{c:?}");
    }

    /// A forklift with no deck at all is not judged by what a slot takes.
    #[test]
    fn a_pallet_too_heavy_for_the_forklift_is_not_covered() {
        let pallet = DeclaredPayload {
            weight_kg: Some(1200.0),
            ..payload("pallet", Some("fork_stacked"))
        };
        let fork = |rated| {
            [AssignedModel {
                max_payload_kg: Some(rated),
                ..model("forklift", 0)
            }]
        };
        let pallet = std::slice::from_ref(&pallet);
        assert_eq!(
            run_handling(pallet, &fork(1500.0)).status,
            CheckStatus::Passed
        );
        assert_eq!(
            run_handling(pallet, &fork(1000.0)).status,
            CheckStatus::Failed
        );
    }

    /// A job template naming a payload type the solution does not declare fails whatever
    /// else is declared: every order from it would be refused.
    #[test]
    fn a_template_carrying_an_undeclared_payload_fails_the_coverage() {
        let templates = ["Feed line 2".to_owned()];
        for payloads in [&[][..], &[payload("box", Some("standard_single"))][..]] {
            let c = payload_handling_covered(payloads, 0, &templates, &[model("amr", 1)]);
            assert_eq!(c.status, CheckStatus::Failed, "{c:?}");
            assert_eq!(
                coded(&c),
                (
                    Some(code::JOB_TEMPLATE_PAYLOAD_UNDECLARED),
                    Some(&json!({ "count": 1, "names": ["Feed line 2"] }))
                )
            );
            assert!(
                c.detail.as_deref().unwrap().contains("Feed line 2"),
                "{c:?}"
            );
        }
    }

    #[test]
    fn wait_nodes_are_service_points_or_nodes_inside_wait_zones() {
        let mut overlay = square();
        // Two robots, one service point (`a`).
        let c = run(&roster(2), Some(&overlay));
        assert_eq!(status(&c, cat::WAIT_NODES_ENOUGH), CheckStatus::Failed);
        assert_eq!(
            coded_of(&c, cat::WAIT_NODES_ENOUGH),
            (
                Some(code::TOO_FEW_WAIT_NODES),
                Some(&json!({ "nodes": 1, "robots": 2 }))
            )
        );
        // Plus a wait zone around `c`.
        overlay["zones"] = json!([{ "id": "w", "taxonomy": "wait",
            "polygon": [[0.9, 0.9], [1.1, 0.9], [1.1, 1.1], [0.9, 1.1]] }]);
        let c = run(&roster(2), Some(&overlay));
        assert_eq!(status(&c, cat::WAIT_NODES_ENOUGH), CheckStatus::Passed);
        // A disabled zone does not count.
        overlay["zones"][0]["enabled"] = json!(false);
        let c = run(&roster(2), Some(&overlay));
        assert_eq!(status(&c, cat::WAIT_NODES_ENOUGH), CheckStatus::Failed);
    }

    /// Each model's robots are counted against the wait nodes it may use: a
    /// node's own list, else its wait zone's, none meaning every model. See
    /// ADR-104.
    #[test]
    fn wait_nodes_are_counted_per_model_where_lists_limit_them() {
        let mut overlay = square();
        for n in 0..4 {
            overlay["nodes"][n]["service_point"] = json!(true);
        }
        overlay["nodes"][0]["wait_models"] = json!(["lift"]);
        overlay["nodes"][1]["wait_models"] = json!(["lift"]);
        overlay["zones"] = json!([{ "id": "w", "taxonomy": "wait", "wait_models": ["roll"],
            "polygon": [[0.9, 0.9], [1.1, 0.9], [1.1, 1.1], [0.9, 1.1]] }]);
        let judge = |lifts: usize, rolls: usize| {
            let models = [
                AssignedModel {
                    units: lifts,
                    ..model("lift", 1)
                },
                AssignedModel {
                    units: rolls,
                    ..model("roll", 1)
                },
            ];
            let layout = Layout::read(overlay.as_object().unwrap());
            wait_nodes_enough(&layout, lifts + rolls, &models)
        };
        // `lift` waits on the two nodes listing it and the one open node;
        // `roll` on the zone's node and the open one.
        assert_eq!(judge(3, 1).status, CheckStatus::Passed);
        assert_eq!(judge(2, 2).status, CheckStatus::Passed);
        let short = judge(1, 3);
        assert_eq!(short.status, CheckStatus::Failed);
        assert_eq!(
            short.detail_code.as_deref(),
            Some(cat::detail_codes::WAIT_NODES_SHORT_FOR_MODEL)
        );
        assert_eq!(
            short.detail_params,
            Some(json!({ "count": 1, "names": ["roll 2/3"] }))
        );
    }

    #[test]
    fn a_wait_node_inside_a_zone_routes_keep_out_of_does_not_count() {
        for taxonomy in ["restricted", "safety"] {
            let mut overlay = square();
            overlay["nodes"][2]["service_point"] = json!(true);
            overlay["zones"] = json!([{ "id": "k", "taxonomy": taxonomy,
                "polygon": [[0.9, 0.9], [1.1, 0.9], [1.1, 1.1], [0.9, 1.1]] }]);
            let c = run(&roster(2), Some(&overlay));
            assert_eq!(
                status(&c, cat::WAIT_NODES_ENOUGH),
                CheckStatus::Failed,
                "{taxonomy}"
            );
            overlay["zones"][0]["enabled"] = json!(false);
            let c = run(&roster(2), Some(&overlay));
            assert_eq!(
                status(&c, cat::WAIT_NODES_ENOUGH),
                CheckStatus::Passed,
                "{taxonomy} switched off"
            );
        }
    }

    #[test]
    fn a_wait_node_does_not_count_where_the_fleet_would_not_park_a_robot() {
        for mark in ["no-stop", "charging-only", "dock"] {
            let mut overlay = square();
            overlay["nodes"][2]["service_point"] = json!(true);
            let c = run(&roster(2), Some(&overlay));
            assert_eq!(status(&c, cat::WAIT_NODES_ENOUGH), CheckStatus::Passed);
            overlay["nodes"][2]["constraints"] = json!([mark]);
            let c = run(&roster(2), Some(&overlay));
            assert_eq!(
                status(&c, cat::WAIT_NODES_ENOUGH),
                CheckStatus::Failed,
                "{mark}"
            );
        }
    }
}
