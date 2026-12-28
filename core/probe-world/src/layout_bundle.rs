//! The layout bundle: one map's route network as a robot receives it from the
//! fleet, addressed by the SHA-256 of its bytes.
//!
//! The bytes are a pure function of the network, so the fleet keeps none: it
//! rebuilds them from the world it installed whenever a robot asks, and the
//! standby of a pair arrives at the same hash from the same world.
//!
//! See ADR-087.

use probe_math::nurbs::Nurbs;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::entity::LinkDrive;
use crate::error::WorldError;
use crate::route_graph::RouteGraph;

/// The `kind` of a layout bundle.
pub const BUNDLE_KIND_LAYOUT: &str = "layout";

/// The format this crate writes and reads.
///
/// `v2` added how links are driven and how near a node counts as reached. A
/// build that reads only `v1` refuses a `v2` bundle instead of reading it and
/// silently driving a dock's entry link forwards. See ADR-094.
pub const LAYOUT_FORMAT: &str = "probe.layout.v2";

/// The frame every coordinate is in: the CAD reference frame of the bundle's
/// map — metres, headings in radians. See ADR-027.
pub const LAYOUT_FRAME: &str = "cad";

/// What a bundle is known by: a robot compares this, never the bytes.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct BundleRef {
    /// What the bundle holds, e.g. [`BUNDLE_KIND_LAYOUT`].
    pub kind: String,
    /// The map the bundle belongs to.
    pub map: String,
    /// Lowercase hex SHA-256 of the bundle bytes.
    pub hash: String,
}

/// One map's route network: nodes and links, nothing a robot does not drive
/// on. Zones, equipment, ports and protocols stay out — work at a station
/// travels in the dispatch.
///
/// Holds the design `enabled` values. The live override layer changes by the
/// second and stays out of the bundle and its hash, or every dispatch would
/// name a layout the robot no longer has. See ADR-068.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LayoutBundle {
    /// [`LAYOUT_FORMAT`].
    pub format: String,
    /// The map the network is drawn on.
    pub map: String,
    /// [`LAYOUT_FRAME`].
    pub frame: String,
    /// Metres from a node within which a robot counts as having reached it,
    /// for every node without its own
    /// [`arrival_radius`](LayoutNode::arrival_radius). Always written, so a
    /// robot never falls back on a default of its own.
    pub node_arrival_radius: f64,
    /// Sorted by id.
    pub nodes: Vec<LayoutNode>,
    /// Sorted by id.
    pub links: Vec<LayoutLink>,
}

/// A route node in a [`LayoutBundle`].
///
/// The display label and the per-pose map id stay out: neither changes where a
/// robot drives, and the bundle names its map once.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LayoutNode {
    pub id: String,
    pub x: f64,
    pub y: f64,
    /// Heading in radians.
    pub theta: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub z: Option<f64>,
    /// Sorted and without repeats: the set is what counts, not the order it
    /// was authored in.
    pub constraints: Vec<String>,
    pub service_point: bool,
    /// Metres; `None` = the bundle's
    /// [`node_arrival_radius`](LayoutBundle::node_arrival_radius).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub arrival_radius: Option<f64>,
    pub enabled: bool,
}

/// A one-way route link in a [`LayoutBundle`]. See ADR-072.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LayoutLink {
    pub id: String,
    pub from: String,
    pub to: String,
    /// m/s; absent = no limit of its own.
    pub speed_limit: Option<f64>,
    /// Absent = the straight-line distance between its nodes.
    pub cost: Option<f64>,
    /// Absent = [`LinkDrive::default`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub drive: Option<LinkDrive>,
    /// Absent = the straight line between its nodes. Left out of the bytes
    /// when absent, so a layout of straight links hashes as it did before
    /// links could curve. See ADR-096.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trajectory: Option<Nurbs>,
    pub enabled: bool,
}

impl LayoutBundle {
    /// The bundle of `graph` as drawn on `map`, every node and link included
    /// whether switched on or not.
    #[must_use]
    pub fn from_graph(map: &str, graph: &RouteGraph) -> Self {
        let mut nodes: Vec<LayoutNode> = graph
            .nodes()
            .map(|n| {
                let mut constraints = n.constraints.clone();
                constraints.sort();
                constraints.dedup();
                LayoutNode {
                    id: n.id.clone(),
                    x: n.position.x,
                    y: n.position.y,
                    theta: n.position.theta,
                    z: n.position.z,
                    constraints,
                    service_point: n.service_point,
                    arrival_radius: n.arrival_radius,
                    enabled: n.enabled,
                }
            })
            .collect();
        nodes.sort_by(|a, b| a.id.cmp(&b.id));
        let mut links: Vec<LayoutLink> = graph
            .links()
            .iter()
            .map(|l| LayoutLink {
                id: l.id.clone(),
                from: l.from.clone(),
                to: l.to.clone(),
                speed_limit: l.speed_limit,
                cost: l.cost,
                drive: l.drive,
                trajectory: l.trajectory.clone(),
                enabled: l.enabled,
            })
            .collect();
        links.sort_by(|a, b| a.id.cmp(&b.id));
        Self {
            format: LAYOUT_FORMAT.to_owned(),
            map: map.to_owned(),
            frame: LAYOUT_FRAME.to_owned(),
            node_arrival_radius: graph.node_arrival_radius(),
            nodes,
            links,
        }
    }

    /// The bytes a robot downloads. Same bundle, same bytes.
    ///
    /// # Panics
    ///
    /// Never: every field is a string, a number, a bool or a list of them, so
    /// `serde_json` has nothing to fail on (a non-finite number is written as
    /// `null`, and world JSON cannot carry one in the first place).
    #[must_use]
    #[expect(
        clippy::expect_used,
        reason = "unreachable: plain data with string keys cannot fail to serialize."
    )]
    pub fn to_bytes(&self) -> Vec<u8> {
        serde_json::to_vec(self).expect("a layout bundle always serializes")
    }

    /// What the bundle is known by.
    #[must_use]
    pub fn identity(&self) -> BundleRef {
        BundleRef {
            kind: BUNDLE_KIND_LAYOUT.to_owned(),
            map: self.map.clone(),
            hash: hex::encode(Sha256::digest(self.to_bytes())),
        }
    }

    /// Read downloaded bytes. The caller checks them against the hash it was
    /// told before trusting them.
    ///
    /// # Errors
    ///
    /// [`WorldError::Json`] when the bytes are not a bundle, and
    /// [`WorldError::InvalidLayoutBundle`] when they are one in a format this
    /// build cannot read.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, WorldError> {
        let bundle: Self = serde_json::from_slice(bytes)?;
        if bundle.format != LAYOUT_FORMAT {
            return Err(WorldError::InvalidLayoutBundle(format!(
                "format `{}`, this build reads `{LAYOUT_FORMAT}`",
                bundle.format
            )));
        }
        Ok(bundle)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::entity::{RouteLink, RouteNode};
    use crate::layer::DEFAULT_NODE_ARRIVAL_RADIUS_M;
    use crate::types::Pose;

    fn node(id: &str, x: f64, y: f64) -> RouteNode {
        RouteNode {
            id: id.into(),
            label: None,
            position: Pose::new(x, y, 0.0),
            constraints: Vec::new(),
            service_point: false,
            wait_models: Vec::new(),
            arrival_radius: None,
            enabled: true,
        }
    }

    fn link(id: &str, from: &str, to: &str) -> RouteLink {
        RouteLink {
            trajectory: None,
            id: id.into(),
            from: from.into(),
            to: to.into(),
            speed_limit: None,
            cost: None,
            drive: None,
            enabled: true,
        }
    }

    fn graph(nodes: Vec<RouteNode>, links: &[RouteLink]) -> RouteGraph {
        RouteGraph::from_nodes_and_links(nodes, links)
    }

    fn triangle() -> (Vec<RouteNode>, Vec<RouteLink>) {
        (
            vec![
                node("A", 0.0, 0.0),
                node("B", 5.0, 0.0),
                node("C", 5.0, 5.0),
            ],
            vec![
                link("AB", "A", "B"),
                link("BC", "B", "C"),
                link("CA", "C", "A"),
            ],
        )
    }

    /// A named edit to one node or link.
    type Change<T> = (&'static str, fn(&mut T));

    fn hash_of(map: &str, nodes: Vec<RouteNode>, links: &[RouteLink]) -> String {
        LayoutBundle::from_graph(map, &graph(nodes, links))
            .identity()
            .hash
    }

    #[test]
    fn the_same_network_given_in_another_order_gives_the_same_bytes() {
        let (nodes, links) = triangle();
        let mut tagged = nodes;
        tagged[0].constraints = vec!["a".into(), "b".into()];
        let canonical = LayoutBundle::from_graph("m1", &graph(tagged.clone(), &links));

        let mut shuffled = tagged;
        shuffled.reverse();
        shuffled[2].constraints = vec!["b".into(), "a".into(), "b".into()];
        let mut reversed_links = links;
        reversed_links.reverse();
        let reordered = LayoutBundle::from_graph("m1", &graph(shuffled, &reversed_links));

        assert_eq!(reordered.to_bytes(), canonical.to_bytes());
        assert_eq!(
            reordered
                .nodes
                .iter()
                .map(|n| n.id.as_str())
                .collect::<Vec<_>>(),
            ["A", "B", "C"]
        );
        assert_eq!(
            reordered
                .links
                .iter()
                .map(|l| l.id.as_str())
                .collect::<Vec<_>>(),
            ["AB", "BC", "CA"]
        );
    }

    #[test]
    fn a_moved_node_changes_the_hash() {
        let (nodes, links) = triangle();
        let before = LayoutBundle::from_graph("m1", &graph(nodes.clone(), &links)).identity();
        let mut moved = nodes;
        moved[2].position.x += 0.001;
        let after = LayoutBundle::from_graph("m1", &graph(moved, &links)).identity();

        assert_ne!(before.hash, after.hash);
        assert_eq!(before.hash.len(), 64);
        assert_eq!(before.kind, BUNDLE_KIND_LAYOUT);
        assert_eq!(before.map, "m1");
    }

    #[test]
    fn every_field_a_robot_drives_by_is_in_the_hash() {
        let (nodes, links) = triangle();
        let base = hash_of("m1", nodes.clone(), &links);

        let node_changes: [Change<RouteNode>; 6] = [
            ("heading", |n| n.position.theta = 1.0),
            ("height", |n| n.position.z = Some(2.0)),
            ("constraint", |n| {
                n.constraints = vec!["charging-only".into()];
            }),
            ("service point", |n| n.service_point = true),
            ("arrival radius", |n| n.arrival_radius = Some(0.05)),
            ("node switched off", |n| n.enabled = false),
        ];
        for (what, change) in node_changes {
            let mut changed = nodes.clone();
            change(&mut changed[0]);
            assert_ne!(hash_of("m1", changed, &links), base, "{what}");
        }

        let link_changes: [Change<RouteLink>; 8] = [
            ("speed limit", |l| l.speed_limit = Some(0.5)),
            ("cost", |l| l.cost = Some(9.0)),
            ("link switched off", |l| l.enabled = false),
            ("link end", |l| l.to = "C".into()),
            ("backing along it", |l| {
                l.drive = Some(LinkDrive {
                    orientation: std::f64::consts::PI,
                    ..LinkDrive::default()
                });
            }),
            ("no turning at its start", |l| {
                l.drive = Some(LinkDrive {
                    rotation_allowed: false,
                    ..LinkDrive::default()
                });
            }),
            ("precise", |l| {
                l.drive = Some(LinkDrive {
                    precise: true,
                    ..LinkDrive::default()
                });
            }),
            ("curve", |l| {
                l.trajectory = Nurbs::arc([0.0, 0.0], 0.3, [5.0, 0.0]);
            }),
        ];
        for (what, change) in link_changes {
            let mut changed = links.clone();
            change(&mut changed[0]);
            assert_ne!(hash_of("m1", nodes.clone(), &changed), base, "{what}");
        }

        assert_ne!(hash_of("m2", nodes.clone(), &links), base, "map");

        let tighter = LayoutBundle::from_graph(
            "m1",
            &graph(nodes, &links).with_node_arrival_radius(Some(0.1)),
        );
        assert_ne!(tighter.identity().hash, base, "network arrival radius");
    }

    /// A straight link writes no curve, so a layout drawn before links could
    /// curve keeps its bytes and its hash. See ADR-096.
    #[test]
    fn a_straight_link_writes_no_curve() {
        let (nodes, links) = triangle();
        let bytes = LayoutBundle::from_graph("m1", &graph(nodes, &links)).to_bytes();
        assert!(!String::from_utf8(bytes).unwrap().contains("trajectory"));
    }

    #[test]
    fn a_network_without_its_own_radius_gives_the_default() {
        let (nodes, links) = triangle();
        let bundle = LayoutBundle::from_graph("m1", &graph(nodes, &links));
        assert!((bundle.node_arrival_radius - DEFAULT_NODE_ARRIVAL_RADIUS_M).abs() < f64::EPSILON);
    }

    #[test]
    fn a_display_name_does_not_change_the_hash() {
        let (nodes, links) = triangle();
        let base = hash_of("m1", nodes.clone(), &links);
        let mut renamed = nodes;
        renamed[0].label = Some("Dock 1".into());
        renamed[0].position.map_id = Some("floor-2".into());

        assert_eq!(hash_of("m1", renamed, &links), base);
    }

    /// Which models may wait on a node is the fleet's to read when it picks a
    /// wait node; the robot drives the same either way.
    #[test]
    fn the_models_that_may_wait_on_a_node_do_not_change_the_hash() {
        let (nodes, links) = triangle();
        let base = hash_of("m1", nodes.clone(), &links);
        let mut limited = nodes;
        limited[0].service_point = true;
        let with_point = hash_of("m1", limited.clone(), &links);
        limited[0].wait_models = vec!["model-a".into()];

        assert_ne!(with_point, base);
        assert_eq!(hash_of("m1", limited, &links), with_point);
    }

    #[test]
    fn a_robot_reads_back_what_the_fleet_wrote() {
        let (mut nodes, mut links) = triangle();
        nodes[1].position.z = Some(1.5);
        nodes[2].arrival_radius = Some(0.05);
        links[0].speed_limit = Some(0.8);
        links[1].drive = Some(LinkDrive {
            orientation: std::f64::consts::PI,
            rotation_allowed: false,
            precise: true,
            ..LinkDrive::default()
        });
        let bundle = LayoutBundle::from_graph("m1", &graph(nodes, &links));

        let read = LayoutBundle::from_bytes(&bundle.to_bytes()).expect("own bytes read back");
        assert_eq!(read, bundle);
        assert_eq!(read.frame, LAYOUT_FRAME);
    }

    #[test]
    fn a_robot_refuses_a_format_it_cannot_read() {
        let mut bundle = LayoutBundle::from_graph("m1", &RouteGraph::default());
        bundle.format = "probe.layout.v1".into();

        let err = LayoutBundle::from_bytes(&bundle.to_bytes()).unwrap_err();
        assert!(matches!(err, WorldError::InvalidLayoutBundle(_)), "{err}");
        assert!(matches!(
            LayoutBundle::from_bytes(b"not a bundle"),
            Err(WorldError::Json(_))
        ));
    }

    #[test]
    fn an_empty_network_still_has_an_identity() {
        let id = LayoutBundle::from_graph("m1", &RouteGraph::default()).identity();
        assert_eq!(id.hash.len(), 64);
    }
}
