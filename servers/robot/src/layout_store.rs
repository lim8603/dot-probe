//! The layouts a robot holds: bundles received and checked against their hash,
//! and the one switched on, whose node coordinates every path is read from.
//!
//! The fleet names a `current` layout to run on and may name a `next` to fetch
//! ahead. The robot checks every bundle it receives and keeps it as received; it
//! switches the fleet's `current` on only while it holds no task, since a task it
//! still holds was planned on the node coordinates of the layout already on. A
//! dispatch names the layout its path was planned on, and the robot refuses one
//! planned on any other. See ADR-087.
//!
//! A path is read leg by leg from the links between its nodes: how each link is
//! driven, whether its start node lets the robot turn, and how near its end
//! counts as reached. The link is the only source of how a leg is driven, so a
//! path between two nodes no link joins is refused rather than driven freely,
//! which in a dock would turn the robot beside the equipment. See ADR-094.

use probe_fleet_interface::equipment::dock_refusal::NO_DOCK_LINKS;
use probe_robot::LegCurve;
use probe_robot::types::{Attitude, Leg, Waypoint};
use probe_world::{
    BUNDLE_KIND_LAYOUT, BundleRef, LayoutBundle, LayoutLink, LayoutNode, OrientationType,
    node_constraint,
};
use sha2::{Digest, Sha256};

/// Why received bytes were not kept.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ReceiveError {
    #[error("bundle kind `{0}` is not a layout")]
    NotLayout(String),
    #[error("bytes hash to {got}, the notice named {expected}")]
    HashMismatch { expected: String, got: String },
    #[error("the bytes are not a layout this robot can read: {0}")]
    Unreadable(String),
    #[error("the bundle is for map `{got}`, the notice named `{expected}`")]
    MapMismatch { expected: String, got: String },
}

/// Why a dispatch's path cannot be driven on the layout switched on.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PathRefusal {
    /// The path was planned on a layout other than the one switched on, or the
    /// robot has none on: it does not set off before it has the fleet's layout.
    #[error("the path was planned on another layout")]
    LayoutMismatch,
    /// A path came without the layout it was planned on.
    #[error("the path names no layout")]
    NoLayout,
    /// A node of the path is not in the layout switched on.
    #[error("node `{0}` is not in the layout")]
    UnknownNode(String),
    /// No link of the layout switched on runs between two nodes of the path.
    #[error("no link runs from `{0}` to `{1}` in the layout")]
    UnknownLink(String, String),
    /// The link between two nodes of the path is drawn as a curve that is not a
    /// valid one.
    #[error("the link from `{0}` to `{1}` is drawn as no valid curve")]
    BadCurve(String, String),
}

/// A dock as the layout draws it: the way in from the entry node to the contact
/// node, and the way back out. See ADR-094.
#[derive(Debug, Clone, PartialEq)]
pub struct Dock {
    /// Where the entry node stands: the robot stops there for the handshake and
    /// comes back out to it.
    pub entry: (f64, f64),
    /// The contact node, reached by the leg the entry link gives.
    pub into: Waypoint,
    /// The entry node, reached from the contact node by the leg the link back out
    /// gives.
    pub out: Waypoint,
}

/// The layouts this robot holds. See the module documentation.
#[derive(Debug, Default)]
pub struct LayoutStore {
    /// Every bundle received and checked that is still on, wanted or ahead.
    held: Vec<(BundleRef, LayoutBundle)>,
    active: Option<BundleRef>,
    /// The fleet's `current`.
    wanted: Option<BundleRef>,
    /// The fleet's `next`.
    ahead: Option<BundleRef>,
}

impl LayoutStore {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Takes the fleet's notice and returns the bundles to fetch, `current`
    /// first. Bundles neither on nor named any more are let go.
    pub fn notice(
        &mut self,
        current: Option<BundleRef>,
        next: Option<BundleRef>,
    ) -> Vec<BundleRef> {
        self.wanted = current;
        self.ahead = next;
        let keep = [&self.active, &self.wanted, &self.ahead];
        self.held
            .retain(|(id, _)| keep.iter().any(|k| k.as_ref() == Some(id)));
        [&self.wanted, &self.ahead]
            .into_iter()
            .flatten()
            .filter(|id| !self.holds(id))
            .cloned()
            .collect()
    }

    /// Checks `bytes`, fetched for `expected`, and keeps them as received.
    ///
    /// # Errors
    /// A bundle that is not a layout, whose bytes do not hash to `expected`, that
    /// this build cannot read, or that is drawn for another map. Nothing is kept
    /// then; the robot fetches again.
    pub fn receive(&mut self, expected: &BundleRef, bytes: &[u8]) -> Result<(), ReceiveError> {
        let bundle = Self::check(expected, bytes)?;
        self.keep(expected, bundle);
        Ok(())
    }

    /// The layout `bytes`, fetched for `expected`, hold once checked as
    /// [`Self::receive`] checks them. It reads no store: a whole bundle is hashed
    /// and decoded here, and whoever holds the store meanwhile need not wait.
    ///
    /// # Errors
    /// As [`Self::receive`].
    pub fn check(expected: &BundleRef, bytes: &[u8]) -> Result<LayoutBundle, ReceiveError> {
        if expected.kind != BUNDLE_KIND_LAYOUT {
            return Err(ReceiveError::NotLayout(expected.kind.clone()));
        }
        let got = hex::encode(Sha256::digest(bytes));
        if got != expected.hash {
            return Err(ReceiveError::HashMismatch {
                expected: expected.hash.clone(),
                got,
            });
        }
        let bundle =
            LayoutBundle::from_bytes(bytes).map_err(|e| ReceiveError::Unreadable(e.to_string()))?;
        if bundle.map != expected.map {
            return Err(ReceiveError::MapMismatch {
                expected: expected.map.clone(),
                got: bundle.map,
            });
        }
        Ok(bundle)
    }

    /// Keeps `bundle`, checked by [`Self::check`] for `expected`, as received.
    pub fn keep(&mut self, expected: &BundleRef, bundle: LayoutBundle) {
        if !self.holds(expected) {
            self.held.push((expected.clone(), bundle));
        }
    }

    /// Switches the fleet's `current` on when it is received and the robot holds
    /// no task. Returns whether the layout switched on changed.
    pub fn settle(&mut self, holding_task: bool) -> bool {
        let Some(wanted) = &self.wanted else {
            return false;
        };
        if holding_task || self.active.as_ref() == Some(wanted) || !self.holds(wanted) {
            return false;
        }
        self.active = Some(wanted.clone());
        true
    }

    /// The layout switched on.
    #[must_use]
    pub fn active(&self) -> Option<&BundleRef> {
        self.active.as_ref()
    }

    /// Every layout received and checked, to report to the fleet.
    pub fn received(&self) -> impl Iterator<Item = &BundleRef> {
        self.held.iter().map(|(id, _)| id)
    }

    /// The layout received and checked that waits to be switched on: the
    /// fleet's `current` while a task keeps it off, else its `next`.
    #[must_use]
    pub fn ready(&self) -> Option<&BundleRef> {
        [&self.wanted, &self.ahead]
            .into_iter()
            .flatten()
            .find(|id| self.active.as_ref() != Some(*id) && self.holds(id))
    }

    /// The path through `nodes`, planned on `layout`, read on the layout switched
    /// on. A task without a path checks only the layout.
    ///
    /// The first waypoint is reached from wherever the robot stands; every later
    /// one by the leg the link into it gives (`leg_of`), along the curve it is
    /// drawn as if it is one, within its node's arrival radius.
    ///
    /// # Errors
    /// [`PathRefusal`] for a path planned on another layout, or on none while
    /// it has nodes, naming a node the layout does not have, stepping between
    /// two nodes no link joins, or along a link drawn as no valid curve.
    pub fn path(
        &self,
        layout: Option<&BundleRef>,
        nodes: &[String],
    ) -> Result<Vec<Waypoint>, PathRefusal> {
        let Some(layout) = layout else {
            return if nodes.is_empty() {
                Ok(Vec::new())
            } else {
                Err(PathRefusal::NoLayout)
            };
        };
        if self.active.as_ref() != Some(layout) {
            return Err(PathRefusal::LayoutMismatch);
        }
        let Some((_, bundle)) = self.held.iter().find(|(id, _)| id == layout) else {
            return Err(PathRefusal::LayoutMismatch);
        };
        let node = |id: &String| {
            bundle
                .nodes
                .iter()
                .find(|n| n.id == *id)
                .ok_or_else(|| PathRefusal::UnknownNode(id.clone()))
        };
        let mut waypoints = Vec::with_capacity(nodes.len());
        let mut from: Option<&LayoutNode> = None;
        for id in nodes {
            let to = node(id)?;
            let reached = Waypoint::new(to.x, to.y)
                .with_arrival(to.arrival_radius.unwrap_or(bundle.node_arrival_radius));
            let waypoint = match from {
                None => reached,
                Some(from) => {
                    let link = link_between(bundle, &from.id, &to.id)
                        .ok_or_else(|| PathRefusal::UnknownLink(from.id.clone(), to.id.clone()))?;
                    let reached = reached.with_leg(leg_of(link, from));
                    match curve_of(link) {
                        None => reached,
                        Some(Ok(curve)) => reached.with_curve(curve),
                        Some(Err(())) => {
                            return Err(PathRefusal::BadCurve(from.id.clone(), to.id.clone()));
                        }
                    }
                }
            };
            waypoints.push(waypoint);
            from = Some(to);
        }
        Ok(waypoints)
    }

    /// Where node `id` stands on `layout`, when `layout` is the one switched on
    /// and has the node.
    #[must_use]
    pub fn node(&self, layout: Option<&BundleRef>, id: &str) -> Option<(f64, f64)> {
        let bundle = self.on(layout)?;
        bundle.nodes.iter().find(|n| n.id == id).map(|n| (n.x, n.y))
    }

    /// The dock whose contact node is `contact` on `layout`, when `layout` is the
    /// one switched on and marks the node [`node_constraint::DOCK`]; `None` for a
    /// node it does not mark so.
    ///
    /// A contact node is a dead end: one entry node leads into it, by one link
    /// switched on, and a link leads back out to that node.
    ///
    /// # Errors
    /// [`NO_DOCK_LINKS`] for a contact node with no way in, more than one, or no
    /// way back out.
    pub fn dock(
        &self,
        layout: Option<&BundleRef>,
        contact: &str,
    ) -> Result<Option<Dock>, &'static str> {
        let Some(bundle) = self.on(layout) else {
            return Ok(None);
        };
        let Some(inside) = bundle.nodes.iter().find(|n| n.id == contact) else {
            return Ok(None);
        };
        if !inside
            .constraints
            .iter()
            .any(|c| c == node_constraint::DOCK)
        {
            return Ok(None);
        }
        let mut into_contact = bundle.links.iter().filter(|l| l.to == contact && l.enabled);
        let (Some(way_in), None) = (into_contact.next(), into_contact.next()) else {
            return Err(NO_DOCK_LINKS);
        };
        let entry = bundle
            .nodes
            .iter()
            .find(|n| n.id == way_in.from)
            .ok_or(NO_DOCK_LINKS)?;
        let way_out = link_between(bundle, contact, &entry.id)
            .filter(|l| l.enabled)
            .ok_or(NO_DOCK_LINKS)?;
        let radius = |node: &LayoutNode| node.arrival_radius.unwrap_or(bundle.node_arrival_radius);
        // A dock link drawn as a curve goes on with its curve, which the follower
        // refuses, as a dock is driven straight to stop to the millimetre.
        let along = |waypoint: Waypoint, link: &LayoutLink| match curve_of(link) {
            None => Ok(waypoint),
            Some(Ok(curve)) => Ok(waypoint.with_curve(curve)),
            Some(Err(())) => Err(NO_DOCK_LINKS),
        };
        Ok(Some(Dock {
            entry: (entry.x, entry.y),
            into: along(
                Waypoint::new(inside.x, inside.y)
                    .with_leg(leg_of(way_in, entry))
                    .with_arrival(radius(inside)),
                way_in,
            )?,
            out: along(
                Waypoint::new(entry.x, entry.y)
                    .with_leg(leg_of(way_out, inside))
                    .with_arrival(radius(entry)),
                way_out,
            )?,
        }))
    }

    /// The layout `layout` names, when it is the one switched on.
    fn on(&self, layout: Option<&BundleRef>) -> Option<&LayoutBundle> {
        let layout = layout.filter(|l| self.active.as_ref() == Some(*l))?;
        self.held
            .iter()
            .find(|(held, _)| held == layout)
            .map(|(_, bundle)| bundle)
    }

    /// Whether the fleet names `id`, as current or next, and it is not received.
    #[must_use]
    pub fn wants(&self, id: &BundleRef) -> bool {
        [&self.wanted, &self.ahead]
            .into_iter()
            .any(|w| w.as_ref() == Some(id))
            && !self.holds(id)
    }

    fn holds(&self, id: &BundleRef) -> bool {
        self.held.iter().any(|(held, _)| held == id)
    }
}

/// The link from `from` to `to`: a switched-on one before one switched off, since
/// the fleet plans only on links switched on and either carries the drive drawn.
fn link_between<'a>(bundle: &'a LayoutBundle, from: &str, to: &str) -> Option<&'a LayoutLink> {
    let mut links = bundle.links.iter().filter(|l| l.from == from && l.to == to);
    let first = links.next()?;
    Some(if first.enabled {
        first
    } else {
        links.find(|l| l.enabled).unwrap_or(first)
    })
}

/// How `link` is driven, leaving `from`.
///
/// A link without a drive of its own is driven forward along its line, turning
/// at its start where the start node allows it. A leg without a rule would steer
/// at the link's end node instead of along the link: a robot that sets off still
/// a few degrees short of the link's heading then runs at a slant beside it, by
/// as much as the fleet's margins for a robot on a node or a link. A start node
/// marked [`node_constraint::NO_ROTATION`] forbids the turn whatever the link
/// allows. See ADR-107.
///
/// The link's speed limit is the leg's. The promotion gate lets through positive
/// limits only; anything else limits nothing.
fn leg_of(link: &LayoutLink, from: &LayoutNode) -> Leg {
    let may_turn = !from
        .constraints
        .iter()
        .any(|c| c == node_constraint::NO_ROTATION);
    let leg = match &link.drive {
        None => Leg {
            attitude: Attitude::Tangent { offset: 0.0 },
            turn_at_start: may_turn,
            precise: false,
            speed_limit: None,
        },
        Some(drive) => Leg {
            attitude: match drive.orientation_type {
                OrientationType::Tangential => Attitude::Tangent {
                    offset: drive.orientation,
                },
                OrientationType::Global => Attitude::Fixed {
                    heading: drive.orientation,
                },
            },
            turn_at_start: drive.rotation_allowed && may_turn,
            precise: drive.precise,
            speed_limit: None,
        },
    };
    Leg {
        speed_limit: link.speed_limit.filter(|v| v.is_finite() && *v > 0.0),
        ..leg
    }
}

/// The curve `link` is drawn as, prepared for following; `None` for a straight
/// link, `Some(Err)` for a curve that is not a valid one.
fn curve_of(link: &LayoutLink) -> Option<Result<LegCurve, ()>> {
    link.trajectory
        .clone()
        .map(|nurbs| LegCurve::new(nurbs).map_err(|_| ()))
}

#[cfg(test)]
mod tests;
