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

/// A robot model's body and the side margin of its fields, as the roster
/// declares them, m.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Footprint {
    /// Along its heading.
    pub length_m: f64,
    pub width_m: f64,
    pub field_side_margin_m: f64,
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
    fn order(&self, other: &Self) -> std::cmp::Ordering {
        let f = |o: &Self| {
            [
                o.footprint.length_m,
                o.footprint.width_m,
                o.footprint.field_side_margin_m,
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

/// Link `(from, to)` → the nodes off it, each with the outlines, one driving
/// the link and the other on the node, that interfere there.
pub type LinkPartners = HashMap<(String, String), Vec<Partner>>;

/// Node id → the nodes it interferes with, for the outlines it was worked out
/// for, and link → the nodes off it a robot driving it interferes with (see
/// [`probe_world::LinkNodePair`]). Empty until worked out.
#[derive(Debug, Clone, Default)]
pub struct NodePairs {
    built_for: Option<Vec<RobotOutline>>,
    table: Arc<HashMap<String, Vec<Partner>>>,
    /// The same nodes, for whichever robots.
    partners: Arc<HashMap<String, Vec<String>>>,
    links: Arc<LinkPartners>,
}

impl NodePairs {
    /// Works the table out for `outlines` on `graph`, unless it is for these
    /// already. Robots of one outline count once.
    pub fn refresh(&mut self, graph: &RouteGraph, mut outlines: Vec<RobotOutline>) {
        outlines.sort_by(RobotOutline::order);
        outlines.dedup();
        if self.built_for.as_ref() == Some(&outlines) {
            return;
        }
        let started = std::time::Instant::now();
        let models: Vec<ModelOutline> = outlines
            .iter()
            .enumerate()
            .map(|(i, o)| ModelOutline {
                id: i.to_string(),
                length_m: o.footprint.length_m,
                width_m: o.footprint.width_m,
                side_margin_m: o.footprint.field_side_margin_m,
                turns_on_spot: o.turns_on_spot,
            })
            .collect();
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
                .push(Partner {
                    node: pair.node,
                    outlines: pair.models,
                });
        }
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

    /// The table as it stands, for whichever robots: where it matters which
    /// robot comes there next is not known, as when choosing a place for one
    /// to wait at.
    #[must_use]
    pub fn partners(&self) -> Arc<HashMap<String, Vec<String>>> {
        Arc::clone(&self.partners)
    }
}
