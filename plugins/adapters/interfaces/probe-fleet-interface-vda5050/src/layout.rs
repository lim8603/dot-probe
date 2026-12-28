//! The fleet's layout as the way an order drives: where its nodes are, and how each
//! link between them is driven.

use std::collections::HashMap;

use probe_fleet_interface::LayoutRef;
use probe_math::distance::point_to_segment;
use probe_world::{LayoutBundle, LayoutLink, OrientationType};

use crate::facts::Facts;
use crate::messages::ControlPoint;
use crate::order::{Heading, Route, RouteLink, RouteNode, trajectory};

/// How near (m) its first node a robot has to stand for the order to start there.
/// Farther off, the order starts where the robot stands and leads to that node. The
/// standard leaves the distance to the robot, so this is about how exactly a robot
/// stops on a node.
const ON_NODE_M: f64 = 0.05;

/// How much farther (m) than a node's arrival radius a robot may be and still stand at
/// it. The fleet took it to have arrived, by its own word or nearer than this.
const STANDS_SLACK_M: f64 = 0.3;

/// One layout, ready to look nodes and links up in.
#[derive(Debug)]
pub struct Layout {
    reference: LayoutRef,
    nodes: HashMap<String, (f64, f64)>,
    /// How near (m) each node a robot has arrived at it.
    radii: HashMap<String, f64>,
    links: HashMap<String, HashMap<String, LayoutLink>>,
}

impl Layout {
    /// Reads the bundle bytes the fleet names `reference`.
    ///
    /// # Errors
    ///
    /// What is wrong with the bytes.
    pub fn read(reference: LayoutRef, bytes: &[u8]) -> Result<Self, String> {
        let bundle = LayoutBundle::from_bytes(bytes).map_err(|e| e.to_string())?;
        let every = bundle.node_arrival_radius;
        let radii = bundle
            .nodes
            .iter()
            .map(|n| (n.id.clone(), n.arrival_radius.unwrap_or(every)))
            .collect();
        let nodes = bundle
            .nodes
            .into_iter()
            .map(|n| (n.id, (n.x, n.y)))
            .collect();
        let mut links: HashMap<String, HashMap<String, LayoutLink>> = HashMap::new();
        for link in bundle.links.into_iter().filter(|l| l.enabled) {
            links
                .entry(link.from.clone())
                .or_default()
                .entry(link.to.clone())
                .or_insert(link);
        }
        Ok(Self {
            reference,
            nodes,
            radii,
            links,
        })
    }

    /// Whether a robot at `(x, y)` stands at the node `id`.
    #[must_use]
    pub fn stands_at(&self, id: &str, (x, y): (f64, f64)) -> bool {
        let node = self.nodes.get(id).zip(self.radii.get(id));
        node.is_some_and(|((nx, ny), radius)| (nx - x).hypot(ny - y) <= radius + STANDS_SLACK_M)
    }

    /// The node whose arrival radius `(x, y)` lies in, the nearest where there are more.
    #[must_use]
    pub fn node_at(&self, (x, y): (f64, f64)) -> Option<&str> {
        let off = |(nx, ny): &(f64, f64)| (nx - x).hypot(ny - y);
        let near = self.nodes.iter().filter_map(|(id, at)| {
            let radius = self.radii.get(id)?;
            Some((id.as_str(), off(at))).filter(|(_, off)| off <= radius)
        });
        near.min_by(|a, b| a.1.total_cmp(&b.1)).map(|(id, _)| id)
    }

    #[must_use]
    pub const fn reference(&self) -> &LayoutRef {
        &self.reference
    }

    /// How fast (m/s) a robot at `(x, y)` may drive to the node `to`: no faster than the link
    /// it stands on, where it sets off partway along one. `None` where nothing slows it.
    ///
    /// # Errors
    ///
    /// The robot reads no limit in an order, and does not stand at the node already.
    fn limit_to(&self, to: &str, (x, y): (f64, f64), facts: &Facts) -> Result<Option<f64>, String> {
        let Some(((to_x, to_y), radius)) = self.nodes.get(to).zip(self.radii.get(to)) else {
            return Ok(None);
        };
        let ways = self.links.iter().filter_map(|(from, ends)| {
            let (from_x, from_y) = self.nodes.get(from)?;
            // The fleet has no robot of the standard's set off from partway along a curve.
            let link = ends.get(to).filter(|link| link.trajectory.is_none())?;
            let off = point_to_segment(x, y, *from_x, *from_y, *to_x, *to_y);
            (off <= radius + STANDS_SLACK_M).then_some(link)
        });
        let mut slowest: Option<f64> = None;
        for link in ways {
            match limit_of(link, facts) {
                Ok(limit) => slowest = slowest.into_iter().chain(limit).reduce(f64::min),
                Err(_) if self.stands_at(to, (x, y)) => {}
                Err(why) => return Err(why),
            }
        }
        Ok(slowest)
    }

    /// The way through `ids` for a robot that stands at `from`, with a lead-in when
    /// that is off the first of them. Without `from` it starts at the first.
    ///
    /// # Errors
    ///
    /// Why the robot cannot be sent it: a node or link this layout lacks, or a link
    /// that has to be driven in a way the robot does not take orders for. Leaving
    /// that out of the order would have it drive the link another way.
    pub fn route(
        &self,
        ids: &[String],
        from: Option<(f64, f64)>,
        facts: &Facts,
    ) -> Result<Route, String> {
        let mut nodes = Vec::with_capacity(ids.len() + 1);
        for id in ids {
            let (x, y) = *self
                .nodes
                .get(id)
                .ok_or_else(|| format!("the layout has no node `{id}`"))?;
            nodes.push(RouteNode {
                id: id.clone(),
                x,
                y,
                theta: None,
            });
        }
        let mut links = Vec::with_capacity(ids.len());
        for pair in ids.windows(2) {
            let link = self
                .links
                .get(&pair[0])
                .and_then(|to| to.get(&pair[1]))
                .ok_or_else(|| {
                    format!("the layout has no link from `{}` to `{}`", pair[0], pair[1])
                })?;
            links.push(as_edge(link, facts)?);
        }
        let off = from
            .zip(nodes.first())
            .filter(|((x, y), first)| (x - first.x).hypot(y - first.y) > ON_NODE_M);
        let lead_in = off.is_some();
        if let Some(((x, y), first)) = off {
            let to = first.id.clone();
            let max_speed = self.limit_to(&to, (x, y), facts)?;
            nodes.insert(
                0,
                RouteNode {
                    id: format!("before.{to}"),
                    x,
                    y,
                    theta: None,
                },
            );
            links.insert(
                0,
                RouteLink {
                    id: format!("to.{to}"),
                    max_speed,
                    ..RouteLink::default()
                },
            );
        }
        Ok(Route {
            map_id: self.reference.map.clone(),
            lead_in,
            nodes,
            links,
        })
    }
}

/// The limit of `link` (m/s) where it slows the robot.
///
/// # Errors
///
/// The robot reads no limit in an order: left out, it would drive as fast as it can.
fn limit_of(link: &LayoutLink, facts: &Facts) -> Result<Option<f64>, String> {
    let slower = link.speed_limit.filter(|limit| *limit < facts.max_speed);
    if slower.is_some() && !facts.reads("order.edges.maximumSpeed") {
        return Err(format!(
            "link `{}` has a speed limit, and the robot reads none in an order",
            link.id
        ));
    }
    Ok(slower)
}

fn as_edge(link: &LayoutLink, facts: &Facts) -> Result<RouteLink, String> {
    let id = &link.id;
    let slower = limit_of(link, facts)?;
    let drive = link.drive.unwrap_or_default();
    let forward = drive.orientation_type == OrientationType::Tangential && drive.orientation == 0.0;
    let turns = facts.reads("order.edges.orientation");
    let to_map = drive.orientation_type == OrientationType::Global;
    if !forward && !turns || to_map && !facts.reads("order.edges.orientationType") {
        return Err(format!(
            "link `{id}` is not driven forward, and the robot reads no heading in an order"
        ));
    }
    let heading = turns.then_some(match drive.orientation_type {
        OrientationType::Global => Heading::Map(drive.orientation),
        OrientationType::Tangential => Heading::Path(drive.orientation),
    });
    let curve = match &link.trajectory {
        None => None,
        Some(_) if !facts.follows_curves() => {
            return Err(format!(
                "link `{id}` is a curve, and the robot follows none"
            ));
        }
        Some(curve) => {
            let points = curve
                .control_points
                .iter()
                .map(|p| ControlPoint {
                    x: p.x,
                    y: p.y,
                    weight: p.weight,
                })
                .collect();
            let degree = u32::try_from(curve.degree).unwrap_or(u32::MAX);
            let curve = trajectory(degree, &curve.knot_vector, points)
                .ok_or_else(|| format!("link `{id}` has a curve with no length"))?;
            Some(curve)
        }
    };
    Ok(RouteLink {
        id: id.clone(),
        max_speed: slower,
        heading,
        curve,
    })
}

#[cfg(test)]
mod tests;
