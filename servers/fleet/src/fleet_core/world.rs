//! The world as the fleet reads it: routes and their costs, where a robot may set
//! off, places, docks and wait nodes.

use super::keep_off::{KeepOff, sets_off_clear};
use super::{
    Arc, BTreeSet, Bound, BundleRef, Busy, Closed, ContactOffset, Cow, Departure, Dock, DoorSpan,
    DriveGrade, DriveTimes, Equipment, EquipmentStep, Exit, GradeTimes, HashMap, HashSet, Hop,
    KeepOut, Kinematics, Lanes, LayoutBundle, LegTimes, LinkBy, LinkKey, MissingProtocol,
    NODE_AT_SLACK_M, ON_LINK_HEADING_TOLERANCE_RAD, ON_LINK_M, OverrideKind, Overrides, PathResult,
    PinnedProtocol, Place, PlanRequest, Port, PortMap, ProtocolExecutor, Reach, RobotInput,
    RouteCosts, RouteGraph, RouteNode, Spot, TargetNaming, TaskBinding, TransferDirection,
    TravelTime, UNLIMITED_LINK_SPEED_MPS, Unworkable, Uuid, WaitTier, WorldContext, WorldDesign,
    WorldError, Zone, ZoneBox, ZoneTaxonomy, capability, congestion, links_by_near,
    node_constraint, standing_off_route,
};
use crate::node_pairs::DEFAULT_FIELD_SIDE_MARGIN_M;
use probe_fleet_interface::AnnouncedDrive;
use std::ops::ControlFlow;

/// How far off a node's centre a robot at the node still stands where node
/// holds read it, in metres. One that stops at the centre, to turn on the spot
/// or at a precise link's end, settles within a centimetre of it; one that
/// halts as it comes within the arrival radius stands on the circle's edge,
/// short of the node on the link it came by (see [`NODE_AT_SLACK_M`]). The
/// node pairs are worked out for a robot at the centre, so the drive shadow
/// reads the other one's body on that link. See ADR-103.
const NODE_CENTRE_M: f64 = 0.05;

impl WorldContext {
    /// Build a world view from a route graph and its zones, with no ports.
    #[must_use]
    pub fn new(graph: RouteGraph, zones: Vec<Zone>) -> Self {
        Self::build(
            WorldDesign {
                graph,
                zones,
                ports: Vec::new(),
                equipment_enabled: HashMap::new(),
                charge_models: HashMap::new(),
                protocols: HashMap::new(),
                layout: None,
            },
            Overrides::default(),
        )
    }

    /// Build a world view that also knows the site's ports.
    #[must_use]
    pub fn with_ports(graph: RouteGraph, zones: Vec<Zone>, ports: &[Port]) -> Self {
        Self::build(
            WorldDesign {
                graph,
                zones,
                ports: ports.to_vec(),
                equipment_enabled: HashMap::new(),
                charge_models: HashMap::new(),
                protocols: HashMap::new(),
                layout: None,
            },
            Overrides::default(),
        )
    }

    /// Build a world view that also knows which equipment placements are in
    /// service — needed to take a disabled placement's ports out with it.
    #[must_use]
    pub fn with_ports_and_equipment(
        graph: RouteGraph,
        zones: Vec<Zone>,
        ports: &[Port],
        equipments: &[Equipment],
    ) -> Self {
        Self::build(
            WorldDesign {
                graph,
                zones,
                ports: ports.to_vec(),
                equipment_enabled: equipments
                    .iter()
                    .map(|e| (e.id.clone(), e.enabled))
                    .collect(),
                charge_models: equipments
                    .iter()
                    .filter_map(|e| Some((e.id.clone(), e.charge_models.clone()?)))
                    .collect(),
                protocols: HashMap::new(),
                layout: None,
            },
            Overrides::default(),
        )
    }

    /// The same world carrying the protocol versions the solution pinned.
    #[must_use]
    pub fn with_protocols(mut self, protocols: Vec<PinnedProtocol>) -> Self {
        self.design.protocols = protocols.into_iter().map(|p| (p.id.clone(), p)).collect();
        // Which ports stand at a door is read from their protocols.
        let costing = self.costing;
        let mut world = Self::build(self.design, self.overrides);
        world.costing = costing;
        world
    }

    /// Name the map this world's network is drawn on, which gives the world
    /// its layout bundle.
    #[must_use]
    pub fn on_map(mut self, map: &str) -> Self {
        self.design.layout = Some(LayoutBundle::from_graph(map, &self.design.graph).identity());
        self
    }

    /// The layout bundle robots must have switched on to drive this world;
    /// `None` until the world is given its map.
    #[must_use]
    pub fn layout(&self) -> Option<&BundleRef> {
        self.design.layout.as_ref()
    }

    /// The bundle [`layout`](Self::layout) names, made again from the design.
    #[must_use]
    pub fn layout_bundle(&self) -> Option<LayoutBundle> {
        let layout = self.design.layout.as_ref()?;
        Some(LayoutBundle::from_graph(&layout.map, &self.design.graph))
    }

    /// Replace the live layer and rebuild the derived view.
    ///
    /// A whole-snapshot swap, like the roster: the list that arrives *is* the
    /// state, because merging would make "this override was removed" unsayable.
    pub fn set_overrides(&mut self, overrides: Overrides) {
        let design = std::mem::take(&mut self.design);
        let costing = std::mem::take(&mut self.costing);
        let node_pairs = std::mem::take(&mut self.node_pairs);
        let shadow = std::mem::take(&mut self.shadow);
        *self = Self::build(design, overrides);
        self.costing = costing;
        (self.node_pairs, self.shadow) = (node_pairs, shadow);
    }

    /// The network as designed, what is switched off among it: where a robot is and what it
    /// may drive is read off this one. Switching a link off takes no robot off it, and none
    /// back that was let drive it. Where a robot may be sent is read off the usable graph.
    /// See ADR-068.
    pub(super) fn drawn(&self) -> &RouteGraph {
        &self.design.graph
    }

    /// What the live layer says right now — the console reads it to mark the
    /// objects it must still draw but grey out.
    #[must_use]
    pub fn overrides(&self) -> &Overrides {
        &self.overrides
    }

    /// Derive the usable view from the design plus the live layer.
    ///
    /// Every exclusion here follows ADR-068: a node nobody may stand on takes its
    /// links and its ports with it, a placement out of service takes all of its
    /// ports, a zone that is off keeps its area and loses its rules.
    fn build(design: WorldDesign, overrides: Overrides) -> Self {
        let node_on =
            |n: &probe_world::RouteNode| overrides.effective(OverrideKind::Node, &n.id, n.enabled);
        let link_on =
            |l: &probe_world::RouteLink| overrides.effective(OverrideKind::Link, &l.id, l.enabled);
        let graph = design.graph.retain_enabled(&node_on, &link_on);
        let zones: Vec<Zone> = design
            .zones
            .iter()
            .filter(|z| overrides.effective(OverrideKind::Zone, &z.id, z.enabled))
            .cloned()
            .collect();
        let usable_ports: Vec<&Port> = design
            .ports
            .iter()
            .filter(|p| {
                let equipment_on = p.equip_id.as_ref().is_none_or(|e| {
                    let designed = design.equipment_enabled.get(e).copied().unwrap_or(true);
                    overrides.effective(OverrideKind::Equipment, e, designed)
                });
                let port_on = overrides.effective(OverrideKind::Port, &p.id, p.enabled);
                // A port whose contact node is off has nowhere to stand, even if the port itself is on.
                let reachable = graph.get_node(&p.node_id).is_some();
                equipment_on && port_on && reachable
            })
            .collect();
        let doors = DoorSpan::of(
            &design,
            &usable_ports.iter().map(|p| p.id.as_str()).collect(),
        );
        let ports = PortMap::from_pairs(
            usable_ports
                .iter()
                .map(|p| (p.id.clone(), p.node_id.clone())),
        );
        let mut closed_nodes: Vec<String> = design
            .graph
            .nodes()
            .filter(|n| graph.get_node(&n.id).is_none())
            .map(|n| n.id.clone())
            .collect();
        closed_nodes.sort();
        let open_links: std::collections::HashSet<&str> =
            graph.links().iter().map(|l| l.id.as_str()).collect();
        let mut closed_links: Vec<String> = design
            .graph
            .links()
            .iter()
            .filter(|l| !open_links.contains(l.id.as_str()))
            .map(|l| l.id.clone())
            .collect();
        closed_links.sort();
        closed_links.dedup();
        let mut curved_links: Vec<String> = graph
            .links()
            .iter()
            .filter(|l| l.trajectory.is_some())
            .map(|l| l.id.clone())
            .collect();
        curved_links.sort();
        curved_links.dedup();
        let keep_outs = KeepOut::of(&graph, &zones);
        let (door_zones, traffic_boxes) = ZoneBox::door_zones_and_all(&doors, &graph, &zones);
        let zones_near = Arc::new(crate::zone_grid::ZoneGrid::of(
            zones.iter().chain(&door_zones).map(|z| &z.polygon),
        ));
        let nearest = Arc::new(crate::node_grid::NodeGrid::of(&graph));
        let (links_near, drawn_links_near) =
            link_grids(&graph, &design.graph, closed_links.is_empty());
        Self {
            node_links: links_by_node(&design.graph),
            design,
            overrides,
            lanes: Lanes::of(&graph),
            hops: hops(&graph),
            graph,
            nearest,
            links_near,
            drawn_links_near,
            costing: congestion::Costing::default(),
            zones,
            ports,
            closed_nodes,
            closed_links,
            curved_links,
            doors,
            door_zones,
            traffic_boxes,
            zones_near,
            kept_from: KeepOut::by_start(&keep_outs),
            keep_outs,
            wait_nodes: Vec::new(),
            yield_nodes: Vec::new(),
            node_pairs: crate::node_pairs::NodePairs::default(),
            // A unit test ticks the core on its own thread: a table coming in
            // between two ticks would change what the next one judges.
            shadow: if cfg!(test) {
                crate::drive_shadow::ShadowTable::inline()
            } else {
                crate::drive_shadow::ShadowTable::default()
            },
        }
        .with_places_sifted()
    }

    /// With the nodes a robot may wait on and those it may step aside to, read off the rest.
    fn with_places_sifted(mut self) -> Self {
        self.wait_nodes = self.sift_wait_nodes();
        self.yield_nodes = self.sift_yield_nodes();
        self
    }

    /// The nodes and links a route from `origin` to `destination` may not use,
    /// by id and sorted: those switched off, and those of every zone it keeps
    /// out of — a `safety` zone unless the route starts in it, a `restricted`
    /// one unless it starts or ends in it. A route that starts in a safety zone
    /// may still not take a way into it, so once out it stays out. A robot that
    /// does not drive curves along them may not take a curved link either, nor
    /// one through a door the robot does not pass ([`Reach`]).
    ///
    /// Policy TP-21.
    fn closed_for(
        &self,
        origin: &str,
        destination: &str,
        reach: &Reach,
    ) -> (Vec<String>, Vec<String>) {
        let mut nodes = self.closed_nodes.clone();
        let mut links = self.closed_links.clone();
        if !reach.follows_curves {
            links.extend(self.curved_links.iter().cloned());
        }
        for door in &self.doors {
            for (link, from) in &door.links {
                if !door.usable || !reach.passes(door.sides[*from].pio) {
                    links.push(link.clone());
                }
            }
        }
        for keep in &self.keep_outs {
            let starts_in = keep.nodes.contains(origin);
            if starts_in && keep.safety {
                links.extend(keep.entering.iter().cloned());
            } else if !starts_in && (keep.safety || !keep.nodes.contains(destination)) {
                nodes.extend(keep.nodes.iter().cloned());
                links.extend(keep.links.iter().cloned());
            }
        }
        nodes.sort();
        nodes.dedup();
        links.sort();
        links.dedup();
        (nodes, links)
    }

    /// The route from `origin` to `destination` on the usable graph, keeping
    /// out of the zones it may not cross, as a dispatch is planned for a robot
    /// that drives curves along them and passes every door ([`Reach::any`]).
    /// Whether some robot can get there at all.
    ///
    /// # Errors
    /// As [`RouteGraph::shortest_path_avoiding`].
    pub fn route(&self, origin: &str, destination: &str) -> Result<PathResult, WorldError> {
        self.route_for(origin, destination, &Reach::any())
    }

    /// [`Self::route`] for a robot that may take what `reach` says.
    ///
    /// # Errors
    /// As [`RouteGraph::shortest_path_avoiding`].
    pub fn route_for(
        &self,
        origin: &str,
        destination: &str,
        reach: &Reach,
    ) -> Result<PathResult, WorldError> {
        self.route_keeping_off(origin, destination, reach, &(Vec::new(), Vec::new()))
    }

    /// [`Self::route_for`] keeping off `off` as well, the ids of nodes and those of links (see
    /// [`Self::closed_by`]).
    ///
    /// # Errors
    /// As [`RouteGraph::shortest_path_avoiding`].
    pub(super) fn route_keeping_off(
        &self,
        origin: &str,
        destination: &str,
        reach: &Reach,
        off: &(Vec<String>, Vec<String>),
    ) -> Result<PathResult, WorldError> {
        let (mut nodes, mut links) = self.closed_for(origin, destination, reach);
        nodes.extend(off.0.iter().cloned());
        links.extend(off.1.iter().cloned());
        self.graph
            .shortest_path_avoiding(origin, destination, &nodes, &links)
    }

    /// Of `places`, nodes outside every zone routes keep out of, the one a robot that
    /// may take what `reach` says reaches at least cost from `starts` (each with the
    /// metres it drives to reach it), keeping off `off` (see [`Self::closed_by`]), with
    /// that cost; of two at one cost, the lesser id. `None` where it reaches none.
    ///
    /// The one that [`Self::route_keeping_off`] to each would pick, by one search from
    /// each start however many places there are: where a route leads changes what is
    /// closed to it only for a place inside such a zone. A route to each would search
    /// all the robot can reach once more for every place no way leads to.
    pub(super) fn nearest_by_route<'p>(
        &self,
        starts: &[(&str, f64)],
        places: impl IntoIterator<Item = &'p str>,
        reach: &Reach,
        off: &(Vec<String>, Vec<String>),
    ) -> Option<(f64, &'p str)> {
        let places: HashSet<&'p str> = places.into_iter().collect();
        if places.is_empty() {
            return None;
        }
        let mut best: Option<(f64, &'p str)> = None;
        for (start, lead) in starts {
            let (mut nodes, mut links) = self.closed_for(start, start, reach);
            nodes.extend(off.0.iter().cloned());
            links.extend(off.1.iter().cloned());
            self.graph
                .visit_by_cost(start, &nodes, &links, |node, route| {
                    let cost = lead + route;
                    if best.is_some_and(|(least, _)| cost > least) {
                        return ControlFlow::Break(());
                    }
                    if let Some(place) = places.get(node)
                        && best.is_none_or(|(least, id)| cost < least || *place < id)
                    {
                        best = Some((cost, place));
                    }
                    ControlFlow::Continue(())
                });
        }
        best
    }

    /// How a robot of `reach`'s drive grade spends time on a route, as the
    /// route graph reads it: the same times a plan request carries, so a route
    /// costed here is the one the planner finds.
    pub(super) fn travel(&self, reach: &Reach) -> TravelTime {
        let times = self.costing.times.of(reach.grade);
        TravelTime::from_millis(times.cruise_mm_s, times.turn_ms_per_rad, times.stop_ms)
    }

    /// The route from `origin` to `destination` that takes a robot of `reach`'s
    /// drive grade the least time, by the rules of [`Self::route_for`]: the
    /// route a dispatch is planned along, and its `total_cost` is seconds.
    /// With routes costed by metres ([`GradeTimes::by_time`] off) it is the
    /// shortest route, its metres read at the cruise speed. See ADR-109.
    ///
    /// # Errors
    /// As [`RouteGraph::shortest_path_avoiding`].
    pub fn quickest_route_for(
        &self,
        origin: &str,
        destination: &str,
        reach: &Reach,
    ) -> Result<PathResult, WorldError> {
        let (nodes, links) = self.closed_for(origin, destination, reach);
        let travel = self.travel(reach);
        if self.costing.times.by_time {
            let busy = &self.costing.busy.seconds;
            return self.graph.quickest_path_avoiding(
                origin,
                destination,
                &nodes,
                &links,
                &travel,
                busy,
            );
        }
        let mut path = self
            .graph
            .shortest_path_avoiding(origin, destination, &nodes, &links)?;
        path.total_cost /= travel.cruise_mps;
        Ok(path)
    }

    /// [`Self::quickest_route_for`] with nothing in the way: the route that
    /// takes the least time to drive, and its `total_cost` is the seconds
    /// driving it takes. What congestion adds steers the choice of route and
    /// is not time a robot is sure to spend, so an estimate of what a trip
    /// costs the battery reads this one. See ADR-109.
    ///
    /// # Errors
    /// As [`RouteGraph::shortest_path_avoiding`].
    pub fn drive_route_for(
        &self,
        origin: &str,
        destination: &str,
        reach: &Reach,
    ) -> Result<PathResult, WorldError> {
        if !self.costing.times.by_time {
            return self.quickest_route_for(origin, destination, reach);
        }
        let (nodes, links) = self.closed_for(origin, destination, reach);
        self.graph.quickest_path_avoiding(
            origin,
            destination,
            &nodes,
            &links,
            &self.travel(reach),
            &probe_world::Congestion::default(),
        )
    }

    /// [`Self::quickest_route_for`] from the far end of the link `way_in`,
    /// given as its `(from, to)` nodes, for a robot on that link: the turn at
    /// `to` onto the route is counted. Routes costed by time only.
    ///
    /// # Errors
    /// As [`RouteGraph::shortest_path_avoiding`].
    fn quickest_route_arriving(
        &self,
        way_in: (&str, &str),
        destination: &str,
        reach: &Reach,
    ) -> Result<PathResult, WorldError> {
        let (nodes, links) = self.closed_for(way_in.1, destination, reach);
        self.graph.quickest_path_arriving(
            way_in,
            destination,
            &nodes,
            &links,
            &self.travel(reach),
            &self.costing.busy.seconds,
        )
    }

    /// The nodes `input`'s robot can set off for from where it stands, each
    /// with the metres it drives to reach it: the node it stands at, as
    /// [`Self::node_at`] reads it, else the far ends of the links it stands on
    /// that it can drive without turning ([`RouteGraph::departure`]). A robot
    /// on the edge of a node's arrival radius, turned there for its next link,
    /// sets off from the node: read as on the link it came along, it would face
    /// across it and could set off for none. A link counts as stood on within
    /// its far node's arrival radius, as the robot itself judges it: one farther
    /// off would have to cross open ground to reach it. Empty where it can set
    /// off for none: turning mid-link is not done, so such a robot waits for a
    /// person.
    ///
    /// A robot that does not join links ([`joins_links`]) drives the first leg
    /// of its route straight at the first node, facing it, so only a straight
    /// link driven facing forward is one it can leave mid-way.
    ///
    /// For a move to a node outside every zone routes keep out of, such as a
    /// wait node or a service point ([`Bound::Outside`]).
    pub(super) fn starts(&self, input: &RobotInput) -> Vec<(String, f64)> {
        self.exits(input, Bound::Outside)
            .into_iter()
            .map(|(node, lead, _)| (node, lead))
            .collect()
    }

    /// Whether `input`'s robot can set off for some node at all: a restricted
    /// zone ahead is no bar, since a move whose work lies in it may go in.
    pub(super) fn can_set_off(&self, input: &RobotInput) -> bool {
        !self.exits(input, Bound::Anywhere).is_empty()
    }

    /// Whether `input`'s robot stands on a node facing along none of the links
    /// there, as a robot does turning on the spot. Stopped then, it stops
    /// wherever the turn has carried it: its pose may drift off the node while
    /// it turns, and a robot off the node facing no link can set off for
    /// nothing. At a node switched off under it, the links it had count.
    pub(super) fn turning_on_a_node(&self, input: &RobotInput) -> bool {
        let at = input.place().and_then(|(x, y)| self.stood_at(x, y));
        let Some(node) = at else {
            return false;
        };
        let on = self.graph.get_node(node).is_some();
        let graph = if on { &self.graph } else { self.drawn() };
        let position = |id: &str| graph.get_node(id).map(|n| (n.position.x, n.position.y));
        let faces = |link: &probe_world::RouteLink, heading: f64| {
            let drive = link.drive.unwrap_or_default();
            let facing = match drive.orientation_type {
                probe_world::OrientationType::Tangential => heading + drive.orientation,
                probe_world::OrientationType::Global => drive.orientation,
            };
            let off = input.theta - facing;
            off.sin().atan2(off.cos()).abs() <= ON_LINK_HEADING_TOLERANCE_RAD
        };
        !graph
            .links()
            .iter()
            .filter(|link| (link.enabled || !on) && (link.from == node || link.to == node))
            .any(|link| {
                let straight = || {
                    let ((x0, y0), (x1, y1)) = (position(&link.from)?, position(&link.to)?);
                    Some((y1 - y0).atan2(x1 - x0))
                };
                let (leave, arrive) = match &link.trajectory {
                    Some(curve) => (Some(curve.start_heading()), Some(curve.end_heading())),
                    None => (straight(), straight()),
                };
                (link.from == node && leave.is_some_and(|h| faces(link, h)))
                    || (link.to == node && arrive.is_some_and(|h| faces(link, h)))
            })
    }

    /// [`Self::starts`] for a move `bound` where it says, each with the start
    /// node of the link the robot leaves by it; `None` for the node it has
    /// reached. None for a robot that is not localized: it sets off from nowhere.
    ///
    /// A way to a dock begins at the dock's entry node, where a robot starts its handshake. One
    /// that stands past it and not docked, as a robot stopped on its way out does, has only the
    /// link back out to that node, or no way at all where it cannot set off along that
    /// ([`Self::in_its_dock`]). Nor has one docked beside the way out a way to a port it runs a
    /// handshake at, which it would refuse each time ([`Dock::keeps_from_transfer`]): `bound` to
    /// the port and not to its node, it is to pick or drop there, as nothing else is sent into a
    /// dock. See ADR-094.
    pub(super) fn exits(
        &self,
        input: &RobotInput,
        bound: Bound<'_>,
    ) -> Vec<(String, f64, Option<String>)> {
        let Some((x, y)) = input.place_now() else {
            return Vec::new();
        };
        let at_node = || self.node_at(x, y).map(|node| (node.to_owned(), 0.0, None));
        let into_dock = match bound {
            Bound::To(place) if joins_links(input) => self.dock_at(place),
            _ => None,
        };
        let shakes_hands = || matches!(bound, Bound::To(at) if self.robot_shakes_hands_at(at));
        let in_dock = into_dock.is_some_and(|(_, dock)| {
            undocked_in(input, &dock)
                || shakes_hands() && stands_so(input, &dock, Dock::keeps_from_transfer)
        });
        let into_dock = into_dock.map(|(contact, _)| contact);
        if !in_dock && let Some(node) = at_node() {
            return vec![node];
        }
        let departure = self.graph.departure(
            x,
            y,
            input.theta,
            self.graph.node_arrival_radius(),
            ON_LINK_HEADING_TOLERANCE_RAD,
            joins_links(input),
        );
        match departure {
            Some(Departure::AtNode(node)) if !in_dock => vec![(node, 0.0, None)],
            Some(Departure::OnLink(exits)) => exits
                .into_iter()
                .filter(|exit| Some(exit.to.as_str()) != into_dock)
                .filter(|exit| !in_dock || Some(exit.from.as_str()) == into_dock)
                .filter(|exit| self.may_drive_on(input, (x, y), &exit.from, &exit.to, bound))
                .map(|exit| (exit.to, exit.left, Some(exit.from)))
                .collect(),
            Some(Departure::AtNode(_)) | None => Vec::new(),
        }
    }

    /// Whether `input`'s robot stands in the dock `goal` lies in and is not docked, by the rule
    /// the robot refuses work there by ([`Dock::holds_undocked`]), with none of the slack
    /// [`Self::node_at`] gives. Whatever starts work or a charge at the dock asks here, so that
    /// none of it is sent as from a node the robot does not count itself at.
    ///
    /// Never one that does not join links, which docks its own way.
    pub(super) fn in_its_dock(&self, input: &RobotInput, goal: &str) -> bool {
        let dock = || self.dock_at(goal);
        joins_links(input) && dock().is_some_and(|(_, dock)| undocked_in(input, &dock))
    }

    /// Whether `place` is a port whose protocol the robot runs.
    fn robot_shakes_hands_at(&self, place: &str) -> bool {
        let port = self.design.ports.iter().find(|p| p.id == place);
        let comm = port.and_then(|port| port.direct_comm.as_ref());
        comm.is_some_and(|comm| comm.executor == ProtocolExecutor::Robot)
    }

    /// Whether `input`'s robot, bound for `place` in a dock, a port or its node, stands at no
    /// node it could begin its work from as it is: on a link, or where it can set off by none.
    /// Never one that does not join links: it docks its own way.
    pub(super) fn off_the_nodes_of_its_dock(&self, input: &RobotInput, place: &str) -> bool {
        joins_links(input) && self.dock_at(place).is_some() && {
            let exits = self.exits(input, Bound::To(place));
            exits.iter().all(|(_, _, from)| from.is_some())
        }
    }

    /// Whether `input`'s robot, standing at `at` on the link `from` → `to`, may drive
    /// on to `to`: that stretch is the first of its route, so it obeys what a
    /// route on the link would. Not a curve a robot that does not follow curves
    /// is given ([`Self::closed_for`]), and into no zone a route keeps out of:
    /// a safety zone, or a restricted one `bound` does not let it into. A zone
    /// the robot stands in it may drive out of, and one behind it on the link is
    /// not in its way: only the stretch ahead counts.
    fn may_drive_on(
        &self,
        input: &RobotInput,
        (x, y): (f64, f64),
        from: &str,
        to: &str,
        bound: Bound<'_>,
    ) -> bool {
        let Some(link) = self
            .graph
            .links()
            .iter()
            .find(|l| l.from == from && l.to == to)
        else {
            return false;
        };
        if link.trajectory.is_some() && !follows_curves(input) {
            return false;
        }
        // A robot that joins links follows the rest of the link; one that does
        // not drives straight at the node.
        let ahead = if joins_links(input) {
            match self.graph.shape(from, to) {
                Some(shape) => shape.ahead_of(x, y),
                None => return false,
            }
        } else {
            match self.graph.get_node(to) {
                Some(node) => vec![[x, y], [node.position.x, node.position.y]],
                None => return false,
            }
        };
        self.keep_outs.iter().all(|keep| {
            let admitted = keep.area.contains_point(x, y)
                || (!keep.safety
                    && match bound {
                        Bound::To(place) => keep.nodes.contains(self.node_of(place)),
                        Bound::Outside => false,
                        Bound::Anywhere => true,
                    });
            admitted || keep.area.entry_along_path(&ahead).is_none()
        })
    }

    /// Of [`Self::exits`], the node a route to `destination`, a node or a port,
    /// is quickest from, counting the time to drive to it, and the start of the
    /// link the robot reaches it along when it stands on one. Ties break on
    /// node id.
    pub(super) fn start_toward(
        &self,
        input: &RobotInput,
        destination: &str,
    ) -> Option<(String, Option<String>)> {
        let goal = self.ports.node_of(destination);
        let reach = Reach::of(input);
        let travel = self.travel(&reach);
        self.exits(input, Bound::To(destination))
            .into_iter()
            .filter_map(|(node, lead, from)| {
                if self.costing.times.by_time
                    && let Some(behind) = from.as_deref()
                {
                    let busy = &self.costing.busy.seconds;
                    let to_end =
                        self.graph
                            .time_to_far_end((behind, &node), lead, &travel, busy)?;
                    let on = if node == goal {
                        0.0
                    } else {
                        self.quickest_route_arriving((behind, &node), goal, &reach)
                            .ok()?
                            .total_cost
                    };
                    return Some((to_end + on, node, from));
                }
                let cost = if node == goal {
                    0.0
                } else {
                    self.quickest_route_for(&node, goal, &reach)
                        .ok()?
                        .total_cost
                };
                Some((lead / travel.cruise_mps + cost, node, from))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(&b.1)))
            .map(|(_, node, from)| (node, from))
    }

    /// What is closed to a route to `goal`, a node, for a robot that may take
    /// what `reach` says and starts outside every zone routes keep out of (see
    /// [`Self::closed_for`]). A route from a node inside such a zone is closed
    /// otherwise.
    pub(super) fn closed_toward(&self, goal: &str, reach: &Reach) -> Closed {
        self.closed_for("", goal, reach)
    }

    /// How long the quickest route to `goal` takes a robot of `reach`'s drive
    /// grade from each node, in seconds, with `closed` closed to it and what
    /// stands in the way as last read (see [`Self::closed_toward`] and
    /// [`RouteGraph::times_to`]).
    pub(super) fn costs_back(&self, goal: &str, closed: Closed, reach: &Reach) -> RouteCosts {
        let travel = self.travel(reach);
        let busy = Arc::clone(&self.costing.busy);
        let (costs, legs) = if self.costing.times.by_time {
            self.graph
                .times_to_with_links(goal, &closed.0, &closed.1, &travel, &busy.seconds)
        } else {
            let mut metres = self.graph.costs_to(goal, &closed.0, &closed.1);
            for cost in metres.values_mut() {
                *cost /= travel.cruise_mps;
            }
            (metres, LegTimes::default())
        };
        RouteCosts {
            closed,
            busy,
            costs: Arc::new(costs),
            legs: Arc::new(legs),
        }
    }

    /// Whether a restricted zone holds `goal`, a node: a route to it may enter
    /// that zone, and a robot may set off into it ([`Bound::To`]), as to no
    /// other node.
    pub(super) fn admits_toward(&self, goal: &str) -> bool {
        self.keep_outs
            .iter()
            .any(|keep| !keep.safety && keep.nodes.contains(goal))
    }

    /// How long the quickest route to `goal`, a node, takes a robot that may
    /// take what `reach` says and sets off by `exits` ([`Self::exits`] toward
    /// the goal), in seconds, counting the drive to the node it sets off from,
    /// as [`Self::start_toward`] chooses that node: read off `back`, the times
    /// to the goal ([`Self::costs_back`]), except from a node inside a zone
    /// routes keep out of, which is routed. `None` where there is no way there.
    ///
    /// `back` is searched for robots outside every such zone, so it holds no
    /// way on from a node inside one. A robot on a link to such a node is
    /// routed from the link as [`Self::start_toward`] and the plan route it:
    /// read from the node alone, it would lose the rest of the link at its own
    /// speed, the wait at the node and the turn there.
    pub(super) fn cost_from(
        &self,
        exits: &[Exit],
        goal: &str,
        reach: &Reach,
        back: &RouteCosts,
    ) -> Option<f64> {
        let travel = self.travel(reach);
        exits
            .iter()
            .filter_map(|(node, lead, from)| {
                // On a link, the robot turns at the node ahead onto the route
                // on and meets what stands there, as one passing it does.
                if self.costing.times.by_time
                    && let Some(from) = from.as_deref()
                {
                    if let Some(cost) = self.graph.time_from_link(
                        &back.legs,
                        (from, node),
                        *lead,
                        &travel,
                        &back.busy.seconds,
                    ) {
                        return Some(cost);
                    }
                    if node != goal && self.kept_out(node, false) {
                        let busy = &self.costing.busy.seconds;
                        let to_end =
                            self.graph
                                .time_to_far_end((from, node), *lead, &travel, busy)?;
                        let on = self
                            .quickest_route_arriving((from, node), goal, reach)
                            .ok()?
                            .total_cost;
                        return Some(to_end + on);
                    }
                }
                let cost = if node == goal {
                    0.0
                } else if let Some(cost) = back.costs.get(node) {
                    *cost
                } else if self.kept_out(node, false) {
                    self.quickest_route_for(node, goal, reach).ok()?.total_cost
                } else {
                    return None;
                };
                Some(lead / travel.cruise_mps + cost)
            })
            .min_by(f64::total_cmp)
    }

    /// The service point nearest `from` by route, where a robot may sit out a
    /// software update: one a move may end on, outside any dock and any zone
    /// routes keep out of, since the robot stays there for the whole update.
    /// Ties break on node id, so every run picks the same. The route is the
    /// one a robot that may take what `reach` says can take.
    #[must_use]
    pub fn nearest_service_point(&self, from: &str, reach: &Reach) -> Option<&str> {
        let points = self
            .graph
            .nodes()
            .filter(|n| n.service_point && n.ends_moves())
            .filter(|n| !n.has_constraint(node_constraint::DOCK) && !self.kept_out(&n.id, false))
            .map(|n| n.id.as_str());
        self.nearest_by_route(&[(from, 0.0)], points, reach, &Default::default())
            .map(|(_, id)| id)
    }

    /// The zone in force that keeps `route` off its hop to the node at index `to`,
    /// for a robot at `at`, read as [`Self::closed_for`] closes nodes and links to
    /// the plan of a route from the node at index `first`: a route planned on this
    /// world is kept off none. A robot standing in a zone may drive out of it,
    /// whatever its route started in.
    pub(super) fn keeps_off_hop(
        &self,
        route: &[String],
        first: usize,
        at: (f64, f64),
        to: usize,
    ) -> Option<&str> {
        let (from, onto) = (route.get(to.checked_sub(1)?)?, route.get(to)?);
        let (origin, goal) = (route.get(first)?, route.last()?);
        self.kept_from
            .get(from)?
            .iter()
            .map(|i| &self.keep_outs[*i])
            .find(|keep| {
                let Some(enters) = keep.ways.get(from).and_then(|onward| onward.get(onto)) else {
                    return false;
                };
                let inside = keep.nodes.contains(origin) || keep.area.contains_point(at.0, at.1);
                if keep.safety {
                    !inside || *enters
                } else {
                    !inside && !keep.nodes.contains(goal)
                }
            })
            .map(|keep| keep.zone.as_str())
    }

    /// The last route index from `from` up to `end` that `route`, planned from the
    /// node at index `first`, may still be driven to by a robot at `at`: short of
    /// the first link switched off, or closed by a zone (see
    /// [`Self::keeps_off_hop`]), which a robot of no known place is not judged by.
    pub(super) fn open_until(
        &self,
        route: &[String],
        first: usize,
        at: Option<(f64, f64)>,
        from: usize,
        end: usize,
    ) -> usize {
        let closed = |i: usize| {
            !self.drives(&route[i - 1], &route[i])
                || i > first
                    && at.is_some_and(|at| self.keeps_off_hop(route, first, at, i).is_some())
        };
        (from + 1..=end)
            .find(|&i| closed(i))
            .map_or(end, |off| end.min(off - 1))
    }

    /// Whether `node` stands inside a zone in force routes keep out of; with
    /// `safety`, inside a `safety` zone only.
    pub(super) fn kept_out(&self, node: &str, safety: bool) -> bool {
        self.keep_outs
            .iter()
            .any(|keep| (keep.safety || !safety) && keep.nodes.contains(node))
    }

    /// Whether a robot may be sent to stand on `node` to charge: it is switched
    /// on, not drawn no-stop and not in a safety zone. A charging-only node is
    /// what a charger's node is for.
    pub(super) fn charges_on(&self, node: &str) -> bool {
        self.graph
            .get_node(node)
            .is_some_and(|n| !n.has_constraint(node_constraint::NO_STOP))
            && !self.kept_out(node, true)
    }

    /// A request to plan `task_id` for `robot_id` from `origin` to `destination`
    /// on this world as it is now, naming what it may not use and how the
    /// robot's drive grade spends time, so the route is its quickest.
    pub(super) fn plan_request(
        &self,
        task_id: Uuid,
        robot_id: Uuid,
        origin: String,
        destination: String,
        reach: &Reach,
    ) -> PlanRequest {
        let (closed_nodes, closed_links) = self.closed_for(&origin, &destination, reach);
        let by_time = self.costing.times.by_time;
        PlanRequest {
            task_id,
            robot_id,
            origin,
            destination,
            closed_nodes,
            closed_links,
            travel: by_time.then(|| self.costing.times.of(reach.grade)),
            busy: if by_time {
                self.costing.busy.ms.clone()
            } else {
                Busy::default()
            },
            arriving_from: None,
        }
    }

    /// Whether the site as designed marks the node `place` resolves to, itself
    /// or a port's contact node, as one no move may end on. A switched-off place
    /// may come back on, so a waiting mission bound there waits; a mark changes
    /// only with a new world, so a world swap cancels the mission instead.
    #[must_use]
    pub fn forbids_ending_at(&self, place: &str) -> bool {
        let node = self
            .design
            .ports
            .iter()
            .find(|p| p.id == place)
            .map_or(place, |p| p.node_id.as_str());
        self.design
            .graph
            .get_node(node)
            .is_some_and(|n| !n.ends_moves())
    }

    /// Whether the site as designed has every node and link of `way` where `other`'s has
    /// them, switched on or not.
    pub(super) fn draws_the_same(&self, way: &[String], other: &Self) -> bool {
        let (ours, theirs) = (&self.design.graph, &other.design.graph);
        let at = |graph: &RouteGraph, id: &str| {
            let node = graph.get_node(id);
            node.map(|n| (n.position.x, n.position.y))
        };
        way.iter().all(|id| at(ours, id) == at(theirs, id))
            && way
                .windows(2)
                .all(|hop| ours.shape(&hop[0], &hop[1]) == theirs.shape(&hop[0], &hop[1]))
    }

    /// Whether the site as designed has a node, port or zone with this id,
    /// switched on or not: what a world swap asks of a waiting mission's targets.
    #[must_use]
    pub fn knows_place(&self, place: &str) -> bool {
        self.design.graph.get_node(place).is_some()
            || self.design.ports.iter().any(|p| p.id == place)
            || self.design.zones.iter().any(|z| z.id == place)
    }

    /// The route node an order's endpoint resolves to — itself if it already
    /// names a node, or the port's contact node.
    #[must_use]
    pub fn node_of<'a>(&'a self, place: &'a str) -> &'a str {
        self.ports.node_of(place)
    }

    /// Whether the site as designed has a port with this id, switched on or not.
    #[must_use]
    pub fn is_port(&self, place: &str) -> bool {
        self.design.ports.iter().any(|p| p.id == place)
    }

    /// Whether the site as designed has a node with this id, switched on or not.
    #[must_use]
    pub fn is_node(&self, place: &str) -> bool {
        self.design.graph.get_node(place).is_some()
    }

    /// The dock a robot works `place` from, a port or its contact node, as the
    /// site is designed, with that contact node. `None` where the node stands in
    /// no dock. See ADR-094.
    #[must_use]
    pub fn dock_at<'a>(&'a self, place: &'a str) -> Option<(&'a str, Dock)> {
        let contact = self.node_of(place);
        Dock::of(&self.design.graph, contact).map(|dock| (contact, dock))
    }

    /// The nodes a robot with no work waits on: switched-on service points and
    /// nodes inside a wait zone in force, as the promotion gate counts them, but
    /// never a dock's contact node, a node a move may not end on, nor one inside
    /// a zone routes keep out of. By id, so a choice among them is the same on
    /// every run. See ADR-095.
    #[must_use]
    pub fn wait_nodes(&self) -> Vec<&RouteNode> {
        self.wait_nodes
            .iter()
            .filter_map(|id| self.graph.get_node(id))
            .collect()
    }

    /// The plain nodes a robot giving way may step aside to when no wait node
    /// is free: nodes a move may end on outside any zone routes keep out of,
    /// but no wait node (those were tried first), no dock's contact or entry
    /// node (where robots work and come out) and no door's side (where a
    /// robot stands to work the door). By id, as [`Self::wait_nodes`]. See
    /// ADR-103.
    #[must_use]
    pub fn yield_nodes(&self) -> Vec<&RouteNode> {
        self.yield_nodes
            .iter()
            .filter_map(|id| self.graph.get_node(id))
            .collect()
    }

    /// The ids of [`Self::yield_nodes`], sifted out of the graph, sorted.
    fn sift_yield_nodes(&self) -> Vec<String> {
        let entries: HashSet<&str> = self
            .graph
            .links()
            .iter()
            .filter(|l| l.enabled && Dock::of(&self.design.graph, &l.to).is_some())
            .map(|l| l.from.as_str())
            .collect();
        let door_sides: HashSet<&str> = self
            .doors
            .iter()
            .flat_map(|d| d.sides.iter().map(|s| s.node.as_str()))
            .collect();
        let mut nodes: Vec<String> = self
            .graph
            .nodes()
            .filter(|n| n.ends_moves() && !n.has_constraint(node_constraint::DOCK))
            .filter(|n| !self.kept_out(&n.id, false))
            .filter(|n| {
                let id = n.id.as_str();
                !entries.contains(id)
                    && !door_sides.contains(id)
                    && !self.wait_nodes.iter().any(|w| w == id)
            })
            .map(|n| n.id.clone())
            .collect();
        nodes.sort();
        nodes
    }

    /// Whether a robot may be left standing on `node`, one of
    /// [`Self::yield_nodes`], with nothing to do: it lies in no traffic zone,
    /// nor on the edge of one ([`stands_in`]), which the robot would keep others out
    /// of, and inside no lane, which it would close both ways. See ADR-104.
    #[must_use]
    pub fn rests_a_robot(&self, node: &RouteNode) -> bool {
        let (x, y) = (node.position.x, node.position.y);
        let edge = NODE_AT_SLACK_M;
        let around = [[x - edge, y - edge], [x + edge, y + edge]];
        !self.lanes.inner.contains_key(&node.id)
            && !self
                .zones_meeting(&around)
                .iter()
                .any(|zone| stands_in(&zone.polygon, (x, y), 0.0))
    }

    /// Whether `node` lies inside a lane one of `route`'s links runs on: a
    /// robot standing there holds the whole lane both ways, so stepped aside
    /// there it would still stand in that route's way. See ADR-103.
    #[must_use]
    pub fn inside_a_lane_of(&self, node: &str, route: &[String]) -> bool {
        let Some(lane) = self.lanes.inner.get(node) else {
            return false;
        };
        route.windows(2).any(|pair| {
            self.lanes
                .link(&pair[0], &pair[1])
                .is_some_and(|(on, _)| on == *lane)
        })
    }

    /// The ids of [`Self::wait_nodes`], sifted out of the graph, sorted.
    fn sift_wait_nodes(&self) -> Vec<String> {
        let mut nodes: Vec<String> = self
            .graph
            .nodes()
            .filter(|n| n.ends_moves() && !n.has_constraint(node_constraint::DOCK))
            .filter(|n| !self.kept_out(&n.id, false))
            .filter(|n| {
                n.service_point
                    || self.zones.iter().any(|z| {
                        z.tags.contains(&ZoneTaxonomy::Wait)
                            && z.polygon.contains_point(n.position.x, n.position.y)
                    })
            })
            .map(|n| n.id.clone())
            .collect();
        nodes.sort();
        nodes
    }

    /// Whether a robot of `model` may wait on wait node `node`, and how near
    /// the node is to its own: [`WaitTier::Own`] where the node's model list
    /// names the model, [`WaitTier::Open`] where no list limits the node, and
    /// `None` where a list leaves the model out.
    ///
    /// The list is the node's own, or else the union of the wait zones in force
    /// it stands in. A robot whose model is not known waits only on open nodes.
    /// See ADR-104.
    #[must_use]
    pub fn wait_tier(&self, node: &RouteNode, model: Option<&str>) -> Option<WaitTier> {
        let list: Vec<&String> = if node.wait_models.is_empty() {
            self.zones
                .iter()
                .filter(|z| {
                    z.tags.contains(&ZoneTaxonomy::Wait)
                        && z.polygon.contains_point(node.position.x, node.position.y)
                })
                .flat_map(|z| z.wait_models.iter())
                .collect()
        } else {
            node.wait_models.iter().collect()
        };
        if list.is_empty() {
            Some(WaitTier::Open)
        } else if model.is_some_and(|model| list.iter().any(|m| m.as_str() == model)) {
            Some(WaitTier::Own)
        } else {
            None
        }
    }

    /// The entry node of the dock around `contact`, read as [`dock_at`](Self::dock_at)
    /// reads the dock. `None` where `contact` stands in no dock.
    ///
    /// Policy TP-19.
    #[must_use]
    pub fn dock_entry(&self, contact: &str) -> Option<&str> {
        Dock::of(&self.design.graph, contact)?;
        self.design
            .graph
            .links()
            .iter()
            .find(|l| l.enabled && l.to == contact)
            .map(|l| l.from.as_str())
    }

    /// The index on `route` of the entry node of the dock the route ends in,
    /// the last time the route passes it before the contact node. `None` where
    /// the route ends in no dock.
    pub(super) fn dock_entry_index(&self, route: &[String]) -> Option<usize> {
        let (contact, before) = route.split_last()?;
        let entry = self.dock_entry(contact)?;
        before.iter().rposition(|node| node == entry)
    }

    /// The node a robot let drive on `route` up to index `to` stands at with no
    /// way on, from then: the route's last node once let drive to it, and on a
    /// route into a dock, the dock's entry node once let drive to it, as the
    /// robot comes back out there when its work ends.
    pub(super) fn standing_ahead<'r>(&self, route: &'r [String], to: usize) -> Option<&'r str> {
        if to + 1 >= route.len() {
            return route.last().map(String::as_str);
        }
        self.dock_entry_index(route)
            .filter(|entry| *entry <= to)
            .map(|entry| route[entry].as_str())
    }

    /// What kind of place `place` is, as the site is designed: a port, with the
    /// equipment placement it belongs to, or else a route node. A port switched
    /// off is still a port; whether it can be worked now is another question.
    #[must_use]
    pub fn binding_of(&self, place: &str) -> TaskBinding {
        self.design
            .ports
            .iter()
            .find(|p| p.id == place)
            .map_or_else(
                || TaskBinding::node(place),
                |p| TaskBinding::Port {
                    equipment_id: p.equip_id.clone(),
                    port: p.id.clone(),
                },
            )
    }

    /// What a robot needs to work `place` moving the payload `direction`, as the
    /// design says: the port's equipment and contact node, the protocol the robot
    /// runs there with the port's stage timeouts written in, and the port's radio
    /// address. The way into the dock is the layout's entry link, not part of this
    /// block. See ADR-085 and ADR-094.
    ///
    /// `Ok(None)` when
    /// `place` is not a port of an equipment placement: a node, or a floor spot
    /// where there is no equipment to work.
    ///
    /// # Errors
    /// [`Unworkable::Protocol`] when the port has the robot run a protocol this
    /// world carries no body for: the robot would enter the equipment without the
    /// handshake the equipment waits for, so the task must not go out.
    pub fn equipment_step(
        &self,
        place: &str,
        direction: TransferDirection,
    ) -> Result<Option<EquipmentStep>, Unworkable> {
        let Some(port) = self.design.ports.iter().find(|p| p.id == place) else {
            return Ok(None);
        };
        self.step_at(port, Some(direction))
    }

    /// Whether the charger placed as `charger` takes a robot of `model`: any
    /// robot where its type lists none, else one whose model the list names. A
    /// robot whose model is not known is not in any list.
    #[must_use]
    pub fn charger_takes(&self, charger: &str, model: Option<&str>) -> bool {
        self.design.charge_models.get(charger).is_none_or(|listed| {
            model.is_some_and(|model| listed.iter().any(|m| m.eq_ignore_ascii_case(model)))
        })
    }

    /// Whether `place` is a port with a payload sensor of its own.
    #[must_use]
    pub(super) fn senses_payload(&self, place: &str) -> bool {
        let mut ports = self.design.ports.iter();
        ports.any(|p| p.id == place && p.senses_payload)
    }

    /// What a robot needs to charge at `charger`, an equipment placement: the
    /// step at its first port where the robot runs a protocol, the same block a
    /// pick or drop carries with no payload direction. `Ok(None)` when no port of
    /// the charger has the robot run one: the fleet commands such a charger
    /// itself. See ADR-085.
    ///
    /// # Errors
    /// As [`equipment_step`](Self::equipment_step).
    pub fn charger_step(&self, charger: &str) -> Result<Option<EquipmentStep>, Unworkable> {
        let Some(port) = self.design.ports.iter().find(|p| {
            p.equip_id.as_deref() == Some(charger)
                && p.direct_comm
                    .as_ref()
                    .is_some_and(|dc| dc.executor == ProtocolExecutor::Robot)
        }) else {
            return Ok(None);
        };
        self.step_at(port, None)
    }

    pub(super) fn step_at(
        &self,
        port: &Port,
        direction: Option<TransferDirection>,
    ) -> Result<Option<EquipmentStep>, Unworkable> {
        let Some(equipment_id) = port.equip_id.clone() else {
            return Ok(None);
        };
        let protocol = match &port.direct_comm {
            Some(dc) if dc.executor == ProtocolExecutor::Robot => Some(
                self.design
                    .protocols
                    .get(&dc.protocol_id)
                    .ok_or_else(|| {
                        Unworkable::Protocol(MissingProtocol {
                            port: port.id.clone(),
                            protocol_id: dc.protocol_id.clone(),
                        })
                    })?
                    .with_stage_timeouts(&dc.timeout_overrides)
                    .with_pause_limit(dc.pause_limit_s),
            ),
            _ => None,
        };
        Ok(Some(EquipmentStep {
            equipment_id,
            port: port.id.clone(),
            contact_node: port.node_id.clone(),
            level: port.level,
            contact_offset: port.contact_offset.map(|o| ContactOffset {
                x_mm: o.x,
                y_mm: o.y,
                z_mm: o.z,
            }),
            dock_tolerance: None,
            direction,
            protocol,
            comm_id: port.comm_id.clone(),
            retries: port.direct_comm.as_ref().map_or(0, |dc| dc.retries),
            slot: None,
            midway: false,
            already_docked: false,
        }))
    }

    /// The links onto a two-way lane that lead to its end at one of `standing`:
    /// the last link of the lane, driven toward that end. A robot routed along
    /// one would wait at the lane's start until the robot standing at the far
    /// end leaves, and should that one's next route come back through the lane,
    /// each would wait at its end for the node the other stands on. See ADR-103.
    pub(super) fn lane_links_toward(&self, standing: &HashSet<String>) -> Vec<String> {
        self.graph
            .links()
            .iter()
            .filter(|link| {
                standing.contains(&link.to)
                    && self
                        .lanes
                        .link(&link.from, &link.to)
                        .is_some_and(|(lane, _)| self.lanes.inner.get(&link.to) != Some(&lane))
            })
            .map(|link| link.id.clone())
            .collect()
    }

    /// Whether `input`'s robot can reach `place` from where it stands as it may
    /// drive, keeping round the doors `avoid` names by placement id and off `off`.
    pub(super) fn reaches_round(
        &self,
        input: &RobotInput,
        place: &str,
        avoid: &BTreeSet<String>,
        off: &KeepOff,
    ) -> bool {
        self.ways_round(input, place, avoid, off).next().is_some()
    }

    /// The nodes of the shortest way by which [`Self::reaches_round`] says that `input`'s robot
    /// reaches `place`, from the first it comes to.
    pub(super) fn way_round_to(
        &self,
        input: &RobotInput,
        place: &str,
        avoid: &BTreeSet<String>,
        off: &KeepOff,
    ) -> Option<Vec<String>> {
        self.ways_round(input, place, avoid, off)
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, way)| way)
    }

    /// The shortest way to `place` from each node `input`'s robot may set off for, with its
    /// metres (see [`Self::reaches_round`]).
    fn ways_round<'a>(
        &'a self,
        input: &'a RobotInput,
        place: &'a str,
        avoid: &BTreeSet<String>,
        off: &'a KeepOff,
    ) -> impl Iterator<Item = (f64, Vec<String>)> + 'a {
        let goal = self.ports.node_of(place);
        let (off_nodes, off_links) = self.closed_by(off);
        let round = self.door_links(avoid);
        let reach = Reach::of(input);
        let exits = if off_nodes.iter().any(|node| node == goal) {
            Vec::new()
        } else {
            self.exits(input, Bound::To(place))
        };
        exits.into_iter().filter_map(move |(node, lead, from)| {
            if !sets_off_clear(&node, from.as_deref(), off) {
                return None;
            }
            if node == goal {
                return Some((lead, vec![node]));
            }
            let (mut nodes, mut links) = self.closed_for(&node, goal, &reach);
            nodes.extend(off_nodes.iter().cloned());
            links.extend(round.iter().chain(&off_links).cloned());
            let way = self
                .graph
                .shortest_path_avoiding(&node, goal, &nodes, &links)
                .ok()?;
            Some((lead + way.total_cost, way.node_ids))
        })
    }

    /// The PIO module a robot needs to work `place`: the one its port's protocol
    /// medium asks for, when the robot runs that protocol. `None` for anything
    /// else, and for a protocol this world has no body for (such a task is held
    /// at dispatch).
    #[must_use]
    pub fn pio_capability_of(&self, place: &str) -> Option<&'static str> {
        let port = self.design.ports.iter().find(|p| p.id == place)?;
        let dc = port
            .direct_comm
            .as_ref()
            .filter(|dc| dc.executor == ProtocolExecutor::Robot)?;
        capability::pio_for_medium(&self.design.protocols.get(&dc.protocol_id)?.medium)
    }

    /// Whether a pick (`to_robot`) or a drop at `place` fits the way the port's
    /// protocol moves payloads, where the robot runs one. None fits a door's port,
    /// whoever runs its protocol: nothing is handed over there. Anything else fits: a
    /// place that is no such port, a protocol this world carries no body for (that
    /// task is held at dispatch), or a body that does not say its way.
    #[must_use]
    pub fn port_takes(&self, place: &str, to_robot: bool) -> bool {
        let port = self.design.ports.iter().find(|p| p.id == place);
        let Some(dc) = port.and_then(|p| p.direct_comm.as_ref()) else {
            return true;
        };
        let Some(runs) = self.design.protocols.get(&dc.protocol_id) else {
            return true;
        };
        let by_robot = dc.executor == ProtocolExecutor::Robot;
        !runs.body.passes_door() && (!by_robot || runs.body.payload_ways().allows(to_robot))
    }

    /// The route node a robot stands on for `place`, if it can stand there now: a
    /// node that is on, or the contact node of a usable port, where a move may
    /// end. `None` for anything else — a zone, a typo, a place switched off, a
    /// node robots only pass, one kept for charging or one inside a `safety`
    /// zone in force.
    #[must_use]
    pub fn place_node<'a>(&'a self, place: &'a str) -> Option<&'a str> {
        let node = self.ports.node_of(place);
        self.graph
            .get_node(node)
            .filter(|n| n.ends_moves() && !self.kept_out(node, true))
            .map(|_| node)
    }

    /// The name an order carries `place` by under `naming`.
    ///
    /// An id the site has, node or port, switched on or not, stays as written.
    /// Under [`TargetNaming::Auto`] a label exactly one port carries becomes that
    /// port's id; a label on two ports says nothing about which, so it stays as
    /// written and admission refuses it like any unknown place.
    #[must_use]
    pub fn canonical_place<'a>(&'a self, place: &'a str, naming: TargetNaming) -> &'a str {
        let is_id = self.design.graph.get_node(place).is_some()
            || self.design.ports.iter().any(|p| p.id == place);
        if is_id || naming == TargetNaming::Id {
            return place;
        }
        let mut carrying = self
            .design
            .ports
            .iter()
            .filter(|p| p.label.as_deref() == Some(place));
        match (carrying.next(), carrying.next()) {
            (Some(port), None) => &port.id,
            _ => place,
        }
    }

    /// The port index, for handing to [`plan_missions`].
    #[must_use]
    pub fn ports(&self) -> &PortMap {
        &self.ports
    }

    /// The zones traffic arbitrates: the site's, and one per door.
    pub(super) fn traffic_zones(&self) -> impl Iterator<Item = &Zone> {
        self.zones.iter().chain(&self.door_zones)
    }

    /// [`Self::traffic_zones`], each with the box around it.
    pub(super) fn traffic_zones_boxed(&self) -> impl Iterator<Item = (&Zone, &ZoneBox)> {
        self.traffic_zones().zip(&self.traffic_boxes)
    }

    /// The zones of [`Self::traffic_zones`] whose box the box around `way`
    /// overlaps, in their order: those [`ZoneBox::meets`] tells of a pass over
    /// every zone, read off the grid of zones.
    pub(super) fn zones_meeting(&self, way: &[[f64; 2]]) -> Vec<&Zone> {
        let (mut lo, mut hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
        for p in way {
            lo = [lo[0].min(p[0]), lo[1].min(p[1])];
            hi = [hi[0].max(p[0]), hi[1].max(p[1])];
        }
        let Some(places) = self.zones_near.across(lo, hi) else {
            return self
                .traffic_zones_boxed()
                .filter(|(_, around)| around.meets(way))
                .map(|(z, _)| z)
                .collect();
        };
        places
            .into_iter()
            .filter(|&i| self.traffic_boxes[i].meets(way))
            .map(|i| {
                self.zones
                    .get(i)
                    .unwrap_or_else(|| &self.door_zones[i - self.zones.len()])
            })
            .collect()
    }

    /// The ids of every zone whose polygon contains `(x, y)`, in the order of
    /// [`Self::traffic_zones`]. Zones may overlap, and a robot standing where
    /// they do holds them all.
    pub(super) fn zones_of(&self, x: f64, y: f64) -> Vec<&str> {
        let Some(places) = self.zones_near.about(x, y) else {
            return self
                .traffic_zones()
                .filter(|z| z.polygon.contains_point(x, y))
                .map(|z| z.id.as_str())
                .collect();
        };
        places
            .map(|i| {
                self.zones
                    .get(i)
                    .unwrap_or_else(|| &self.door_zones[i - self.zones.len()])
            })
            .filter(|z| z.polygon.contains_point(x, y))
            .map(|z| z.id.as_str())
            .collect()
    }

    /// The graph node id nearest to `(x, y)`.
    pub(super) fn nearest_node_id(&self, x: f64, y: f64) -> Option<&str> {
        self.nearest.nearest(x, y)
    }

    /// The graph node nearest to `(x, y)`: the one [`RouteGraph::nearest_node`]
    /// finds, read off the grid of nodes rather than every node.
    pub(super) fn nearest_node(&self, x: f64, y: f64) -> Option<&RouteNode> {
        self.graph.get_node(self.nearest.nearest(x, y)?)
    }

    /// Whether a robot at `(x, y)` has reached node `id`: the node is the one
    /// nearest it and it stands within the node's arrival radius, as a robot
    /// judges its own arrival. Nearest alone is not there: the nearest node of a
    /// robot halfway along a long link is the far end.
    pub(super) fn reached(&self, id: &str, x: f64, y: f64) -> bool {
        self.node_at(x, y) == Some(id)
    }

    /// The node a robot at `(x, y)` stands at: the one nearest it, where it
    /// stands within that node's arrival radius and [`NODE_AT_SLACK_M`] more.
    pub(super) fn node_at(&self, x: f64, y: f64) -> Option<&str> {
        self.nearest_node(x, y)
            .filter(|n| {
                let radius = n
                    .arrival_radius
                    .unwrap_or_else(|| self.graph.node_arrival_radius());
                (n.position.x - x).hypot(n.position.y - y) <= radius + NODE_AT_SLACK_M
            })
            .map(|n| n.id.as_str())
    }

    /// The node a robot at `(x, y)` stands at, switched on or off: what is read of a robot
    /// that is in the way of others, where [`Self::node_at`] is for where one may set off
    /// from or was sent.
    pub(super) fn stood_at(&self, x: f64, y: f64) -> Option<&str> {
        self.node_at(x, y).or_else(|| self.switched_off_at(x, y))
    }

    /// The switched-off node a robot at `(x, y)` stands at, as [`Self::node_at`] reads one
    /// that is on: it stands there, though no robot is sent there.
    fn switched_off_at(&self, x: f64, y: f64) -> Option<&str> {
        let graph = self.drawn();
        self.closed_nodes
            .iter()
            .filter_map(|id| graph.get_node(id))
            .map(|n| (n, (n.position.x - x).hypot(n.position.y - y)))
            .filter(|(n, off)| {
                let radius = n
                    .arrival_radius
                    .unwrap_or_else(|| graph.node_arrival_radius());
                *off <= radius + NODE_AT_SLACK_M
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(n, _)| n.id.as_str())
    }

    /// Where a robot at `at`, at `node` but off its centre by more than
    /// [`NODE_CENTRE_M`], stands on the network: on the nearest of the links
    /// that start or end at the node, within [`ON_LINK_M`] of it. `None` for a
    /// robot at the node's centre, which node holds read where it stands.
    pub(super) fn standing_short_of(&self, node: &str, at: (f64, f64)) -> Option<Place> {
        let centre = &self.drawn().get_node(node)?.position;
        if (centre.x - at.0).hypot(centre.y - at.1) <= NODE_CENTRE_M {
            return None;
        }
        self.node_links
            .get(node)?
            .iter()
            .filter_map(|link| {
                let (gap, along) = self.drawn().shape(&link.0, &link.1)?.place(at.0, at.1);
                (gap <= ON_LINK_M).then(|| {
                    let place = Place {
                        link: link.clone(),
                        from_m: along,
                        to_m: along,
                    };
                    (gap, place)
                })
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, place)| place)
    }

    /// Where on a link a robot at `at` stands, at a node or off every one. `None` off the
    /// network and at the centre of a node.
    pub(super) fn standing_at(&self, at: (f64, f64)) -> Option<Place> {
        let spot = self.spot(at.0, at.1, true);
        match spot.node.as_deref() {
            Some(node) => self.standing_short_of(node, at),
            None => standing_off_route(&self.links_of(&spot)),
        }
    }

    /// The rest of the link a robot at `spot`, off every node, stands on that ends at
    /// `node`: the way it drives there. `None` for a robot on no such link.
    pub(super) fn link_onto(&self, spot: &Spot, node: &str) -> Option<Place> {
        let links = self.links_of(spot);
        let on = links
            .iter()
            .filter(|by| by.gap <= ON_LINK_M && by.link.1 == node)
            .min_by(|a, b| a.gap.total_cmp(&b.gap))?;
        Some(Place {
            to_m: self.drawn().shape(&on.link.0, &on.link.1)?.length,
            from_m: on.along,
            link: on.link.clone(),
        })
    }

    /// How far off a link a robot standing off every node is on it for
    /// traffic holds: the graph's default arrival radius and
    /// [`NODE_AT_SLACK_M`] more, one width for every link. It is not the
    /// radius of a node at either end, which [`Self::node_at`] reads: a node
    /// whose own radius is wider holds a robot near it as at the node first.
    pub(super) fn on_link_m(&self) -> f64 {
        self.graph.node_arrival_radius() + NODE_AT_SLACK_M
    }

    /// Where a robot at `(x, y)` stands on the network (see [`Spot`]), with
    /// the links it stands by read now only if `read_links`.
    pub(super) fn spot(&self, x: f64, y: f64, read_links: bool) -> Spot {
        let node = self.stood_at(x, y).map(str::to_owned);
        let by = if node.is_some() {
            Some(Vec::new())
        } else {
            read_links.then(|| self.links_by_at((x, y)))
        };
        Spot {
            position: (x, y),
            node,
            by,
        }
    }

    /// The links a robot at `at` off every node stands by, as far off as traffic
    /// holds or the drive shadow read a robot on a link, each with whether it is
    /// switched on now.
    pub(super) fn links_by_at(&self, at: (f64, f64)) -> Vec<LinkBy> {
        let mut links = links_by_near(
            self.drawn(),
            &self.drawn_links_near,
            at.0,
            at.1,
            self.on_link_m().max(ON_LINK_M),
        );
        for by in &mut links {
            by.enabled = self.drives(&by.link.0, &by.link.1);
        }
        links
    }

    /// The links a robot at `spot`, off every node, is on: those within
    /// [`Self::on_link_m`] of it that are switched on, or, with none, those switched off
    /// under it.
    pub(super) fn links_under(&self, spot: &Spot) -> Vec<LinkKey> {
        let reach = self.on_link_m();
        let by = self.links_of(spot);
        let under = |on: bool| {
            by.iter()
                .filter(|by| by.enabled == on && by.gap <= reach)
                .map(|by| by.link.clone())
                .collect::<Vec<_>>()
        };
        let on = under(true);
        if on.is_empty() { under(false) } else { on }
    }

    /// The links `spot` stands by: as read with it, or read now.
    pub(super) fn links_of<'s>(&self, spot: &'s Spot) -> Cow<'s, [LinkBy]> {
        spot.by.as_deref().map_or_else(
            || Cow::Owned(self.links_by_at(spot.position)),
            Cow::Borrowed,
        )
    }
}

/// Adds `grown`, the way `robot` was just let on, to its places and to `held`.
pub(super) fn hold_let_on(
    places: &mut HashMap<Uuid, crate::drive_shadow::RobotPlaces>,
    held: &mut crate::drive_shadow::LinkIndex<Uuid>,
    robot: Uuid,
    grown: impl Iterator<Item = Place>,
) {
    let Some(mine) = places.get_mut(&robot) else {
        return;
    };
    for place in grown {
        held.entry(place.link.clone())
            .or_default()
            .push((robot, place.clone(), mine.outline));
        mine.let_on.push(place);
    }
}

/// The grids over the links of `usable` and of `drawn`, the design it was sifted out of:
/// one grid where that left no link out (`whole`).
fn link_grids(
    usable: &RouteGraph,
    drawn: &RouteGraph,
    whole: bool,
) -> (
    Arc<crate::link_grid::LinkGrid>,
    Arc<crate::link_grid::LinkGrid>,
) {
    let near = Arc::new(crate::link_grid::LinkGrid::of(usable));
    let drawn_near = if whole {
        Arc::clone(&near)
    } else {
        Arc::new(crate::link_grid::LinkGrid::of(drawn))
    };
    (near, drawn_near)
}

/// Each node's links on `graph`, leaving it or arriving at it.
fn links_by_node(graph: &RouteGraph) -> HashMap<String, Vec<LinkKey>> {
    let mut node_links: HashMap<String, Vec<LinkKey>> = HashMap::new();
    for l in graph.links() {
        let key = (l.from.clone(), l.to.clone());
        node_links
            .entry(l.from.clone())
            .or_default()
            .push(key.clone());
        node_links.entry(l.to.clone()).or_default().push(key);
    }
    node_links
}

/// The links of `graph`, by their `from` node and then their `to` node.
fn hops(graph: &RouteGraph) -> HashMap<String, HashMap<String, Hop>> {
    let mut hops: HashMap<String, HashMap<String, Hop>> = HashMap::new();
    for l in graph.links() {
        let by_to = hops.entry(l.from.clone()).or_default();
        let hop = by_to.entry(l.to.clone()).or_insert_with(|| Hop {
            speed_mps: l.speed_limit.unwrap_or(UNLIMITED_LINK_SPEED_MPS),
            ids: Vec::new(),
        });
        hop.ids.push(l.id.clone());
    }
    hops
}

/// What of `input`'s robot sets which nodes interfere for it; `None` when its
/// footprint is not entered, and it then interferes with any robot it could.
/// One that has not said how it drives is taken to turn on the spot, as its
/// outline is the wider. See ADR-105.
pub(super) fn robot_outline(input: &RobotInput) -> Option<crate::node_pairs::RobotOutline> {
    use probe_fleet_interface::Kinematics;
    let drive = input
        .handover
        .announce
        .as_ref()
        .and_then(|announce| announce.drive.as_ref());
    Some(crate::node_pairs::RobotOutline {
        footprint: input.footprint?,
        turns_on_spot: drive
            .is_none_or(|d| matches!(d.kinematics, Kinematics::Differential | Kinematics::Mecanum)),
        follows_curves: follows_curves(input),
    })
}

/// How far (m) `input`'s robot's body reaches from its centre, whichever way
/// it faces: half the diagonal of its footprint, half its longer side when
/// only that is entered, and none when neither is.
pub(super) fn body_reach(input: &RobotInput) -> f64 {
    input
        .footprint
        .map(|f| f.length_m.hypot(f.width_m) / 2.0)
        .or_else(|| input.longer_side_m.map(|side| side / 2.0))
        .unwrap_or(0.0)
}

/// Whether the size of `input`'s robot is entered: [`body_reach`] reads another as a point.
pub(super) const fn has_size(input: &RobotInput) -> bool {
    input.footprint.is_some() || input.longer_side_m.is_some()
}

/// The least distance (m) between the centres of the robots of `a` and `b` at which neither
/// body is in the other's field, whichever way they face, as far as their sizes are entered.
pub(super) fn clear_apart(a: &RobotInput, b: &RobotInput) -> f64 {
    let field = |input: &RobotInput| {
        input.footprint.map_or(DEFAULT_FIELD_SIDE_MARGIN_M, |f| {
            f.field_side_margin_m.max(f.field_front_margin_m)
        })
    };
    body_reach(a) + body_reach(b) + field(a).max(field(b))
}

/// Whether a robot standing at `at` with its body reaching `reach` (m) stands
/// in `polygon`: its centre inside, or within its reach of an edge, and never
/// less than [`NODE_AT_SLACK_M`]. A node on an edge reads either way by its
/// centre alone, while the robot standing there is read in the zone by where
/// it reports itself, so a robot moved aside there for the zone would still
/// hold it.
pub(super) fn stands_in(polygon: &probe_world::Polygon, at: (f64, f64), reach: f64) -> bool {
    if polygon.contains_point(at.0, at.1) {
        return true;
    }
    let margin = reach.max(NODE_AT_SLACK_M);
    let v = &polygon.vertices;
    (0..v.len()).any(|i| {
        let (a, b) = (v[i], v[(i + 1) % v.len()]);
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let len2 = dx.mul_add(dx, dy * dy);
        let t = if len2 == 0.0 {
            0.0
        } else {
            (((at.0 - a[0]) * dx + (at.1 - a[1]) * dy) / len2).clamp(0.0, 1.0)
        };
        (at.0 - (a[0] + t * dx)).hypot(at.1 - (a[1] + t * dy)) <= margin
    })
}

/// Whether `input`'s robot said it drives a curved link along its curve. One
/// that did not say, an older robot among them, is taken not to: driven
/// straight, a curve would cut across whatever lies inside it. See ADR-096.
fn follows_curves(input: &RobotInput) -> bool {
    input
        .handover
        .announce
        .as_ref()
        .and_then(|announce| announce.drive.as_ref())
        .is_some_and(|drive| drive.follows_curves)
}

/// Whether `input`'s robot stands in `dock` and is not docked, by the drive it announced.
fn undocked_in(input: &RobotInput, dock: &Dock) -> bool {
    stands_so(input, dock, Dock::holds_undocked)
}

/// What `judge` says of where `input`'s robot stands in `dock`, by the drive it announced:
/// `false` where either is not known.
fn stands_so(
    input: &RobotInput,
    dock: &Dock,
    judge: fn(&Dock, &AnnouncedDrive, (f64, f64), f64) -> bool,
) -> bool {
    let announce = input.handover.announce.as_ref();
    let drive = announce.and_then(|announce| announce.drive.as_ref());
    let known = drive.zip(input.place_now());
    known.is_some_and(|(drive, at)| judge(dock, drive, at, input.theta))
}

/// Whether `input`'s robot said it sets off along a link from where it stands
/// on it, at the link's drive and without turning. One that says nothing drives
/// straight for its route's first node, facing it.
pub(super) fn joins_links(input: &RobotInput) -> bool {
    input
        .handover
        .announce
        .as_ref()
        .and_then(|announce| announce.drive.as_ref())
        .is_some_and(|drive| drive.joins_links)
}

impl DriveGrade {
    fn of(input: &RobotInput) -> Self {
        let kinematics = input
            .handover
            .announce
            .as_ref()
            .and_then(|announce| announce.drive.as_ref())
            .map(|drive| drive.kinematics);
        match kinematics {
            Some(Kinematics::SingleSteer | Kinematics::DoubleSteer) => Self::Steers,
            Some(Kinematics::Differential | Kinematics::Mecanum) | None => Self::Pivots,
        }
    }
}

impl Default for GradeTimes {
    /// What a differential model measured on the simulation server: 36 m of
    /// straight link, and turns of 45, 90 and 180 degrees on a node. The
    /// steering figures come from that model given a steering drive and turns
    /// of 45 and 90 degrees only: it rounds a corner off without stopping.
    ///
    /// Routes are costed by time, and time always comes with how busy the way
    /// is: costed by time alone, every robot takes the way with the fewest
    /// turns and the main aisles fill, which a run of 200 robots finished fewer
    /// orders by. With the busy weighting, two pairs of 200-robot runs finished
    /// about 3 % more than by metres. See ADR-109.
    fn default() -> Self {
        Self {
            pivots: DriveTimes {
                cruise_mm_s: 1500,
                turn_ms_per_rad: 1260,
                stop_ms: 2680,
            },
            steers: DriveTimes {
                cruise_mm_s: 1500,
                turn_ms_per_rad: 107,
                stop_ms: 1140,
            },
            by_time: true,
        }
    }
}

impl GradeTimes {
    fn of(&self, grade: DriveGrade) -> DriveTimes {
        match grade {
            DriveGrade::Pivots => self.pivots,
            DriveGrade::Steers => self.steers,
        }
    }
}

impl Reach {
    /// What a robot that drives every curve and passes every door may take:
    /// whether some robot can get there at all.
    #[must_use]
    pub fn any() -> Self {
        Self {
            follows_curves: true,
            grade: DriveGrade::Pivots,
            door_pios: vec![capability::PIO_RF, capability::PIO_IR],
        }
    }

    /// What `input`'s robot may take. A robot passes a door when it reads the
    /// doors on its route (it speaks the contract) and carries the PIO module the
    /// door's protocol speaks over: on its roster and announced fitted at its
    /// boot, as for any work (see ADR-088). One that has not announced itself
    /// is taken to read none.
    #[must_use]
    pub fn of(input: &RobotInput) -> Self {
        let door_pios = match input.handover.announce.as_ref() {
            Some(announce) if announce.speaks_contract() => {
                [capability::PIO_RF, capability::PIO_IR]
                    .into_iter()
                    .filter(|pio| {
                        input.capabilities.has(pio)
                            && announce.capabilities.iter().any(|c| c == pio)
                    })
                    .collect()
            }
            _ => Vec::new(),
        };
        Self {
            follows_curves: follows_curves(input),
            grade: DriveGrade::of(input),
            door_pios,
        }
    }

    fn passes(&self, pio: Option<&str>) -> bool {
        pio.is_some_and(|pio| self.door_pios.contains(&pio))
    }
}

#[cfg(test)]
mod dock_shared_tests;
#[cfg(test)]
mod dock_start_tests;
#[cfg(test)]
mod nearest_tests;
#[cfg(test)]
mod tests;
