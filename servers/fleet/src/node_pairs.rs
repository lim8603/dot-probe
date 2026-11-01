//! The node pairs traffic holds as one: nodes where robots standing or turning
//! on both would reach into each other's safety fields.
//!
//! Which nodes interfere depends on the robots that drive there as well as on
//! the network, so the table is worked out again when either changes, not each
//! tick. A robot that holds a node holds its partners with it, and no other
//! robot is let onto them: none is stood beside a node a robot turns on, none
//! turns beside one standing, and none passes either. See ADR-105.

use std::collections::HashMap;
use std::sync::Arc;

use probe_world::{ModelOutline, RouteGraph, SiteLink, SiteNode, interfering_pairs};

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

/// Node id → the nodes it interferes with, for the outlines it was worked out
/// for. Empty until worked out.
#[derive(Debug, Clone, Default)]
pub struct NodePairs {
    built_for: Option<Vec<RobotOutline>>,
    partners: Arc<HashMap<String, Vec<String>>>,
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
        let pairs = interfering_pairs(&nodes, &site_links, &models, |m, i| {
            links[i].trajectory.is_none() || outlines[m].follows_curves
        });
        let mut partners: HashMap<String, Vec<String>> = HashMap::new();
        for pair in pairs {
            partners
                .entry(pair.a.clone())
                .or_default()
                .push(pair.b.clone());
            partners.entry(pair.b).or_default().push(pair.a);
        }
        self.partners = Arc::new(partners);
        self.built_for = Some(outlines);
    }

    /// The table as it stands.
    #[must_use]
    pub fn partners(&self) -> Arc<HashMap<String, Vec<String>>> {
        Arc::clone(&self.partners)
    }
}
