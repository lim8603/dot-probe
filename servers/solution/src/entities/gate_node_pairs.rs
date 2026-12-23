//! Promotion gate, interfering nodes: two nodes where a robot standing or
//! turning on one would reach with its safety fields into a robot on the other.
//!
//! The pairs are the fleet's own table (`probe_world::interfering_pairs`), read
//! for the widest case the gate can know: it does not know which robot drives
//! which link, so every assigned model counts on every link, loaded as the
//! solution declares. The fleet holds such a pair as one node, so the layout
//! works but cannot use both nodes at once. That holding cannot settle a pair
//! whose two nodes are drawn to work at the same time, two ports of one
//! equipment, nor one whose partner is the only way between two other nodes:
//! a robot standing on one node then cuts the route for as long as it stands.
//! See ADR-105.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};

use probe_world::{InterferingPair, ModelOutline, SiteLink, SiteNode, interfering_pairs};
use serde_json::{Value, json};

use super::gate_catalog::{self as cat, CheckResult, detail_codes as code};
use super::gate_checks::Layout;
use super::gate_doors::runs_door;
use super::gate_geometry::{RobotEnvelope, STEERING, no_dimensions};
use crate::message_codes::{Item, Message, listed};

/// The checks this module records, for the caller to skip without an overlay.
pub(crate) const KEYS: [&str; 2] = [cat::NODE_PAIRS_SETTLED, cat::NODE_PAIRS_HELD_TOGETHER];

/// Why holding a pair as one node does not settle it.
enum Unsettled<'a> {
    /// Both nodes work for this equipment, at two of its ports.
    Together(&'a str),
    /// A robot standing on the pair's one node blocks its other, the only way
    /// from `from` to `to`.
    Cuts { from: &'a str, to: &'a str },
}

/// The interfering pairs, the blocking check failing those that holding does
/// not settle and the advisory one listing those it does.
pub(crate) fn evaluate(layout: &Layout<'_>, robots: &[RobotEnvelope]) -> Vec<CheckResult> {
    let fitted: Vec<&RobotEnvelope> = robots
        .iter()
        .filter(|r| r.width_m.is_some_and(|w| w > 0.0) && r.depth_m.is_some_and(|d| d > 0.0))
        .collect();
    if fitted.is_empty() {
        return KEYS
            .into_iter()
            .map(|key| CheckResult::skipped_as(key, no_dimensions()))
            .collect();
    }
    let models: Vec<ModelOutline> = fitted
        .iter()
        .map(|r| ModelOutline {
            id: r.name.to_string(),
            length_m: r.depth_m.unwrap_or_default(),
            width_m: r.width_m.unwrap_or_default(),
            side_margin_m: r.side_margin_m,
            front_margin_m: r.front_margin_m,
            turns_on_spot: r.drive.as_deref() != Some(STEERING),
        })
        .collect();
    let nodes: Vec<SiteNode<'_>> = layout
        .nodes
        .iter()
        .filter_map(|(&id, pos)| {
            let [x, y] = (*pos)?;
            Some(SiteNode {
                id,
                x,
                y,
                stands: !layout.no_stop.contains(id),
                turns: !layout.no_rotation.contains(id),
            })
        })
        .collect();
    let links: Vec<SiteLink<'_>> = layout
        .links
        .iter()
        .map(|l| SiteLink {
            from: l.from,
            to: l.to,
            curve: l.curve.as_ref(),
            drive: l.drive.unwrap_or_default(),
        })
        .collect();
    let pairs = interfering_pairs(&nodes, &links, &models, |_, _| true);
    let graph = Graph::of(layout);
    let together = together(layout, &graph);
    let mut unsettled = Vec::new();
    let mut held = Vec::new();
    for pair in &pairs {
        let gap = format!("{:.2} m", pair.distance_m);
        match settle(pair, &together, &graph) {
            Some(Unsettled::Together(equipment)) => {
                unsettled.push(format!("{} – {} ({gap} · {equipment})", pair.a, pair.b));
            }
            Some(Unsettled::Cuts { from, to }) => {
                unsettled.push(format!("{} – {} ({gap} · {from} ↛ {to})", pair.a, pair.b));
            }
            None => {
                let named = model_names(pair, &fitted);
                let run = named
                    .iter()
                    .map(ToString::to_string)
                    .collect::<Vec<_>>()
                    .join(" / ");
                held.push(Message::new(
                    code::NODE_PAIR_HELD,
                    json!({
                        "a": pair.a,
                        "b": pair.b,
                        "gap": format!("{:.2}", pair.distance_m),
                        "models": named,
                    }),
                    format!("{} – {} ({gap} · {run})", pair.a, pair.b),
                ));
            }
        }
    }
    vec![settled_check(&unsettled), held_check(&held)]
}

fn settled_check(unsettled: &[String]) -> CheckResult {
    if unsettled.is_empty() {
        return CheckResult::passed(cat::NODE_PAIRS_SETTLED);
    }
    let pairs = listed(unsettled);
    CheckResult::failed_with_code(
        cat::NODE_PAIRS_SETTLED,
        code::NODE_PAIRS_UNSETTLED,
        json!({ "count": unsettled.len(), "pairs": pairs.value }),
        format!(
            "{} interfering node pair(s) traffic cannot hold as one: {} (gap · the equipment \
             whose two ports they are, or the route a robot on one cuts) — space the two nodes \
             apart by the robot's turning circle and side margin",
            unsettled.len(),
            pairs.text
        ),
    )
}

fn held_check(held: &[Message]) -> CheckResult {
    if held.is_empty() {
        return CheckResult::passed(cat::NODE_PAIRS_HELD_TOGETHER);
    }
    let pairs = listed(held);
    CheckResult::failed_with_code(
        cat::NODE_PAIRS_HELD_TOGETHER,
        code::NODE_PAIRS_HELD,
        json!({ "count": held.len(), "pairs": pairs.value }),
        format!(
            "{} interfering node pair(s) traffic holds as one, so robots never use both nodes \
             at once: {} (gap · models)",
            held.len(),
            pairs.text
        ),
    )
}

/// The models whose robots interfere on the pair, by name, without repeats.
fn model_names(pair: &InterferingPair, robots: &[&RobotEnvelope]) -> Vec<Item> {
    let names: BTreeMap<String, &Item> = pair
        .models
        .iter()
        .flat_map(|&(a, b)| [&robots[a].name, &robots[b].name])
        .map(|name| (name.to_string(), name))
        .collect();
    names.into_values().cloned().collect()
}

/// What holding the pair leaves unsettled, if anything.
fn settle<'a>(
    pair: &InterferingPair,
    together: &HashMap<(&str, &str), &'a str>,
    graph: &Graph<'a>,
) -> Option<Unsettled<'a>> {
    let (a, b) = (pair.a.as_str(), pair.b.as_str());
    if let Some(equipment) = together.get(&(a, b)).or_else(|| together.get(&(b, a))) {
        return Some(Unsettled::Together(equipment));
    }
    graph
        .cut(a, b)
        .or_else(|| graph.cut(b, a))
        .map(|(from, to)| Unsettled::Cuts { from, to })
}

/// Node pairs drawn to work at once, each with its equipment: a node of one
/// port of the equipment and a node of another. A port's nodes are its contact
/// node and, where the contact is a dead end, the entry node it is reached
/// from. A contact and its own entry are not such a pair: one robot works the
/// port from both in turn. A floor spot with no equipment and a door's ports
/// are left out.
fn together<'a>(layout: &Layout<'a>, graph: &Graph<'a>) -> HashMap<(&'a str, &'a str), &'a str> {
    // Equipment → each of its ports' nodes.
    let mut by_equipment: HashMap<&str, Vec<Vec<&str>>> = HashMap::new();
    for port in &layout.ports {
        let Some(equipment) = port
            .get("equip_id")
            .and_then(Value::as_str)
            .filter(|e| !e.trim().is_empty())
        else {
            continue;
        };
        let Some(contact) = port.get("node_id").and_then(Value::as_str) else {
            continue;
        };
        if runs_door(port) || !layout.nodes.contains_key(contact) {
            continue;
        }
        let mut nodes = vec![contact];
        if let Some(entry) = graph.only_neighbour(contact) {
            nodes.push(entry);
        }
        by_equipment.entry(equipment).or_default().push(nodes);
    }
    let mut out = HashMap::new();
    for (equipment, ports) in by_equipment {
        for (i, first) in ports.iter().enumerate() {
            for second in &ports[i + 1..] {
                for &a in first {
                    for &b in second {
                        let one_port = |nodes: &[&str]| nodes.contains(&a) && nodes.contains(&b);
                        if a != b && !one_port(first) && !one_port(second) {
                            out.insert((a, b), equipment);
                        }
                    }
                }
            }
        }
    }
    out
}

/// The enabled route graph, as robots drive it.
struct Graph<'a> {
    next: HashMap<&'a str, Vec<&'a str>>,
    prev: HashMap<&'a str, Vec<&'a str>>,
}

impl<'a> Graph<'a> {
    fn of(layout: &Layout<'a>) -> Self {
        let mut next: HashMap<&str, Vec<&str>> = HashMap::new();
        let mut prev: HashMap<&str, Vec<&str>> = HashMap::new();
        for link in &layout.links {
            next.entry(link.from).or_default().push(link.to);
            prev.entry(link.to).or_default().push(link.from);
        }
        Self { next, prev }
    }

    /// The one node `node` is linked with, either way, if there is only one.
    fn only_neighbour(&self, node: &str) -> Option<&'a str> {
        let around: BTreeSet<&str> = self
            .next
            .get(node)
            .into_iter()
            .chain(self.prev.get(node))
            .flatten()
            .copied()
            .filter(|&n| n != node)
            .collect();
        let mut it = around.into_iter();
        match (it.next(), it.next()) {
            (Some(only), None) => Some(only),
            _ => None,
        }
    }

    /// Two nodes a robot standing on `standing` parts by blocking `partner`
    /// too, where blocking `standing` alone kept them joined; `None` if none.
    ///
    /// A route lost that way runs through `partner`, from a node before it to
    /// one after it, so it is enough to ask whether each node before `partner`
    /// still reaches each node after it: if they all do, every route through
    /// `partner` has a way round it. A node `standing` blocks itself is not the
    /// partner's doing, so the nodes of a lane on either side of a robot do not
    /// count.
    fn cut(&self, standing: &str, partner: &str) -> Option<(&'a str, &'a str)> {
        let blocked = [standing, partner];
        let around = |map: &HashMap<&'a str, Vec<&'a str>>| -> BTreeSet<&'a str> {
            map.get(partner)
                .into_iter()
                .flatten()
                .copied()
                .filter(|n| !blocked.contains(n))
                .collect()
        };
        let after = around(&self.next);
        for from in around(&self.prev) {
            let reached = self.reach(from, &blocked);
            if let Some(&to) = after
                .iter()
                .find(|&&to| to != from && !reached.contains(to))
            {
                return Some((from, to));
            }
        }
        None
    }

    /// The nodes `start` reaches without passing `blocked`.
    fn reach(&self, start: &'a str, blocked: &[&str]) -> HashSet<&'a str> {
        let mut seen = HashSet::from([start]);
        let mut queue = VecDeque::from([start]);
        while let Some(node) = queue.pop_front() {
            for &next in self.next.get(node).into_iter().flatten() {
                if !blocked.contains(&next) && seen.insert(next) {
                    queue.push_back(next);
                }
            }
        }
        seen
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use serde_json::json;

    use super::*;
    use crate::entities::gate_catalog::CheckStatus;

    fn node(id: &str, x: f64, y: f64) -> Value {
        json!({ "id": id, "position": { "x": x, "y": y, "theta": 0.0 } })
    }

    fn link(from: &str, to: &str) -> Value {
        json!({ "id": format!("{from}{to}"), "from": from, "to": to })
    }

    /// A differential robot 1.0 m long and 0.6 m wide, its fields 0.3 m past
    /// its sides: on a node it only faces one way, its fields reach 0.8 m along
    /// and 0.6 m across; turning, 0.88 m round.
    fn robot() -> RobotEnvelope {
        RobotEnvelope {
            name: "amr".into(),
            width_m: Some(0.6),
            depth_m: Some(1.0),
            drive: Some("differential".to_owned()),
            turning_radius_m: None,
            curve_radius_floor_m: 0.05,
            kind: "amr".to_owned(),
            slot_rows: 1,
            slot_cols: 1,
            accepts: None,
            pio: BTreeSet::new(),
            side_margin_m: 0.3,
            front_margin_m: 0.3,
        }
    }

    fn run(overlay: &Value, robots: &[RobotEnvelope]) -> Vec<CheckResult> {
        let obj = overlay.as_object().expect("an overlay object");
        evaluate(&Layout::read(obj), robots)
    }

    fn status(checks: &[CheckResult], key: &str) -> CheckStatus {
        checks.iter().find(|c| c.key == key).expect(key).status
    }

    fn detail(checks: &[CheckResult], key: &str) -> String {
        let check = checks.iter().find(|c| c.key == key).expect(key);
        check.detail.clone().unwrap_or_default()
    }

    /// A loop round a 10 m square, `a` to `d`, each side one way.
    fn square_loop() -> Value {
        json!({
            "nodes": [
                node("a", 0.0, 0.0), node("b", 10.0, 0.0),
                node("c", 10.0, 10.0), node("d", 0.0, 10.0)
            ],
            "links": [link("a", "b"), link("b", "c"), link("c", "d"), link("d", "a")]
        })
    }

    /// Nodes far enough apart pass both checks.
    #[test]
    fn nodes_spaced_apart_pass_both_checks() {
        let checks = run(&square_loop(), &[robot()]);
        assert_eq!(
            status(&checks, cat::NODE_PAIRS_SETTLED),
            CheckStatus::Passed
        );
        assert_eq!(
            status(&checks, cat::NODE_PAIRS_HELD_TOGETHER),
            CheckStatus::Passed
        );
    }

    /// The loop with a wait node 1.4 m past corner `b`, a dead end reached in
    /// and out from `b`: turning there, the robots on the two reach each other
    /// (0.88 m of field past 0.58 m of body), and standing they do not.
    /// `bypass` adds a link from `a` straight to `c`.
    fn spur(bypass: bool) -> Value {
        let mut overlay = square_loop();
        overlay["nodes"]
            .as_array_mut()
            .unwrap()
            .push(node("w", 11.4, 0.0));
        let links = overlay["links"].as_array_mut().unwrap();
        links.extend([link("b", "w"), link("w", "b")]);
        if bypass {
            links.push(link("a", "c"));
        }
        overlay
    }

    /// A robot waiting on the spur blocks the corner, the only way on round
    /// the loop, for as long as it waits; with a way past the corner traffic
    /// holds the two as one, a warning and not a failure.
    #[test]
    fn a_pair_traffic_holds_as_one_is_a_warning() {
        let checks = run(&spur(false), &[robot()]);
        assert_eq!(
            status(&checks, cat::NODE_PAIRS_SETTLED),
            CheckStatus::Failed
        );
        let why = detail(&checks, cat::NODE_PAIRS_SETTLED);
        assert!(why.contains("b – w (1.40 m · a ↛ c)"), "{why}");
        let checks = run(&spur(true), &[robot()]);
        assert_eq!(
            status(&checks, cat::NODE_PAIRS_SETTLED),
            CheckStatus::Passed
        );
        assert_eq!(
            status(&checks, cat::NODE_PAIRS_HELD_TOGETHER),
            CheckStatus::Failed
        );
        let held = detail(&checks, cat::NODE_PAIRS_HELD_TOGETHER);
        assert!(held.contains("b – w (1.40 m · amr)"), "{held}");
    }

    /// A robot parked beside the loop where the loop is the only way on: its
    /// fields block the loop node beside it, and with it every route round the
    /// loop for as long as it stands. Holding cannot settle that.
    #[test]
    fn a_partner_on_the_only_way_on_fails() {
        let mut overlay = square_loop();
        let nodes = overlay["nodes"].as_array_mut().unwrap();
        nodes.extend([node("m", 5.0, 0.0), node("p", 5.0, 1.0)]);
        overlay["links"] = json!([
            link("a", "m"),
            link("m", "b"),
            link("b", "c"),
            link("c", "d"),
            link("d", "a"),
            link("p", "d"),
            link("c", "p")
        ]);
        let checks = run(&overlay, &[robot()]);
        assert_eq!(
            status(&checks, cat::NODE_PAIRS_SETTLED),
            CheckStatus::Failed
        );
        let why = detail(&checks, cat::NODE_PAIRS_SETTLED);
        assert!(why.contains("m – p (1.00 m · a ↛ b)"), "{why}");
    }

    /// The same robot parked where the loop has a second way past it: the
    /// loop's nodes keep their routes while it stands, so holding settles it.
    #[test]
    fn a_partner_with_a_way_round_is_held() {
        let mut overlay = square_loop();
        let nodes = overlay["nodes"].as_array_mut().unwrap();
        nodes.extend([node("m", 5.0, 0.0), node("p", 5.0, 1.0)]);
        overlay["links"] = json!([
            link("a", "m"),
            link("m", "b"),
            link("a", "b"),
            link("b", "c"),
            link("c", "d"),
            link("d", "a"),
            link("p", "d"),
            link("c", "p")
        ]);
        let checks = run(&overlay, &[robot()]);
        assert_eq!(
            status(&checks, cat::NODE_PAIRS_SETTLED),
            CheckStatus::Passed
        );
        assert!(detail(&checks, cat::NODE_PAIRS_HELD_TOGETHER).contains("m – p"));
    }

    /// Two nodes a robot stands on one after the other along one lane are not
    /// the partner's doing: the robot on the first blocks the lane itself.
    #[test]
    fn neighbours_along_one_lane_are_held_not_failed() {
        let mut overlay = square_loop();
        overlay["nodes"]
            .as_array_mut()
            .unwrap()
            .push(node("m", 1.0, 0.0));
        overlay["links"] = json!([
            link("a", "m"),
            link("m", "b"),
            link("b", "c"),
            link("c", "d"),
            link("d", "a")
        ]);
        let checks = run(&overlay, &[robot()]);
        assert_eq!(
            status(&checks, cat::NODE_PAIRS_SETTLED),
            CheckStatus::Passed
        );
        assert!(detail(&checks, cat::NODE_PAIRS_HELD_TOGETHER).contains("a – m"));
    }

    /// Two docks of one equipment side by side, `depth` m deep, each a dead end
    /// off its own entry node on a lane round a loop.
    fn docks(depth: f64) -> Value {
        let contact = |id: &str, x: f64| {
            json!({ "id": id, "position": { "x": x, "y": -depth, "theta": 0.0 },
                    "constraints": ["dock", "no-rotation"] })
        };
        json!({
            "nodes": [
                node("a", 0.0, 0.0), node("e1", 4.0, 0.0), node("e2", 4.8, 0.0),
                node("b", 9.0, 0.0), node("t", 4.5, 8.0), contact("c1", 4.0), contact("c2", 4.8)
            ],
            "links": [
                link("a", "e1"), link("e1", "e2"), link("e2", "b"), link("b", "t"), link("t", "a"),
                link("e1", "c1"), link("c1", "e1"), link("e2", "c2"), link("c2", "e2")
            ],
            "ports": [
                { "id": "P1", "node_id": "c1", "equip_id": "conveyor" },
                { "id": "P2", "node_id": "c2", "equip_id": "conveyor" }
            ]
        })
    }

    /// The two contacts 0.8 m apart interfere, and holding them as one leaves
    /// one port idle while the other works.
    #[test]
    fn two_ports_of_one_equipment_that_interfere_fail() {
        let checks = run(&docks(2.0), &[robot()]);
        assert_eq!(
            status(&checks, cat::NODE_PAIRS_SETTLED),
            CheckStatus::Failed
        );
        let why = detail(&checks, cat::NODE_PAIRS_SETTLED);
        assert!(why.contains("c1 – c2 (0.80 m · conveyor)"), "{why}");
    }

    /// A dock's contact and its own entry are worked in turn by one robot, so
    /// they are not a pair drawn to work at once, not even where a second port
    /// of the equipment stands on the same contact; the two docks' nodes are.
    #[test]
    fn a_contact_and_its_own_entry_are_not_drawn_to_work_at_once() {
        let mut overlay = docks(1.0);
        overlay["ports"]
            .as_array_mut()
            .unwrap()
            .push(json!({ "id": "P1-upper", "node_id": "c1", "equip_id": "conveyor" }));
        let layout = Layout::read(overlay.as_object().expect("an overlay object"));
        let graph = Graph::of(&layout);
        let together = together(&layout, &graph);
        for (a, b) in [("c1", "e1"), ("e1", "c1"), ("c2", "e2"), ("e2", "c2")] {
            assert!(!together.contains_key(&(a, b)), "{a} – {b}");
        }
        for (a, b) in [("c1", "c2"), ("c1", "e2"), ("e1", "c2"), ("e1", "e2")] {
            assert_eq!(together.get(&(a, b)), Some(&"conveyor"), "{a} – {b}");
        }
    }

    /// Without a model's width and depth there is no outline to judge.
    #[test]
    fn without_dimensions_both_checks_are_skipped() {
        let bare = RobotEnvelope {
            width_m: None,
            ..robot()
        };
        let checks = run(&square_loop(), &[bare]);
        for key in KEYS {
            assert_eq!(status(&checks, key), CheckStatus::Skipped, "{key}");
        }
    }

    /// The gate judges every assigned model on every link: a steering robot
    /// does not turn on the spot, a differential one does, and the wider reach
    /// decides.
    #[test]
    fn the_widest_model_on_any_link_decides() {
        let overlay = spur(true);
        let steering = RobotEnvelope {
            name: "steer".into(),
            drive: Some(STEERING.to_owned()),
            ..robot()
        };
        let alone = run(&overlay, std::slice::from_ref(&steering));
        assert_eq!(
            status(&alone, cat::NODE_PAIRS_HELD_TOGETHER),
            CheckStatus::Passed
        );
        let mixed = run(&overlay, &[steering, robot()]);
        assert!(detail(&mixed, cat::NODE_PAIRS_HELD_TOGETHER).contains("b – w"));
    }
}
