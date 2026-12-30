//! The node pairs traffic holds as one: nodes where robots standing or turning
//! on both would reach into each other's safety fields.
//!
//! Which nodes interfere depends on the robots that drive there as well as on
//! the network, so the table is worked out again when either changes, not each
//! tick, and it says for which two robots each pair interferes. A robot that
//! holds a node holds its partners with it against the robots it would
//! interfere with there: none is stood beside a node a robot turns on, none
//! turns beside one standing, and none passes either. A robot driving a link
//! holds the nodes off it its way reaches in the same way, as a curve bulges
//! out past its ends. See ADR-105.

use std::collections::HashMap;
use std::sync::Arc;

use probe_world::{
    ModelOutline, RouteGraph, SiteLink, SiteNode, interfering_link_nodes, interfering_pairs,
};

/// How far a model's safety fields reach past the body's sides when the
/// Solution does not say, m: the default a model is entered with.
pub const DEFAULT_FIELD_SIDE_MARGIN_M: f64 = 0.3;

/// A robot model's body and the margins of its fields, as the roster declares
/// them, m.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Footprint {
    /// Along its heading.
    pub length_m: f64,
    pub width_m: f64,
    pub field_side_margin_m: f64,
    /// Past its body the way it comes in to stand on a node (see
    /// [`probe_world::ModelOutline::front_margin_m`]).
    pub field_front_margin_m: f64,
}

/// What of a robot sets which nodes interfere.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RobotOutline {
    pub footprint: Footprint,
    pub turns_on_spot: bool,
    /// One that does not is planned around curved links, so drives none.
    pub follows_curves: bool,
}

impl RobotOutline {
    pub(crate) fn order(&self, other: &Self) -> std::cmp::Ordering {
        let f = |o: &Self| {
            [
                o.footprint.length_m,
                o.footprint.width_m,
                o.footprint.field_side_margin_m,
                o.footprint.field_front_margin_m,
            ]
        };
        f(self)
            .iter()
            .zip(f(other).iter())
            .map(|(a, b)| a.total_cmp(b))
            .find(|o| o.is_ne())
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(self.turns_on_spot.cmp(&other.turns_on_spot))
            .then(self.follows_curves.cmp(&other.follows_curves))
    }
}

/// A node another one interferes with, and for which robots: each two
/// outlines, by [`NodePairs::index_of`], one on the first node and the other on
/// this one, that interfere there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Partner {
    pub node: String,
    pub outlines: Vec<(usize, usize)>,
}

impl Partner {
    /// Whether a robot of outline `here` on the first node interferes with one
    /// of outline `there` on this one. A robot whose outline is not known
    /// interferes with any it could.
    #[must_use]
    pub fn between(&self, here: Option<usize>, there: Option<usize>) -> bool {
        self.outlines.iter().any(|(h, t)| {
            here.is_none_or(|here| here == *h) && there.is_none_or(|there| there == *t)
        })
    }
}

/// A node off a link that a robot driving the link interferes with, for which
/// robots and where along the link.
#[derive(Debug, Clone, PartialEq)]
pub struct LinkPartner {
    pub node: String,
    /// Each two outlines, by [`NodePairs::index_of`], one driving the link and
    /// the other on the node, that interfere there.
    pub outlines: Vec<(usize, usize)>,
    /// For each of `outlines`, the stretch of the link, m from its `from`
    /// node, the driving robot's centre is within when they interfere (see
    /// [`probe_world::LinkNodePair::along_m`]).
    pub along_m: Vec<(f64, f64)>,
}

impl LinkPartner {
    /// Whether a robot of outline `here` driving the link interferes with one
    /// of outline `there` on the node anywhere along it. A robot whose outline
    /// is not known interferes with any it could.
    #[must_use]
    pub fn between(&self, here: Option<usize>, there: Option<usize>) -> bool {
        self.within(here, there, (f64::NEG_INFINITY, f64::INFINITY))
    }

    /// Whether a robot of outline `here` with its centre within `along_m` of
    /// the link (m from its `from` node) interferes with one of outline
    /// `there` on the node: a robot past the stretch where the two meet no
    /// longer reaches it.
    #[must_use]
    pub fn within(&self, here: Option<usize>, there: Option<usize>, along_m: (f64, f64)) -> bool {
        let (lo, hi) = (along_m.0.min(along_m.1), along_m.0.max(along_m.1));
        self.outlines
            .iter()
            .zip(&self.along_m)
            .any(|((h, t), (from, to))| {
                here.is_none_or(|here| here == *h)
                    && there.is_none_or(|there| there == *t)
                    && *from <= hi
                    && lo <= *to
            })
    }
}

/// Link `(from, to)` → the nodes off it, each with the outlines, one driving
/// the link and the other on the node, that interfere there.
pub type LinkPartners = HashMap<(String, String), Vec<LinkPartner>>;

/// Node id → the nodes it interferes with, for the outlines it was worked out
/// for, and link → the nodes off it a robot driving it interferes with (see
/// [`probe_world::LinkNodePair`]). Empty until worked out.
#[derive(Debug, Clone, Default)]
pub struct NodePairs {
    built_for: Option<Vec<RobotOutline>>,
    /// Whether the body of every robot was entered as the table was last asked for: only then
    /// is it known how far apart any two of them stand clear (see [`Self::clear_of`]).
    pub every_size_known: bool,
    table: Arc<HashMap<String, Vec<Partner>>>,
    /// The same nodes, for whichever robots.
    partners: Arc<HashMap<String, Vec<String>>>,
    links: Arc<LinkPartners>,
    /// Node → the links of `links` it is off.
    links_beside: Arc<HashMap<String, Vec<(String, String)>>>,
}

impl NodePairs {
    /// Works the table out on `graph` for `outlines` and those it was worked
    /// out for already, unless those cover `outlines`. Robots of one outline
    /// count once.
    ///
    /// The outlines it is for only grow until the world is built again. A
    /// table for outlines no robot has now still holds every pair of those
    /// that have one: a robot of a known outline matches only its own, and one
    /// of no known outline matches any, so it stays right, only no tighter.
    /// Worked out only for the outlines of the moment, it would be worked out
    /// again each time a robot joined: it holds the outline of one that has
    /// not said how it drives until it says, and robots join one by one.
    pub fn refresh(&mut self, graph: &RouteGraph, outlines: Vec<RobotOutline>) {
        let before = self.built_for.as_ref().map_or(0, Vec::len);
        let mut outlines: Vec<RobotOutline> = match &self.built_for {
            Some(built) if outlines.iter().all(|o| built.contains(o)) => return,
            Some(built) => built.iter().copied().chain(outlines).collect(),
            None => outlines,
        };
        outlines.sort_by(RobotOutline::order);
        outlines.dedup();
        let started = std::time::Instant::now();
        let models = models_of(&outlines);
        let nodes: Vec<SiteNode<'_>> = graph.nodes().map(SiteNode::of).collect();
        let links = graph.links();
        let site_links: Vec<SiteLink<'_>> = links.iter().map(SiteLink::of).collect();
        let drives =
            |m: usize, i: usize| links[i].trajectory.is_none() || outlines[m].follows_curves;
        let mut by_link = LinkPartners::new();
        for pair in interfering_link_nodes(&nodes, &site_links, &models, drives) {
            by_link
                .entry((pair.from, pair.to))
                .or_default()
                .push(LinkPartner {
                    node: pair.node,
                    outlines: pair.models,
                    along_m: pair.along_m,
                });
        }
        let mut beside: HashMap<String, Vec<(String, String)>> = HashMap::new();
        for (link, partners) in &by_link {
            for partner in partners {
                let links = beside.entry(partner.node.clone()).or_default();
                links.push(link.clone());
            }
        }
        self.links_beside = Arc::new(beside);
        self.links = Arc::new(by_link);
        let pairs = interfering_pairs(&nodes, &site_links, &models, drives);
        let mut table: HashMap<String, Vec<Partner>> = HashMap::new();
        for pair in pairs {
            let back = pair.models.iter().map(|(a, b)| (*b, *a)).collect();
            table.entry(pair.a.clone()).or_default().push(Partner {
                node: pair.b.clone(),
                outlines: pair.models,
            });
            table.entry(pair.b).or_default().push(Partner {
                node: pair.a,
                outlines: back,
            });
        }
        self.partners = Arc::new(
            table
                .iter()
                .map(|(node, partners)| {
                    (
                        node.clone(),
                        partners.iter().map(|p| p.node.clone()).collect(),
                    )
                })
                .collect(),
        );
        self.table = Arc::new(table);
        // Worked out inside the tick: how often and how long shows whether the
        // tick can afford it as robots join and announce how they drive.
        tracing::info!(
            outlines = outlines.len(),
            new_outlines = outlines.len() - before,
            nodes = self.partners.len(),
            links = self.links.len(),
            elapsed_ms = started.elapsed().as_secs_f64() * 1000.0,
            "the interfering node pairs are worked out again"
        );
        self.built_for = Some(outlines);
    }

    /// The index of `outline` among those the table was worked out for, which
    /// [`Partner::outlines`] name robots by.
    #[must_use]
    pub fn index_of(&self, outline: &RobotOutline) -> Option<usize> {
        self.built_for.as_ref()?.iter().position(|o| o == outline)
    }

    /// The least distance (m) between the centre of a robot of `footprint` and that of any
    /// robot the table was worked out for at which neither body is in the other's field,
    /// whichever way they face.
    #[must_use]
    pub fn clear_of(&self, footprint: &Footprint) -> f64 {
        let reach = |f: &Footprint| f.length_m.hypot(f.width_m) / 2.0;
        let field = |f: &Footprint| f.field_side_margin_m.max(f.field_front_margin_m);
        let others = self.built_for.iter().flatten().map(|o| o.footprint);
        let (far, wide) = others.fold((0.0, field(footprint)), |(far, wide), other| {
            (reach(&other).max(far), field(&other).max(wide))
        });
        reach(footprint) + far + wide
    }

    /// The table as it stands.
    #[must_use]
    pub fn table(&self) -> Arc<HashMap<String, Vec<Partner>>> {
        Arc::clone(&self.table)
    }

    /// The links and the nodes off them that interfere, as they stand.
    #[must_use]
    pub fn links(&self) -> Arc<LinkPartners> {
        Arc::clone(&self.links)
    }

    /// The links a robot of outline `driving` may not drive for one of outline `there` on
    /// `node`, off them.
    pub fn shut_from<'a>(
        &'a self,
        node: &'a str,
        there: Option<usize>,
        driving: Option<usize>,
    ) -> impl Iterator<Item = &'a (String, String)> {
        let links = self.links_beside.get(node).into_iter().flatten();
        links.filter(move |link| {
            let partners = self.links.get(*link).into_iter().flatten();
            let mut here = partners.filter(|partner| partner.node == node);
            here.any(|partner| partner.between(driving, there))
        })
    }

    /// The table as it stands, for whichever robots: where it matters which
    /// robot comes there next is not known, as when choosing a place for one
    /// to wait at.
    #[must_use]
    pub fn partners(&self) -> Arc<HashMap<String, Vec<String>>> {
        Arc::clone(&self.partners)
    }
}

/// `outlines` as the world's tables read them: model `i` is outline `i`.
pub(crate) fn models_of(outlines: &[RobotOutline]) -> Vec<ModelOutline> {
    outlines
        .iter()
        .enumerate()
        .map(|(i, o)| ModelOutline {
            id: i.to_string(),
            length_m: o.footprint.length_m,
            width_m: o.footprint.width_m,
            side_margin_m: o.footprint.field_side_margin_m,
            front_margin_m: o.footprint.field_front_margin_m,
            turns_on_spot: o.turns_on_spot,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Nodes `A`, `B` 2 m on and `C` far off, in a line, linked both ways.
    fn line() -> RouteGraph {
        let nodes = serde_json::json!([
            {"id": "A", "position": {"x": 0.0, "y": 0.0, "theta": 0.0}},
            {"id": "B", "position": {"x": 2.0, "y": 0.0, "theta": 0.0}},
            {"id": "C", "position": {"x": 20.0, "y": 0.0, "theta": 0.0}},
        ]);
        let links = serde_json::json!([
            {"id": "AB", "from": "A", "to": "B"},
            {"id": "BA", "from": "B", "to": "A"},
            {"id": "BC", "from": "B", "to": "C"},
            {"id": "CB", "from": "C", "to": "B"},
        ]);
        RouteGraph::from_nodes_and_links(
            serde_json::from_value(nodes).unwrap(),
            &serde_json::from_value::<Vec<probe_world::RouteLink>>(links).unwrap(),
        )
    }

    fn carrier(follows_curves: bool) -> RobotOutline {
        RobotOutline {
            footprint: Footprint {
                length_m: 2.1,
                width_m: 1.3,
                field_side_margin_m: 0.3,
                field_front_margin_m: 0.3,
            },
            turns_on_spot: true,
            follows_curves,
        }
    }

    /// Robots join one by one, each on the outline of one that has not said
    /// how it drives until it says: the table is worked out again only for an
    /// outline it has not met, and keeps the pairs of those it has.
    #[test]
    fn the_table_is_worked_out_again_only_for_an_outline_it_has_not_met() {
        let graph = line();
        let (unsaid, said) = (carrier(false), carrier(true));
        let small = RobotOutline {
            footprint: Footprint {
                length_m: 0.8,
                width_m: 0.6,
                field_side_margin_m: 0.3,
                field_front_margin_m: 0.3,
            },
            ..said
        };
        let mut pairs = NodePairs::default();
        pairs.refresh(&graph, vec![unsaid]);
        pairs.refresh(&graph, vec![said]);
        let table = pairs.table();
        assert!(pairs.index_of(&unsaid).is_some() && pairs.index_of(&said).is_some());

        for outlines in [vec![unsaid], vec![said, said], vec![unsaid, said], vec![]] {
            pairs.refresh(&graph, outlines.clone());
            assert!(
                Arc::ptr_eq(&table, &pairs.table()),
                "{outlines:?} is covered already"
            );
        }

        pairs.refresh(&graph, vec![small]);
        assert!(!Arc::ptr_eq(&table, &pairs.table()), "a new outline");
        for outline in [unsaid, said, small] {
            assert!(pairs.index_of(&outline).is_some(), "{outline:?}");
        }
        let said_at = pairs.index_of(&said);
        assert!(
            pairs.table()["A"]
                .iter()
                .any(|p| p.node == "B" && p.between(said_at, said_at)),
            "two carriers 2 m apart in line still interfere"
        );
    }

    /// A link is shut by a robot on a node beside it by which of the two is large: turning on
    /// the spot a long one reaches farther than it does beside its way as it drives.
    #[test]
    fn a_link_is_shut_from_a_node_beside_it_by_the_size_of_each_robot() {
        let nodes = serde_json::json!([
            {"id": "A", "position": {"x": 0.0, "y": 0.0, "theta": 0.0}},
            {"id": "C", "position": {"x": 20.0, "y": 0.0, "theta": 0.0}},
            {"id": "N", "position": {"x": 10.0, "y": 1.5, "theta": 0.0}},
            {"id": "N0", "position": {"x": 10.0, "y": 21.5, "theta": 0.0}},
        ]);
        let links = serde_json::json!([
            {"id": "AC", "from": "A", "to": "C"},
            {"id": "N0N", "from": "N0", "to": "N"},
        ]);
        let graph = RouteGraph::from_nodes_and_links(
            serde_json::from_value(nodes).unwrap(),
            &serde_json::from_value::<Vec<probe_world::RouteLink>>(links).unwrap(),
        );
        let large = carrier(true);
        let small = RobotOutline {
            footprint: Footprint {
                length_m: 0.8,
                width_m: 0.6,
                ..large.footprint
            },
            ..large
        };
        let mut pairs = NodePairs::default();
        pairs.refresh(&graph, vec![small, large]);
        let [small, large] = [small, large].map(|outline| pairs.index_of(&outline));
        let shut = |there, driving| pairs.shut_from("N", there, driving).count();
        assert_eq!(shut(large, small), 1, "a large one stands there");
        assert_eq!(shut(small, large), 0, "a small one stands there");
    }
}
