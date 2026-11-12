//! Property tests of [`RouteGraph::shortest_path_avoiding`] against an independent
//! reference: Dijkstra over a `petgraph` graph built from the same nodes and links.
//!
//! The reference states the routing rules on its own terms, so a shortcut in the
//! A* search (an estimate that overshoots, a stale entry kept, a closed or
//! charging-only node walked through) shows as a cost or a reachability the two
//! disagree on.

use std::collections::HashSet;

use petgraph::algo::dijkstra;
use petgraph::graph::{DiGraph, NodeIndex};
use probe_world::entity::node_constraint;
use probe_world::{PathResult, Pose, RouteGraph, RouteLink, RouteNode, WorldError};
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
        (a.0 - b.0).hypot(a.1 - b.1)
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
