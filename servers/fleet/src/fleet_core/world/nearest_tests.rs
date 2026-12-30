//! [`WorldContext::nearest_by_route`] against a route to each place, on random networks.

use super::super::tests::square_zone;
use super::*;
use probe_world::{Pose, RouteLink};
use proptest::prelude::*;

/// A network with zones, what is kept off on it, and where the robot sets off from.
#[derive(Debug, Clone)]
struct Case {
    /// Where each node is, m, and whether it is kept for charging.
    nodes: Vec<((i32, i32), bool)>,
    /// From, to and cost.
    links: Vec<(usize, usize, i32)>,
    /// Where each begins and how far it runs, along x, and whether it is a safety zone.
    zones: Vec<(i32, i32, bool)>,
    off_nodes: Vec<usize>,
    off_links: Vec<usize>,
    /// The nodes it sets off for, with the metres to each.
    starts: Vec<(usize, i32)>,
}

/// Costs are whole numbers, so that many ways and places cost the same to the last bit.
fn case() -> impl Strategy<Value = Case> {
    (2usize..14).prop_flat_map(|n| {
        let charging = prop::bool::weighted(0.15);
        let nodes = prop::collection::vec(((0..30, -10..10), charging), n);
        let links = prop::collection::vec((0..n, 0..n, 0..12), 0..(n * 3));
        let zones = prop::collection::vec((0..30, 1..8, any::<bool>()), 0..3);
        let off_nodes = prop::collection::vec(0..n, 0..3);
        let off_links = prop::collection::vec(0..(n * 3), 0..3);
        let starts = prop::collection::vec((0..n, 0..6), 0..3);
        (nodes, links, zones, off_nodes, off_links, starts).prop_map(
            |(nodes, links, zones, off_nodes, off_links, starts)| Case {
                nodes,
                links,
                zones,
                off_nodes,
                off_links,
                starts,
            },
        )
    })
}

fn world_of(case: &Case) -> WorldContext {
    let nodes = case
        .nodes
        .iter()
        .enumerate()
        .map(|(i, ((x, y), charging))| {
            let only = charging.then(|| node_constraint::CHARGING_ONLY.to_owned());
            RouteNode {
                constraints: only.into_iter().collect(),
                position: Pose::new(f64::from(*x), f64::from(*y), 0.0),
                ..super::super::tests::node(&format!("N{i}"), 0.0, 0.0)
            }
        });
    let links = case.links.iter().enumerate().map(|(i, (from, to, cost))| {
        let (from, to) = (format!("N{from}"), format!("N{to}"));
        RouteLink {
            cost: Some(f64::from(*cost)),
            ..super::super::tests::link(&format!("L{i}"), &from, &to)
        }
    });
    let zones = case
        .zones
        .iter()
        .enumerate()
        .map(|(i, (at, long, safety))| {
            let kind = if *safety {
                ZoneTaxonomy::Safety
            } else {
                ZoneTaxonomy::Restricted
            };
            Zone {
                tags: vec![kind],
                ..square_zone(&format!("Z{i}"), f64::from(*at), f64::from(at + long))
            }
        });
    let links: Vec<RouteLink> = links.collect();
    let graph = RouteGraph::from_nodes_and_links(nodes.collect(), &links);
    WorldContext::new(graph, zones.collect())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(4_000))]

    /// One search from each start picks the place that a route to every one of them would,
    /// at its cost: the cheapest, and of two that cost the same the lesser id.
    #[test]
    fn the_nearest_place_is_the_one_a_route_to_each_picks(case in case()) {
        let world = world_of(&case);
        let ids = |of: &[usize], kind: &str| of.iter().map(|i| format!("{kind}{i}")).collect();
        let off: (Vec<String>, Vec<String>) = (ids(&case.off_nodes, "N"), ids(&case.off_links, "L"));
        let starts: Vec<(String, f64)> = case
            .starts
            .iter()
            .filter(|(node, _)| !case.off_nodes.contains(node))
            .map(|(node, lead)| (format!("N{node}"), f64::from(*lead)))
            .collect();
        let starts: Vec<(&str, f64)> = starts.iter().map(|(n, lead)| (n.as_str(), *lead)).collect();
        let places: Vec<&str> = world
            .graph
            .nodes()
            .map(|n| n.id.as_str())
            .filter(|id| !world.kept_out(id, false))
            .collect();
        let reach = Reach::any();
        let by_a_route_to_each = places
            .iter()
            .flat_map(|place| starts.iter().map(move |start| (*place, start)))
            .filter_map(|(place, (start, lead))| {
                let route = if *start == place {
                    0.0
                } else {
                    world.route_keeping_off(start, place, &reach, &off).ok()?.total_cost
                };
                Some((lead + route, place))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(b.1)));
        let nearest = world.nearest_by_route(&starts, places.iter().copied(), &reach, &off);
        prop_assert_eq!(nearest, by_a_route_to_each);
    }
}
