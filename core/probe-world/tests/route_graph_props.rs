//! Property tests of [`RouteGraph::shortest_path_avoiding`] against an independent
//! reference: Dijkstra over a `petgraph` graph built from the same nodes and links.
//!
//! The reference states the routing rules on its own terms, so a shortcut in the
//! A* search (an estimate that overshoots, a stale entry kept, a closed or
//! charging-only node walked through) shows as a cost or a reachability the two
//! disagree on.

use probe_math::float;
use std::collections::{HashMap, HashSet};
use std::ops::ControlFlow;

use petgraph::algo::dijkstra;
use petgraph::graph::{DiGraph, NodeIndex};
use probe_world::entity::node_constraint;
use probe_world::{
    Congestion, PathResult, Pose, RouteGraph, RouteLink, RouteNode, TravelTime, WorldError,
};
use proptest::prelude::*;

/// One generated world: node positions, which nodes are kept for charging, and
/// the links between them with their authored cost, if any.
#[derive(Debug, Clone)]
struct Case {
    positions: Vec<(f64, f64)>,
    charging: Vec<bool>,
    /// `(from, to, cost)` by node index.
    links: Vec<(usize, usize, Option<f64>)>,
    closed_nodes: Vec<usize>,
    closed_links: Vec<usize>,
    start: usize,
    goal: usize,
}

fn node_id(i: usize) -> String {
    format!("N{i}")
}

fn link_id(i: usize) -> String {
    format!("L{i}")
}

fn node(i: usize, (x, y): (f64, f64), charging: bool) -> RouteNode {
    RouteNode {
        enabled: true,
        id: node_id(i),
        label: None,
        position: Pose::new(x, y, 0.0),
        constraints: if charging {
            vec![node_constraint::CHARGING_ONLY.to_owned()]
        } else {
            vec![]
        },
        service_point: false,
        wait_models: Vec::new(),
        arrival_radius: None,
    }
}

fn link(i: usize, from: usize, to: usize, cost: Option<f64>) -> RouteLink {
    RouteLink {
        trajectory: None,
        enabled: true,
        id: link_id(i),
        from: node_id(from),
        to: node_id(to),
        speed_limit: None,
        cost,
        drive: None,
    }
}

fn case() -> impl Strategy<Value = Case> {
    (2usize..12).prop_flat_map(|n| {
        let position = (0.0f64..100.0, 0.0f64..100.0);
        // An authored cost may sit under the straight distance, which lowers the
        // A* estimate for the whole graph, or be zero.
        let cost = prop_oneof![Just(None), (0.0f64..150.0).prop_map(Some)];
        let links = prop::collection::vec((0..n, 0..n, cost), 0..(n * 3));
        (
            prop::collection::vec(position, n),
            prop::collection::vec(prop::bool::weighted(0.2), n),
            links,
            prop::collection::vec(0..n, 0..3),
            prop::collection::vec(any::<prop::sample::Index>(), 0..3),
            0..n,
            0..n,
        )
            .prop_map(
                |(positions, charging, links, closed_nodes, closed_links, start, goal)| {
                    let closed_links = if links.is_empty() {
                        Vec::new()
                    } else {
                        closed_links.iter().map(|i| i.index(links.len())).collect()
                    };
                    Case {
                        positions,
                        charging,
                        links,
                        closed_nodes,
                        closed_links,
                        start,
                        goal,
                    }
                },
            )
    })
}

/// The cost of each link as routing reads it: its authored cost, else the
/// straight distance between its nodes (no link here is curved).
fn cost_of(case: &Case, (from, to, cost): (usize, usize, Option<f64>)) -> f64 {
    cost.unwrap_or_else(|| {
        let (a, b) = (case.positions[from], case.positions[to]);
        float::hypot(a.0 - b.0, a.1 - b.1)
    })
}

/// The cheapest cost from start to goal by the routing rules, or `None` when the
/// goal cannot be reached: a closed node or link is not there, and a node kept
/// for charging may start or end a route but is never passed through.
fn reference(case: &Case) -> Option<f64> {
    let closed_nodes: HashSet<usize> = case.closed_nodes.iter().copied().collect();
    let closed_links: HashSet<usize> = case.closed_links.iter().copied().collect();
    let mut graph = DiGraph::<(), f64>::new();
    let index: Vec<NodeIndex> = (0..case.positions.len())
        .map(|_| graph.add_node(()))
        .collect();
    for (i, &(from, to, cost)) in case.links.iter().enumerate() {
        let leaves_a_charger = from != case.start && case.charging[from];
        if closed_links.contains(&i)
            || closed_nodes.contains(&from)
            || closed_nodes.contains(&to)
            || leaves_a_charger
        {
            continue;
        }
        graph.add_edge(index[from], index[to], cost_of(case, (from, to, cost)));
    }
    let costs = dijkstra(&graph, index[case.start], Some(index[case.goal]), |e| {
        *e.weight()
    });
    costs.get(&index[case.goal]).copied()
}

fn route(case: &Case) -> Result<PathResult, WorldError> {
    let (graph, closed_nodes, closed_links) = graph_of(case);
    graph.shortest_path_avoiding(
        &node_id(case.start),
        &node_id(case.goal),
        &closed_nodes,
        &closed_links,
    )
}

/// The case's graph, with what is closed in it by id.
fn graph_of(case: &Case) -> (RouteGraph, Vec<String>, Vec<String>) {
    let nodes = case
        .positions
        .iter()
        .enumerate()
        .map(|(i, &p)| node(i, p, case.charging[i]))
        .collect();
    let links: Vec<RouteLink> = case
        .links
        .iter()
        .enumerate()
        .map(|(i, &(from, to, cost))| link(i, from, to, cost))
        .collect();
    let graph = RouteGraph::from_nodes_and_links(nodes, &links);
    let closed_nodes: Vec<String> = case.closed_nodes.iter().map(|&i| node_id(i)).collect();
    let closed_links: Vec<String> = case.closed_links.iter().map(|&i| link_id(i)).collect();
    (graph, closed_nodes, closed_links)
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-9 * a.abs().max(b.abs()).max(1.0)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2_000))]

    /// A* finds a route exactly when the reference does, at the reference's cost,
    /// and the route it gives is one the rules allow.
    #[test]
    fn a_star_matches_dijkstra(case in case()) {
        let closed_start_or_goal =
            case.closed_nodes.contains(&case.start) || case.closed_nodes.contains(&case.goal);
        match (route(&case), reference(&case)) {
            (Err(WorldError::RouteNodeNotFound(_)), _) => {
                prop_assert!(closed_start_or_goal, "only a closed end is unknown");
            }
            (Err(WorldError::NoPath { .. }), best) => {
                prop_assert!(!closed_start_or_goal);
                prop_assert_eq!(best, None, "the reference reaches the goal");
            }
            (Err(other), _) => {
                return Err(TestCaseError::fail(format!("unexpected error {other:?}")));
            }
            (Ok(path), best) => {
                prop_assert!(!closed_start_or_goal);
                let Some(best) = best else {
                    return Err(TestCaseError::fail("A* reached a goal the reference cannot"));
                };
                prop_assert!(close(path.total_cost, best), "A* {} vs Dijkstra {best}", path.total_cost);
                check_path(&case, &path)?;
            }
        }
    }

    /// The search back from the goal costs every node as A* does forward from
    /// it: the same cost where A* finds a route, and no cost where it finds none.
    #[test]
    fn costs_to_match_a_star(case in case()) {
        let (graph, closed_nodes, closed_links) = graph_of(&case);
        let goal = node_id(case.goal);
        let costs = graph.costs_to(&goal, &closed_nodes, &closed_links);
        for start in 0..case.positions.len() {
            let from = node_id(start);
            let forward = graph.shortest_path_avoiding(&from, &goal, &closed_nodes, &closed_links);
            match (forward, costs.get(&from)) {
                (Ok(path), Some(back)) => prop_assert!(
                    close(path.total_cost, *back),
                    "{from}: A* {} vs back {back}",
                    path.total_cost
                ),
                (Err(_), None) => {}
                (forward, back) => {
                    return Err(TestCaseError::fail(format!(
                        "{from}: A* {forward:?} vs back {back:?}"
                    )));
                }
            }
        }
    }

    /// One search from the start shows every node A* finds a route to and no other, each
    /// once and at the cost of that route, the cheapest first, and stops where it is told.
    #[test]
    fn a_visit_by_cost_matches_a_star(case in case(), stop_after in 0usize..12) {
        let (graph, closed_nodes, closed_links) = graph_of(&case);
        let from = node_id(case.start);
        let mut seen: Vec<(String, f64)> = Vec::new();
        graph.visit_by_cost(&from, &closed_nodes, &closed_links, |node, cost| {
            seen.push((node.to_owned(), cost));
            ControlFlow::Continue(())
        });
        prop_assert!(seen.is_sorted_by(|a, b| a.1 <= b.1), "{seen:?}");
        let costs: HashMap<&str, f64> = seen.iter().map(|(n, c)| (n.as_str(), *c)).collect();
        prop_assert_eq!(costs.len(), seen.len(), "each once");
        for goal in (0..case.positions.len()).map(node_id) {
            let route = graph.shortest_path_avoiding(&from, &goal, &closed_nodes, &closed_links);
            match (route, costs.get(goal.as_str())) {
                (Ok(path), Some(cost)) => prop_assert!(
                    close(path.total_cost, *cost),
                    "{goal}: A* {} vs {cost}",
                    path.total_cost
                ),
                (Err(_), None) => {}
                (route, cost) => {
                    return Err(TestCaseError::fail(format!("{goal}: A* {route:?} vs {cost:?}")));
                }
            }
        }

        let mut shown = 0;
        graph.visit_by_cost(&from, &closed_nodes, &closed_links, |_, _| {
            shown += 1;
            if shown > stop_after {
                ControlFlow::Break(())
            } else {
                ControlFlow::Continue(())
            }
        });
        prop_assert_eq!(shown, seen.len().min(stop_after + 1));
    }
}

/// The route walks real, open links from start to goal, passes no charger's node,
/// and costs what its links add up to.
fn check_path(case: &Case, path: &PathResult) -> Result<(), TestCaseError> {
    prop_assert_eq!(path.node_ids.first(), Some(&node_id(case.start)));
    prop_assert_eq!(path.node_ids.last(), Some(&node_id(case.goal)));
    prop_assert_eq!(path.link_ids.len() + 1, path.node_ids.len());
    let mut walked = 0.0;
    for (step, id) in path.link_ids.iter().enumerate() {
        let Some(i) = id.strip_prefix('L').and_then(|n| n.parse::<usize>().ok()) else {
            return Err(TestCaseError::fail(format!(
                "not a generated link id: {id}"
            )));
        };
        prop_assert!(!case.closed_links.contains(&i), "walks closed link {id}");
        let (from, to, cost) = case.links[i];
        prop_assert_eq!(&path.node_ids[step], &node_id(from));
        prop_assert_eq!(&path.node_ids[step + 1], &node_id(to));
        prop_assert!(!case.closed_nodes.contains(&to));
        if step > 0 {
            prop_assert!(
                !case.charging[from],
                "passes through charger {}",
                node_id(from)
            );
        }
        walked += cost_of(case, (from, to, cost));
    }
    prop_assert!(
        close(walked, path.total_cost),
        "links add up to {walked}, not {}",
        path.total_cost
    );
    Ok(())
}

/// How fast each generated link may be driven, by link index: a limit or none.
fn speed_limits() -> impl Strategy<Value = Vec<Option<f64>>> {
    prop::collection::vec(prop_oneof![Just(None), (0.1f64..3.0).prop_map(Some)], 36)
}

/// Seconds something in the way adds, by node and by link index: none for
/// most places, as on a site where a few of them are busy.
fn busy() -> impl Strategy<Value = (Vec<f64>, Vec<f64>)> {
    let seconds = || prop_oneof![3 => Just(0.0), 1 => 0.0f64..60.0];
    (
        prop::collection::vec(seconds(), 12),
        prop::collection::vec(seconds(), 36),
    )
}

/// `busy` as the route graph takes it, by id.
fn congestion((nodes, links): &(Vec<f64>, Vec<f64>)) -> Congestion {
    let named = |seconds: &[f64], id: fn(usize) -> String| {
        seconds
            .iter()
            .enumerate()
            .filter(|(_, s)| **s > 0.0)
            .map(|(i, s)| (id(i), *s))
            .collect()
    };
    Congestion {
        nodes: named(nodes, node_id),
        links: named(links, link_id),
    }
}

fn travel() -> impl Strategy<Value = TravelTime> {
    (0.2f64..3.0, 0.0f64..4.0, 0.0f64..5.0).prop_map(|(cruise_mps, turn_s_per_rad, stop_s)| {
        TravelTime {
            cruise_mps,
            turn_s_per_rad,
            stop_s,
        }
    })
}

/// The case's graph with `limits` on its links, and what is closed in it by id.
fn timed_graph_of(case: &Case, limits: &[Option<f64>]) -> (RouteGraph, Vec<String>, Vec<String>) {
    let nodes = case
        .positions
        .iter()
        .enumerate()
        .map(|(i, &p)| node(i, p, case.charging[i]))
        .collect();
    let links: Vec<RouteLink> = case
        .links
        .iter()
        .enumerate()
        .map(|(i, &(from, to, cost))| RouteLink {
            speed_limit: limits[i],
            ..link(i, from, to, cost)
        })
        .collect();
    let graph = RouteGraph::from_nodes_and_links(nodes, &links);
    let closed_nodes: Vec<String> = case.closed_nodes.iter().map(|&i| node_id(i)).collect();
    let closed_links: Vec<String> = case.closed_links.iter().map(|&i| link_id(i)).collect();
    (graph, closed_nodes, closed_links)
}

/// The least seconds from start to goal by the routing rules, or `None` when the
/// goal cannot be reached: every link relaxed against every link that follows
/// it, as many times as there are links. A link takes its cost at the slower of
/// its limit and the cruise speed; two links that head different ways take a
/// stop and a turn between them. A link adds the seconds `busy` names for it
/// and for the node it ends on.
fn quickest_reference(
    case: &Case,
    limits: &[Option<f64>],
    travel: &TravelTime,
    busy: &(Vec<f64>, Vec<f64>),
) -> Option<f64> {
    if case.start == case.goal {
        return Some(0.0);
    }
    let open = |i: usize| {
        let (from, to, _) = case.links[i];
        !case.closed_links.contains(&i)
            && !case.closed_nodes.contains(&from)
            && !case.closed_nodes.contains(&to)
    };
    let along = |i: usize| {
        let speed = limits[i].map_or(travel.cruise_mps, |limit| limit.min(travel.cruise_mps));
        cost_of(case, case.links[i]) / speed + busy.1[i] + busy.0[case.links[i].1]
    };
    let heading = |i: usize| {
        let (from, to, _) = case.links[i];
        let (a, b) = (case.positions[from], case.positions[to]);
        float::atan2(b.1 - a.1, b.0 - a.0)
    };
    let corner = |i: usize, j: usize| {
        let off = heading(j) - heading(i);
        let turned = float::atan2(float::sin(off), float::cos(off)).abs();
        if turned <= 0.05 {
            0.0
        } else {
            travel.stop_s + turned * travel.turn_s_per_rad
        }
    };
    let count = case.links.len();
    let mut best = vec![f64::INFINITY; count];
    for (i, slot) in best.iter_mut().enumerate() {
        if case.links[i].0 == case.start && open(i) {
            *slot = along(i);
        }
    }
    for _ in 0..count {
        for i in 0..count {
            let joint = case.links[i].1;
            if !best[i].is_finite() || case.charging[joint] {
                continue;
            }
            for j in 0..count {
                if case.links[j].0 == joint && open(j) {
                    let through = best[i] + corner(i, j) + along(j);
                    if through < best[j] {
                        best[j] = through;
                    }
                }
            }
        }
    }
    (0..count)
        .filter(|&i| case.links[i].1 == case.goal)
        .map(|i| best[i])
        .filter(|s| s.is_finite())
        .min_by(f64::total_cmp)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2_000))]

    /// The search by time finds a route exactly when the reference does, and one
    /// that takes the reference's seconds.
    #[test]
    fn quickest_path_matches_the_reference(
        case in case(),
        limits in speed_limits(),
        travel in travel(),
        busy in busy(),
    ) {
        let (graph, closed_nodes, closed_links) = timed_graph_of(&case, &limits);
        let found = graph.quickest_path_avoiding(
            &node_id(case.start),
            &node_id(case.goal),
            &closed_nodes,
            &closed_links,
            &travel,
            &congestion(&busy),
        );
        let closed_start_or_goal =
            case.closed_nodes.contains(&case.start) || case.closed_nodes.contains(&case.goal);
        match (found, quickest_reference(&case, &limits, &travel, &busy)) {
            (Err(WorldError::RouteNodeNotFound(_)), _) => prop_assert!(closed_start_or_goal),
            (Err(WorldError::NoPath { .. }), best) => {
                prop_assert!(!closed_start_or_goal);
                prop_assert_eq!(best, None, "the reference reaches the goal");
            }
            (Err(other), _) => {
                return Err(TestCaseError::fail(format!("unexpected error {other:?}")));
            }
            (Ok(path), best) => {
                prop_assert!(!closed_start_or_goal);
                let Some(best) = best else {
                    return Err(TestCaseError::fail("reached a goal the reference cannot"));
                };
                prop_assert!(close(path.total_cost, best), "{} vs reference {best}", path.total_cost);
                prop_assert_eq!(path.node_ids.first(), Some(&node_id(case.start)));
                prop_assert_eq!(path.node_ids.last(), Some(&node_id(case.goal)));
                prop_assert_eq!(path.link_ids.len() + 1, path.node_ids.len());
            }
        }
    }

    /// The search back from the goal times every node as the search by time
    /// does forward from it.
    #[test]
    fn times_to_match_the_quickest_path(
        case in case(),
        limits in speed_limits(),
        travel in travel(),
        busy in busy(),
    ) {
        let (graph, closed_nodes, closed_links) = timed_graph_of(&case, &limits);
        let goal = node_id(case.goal);
        let busy = congestion(&busy);
        let times = graph.times_to(&goal, &closed_nodes, &closed_links, &travel, &busy);
        for start in 0..case.positions.len() {
            let from = node_id(start);
            let forward =
                graph.quickest_path_avoiding(&from, &goal, &closed_nodes, &closed_links, &travel, &busy);
            match (forward, times.get(&from)) {
                (Ok(path), Some(back)) => prop_assert!(
                    close(path.total_cost, *back),
                    "{from}: forward {} vs back {back}",
                    path.total_cost
                ),
                (Err(_), None) => {}
                (forward, back) => {
                    return Err(TestCaseError::fail(format!(
                        "{from}: forward {forward:?} vs back {back:?}"
                    )));
                }
            }
        }
    }
}

/// A slow straight way east and a longer way round it with two right-angle
/// corners: `A → M → D` along y = 0 limited to 0.5 m/s, `A → U → V → D` round by
/// y = 5 with no limit.
fn slow_straight_or_round() -> RouteGraph {
    let at = [
        ("A", 0.0, 0.0),
        ("M", 10.0, 0.0),
        ("D", 20.0, 0.0),
        ("U", 0.0, 5.0),
        ("V", 20.0, 5.0),
    ];
    let nodes = at
        .iter()
        .map(|&(id, x, y)| RouteNode {
            id: id.to_owned(),
            ..node(0, (x, y), false)
        })
        .collect();
    let named = |id: &str, from: &str, to: &str, speed_limit: Option<f64>| RouteLink {
        id: id.to_owned(),
        from: from.to_owned(),
        to: to.to_owned(),
        speed_limit,
        ..link(0, 0, 0, None)
    };
    let links = [
        named("AM", "A", "M", Some(0.5)),
        named("MD", "M", "D", Some(0.5)),
        named("AU", "A", "U", None),
        named("UV", "U", "V", None),
        named("VD", "V", "D", None),
    ];
    RouteGraph::from_nodes_and_links(nodes, &links)
}

/// By metres the straight way is shorter; by time the way round is quicker,
/// until its corners cost more than the slow links do.
#[test]
fn time_takes_the_longer_way_when_it_is_quicker() {
    let graph = slow_straight_or_round();
    let by_metres = graph.shortest_path("A", "D").unwrap();
    assert_eq!(by_metres.node_ids, ["A", "M", "D"]);

    let quick_turns = TravelTime {
        cruise_mps: 1.0,
        turn_s_per_rad: 1.0,
        stop_s: 2.0,
    };
    let round = graph
        .quickest_path_avoiding("A", "D", &[], &[], &quick_turns, &Congestion::default())
        .unwrap();
    assert_eq!(round.node_ids, ["A", "U", "V", "D"]);
    let corners = 2.0 * (2.0 + std::f64::consts::FRAC_PI_2);
    assert!(
        close(round.total_cost, 30.0 + corners),
        "{}",
        round.total_cost
    );

    let slow_turns = TravelTime {
        stop_s: 5.0,
        ..quick_turns
    };
    let straight = graph
        .quickest_path_avoiding("A", "D", &[], &[], &slow_turns, &Congestion::default())
        .unwrap();
    assert_eq!(straight.node_ids, ["A", "M", "D"]);
    assert!(close(straight.total_cost, 40.0), "{}", straight.total_cost);

    // Something standing on the way round costs the route its wait, and past
    // what the slow links cost the route goes straight again.
    let standing = |seconds: f64| Congestion {
        nodes: [("V".to_owned(), seconds)].into(),
        ..Congestion::default()
    };
    let short_wait = graph
        .quickest_path_avoiding("A", "D", &[], &[], &quick_turns, &standing(2.0))
        .unwrap();
    assert_eq!(short_wait.node_ids, ["A", "U", "V", "D"]);
    assert!(
        close(short_wait.total_cost, 32.0 + corners),
        "{}",
        short_wait.total_cost
    );
    let long_wait = graph
        .quickest_path_avoiding("A", "D", &[], &[], &quick_turns, &standing(30.0))
        .unwrap();
    assert_eq!(long_wait.node_ids, ["A", "M", "D"]);
}

/// A route already given is timed as it runs, corners and slow links counted,
/// though a quicker one exists; nodes no link joins in order have no time.
#[test]
fn a_given_route_is_timed_as_it_runs() {
    let graph = slow_straight_or_round();
    let quick_turns = TravelTime {
        cruise_mps: 1.0,
        turn_s_per_rad: 1.0,
        stop_s: 2.0,
    };
    let ids = |nodes: &[&str]| nodes.iter().map(|n| (*n).to_owned()).collect::<Vec<_>>();
    let corners = 2.0 * (2.0 + std::f64::consts::FRAC_PI_2);
    let round = graph.time_along(&ids(&["A", "U", "V", "D"]), &quick_turns);
    assert!(round.is_some_and(|s| close(s, 30.0 + corners)), "{round:?}");
    let straight = graph.time_along(&ids(&["A", "M", "D"]), &quick_turns);
    assert!(straight.is_some_and(|s| close(s, 40.0)), "{straight:?}");
    assert_eq!(graph.time_along(&ids(&["A", "D"]), &quick_turns), None);
    assert_eq!(graph.time_along(&ids(&["A"]), &quick_turns), Some(0.0));
}

/// `A` (0, 0) → `B` (10, 0) and `S` (10, -10) → `B`, the two ways onto `B`;
/// from `B` to `G` (20, 10) either up to `C` (10, 10) and right, or right to
/// `D` (20, 0) and up: as long, one right-angle corner on each beyond `B`.
fn two_ways_on_from_b() -> RouteGraph {
    let at = [
        ("A", 0.0, 0.0),
        ("B", 10.0, 0.0),
        ("S", 10.0, -10.0),
        ("C", 10.0, 10.0),
        ("D", 20.0, 0.0),
        ("G", 20.0, 10.0),
    ];
    let nodes = at
        .iter()
        .map(|&(id, x, y)| RouteNode {
            id: id.to_owned(),
            ..node(0, (x, y), false)
        })
        .collect();
    let named = |id: &str, from: &str, to: &str| RouteLink {
        id: id.to_owned(),
        from: from.to_owned(),
        to: to.to_owned(),
        ..link(0, 0, 0, None)
    };
    let links = [
        named("AB", "A", "B"),
        named("SB", "S", "B"),
        named("BC", "B", "C"),
        named("CG", "C", "G"),
        named("BD", "B", "D"),
        named("DG", "D", "G"),
    ];
    RouteGraph::from_nodes_and_links(nodes, &links)
}

/// A robot on a link reaching `B` turns there onto the first link of its
/// path, as a robot passing `B` would: the path that goes straight on at `B`
/// is the quicker, whichever way the robot comes in, and the time read off
/// one search back from the goal is the time of that path.
#[test]
fn a_robot_on_a_link_counts_the_turn_at_the_node_ahead() {
    let graph = two_ways_on_from_b();
    let travel = TravelTime {
        cruise_mps: 1.0,
        turn_s_per_rad: 1.0,
        stop_s: 2.0,
    };
    let none = Congestion::default();
    let corner = 2.0 + std::f64::consts::FRAC_PI_2;

    let from_a = graph
        .quickest_path_arriving(("A", "B"), "G", &[], &[], &travel, &none)
        .unwrap();
    assert_eq!(from_a.node_ids, ["B", "D", "G"]);
    assert!(
        close(from_a.total_cost, 20.0 + corner),
        "{}",
        from_a.total_cost
    );
    let from_s = graph
        .quickest_path_arriving(("S", "B"), "G", &[], &[], &travel, &none)
        .unwrap();
    assert_eq!(from_s.node_ids, ["B", "C", "G"]);

    let busy = Congestion {
        nodes: [("B".to_owned(), 3.0)].into(),
        ..Congestion::default()
    };
    let (_, legs) = graph.times_to_with_links("G", &[], &[], &travel, &busy);
    let from_link = graph
        .time_from_link(&legs, ("A", "B"), 4.0, &travel, &busy)
        .unwrap();
    assert!(
        close(from_link, 4.0 + 3.0 + 20.0 + corner),
        "the rest of the link, what stands on B, the path on: {from_link}"
    );
    assert_eq!(
        graph.time_from_link(&legs, ("A", "G"), 4.0, &travel, &busy),
        None
    );
}
