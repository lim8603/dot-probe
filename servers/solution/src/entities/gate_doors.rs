//! Promotion gate, doors: a door on the route is drawn the way the fleet routes
//! through it, and the robots that pass it fit it.
//!
//! A door is an equipment placement whose ports run a door's protocol, one on
//! each side: a robot opens it at the node of the side it comes from, drives
//! the links between the two sides' nodes and closes it at the other side's
//! node. The door is read the way the fleet reads it, from every port and link
//! of the design whether switched on or not: switching one off closes the door,
//! it does not redraw it. See ADR-102.

use std::collections::{BTreeMap, HashMap};

use probe_fleet_interface::capability;
use serde_json::{Map, Value, json};

use super::gate_catalog::{self as cat, CheckResult, detail_codes as code};
use super::gate_checks::Layout;
use super::gate_geometry::{RobotEnvelope, no_dimensions};
use crate::message_codes::{Message, listed};

/// The checks this module records, for the caller to skip without an overlay.
pub(crate) const KEYS: [&str; 4] = [
    cat::DOOR_DRAWN,
    cat::DOOR_LINKS_SPEED_LIMITED,
    cat::DOOR_WIDE_ENOUGH,
    cat::DOOR_LEAF_CLEAR,
];

/// An equipment unit's type envelope in metres; `None` = not entered. For a
/// door, `width_m` is the opening a robot drives through and `depth_m` the
/// reach of its leaf along the way through, centred on the placement.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct PlacementSize {
    pub width_m: Option<f64>,
    pub depth_m: Option<f64>,
}

/// The protocol template whose runs drive the robot through a door; saving a
/// protocol keeps the template and the pass action together.
pub(crate) const DOOR_TEMPLATE: &str = "door";

/// Room for rounding in metres, so a fit to the millimetre passes.
const EPSILON_M: f64 = 1e-6;

/// Whether `port` runs a door's protocol: it stands on one side of a door, not
/// in a dock. Reads the enriched overlay.
pub(crate) fn runs_door(port: &Value) -> bool {
    port.get("direct_comm")
        .and_then(|dc| dc.get("protocol_template"))
        .and_then(Value::as_str)
        == Some(DOOR_TEMPLATE)
}

/// The door checks over the enriched overlay `design`, the robots it is
/// promoted for, and the placements' type envelopes by placement id.
pub(crate) fn evaluate(
    design: &Map<String, Value>,
    layout: &Layout<'_>,
    robots: &[RobotEnvelope],
    sizes: &HashMap<String, PlacementSize>,
) -> Vec<CheckResult> {
    let doors = doors_of(design);
    if doors.is_empty() {
        return KEYS.into_iter().map(no_doors).collect();
    }
    let links = links_of(design);
    let positions = positions_of(design);
    let spans: Vec<Span<'_>> = doors
        .iter()
        .filter_map(|door| Span::of(door, &links, &positions))
        .collect();
    vec![
        door_drawn(&doors, &spans),
        door_links_speed_limited(&spans),
        door_wide_enough(&spans, robots, sizes),
        door_leaf_clear(&spans, layout, robots, sizes),
    ]
}

/// One placement whose ports run a door's protocol.
struct Door<'a> {
    id: &'a str,
    name: String,
    sides: Vec<Side<'a>>,
    /// The placement's position; `None` when the placement is not in the overlay.
    centre: Option<[f64; 2]>,
}

/// One port of a [`Door`].
struct Side<'a> {
    node: &'a str,
    /// The protocol's medium (`IR` · `RF` · `NONE`); `None` = not read.
    medium: Option<&'a str>,
    /// The robot runs the handshake (`executor` absent or `robot`). The fleet
    /// takes only such ports for a door's sides and drives a robot straight
    /// through any other.
    robot_runs: bool,
}

/// A door drawn as two ports on different nodes: the links between the two
/// nodes are the ones a robot drives through it.
struct Span<'a> {
    door: &'a Door<'a>,
    nodes: [(&'a str, Option<[f64; 2]>); 2],
    links: Vec<&'a RawLink<'a>>,
}

impl<'a> Span<'a> {
    fn of(
        door: &'a Door<'a>,
        links: &'a [RawLink<'a>],
        positions: &HashMap<&'a str, Option<[f64; 2]>>,
    ) -> Option<Self> {
        let [a, b] = door.sides.as_slice() else {
            return None;
        };
        if a.node == b.node {
            return None;
        }
        let at = |node: &'a str| (node, positions.get(node).copied().flatten());
        Some(Self {
            door,
            nodes: [at(a.node), at(b.node)],
            links: links
                .iter()
                .filter(|l| {
                    (l.from == a.node && l.to == b.node) || (l.from == b.node && l.to == a.node)
                })
                .collect(),
        })
    }

    /// Whether the fleet routes through the door: both sides run by the robot,
    /// a link between them, and the door itself between its two sides' nodes.
    fn routed(&self) -> bool {
        self.door.sides.iter().all(|s| s.robot_runs) && !self.links.is_empty() && self.between()
    }

    /// Whether the placement stands between the two sides' nodes along the way
    /// through; unknown positions are not held against the door.
    fn between(&self) -> bool {
        let (Some(c), Some(u), Some(a)) = (self.door.centre, self.along(), self.nodes[0].1) else {
            return true;
        };
        let Some(b) = self.nodes[1].1 else {
            return true;
        };
        let to = |p: [f64; 2]| (p[0] - c[0]) * u[0] + (p[1] - c[1]) * u[1];
        to(a) < 0.0 && to(b) > 0.0
    }

    /// The unit direction from the first side's node to the second's.
    fn along(&self) -> Option<[f64; 2]> {
        let (a, b) = (self.nodes[0].1?, self.nodes[1].1?);
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let length = dx.hypot(dy);
        (length > EPSILON_M).then(|| [dx / length, dy / length])
    }

    /// The assigned models that drive through the door: those carrying the PIO
    /// module of a side's medium.
    fn passers<'r>(&self, robots: &'r [RobotEnvelope]) -> Vec<&'r RobotEnvelope> {
        let modules: Vec<&str> = self
            .door
            .sides
            .iter()
            .filter_map(|s| capability::pio_for_medium(s.medium?))
            .collect();
        robots
            .iter()
            .filter(|r| modules.iter().any(|m| r.pio.contains(*m)))
            .collect()
    }
}

/// A link of the design, switched on or not.
struct RawLink<'a> {
    id: &'a str,
    from: &'a str,
    to: &'a str,
    speed_limit: Option<f64>,
}

fn items<'a>(design: &'a Map<String, Value>, key: &str) -> &'a [Value] {
    design
        .get(key)
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice)
}

fn text<'a>(item: &'a Value, key: &str) -> Option<&'a str> {
    item.get(key)
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
}

fn doors_of(design: &Map<String, Value>) -> Vec<Door<'_>> {
    let mut sides: BTreeMap<&str, Vec<Side<'_>>> = BTreeMap::new();
    for port in items(design, "ports").iter().filter(|p| runs_door(p)) {
        let Some(placement) = text(port, "equip_id") else {
            continue;
        };
        let dc = port.get("direct_comm");
        sides.entry(placement).or_default().push(Side {
            node: text(port, "node_id").unwrap_or(""),
            medium: dc.and_then(|dc| text(dc, "protocol_medium")),
            robot_runs: dc
                .and_then(|dc| text(dc, "executor"))
                .is_none_or(|e| e == "robot"),
        });
    }
    let placements = items(design, "equipments");
    sides
        .into_iter()
        .map(|(id, sides)| {
            let placement = placements
                .iter()
                .find(|e| e.get("id").and_then(Value::as_str) == Some(id));
            Door {
                id,
                name: placement
                    .and_then(|e| text(e, "label"))
                    .unwrap_or(id)
                    .to_owned(),
                sides,
                centre: placement
                    .and_then(|e| e.get("pose"))
                    .and_then(|p| Some([p.get("x")?.as_f64()?, p.get("y")?.as_f64()?])),
            }
        })
        .collect()
}

fn links_of(design: &Map<String, Value>) -> Vec<RawLink<'_>> {
    items(design, "links")
        .iter()
        .filter_map(|l| {
            Some(RawLink {
                id: l.get("id").and_then(Value::as_str).unwrap_or("?"),
                from: l.get("from").and_then(Value::as_str)?,
                to: l.get("to").and_then(Value::as_str)?,
                speed_limit: l.get("speed_limit").and_then(Value::as_f64),
            })
        })
        .collect()
}

fn positions_of(design: &Map<String, Value>) -> HashMap<&str, Option<[f64; 2]>> {
    items(design, "nodes")
        .iter()
        .filter_map(|n| {
            let id = n.get("id").and_then(Value::as_str)?;
            let pos = n
                .get("position")
                .and_then(|p| Some([p.get("x")?.as_f64()?, p.get("y")?.as_f64()?]));
            Some((id, pos))
        })
        .collect()
}

fn no_doors(key: &'static str) -> CheckResult {
    CheckResult::skipped_with_code(
        key,
        code::NO_DOORS,
        json!({}),
        "No equipment on the route runs a door's protocol",
    )
}

/// Every door is drawn the way the fleet routes through it: two ports on
/// different nodes, each run by the robot, a link between the two nodes, and
/// the placement between them. The fleet leaves any other door out of its
/// routes, so robots would drive into it shut.
fn door_drawn(doors: &[Door<'_>], spans: &[Span<'_>]) -> CheckResult {
    let wrong: Vec<&str> = doors
        .iter()
        .filter(|d| !spans.iter().any(|s| std::ptr::eq(s.door, *d) && s.routed()))
        .map(|d| d.name.as_str())
        .collect();
    if wrong.is_empty() {
        return CheckResult::passed(cat::DOOR_DRAWN);
    }
    let names = listed(&wrong);
    CheckResult::failed_with_code(
        cat::DOOR_DRAWN,
        code::DOORS_MISDRAWN,
        json!({ "count": wrong.len(), "doors": names.value }),
        format!(
            "{} door(s) not drawn as a door: {} — put one robot-run port on each side, on two \
             different nodes joined by a link, with the door between them",
            wrong.len(),
            names.text
        ),
    )
}

/// Every link through a door says how fast a robot drives it: slow enough that
/// the robot's scanner field stays inside the door's opening. The value is the
/// site's; the check asks only that someone set it.
fn door_links_speed_limited(spans: &[Span<'_>]) -> CheckResult {
    let mut unlimited: Vec<&str> = spans
        .iter()
        .flat_map(|s| &s.links)
        .filter(|l| l.speed_limit.is_none())
        .map(|l| l.id)
        .collect();
    if spans.iter().all(|s| s.links.is_empty()) {
        return no_doors(cat::DOOR_LINKS_SPEED_LIMITED);
    }
    if unlimited.is_empty() {
        return CheckResult::passed(cat::DOOR_LINKS_SPEED_LIMITED);
    }
    unlimited.sort_unstable();
    let links = listed(&unlimited);
    CheckResult::failed_with_code(
        cat::DOOR_LINKS_SPEED_LIMITED,
        code::DOOR_LINKS_UNLIMITED,
        json!({ "count": unlimited.len(), "links": links.value }),
        format!(
            "{} link(s) through a door without a speed limit: {} — set a speed at which the \
             scanner field stays inside the door",
            unlimited.len(),
            links.text
        ),
    )
}

/// What the size checks judge: the routed doors that some assigned model
/// drives through, with those models. `Err` is the result to record instead.
fn passed_doors<'s, 'r>(
    key: &'static str,
    spans: &'s [Span<'s>],
    robots: &'r [RobotEnvelope],
) -> Result<Vec<(&'s Span<'s>, Vec<&'r RobotEnvelope>)>, Box<CheckResult>> {
    let routed: Vec<&Span<'_>> = spans.iter().filter(|s| s.routed()).collect();
    if routed.is_empty() {
        return Err(Box::new(no_doors(key)));
    }
    let passed: Vec<_> = routed
        .into_iter()
        .map(|s| (s, s.passers(robots)))
        .filter(|(_, passers)| !passers.is_empty())
        .collect();
    if passed.is_empty() {
        return Err(Box::new(CheckResult::skipped_with_code(
            key,
            code::NO_DOOR_PASSERS,
            json!({}),
            "No assigned model carries the PIO module of a door's medium",
        )));
    }
    Ok(passed)
}

fn size_missing(key: &'static str, doors: &[&str]) -> CheckResult {
    let names = listed(doors);
    CheckResult::failed_with_code(
        key,
        code::DOOR_SIZE_MISSING,
        json!({ "count": doors.len(), "doors": names.value }),
        format!(
            "{} door(s) without their size: {} — enter the width and depth on the door's \
             equipment type",
            doors.len(),
            names.text
        ),
    )
}

/// A door's opening (its type's width) takes the widest model that drives
/// through it, loaded, with no margin: the same reading as two robots passing
/// on a lane.
fn door_wide_enough(
    spans: &[Span<'_>],
    robots: &[RobotEnvelope],
    sizes: &HashMap<String, PlacementSize>,
) -> CheckResult {
    let key = cat::DOOR_WIDE_ENOUGH;
    let passed = match passed_doors(key, spans, robots) {
        Ok(passed) => passed,
        Err(result) => return *result,
    };
    let unmeasured_doors: Vec<&str> = passed
        .iter()
        .filter(|(s, _)| width_of(sizes, s).is_none())
        .map(|(s, _)| s.door.name.as_str())
        .collect();
    if !unmeasured_doors.is_empty() {
        return size_missing(key, &unmeasured_doors);
    }
    let mut unmeasured = false;
    let mut narrow = Vec::new();
    for (span, passers) in &passed {
        let opening = width_of(sizes, span).unwrap_or(f64::INFINITY);
        unmeasured |= passers.iter().any(|r| r.width_m.is_none());
        let widest = passers
            .iter()
            .filter_map(|r| Some((r.width_m?, &r.name)))
            .max_by(|a, b| a.0.total_cmp(&b.0));
        if let Some((width, model)) = widest
            && width > opening + EPSILON_M
        {
            let door = &span.door.name;
            let opening = format!("{opening:.2}");
            let width = format!("{width:.2}");
            let text = format!("{door} {opening} m < {model} {width} m");
            narrow.push(Message::new(
                code::DOOR_NARROW,
                json!({ "door": door, "opening": opening, "model": model, "width": width }),
                text,
            ));
        }
    }
    if !narrow.is_empty() {
        let doors = listed(&narrow);
        return CheckResult::failed_with_code(
            key,
            code::DOORS_TOO_NARROW,
            json!({ "count": narrow.len(), "doors": doors.value }),
            format!(
                "{} door(s) narrower than a model that drives through: {} — check the door \
                 type's width (its opening)",
                narrow.len(),
                doors.text
            ),
        );
    }
    if unmeasured {
        return CheckResult::skipped_as(key, no_dimensions());
    }
    CheckResult::passed(key)
}

/// A robot stopping at either side's node stands clear of the door's leaf: the
/// leaf reaches half the type's depth to each side of the placement, and the
/// robot stops short of a node by the node's arrival radius, nearer the door
/// when it comes through, with half the longest passing model's length (loaded)
/// beyond that. A node too near is moved away from the door; the reach is
/// judged along the way through.
fn door_leaf_clear(
    spans: &[Span<'_>],
    layout: &Layout<'_>,
    robots: &[RobotEnvelope],
    sizes: &HashMap<String, PlacementSize>,
) -> CheckResult {
    let key = cat::DOOR_LEAF_CLEAR;
    let passed = match passed_doors(key, spans, robots) {
        Ok(passed) => passed,
        Err(result) => return *result,
    };
    let unmeasured_doors: Vec<&str> = passed
        .iter()
        .filter(|(s, _)| depth_of(sizes, s).is_none())
        .map(|(s, _)| s.door.name.as_str())
        .collect();
    if !unmeasured_doors.is_empty() {
        return size_missing(key, &unmeasured_doors);
    }
    let mut unmeasured = false;
    let mut near = Vec::new();
    for (span, passers) in &passed {
        unmeasured |= passers.iter().any(|r| r.depth_m.is_none());
        let longest = passers
            .iter()
            .filter_map(|r| Some((r.depth_m?, &r.name)))
            .max_by(|a, b| a.0.total_cmp(&b.0));
        let (Some((length, model)), Some(centre), Some(along), Some(leaf)) = (
            longest,
            span.door.centre,
            span.along(),
            depth_of(sizes, span),
        ) else {
            continue;
        };
        for (node, position) in span.nodes {
            let Some(p) = position else {
                continue;
            };
            let from_door = ((p[0] - centre[0]) * along[0] + (p[1] - centre[1]) * along[1]).abs();
            let need = leaf / 2.0 + layout.arrival_radius(node) + length / 2.0;
            if from_door + EPSILON_M < need {
                let door = &span.door.name;
                let distance = format!("{:.2}", need - from_door);
                let text = format!("{node} +{distance} m ({door}, {model})");
                near.push(Message::new(
                    code::DOOR_LEAF_NODE,
                    json!({ "node": node, "distance": distance, "door": door, "model": model }),
                    text,
                ));
            }
        }
    }
    if !near.is_empty() {
        let nodes = listed(&near);
        return CheckResult::failed_with_code(
            key,
            code::DOOR_LEAF_REACHES,
            json!({ "count": near.len(), "nodes": nodes.value }),
            format!(
                "{} node(s) where a stopped robot stands in a door's leaf: {} — move each node \
                 that much farther from the door, and its neighbours a little if they come too near",
                near.len(),
                nodes.text
            ),
        );
    }
    if unmeasured {
        return CheckResult::skipped_as(key, no_dimensions());
    }
    CheckResult::passed(key)
}

fn width_of(sizes: &HashMap<String, PlacementSize>, span: &Span<'_>) -> Option<f64> {
    sizes.get(span.door.id).and_then(|s| s.width_m)
}

fn depth_of(sizes: &HashMap<String, PlacementSize>, span: &Span<'_>) -> Option<f64> {
    sizes.get(span.door.id).and_then(|s| s.depth_m)
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeSet, HashMap};

    use serde_json::{Value, json};

    use super::*;
    use crate::entities::gate_catalog::CheckStatus;

    fn node(id: &str, x: f64, y: f64) -> Value {
        json!({ "id": id, "position": { "x": x, "y": y, "theta": 0.0 } })
    }

    fn side(id: &str, node: &str, medium: &str) -> Value {
        json!({
            "id": id, "node_id": node, "equip_id": "door-1",
            "direct_comm": { "protocol_id": "p", "protocol_medium": medium,
                             "protocol_template": "door" }
        })
    }

    /// A door at (5, 0) between `W` (3, 0) and `E` (7, 0), driven both ways at
    /// 0.3 m/s, with the route on to `A` and `B` beyond it.
    fn doorway() -> Value {
        json!({
            "nodes": [node("A", 0.0, 0.0), node("W", 3.0, 0.0), node("E", 7.0, 0.0),
                      node("B", 10.0, 0.0)],
            "links": [
                { "id": "AW", "from": "A", "to": "W" },
                { "id": "WE", "from": "W", "to": "E", "speed_limit": 0.3 },
                { "id": "EW", "from": "E", "to": "W", "speed_limit": 0.3 },
                { "id": "EB", "from": "E", "to": "B" }
            ],
            "equipments": [
                { "id": "door-1", "label": "Speed door", "pose": { "x": 5.0, "y": 0.0, "theta": 0.0 } }
            ],
            "ports": [side("D-W", "W", "RF"), side("D-E", "E", "RF")]
        })
    }

    /// 1.4 m open, its leaf reaching 0.5 m to each side.
    fn sized() -> HashMap<String, PlacementSize> {
        HashMap::from([(
            "door-1".to_owned(),
            PlacementSize {
                width_m: Some(1.4),
                depth_m: Some(1.0),
            },
        )])
    }

    fn robot(name: &str, width: f64, length: f64, pio: &[&str]) -> RobotEnvelope {
        RobotEnvelope {
            name: name.into(),
            width_m: Some(width),
            depth_m: Some(length),
            drive: Some("differential".to_owned()),
            turning_radius_m: None,
            curve_radius_floor_m: 0.05,
            kind: "amr".to_owned(),
            slot_rows: 1,
            slot_cols: 1,
            accepts: None,
            pio: pio.iter().map(|m| (*m).to_owned()).collect::<BTreeSet<_>>(),
            side_margin_m: 0.3,
            front_margin_m: 0.3,
        }
    }

    fn run(
        overlay: &Value,
        robots: &[RobotEnvelope],
        sizes: &HashMap<String, PlacementSize>,
    ) -> Vec<CheckResult> {
        let design = overlay.as_object().unwrap();
        evaluate(design, &Layout::read(design), robots, sizes)
    }

    fn find<'a>(checks: &'a [CheckResult], key: &str) -> &'a CheckResult {
        checks.iter().find(|c| c.key == key).expect(key)
    }

    fn coded(check: &CheckResult) -> (CheckStatus, Option<String>, Value) {
        (
            check.status,
            check.detail_code.clone(),
            check.detail_params.clone().unwrap_or(Value::Null),
        )
    }

    /// A 1.0 m wide, 1.2 m long robot with an RF module: stopped 0.2 m short of
    /// `E` on its way through, its tail is 1.2 m from the door, clear of the
    /// 0.5 m leaf.
    fn passer() -> Vec<RobotEnvelope> {
        vec![robot("AMR", 1.0, 1.2, &["pio_rf"])]
    }

    #[test]
    fn a_door_drawn_and_sized_for_its_robots_passes_every_door_check() {
        let checks = run(&doorway(), &passer(), &sized());
        assert_eq!(checks.len(), KEYS.len());
        for key in KEYS {
            assert_eq!(find(&checks, key).status, CheckStatus::Passed, "{key}");
        }
    }

    #[test]
    fn a_layout_without_a_door_skips_the_door_checks() {
        let mut overlay = doorway();
        overlay["ports"] = json!([]);
        for check in run(&overlay, &passer(), &sized()) {
            assert_eq!(check.status, CheckStatus::Skipped, "{}", check.key);
            assert_eq!(check.detail_code.as_deref(), Some(code::NO_DOORS));
        }
    }

    /// Each way of drawing a door the fleet would not route through: robots would
    /// drive into it shut. A port that runs any other protocol is not a door's.
    #[test]
    fn a_door_the_fleet_would_not_route_through_fails_as_misdrawn() {
        type Spoil = (&'static str, fn(&mut Value));
        let spoiled: [Spoil; 6] = [
            ("one side", |o| {
                o["ports"].as_array_mut().unwrap().pop();
            }),
            ("three sides", |o| {
                o["ports"]
                    .as_array_mut()
                    .unwrap()
                    .push(side("D-X", "B", "RF"));
            }),
            ("one node", |o| o["ports"][1]["node_id"] = json!("W")),
            ("no link", |o| {
                o["links"]
                    .as_array_mut()
                    .unwrap()
                    .retain(|l| l["id"] != "WE" && l["id"] != "EW");
            }),
            ("run by the fleet", |o| {
                o["ports"][0]["direct_comm"]["executor"] = json!("fleet");
            }),
            ("not between its sides", |o| {
                o["equipments"][0]["pose"]["x"] = json!(8.0);
            }),
        ];
        for (why, spoil) in spoiled {
            let mut overlay = doorway();
            spoil(&mut overlay);
            let (status, detail, params) =
                coded(find(&run(&overlay, &passer(), &sized()), cat::DOOR_DRAWN));
            assert_eq!(status, CheckStatus::Failed, "{why}");
            assert_eq!(detail.as_deref(), Some(code::DOORS_MISDRAWN), "{why}");
            assert_eq!(params["doors"], json!(["Speed door"]), "{why}");
        }

        let mut transfer = doorway();
        transfer["ports"][0]["direct_comm"]["protocol_template"] = json!("transfer");
        transfer["ports"][1]["direct_comm"]["protocol_template"] = json!("transfer");
        assert_eq!(
            find(&run(&transfer, &passer(), &sized()), cat::DOOR_DRAWN).status,
            CheckStatus::Skipped
        );
    }

    /// A door switched off is closed, not redrawn: its ports and links still make
    /// the door.
    #[test]
    fn a_switched_off_side_still_draws_the_door() {
        let mut overlay = doorway();
        overlay["ports"][0]["enabled"] = json!(false);
        overlay["links"][1]["enabled"] = json!(false);
        let checks = run(&overlay, &passer(), &sized());
        assert_eq!(find(&checks, cat::DOOR_DRAWN).status, CheckStatus::Passed);
    }

    #[test]
    fn a_link_through_a_door_needs_a_speed_limit() {
        let mut overlay = doorway();
        overlay["links"][2]
            .as_object_mut()
            .unwrap()
            .remove("speed_limit");
        let (status, detail, params) = coded(find(
            &run(&overlay, &passer(), &sized()),
            cat::DOOR_LINKS_SPEED_LIMITED,
        ));
        assert_eq!(status, CheckStatus::Failed);
        assert_eq!(detail.as_deref(), Some(code::DOOR_LINKS_UNLIMITED));
        assert_eq!(params["links"], json!(["EW"]));
    }

    /// The opening takes the widest model through the door with no margin; a
    /// model without the door's PIO module does not drive through it and is not
    /// measured against it.
    #[test]
    fn a_door_narrower_than_a_model_through_it_fails() {
        let exact = [robot("AMR", 1.4, 1.2, &["pio_rf"])];
        let check = |robots: &[RobotEnvelope]| {
            coded(find(
                &run(&doorway(), robots, &sized()),
                cat::DOOR_WIDE_ENOUGH,
            ))
        };
        assert_eq!(check(&exact).0, CheckStatus::Passed);

        let wide = [
            robot("AMR", 1.0, 1.2, &["pio_rf"]),
            robot("Wide", 1.6, 1.2, &["pio_rf", "pio_ir"]),
        ];
        let (status, detail, params) = check(&wide);
        assert_eq!(status, CheckStatus::Failed);
        assert_eq!(detail.as_deref(), Some(code::DOORS_TOO_NARROW));
        assert_eq!(params["doors"][0]["code"], code::DOOR_NARROW);
        assert_eq!(
            params["doors"][0]["params"],
            json!({ "door": "Speed door", "opening": "1.40", "model": "Wide", "width": "1.60" })
        );

        let infrared = [
            robot("AMR", 1.0, 1.2, &["pio_rf"]),
            robot("Wide", 1.6, 1.2, &["pio_ir"]),
        ];
        assert_eq!(check(&infrared).0, CheckStatus::Passed);
    }

    /// A robot stops short of a node by its arrival radius, on the door's side
    /// when it comes through: the leaf (0.5 m) plus that radius (0.2 m) plus half
    /// the longest model through (0.6 m) is 1.3 m from the door. `E` at 1.0 m must
    /// move 0.3 m farther; `W` at 2.0 m is clear.
    #[test]
    fn a_node_whose_stopped_robot_stands_in_the_leaf_fails() {
        let mut overlay = doorway();
        overlay["nodes"][2]["position"]["x"] = json!(6.0);
        let (status, detail, params) = coded(find(
            &run(&overlay, &passer(), &sized()),
            cat::DOOR_LEAF_CLEAR,
        ));
        assert_eq!(status, CheckStatus::Failed);
        assert_eq!(detail.as_deref(), Some(code::DOOR_LEAF_REACHES));
        let reached =
            json!({ "node": "E", "distance": "0.30", "door": "Speed door", "model": "AMR" });
        assert_eq!(params["nodes"][0]["code"], code::DOOR_LEAF_NODE);
        assert_eq!(params["nodes"][0]["params"], reached);

        // The node's own radius counts, so a wider one asks for more room.
        overlay["nodes"][2]["position"]["x"] = json!(6.3);
        assert_eq!(
            find(&run(&overlay, &passer(), &sized()), cat::DOOR_LEAF_CLEAR).status,
            CheckStatus::Passed
        );
        overlay["nodes"][2]["arrival_radius"] = json!(0.5);
        let (_, _, params) = coded(find(
            &run(&overlay, &passer(), &sized()),
            cat::DOOR_LEAF_CLEAR,
        ));
        assert_eq!(params["nodes"][0]["params"], reached);
    }

    #[test]
    fn a_door_type_without_its_size_cannot_be_judged_and_fails() {
        let sizes = HashMap::from([(
            "door-1".to_owned(),
            PlacementSize {
                width_m: Some(1.4),
                depth_m: None,
            },
        )]);
        let checks = run(&doorway(), &passer(), &sizes);
        assert_eq!(
            find(&checks, cat::DOOR_WIDE_ENOUGH).status,
            CheckStatus::Passed
        );
        let (status, detail, params) = coded(find(&checks, cat::DOOR_LEAF_CLEAR));
        assert_eq!(status, CheckStatus::Failed);
        assert_eq!(detail.as_deref(), Some(code::DOOR_SIZE_MISSING));
        assert_eq!(params["doors"], json!(["Speed door"]));

        let checks = run(&doorway(), &passer(), &HashMap::new());
        assert_eq!(
            find(&checks, cat::DOOR_WIDE_ENOUGH).detail_code.as_deref(),
            Some(code::DOOR_SIZE_MISSING)
        );
    }

    /// With no assigned model carrying the door's PIO module, no robot drives
    /// through it and there is nothing to size; a model through it without its own
    /// dimensions leaves the size unjudged, never passed.
    #[test]
    fn the_size_checks_skip_when_nothing_measured_drives_through() {
        let checks = run(&doorway(), &[robot("AMR", 1.0, 1.2, &["pio_ir"])], &sized());
        for key in [cat::DOOR_WIDE_ENOUGH, cat::DOOR_LEAF_CLEAR] {
            let check = find(&checks, key);
            assert_eq!(check.status, CheckStatus::Skipped, "{key}");
            assert_eq!(check.detail_code.as_deref(), Some(code::NO_DOOR_PASSERS));
        }

        let bare = RobotEnvelope {
            width_m: None,
            depth_m: None,
            ..robot("Bare", 0.0, 0.0, &["pio_rf"])
        };
        let checks = run(&doorway(), &[bare], &sized());
        for key in [cat::DOOR_WIDE_ENOUGH, cat::DOOR_LEAF_CLEAR] {
            assert_eq!(find(&checks, key).status, CheckStatus::Skipped, "{key}");
        }
    }
}
