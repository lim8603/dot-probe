//! Fleet decision core: the I/O-free heart of the Dual-Loop tick. See ADR-015.
//!
//! [`FleetCore`] owns the orchestration brain (missions, the three plugins, the
//! event log, and the sim clock) and performs the *decision* half of a tick:
//! fold in robot events, allocate ready tasks to available robots, and decide
//! what to dispatch. It deliberately owns **no** robot sessions and touches
//! **no** channels — the caller gathers [`RobotInput`]s from wherever the
//! sessions live and applies the resulting [`TickDecision`].
//!
//! Two callers share this core, so the decision logic lives in exactly one place:
//!
//! - [`FleetServer`](crate::server::FleetServer) — synchronous, single-threaded,
//!   owns the sessions directly and drives the core from one thread.
//! - [`FleetRuntime`](crate::runtime::FleetRuntime) — asynchronous, one tokio
//!   actor per robot feeding the core over channels.

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use probe_alarm::{
    Alarm, AlarmCode, AlarmGrade, AlarmManager, AlarmOrigin, AlarmRecovery, AlarmTransition,
};
use probe_charger::{ChargeCommand, ChargerId, ChargerPort};
use probe_clock::{DeterminismLevel, SimClock};
use probe_event::types::{EventEnvelope, SimTime};
use probe_event::{EventLog, ProbeEvent};
use probe_fleet_interface::equipment::{HandshakeCause, HandshakeFailure, TransferPhase};
use probe_fleet_interface::{
    AlarmCategory as WireAlarmCategory, AlarmGrade as WireAlarmGrade,
    AlarmRecovery as WireAlarmRecovery, Capabilities, CapabilityId, ContactOffset, EquipmentStep,
    Interrupt, LoadAboard, ReclaimAction, ReclaimVerdict, ReportedAlarm, RobotFaultState,
    RobotRunState, RobotTaskEvent, TaskBinding, TaskSpec, TransferDirection, capability,
};
use probe_host_interface::{
    HostEndReason, HostEquipmentFailure, HostInterfacePort, HostOrder, HostOrderState,
    OrderStatusReport,
};
use probe_orchestration::{
    Allocation, AllocationContext, ExecutionPlan, PlanError, PlanRequest, PlannerPort, RobotView,
    SchedulerPort, TaskView, TrafficContext, TrafficDecision, TrafficPort, ZoneOccupancy,
    ZoneRequest,
};
use probe_world::{
    BundleRef, Departure, Equipment, LayoutBundle, LinkShape, PathResult, PinnedProtocol, Port,
    ProtocolExecutor, RouteGraph, RouteNode, WorldError, Zone, ZoneTaxonomy, node_constraint,
};

use crate::overrides::{OverrideKind, Overrides};
use uuid::Uuid;

use crate::dock_fit::{self, Dock};
use crate::ids::{MissionId, OrderId, TaskId};
use crate::mission::{Mission, MissionSpec, MissionState};
use crate::order::{
    CancelKind, Order, OrderIntent, OrderSource, OrderSpec, OrderState, OrderStep, RejectionReason,
    StepKind,
};
use crate::order_manager::{
    ClockReading, NAVIGATE, OrderManager, OrderOutcome, OrderRecord, PortMap, SOFTWARE_UPDATE,
    plan_missions,
};
use crate::payload_deadlines::PayloadDeadlines;
use crate::payload_fit::{self, PayloadFacts};
use crate::payload_hold::{
    EndReason, EvidenceGrade, HeldOutcome, Hold, HoldError, PayloadJudgement, PayloadPlace,
    Redirect, Settlement,
};
use crate::persist::{FleetPersistSnapshot, RecoveryPolicy, recovery_policy_for};
use crate::readiness::{ClockFrame, ClockLevel, ClockTolerance, Readiness, Unready};
use crate::robot_handover::{HandoverInput, HandoverTracker, InitIntent};
use crate::site_policy::{ChargeDone, ExceptionReport, HeldOnStop, SitePolicy, TargetNaming};
use crate::task::{Task, TaskDag, TaskState};
use crate::template::{TemplateError, TemplateRegistry};

/// Default Fleet tick period: 5 Hz. See ADR-015.
pub const DEFAULT_TICK_DT_MS: u64 = 200;

/// Default state of charge (0.0–1.0) at or below which an idle robot is sent to
/// charge by the fleet energy policy.
pub const DEFAULT_LOW_SOC: f64 = 0.3;

/// Default state of charge (0.0–1.0) at which the fleet stops charging and
/// releases the charger.
pub const DEFAULT_TARGET_SOC: f64 = 0.9;

/// How near (m) a robot stands to a charger with no route node to be on it,
/// where the fleet runs without a world.
const CHARGER_STAND_M: f64 = 0.5;

/// How far (m) a robot whose model has no size may stand from the route network
/// before it is off the graph. See [`FleetCore::set_off_graph_tolerance`].
pub const DEFAULT_OFF_GRAPH_TOLERANCE_M: f64 = 1.0;

/// A robot is off the graph beyond this many times its longer side.
pub const DEFAULT_OFF_GRAPH_SIZE_FACTOR: f64 = 1.5;

/// How far (rad) a robot standing on a link may face from the way the link
/// drives and still set off along it without turning: the follower's own
/// default before it turns on the spot.
const ON_LINK_HEADING_TOLERANCE_RAD: f64 = 5.0 * std::f64::consts::PI / 180.0;

/// How far (route length, m) an idle robot is moved before a reserved swap to a
/// node that stands on the new route network. See [`FleetCore::set_park_limit_m`].
pub const DEFAULT_PARK_LIMIT_M: f64 = 10.0;

/// How long (sim time) a restored mission waits for its robot to reclaim it.
/// See [`FleetCore::set_claim_window_ms`].
pub const DEFAULT_CLAIM_WINDOW_MS: u64 = 60_000;

/// The Fleet's topological view of the site: the route graph (snap a robot pose
/// to a node, route between nodes) plus the zones (per-hop traffic arbitration).
///
/// Optional on [`FleetCore`] — with no world configured the tick skips planner /
/// traffic auto-wiring and behaves as a pure allocator + dispatcher.
#[derive(Debug, Clone)]
pub struct WorldContext {
    /// The site **as designed** — every object, including the ones switched
    /// off. Kept whole because the derived view below has to be rebuilt
    /// whenever an override arrives, and because a console that only knew the
    /// enabled half could not draw what is switched off. See ADR-068.
    design: WorldDesign,
    /// The live layer on top of the design values (ADR-068).
    overrides: Overrides,
    /// Derived: the graph routing walks — enabled nodes and links only.
    graph: RouteGraph,
    /// Derived: the zones whose rules apply. A disabled zone keeps its area
    /// and loses its rules, so it is simply absent here.
    zones: Vec<Zone>,
    /// Derived: usable ports, by id, mapped to the contact node a robot stands on
    /// to work them. A port is usable when the port, its equipment and its
    /// contact node are all on.
    ports: PortMap,
    /// Derived: the designed nodes and links the graph above leaves out, by id
    /// and sorted. The planner plugin keeps the design graph it was built on,
    /// so every plan request names these.
    closed_nodes: Vec<String>,
    closed_links: Vec<String>,
    /// Derived: the usable links drawn as curves, by id and sorted. A robot
    /// that does not drive a curve along it is planned around them. See ADR-096.
    curved_links: Vec<String>,
    /// Derived: the zones in force no route crosses, with the nodes and links
    /// of the graph above they cover.
    keep_outs: Vec<KeepOut>,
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

/// Whether `input`'s robot said it sets off along a link from where it stands
/// on it, at the link's drive and without turning. One that says nothing drives
/// straight for its route's first node, facing it.
fn joins_links(input: &RobotInput) -> bool {
    input
        .handover
        .announce
        .as_ref()
        .and_then(|announce| announce.drive.as_ref())
        .is_some_and(|drive| drive.joins_links)
}

/// A zone in force that routes keep out of, and what of the usable graph it
/// covers: the nodes inside it and the links that lie in it.
///
/// A `safety` zone keeps every route out and no move ends in it. A `restricted`
/// zone admits only the work it holds: a move that starts or ends inside it may
/// cross it, no other. A robot already standing in either may leave it; out of
/// a safety zone it only leaves, so a route that came out does not go back in.
#[derive(Debug, Clone)]
struct KeepOut {
    safety: bool,
    /// The zone's outline, for the part of a link a robot drives from mid-way.
    area: probe_world::Polygon,
    nodes: HashSet<String>,
    /// Every link that lies in the zone somewhere along it, from inside or not.
    links: Vec<String>,
    /// Of `links`, those that start outside the zone: the ways into it.
    entering: Vec<String>,
}

impl KeepOut {
    /// The zones of `zones` routes keep out of, as they cover `graph`.
    fn of(graph: &RouteGraph, zones: &[Zone]) -> Vec<Self> {
        zones
            .iter()
            .filter_map(|zone| {
                let safety = zone.tags.contains(&ZoneTaxonomy::Safety);
                if !safety && !zone.tags.contains(&ZoneTaxonomy::Restricted) {
                    return None;
                }
                let nodes: HashSet<String> = graph
                    .nodes()
                    .filter(|n| zone.polygon.contains_point(n.position.x, n.position.y))
                    .map(|n| n.id.clone())
                    .collect();
                let mut links = Vec::new();
                let mut entering = Vec::new();
                for l in graph.links() {
                    // Along the link's shape: a curve bows off its chord (ADR-096 D6).
                    let Some(shape) = graph.shape(&l.from, &l.to) else {
                        continue;
                    };
                    if zone.polygon.entry_along_path(&shape.points).is_some() {
                        links.push(l.id.clone());
                        if !nodes.contains(&l.from) {
                            entering.push(l.id.clone());
                        }
                    }
                }
                Some(Self {
                    safety,
                    area: zone.polygon.clone(),
                    nodes,
                    links,
                    entering,
                })
            })
            .collect()
    }
}

/// Where a robot standing mid-link is to go, for the zones the rest of the link
/// may take it into ([`WorldContext::exits`]).
#[derive(Debug, Clone, Copy)]
enum Bound<'a> {
    /// To this node: a restricted zone holding it lets the robot in.
    To(&'a str),
    /// To a node outside every zone routes keep out of: no restricted zone lets
    /// it in.
    Outside,
    /// Anywhere, when the question is whether it can set off at all: a
    /// restricted zone is no bar, as some move's work may lie in it.
    Anywhere,
}

/// A port has the robot run a protocol the world carries no body for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MissingProtocol {
    pub port: String,
    pub protocol_id: String,
}

/// Why a task at an equipment port cannot go out.
///
/// The dock itself is not one of them: it is the layout's entry link, which the
/// promotion gate checks. See ADR-094.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Unworkable {
    /// The port has the robot run a protocol the world carries no body for.
    Protocol(MissingProtocol),
}

/// The site as the world IR declares it, before the live layer.
#[derive(Debug, Clone, Default)]
struct WorldDesign {
    graph: RouteGraph,
    zones: Vec<Zone>,
    ports: Vec<Port>,
    /// Equipment `enabled`, by placement id — a disabled placement takes all of
    /// its ports with it.
    equipment_enabled: HashMap<String, bool>,
    /// The protocol versions the solution pinned, by protocol id: the bodies a
    /// robot runs at the ports that name them. See ADR-085.
    protocols: HashMap<String, PinnedProtocol>,
    /// What the robots on this world must have switched on: the layout bundle
    /// of `graph`, worked out once when the world is built. The bytes are not
    /// kept; [`WorldContext::layout_bundle`] makes them again. See ADR-087.
    layout: Option<BundleRef>,
}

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
        self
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
        *self = Self::build(design, overrides);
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
        let ports = PortMap::from_pairs(design.ports.iter().filter_map(|p| {
            let equipment_on = p.equip_id.as_ref().is_none_or(|e| {
                let designed = design.equipment_enabled.get(e).copied().unwrap_or(true);
                overrides.effective(OverrideKind::Equipment, e, designed)
            });
            let port_on = overrides.effective(OverrideKind::Port, &p.id, p.enabled);
            // A port whose contact node is off has nowhere to stand, even if the port itself is on.
            let reachable = graph.get_node(&p.node_id).is_some();
            (equipment_on && port_on && reachable).then(|| (p.id.clone(), p.node_id.clone()))
        }));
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
        Self {
            design,
            overrides,
            graph,
            zones,
            ports,
            closed_nodes,
            closed_links,
            curved_links,
            keep_outs,
        }
    }

    /// The nodes and links a route from `origin` to `destination` may not use,
    /// by id and sorted: those switched off, and those of every zone it keeps
    /// out of — a `safety` zone unless the route starts in it, a `restricted`
    /// one unless it starts or ends in it. A route that starts in a safety zone
    /// may still not take a way into it, so once out it stays out. A robot that
    /// does not drive curves along them may not take a curved link either.
    fn closed_for(
        &self,
        origin: &str,
        destination: &str,
        follows_curves: bool,
    ) -> (Vec<String>, Vec<String>) {
        let mut nodes = self.closed_nodes.clone();
        let mut links = self.closed_links.clone();
        if !follows_curves {
            links.extend(self.curved_links.iter().cloned());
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
    /// that drives curves along them. Whether some robot can get there at all.
    ///
    /// # Errors
    /// As [`RouteGraph::shortest_path_avoiding`].
    pub fn route(&self, origin: &str, destination: &str) -> Result<PathResult, WorldError> {
        self.route_for(origin, destination, true)
    }

    /// [`Self::route`] for a robot that does, or does not, drive curves along
    /// them.
    ///
    /// # Errors
    /// As [`RouteGraph::shortest_path_avoiding`].
    pub fn route_for(
        &self,
        origin: &str,
        destination: &str,
        follows_curves: bool,
    ) -> Result<PathResult, WorldError> {
        let (nodes, links) = self.closed_for(origin, destination, follows_curves);
        self.graph
            .shortest_path_avoiding(origin, destination, &nodes, &links)
    }

    /// The nodes `input`'s robot can set off for from where it stands, each
    /// with the metres it drives to reach it: the node it has reached, else the
    /// far ends of the links it stands on that it can drive without turning
    /// ([`RouteGraph::departure`]). A link counts as stood on within its far
    /// node's arrival radius, as the robot itself judges it: one farther off
    /// would have to cross open ground to reach it. Empty where it can set off
    /// for none: turning mid-link is not done, so such a robot waits for a
    /// person.
    ///
    /// A robot that does not join links ([`joins_links`]) drives the first leg
    /// of its route straight at the first node, facing it, so only a straight
    /// link driven facing forward is one it can leave mid-way.
    ///
    /// For a move to a node outside every zone routes keep out of, such as a
    /// wait node or a service point ([`Bound::Outside`]).
    fn starts(&self, input: &RobotInput) -> Vec<(String, f64)> {
        self.exits(input, Bound::Outside)
            .into_iter()
            .map(|(node, lead, _)| (node, lead))
            .collect()
    }

    /// Whether `input`'s robot can set off for some node at all: a restricted
    /// zone ahead is no bar, since a move whose work lies in it may go in.
    fn can_set_off(&self, input: &RobotInput) -> bool {
        !self.exits(input, Bound::Anywhere).is_empty()
    }

    /// [`Self::starts`] for a move `bound` where it says, each with the start
    /// node of the link the robot leaves by it; `None` for the node it has
    /// reached.
    fn exits(&self, input: &RobotInput, bound: Bound<'_>) -> Vec<(String, f64, Option<String>)> {
        let (x, y) = input.position;
        match self.graph.departure(
            x,
            y,
            input.theta,
            self.graph.node_arrival_radius(),
            ON_LINK_HEADING_TOLERANCE_RAD,
            joins_links(input),
        ) {
            Some(Departure::AtNode(node)) => vec![(node, 0.0, None)],
            Some(Departure::OnLink(exits)) => exits
                .into_iter()
                .filter(|exit| self.may_drive_on(input, &exit.from, &exit.to, bound))
                .map(|exit| (exit.to, exit.left, Some(exit.from)))
                .collect(),
            None => Vec::new(),
        }
    }

    /// Whether `input`'s robot, standing on the link `from` → `to`, may drive
    /// on to `to`: that stretch is the first of its route, so it obeys what a
    /// route on the link would. Not a curve a robot that does not follow curves
    /// is given ([`Self::closed_for`]), and into no zone a route keeps out of:
    /// a safety zone, or a restricted one `bound` does not let it into. A zone
    /// the robot stands in it may drive out of, and one behind it on the link is
    /// not in its way: only the stretch ahead counts.
    fn may_drive_on(&self, input: &RobotInput, from: &str, to: &str, bound: Bound<'_>) -> bool {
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
        let (x, y) = input.position;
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
                        Bound::To(goal) => keep.nodes.contains(goal),
                        Bound::Outside => false,
                        Bound::Anywhere => true,
                    });
            admitted || keep.area.entry_along_path(&ahead).is_none()
        })
    }

    /// Of [`Self::exits`], the node a route to `destination`, a node or a port,
    /// is cheapest from, counting the metres to it, and the start of the link
    /// the robot reaches it along when it stands on one. Ties break on node id.
    fn start_toward(
        &self,
        input: &RobotInput,
        destination: &str,
    ) -> Option<(String, Option<String>)> {
        let goal = self.ports.node_of(destination);
        self.exits(input, Bound::To(goal))
            .into_iter()
            .filter_map(|(node, lead, from)| {
                let cost = if node == goal {
                    0.0
                } else {
                    self.route_for(&node, goal, follows_curves(input))
                        .ok()?
                        .total_cost
                };
                Some((lead + cost, node, from))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(&b.1)))
            .map(|(_, node, from)| (node, from))
    }

    /// The service point nearest `from` by route, where a robot may sit out a
    /// software update: one a move may end on, outside any dock and any zone
    /// routes keep out of, since the robot stays there for the whole update.
    /// Ties break on node id, so every run picks the same. The route is the
    /// one a robot that does, or does not, drive curves along them can take.
    #[must_use]
    pub fn nearest_service_point(&self, from: &str, follows_curves: bool) -> Option<&str> {
        self.graph
            .nodes()
            .filter(|n| n.service_point && n.ends_moves())
            .filter(|n| !n.has_constraint(node_constraint::DOCK) && !self.kept_out(&n.id, false))
            .filter_map(|n| {
                let cost = if n.id == from {
                    0.0
                } else {
                    self.route_for(from, &n.id, follows_curves).ok()?.total_cost
                };
                Some((cost, n.id.as_str()))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(b.1)))
            .map(|(_, id)| id)
    }

    /// Whether `node` stands inside a zone in force routes keep out of; with
    /// `safety`, inside a `safety` zone only.
    fn kept_out(&self, node: &str, safety: bool) -> bool {
        self.keep_outs
            .iter()
            .any(|keep| (keep.safety || !safety) && keep.nodes.contains(node))
    }

    /// Whether a robot may be sent to stand on `node` to charge: it is switched
    /// on, not drawn no-stop and not in a safety zone. A charging-only node is
    /// what a charger's node is for.
    fn charges_on(&self, node: &str) -> bool {
        self.graph
            .get_node(node)
            .is_some_and(|n| !n.has_constraint(node_constraint::NO_STOP))
            && !self.kept_out(node, true)
    }

    /// A request to plan `task_id` for `robot_id` from `origin` to `destination`
    /// on this world as it is now, naming what it may not use.
    fn plan_request(
        &self,
        task_id: Uuid,
        robot_id: Uuid,
        origin: String,
        destination: String,
        follows_curves: bool,
    ) -> PlanRequest {
        let (closed_nodes, closed_links) = self.closed_for(&origin, &destination, follows_curves);
        PlanRequest {
            task_id,
            robot_id,
            origin,
            destination,
            closed_nodes,
            closed_links,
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
        let mut nodes: Vec<&RouteNode> = self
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
            .collect();
        nodes.sort_by(|a, b| a.id.cmp(&b.id));
        nodes
    }

    /// The entry node of the dock around `contact`, read as [`dock_at`](Self::dock_at)
    /// reads the dock. `None` where `contact` stands in no dock.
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

    fn step_at(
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
                    .with_stage_timeouts(&dc.timeout_overrides),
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
        }))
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
    /// protocol moves payloads, where the robot runs one. Anything else fits: a
    /// place that is no such port, a protocol this world carries no body for (that
    /// task is held at dispatch), or a body that does not say its way.
    #[must_use]
    pub fn port_takes(&self, place: &str, to_robot: bool) -> bool {
        let Some(dc) = self
            .design
            .ports
            .iter()
            .find(|p| p.id == place)
            .and_then(|p| p.direct_comm.as_ref())
            .filter(|dc| dc.executor == ProtocolExecutor::Robot)
        else {
            return true;
        };
        self.design
            .protocols
            .get(&dc.protocol_id)
            .is_none_or(|p| p.body.payload_ways().allows(to_robot))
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

    /// The ids of every zone whose polygon contains `(x, y)`. Zones may
    /// overlap, and a robot standing where they do holds them all.
    fn zones_of(&self, x: f64, y: f64) -> Vec<&str> {
        self.zones
            .iter()
            .filter(|z| z.polygon.contains_point(x, y))
            .map(|z| z.id.as_str())
            .collect()
    }

    /// The graph node id nearest to `(x, y)`.
    fn nearest_node_id(&self, x: f64, y: f64) -> Option<&str> {
        self.graph.nearest_node(x, y).map(|n| n.id.as_str())
    }

    /// Whether a robot at `(x, y)` has reached node `id`: the node is the one
    /// nearest it and it stands within the node's arrival radius, as a robot
    /// judges its own arrival. Nearest alone is not there: the nearest node of a
    /// robot halfway along a long link is the far end.
    fn reached(&self, id: &str, x: f64, y: f64) -> bool {
        self.graph.nearest_node(x, y).is_some_and(|n| {
            let radius = n
                .arrival_radius
                .unwrap_or_else(|| self.graph.node_arrival_radius());
            n.id == id && (n.position.x - x).hypot(n.position.y - y) <= radius
        })
    }

    /// The zones a robot at `(x, y)`, standing in `current`, would enter next
    /// driving the rest of `route`; empty if it enters none. Usually one: more
    /// only where zone edges meet at the point it crosses, so it enters them
    /// together.
    ///
    /// The way is walked as the robot drives it, each link along its shape (a
    /// curve where it is one, ADR-096 D6), and a zone counts where that line
    /// first meets it. A robot drives to the route's first node first, straight
    /// from wherever it stands, then link after link; once past it, from where
    /// it stands along the rest of its link. Which of the two it is doing only
    /// the robot knows (`progress`). Where it does not say and has not been
    /// seen past the first node, the zones of both ways are asked for: asking
    /// for one too many holds it back, missing the one ahead lets it on.
    ///
    /// Judged from its position alone, the link a robot is on is the one whose
    /// line passes nearest it, not the one leaving its nearest node: a curve can
    /// bend back behind the heading it leaves its node with, and its robot then
    /// stands nearer that node and behind it while far along the link. A zone a
    /// link runs through stands in the way though neither end of the link is in
    /// it. Every zone the robot already stands in is left out: one of them is not
    /// ahead, and asking for it would hide the zone that is.
    fn next_hop_zones(
        &self,
        route: &[String],
        x: f64,
        y: f64,
        current: &[&str],
        progress: RouteProgress,
    ) -> Vec<String> {
        let nodes: Vec<&RouteNode> = route
            .iter()
            .filter_map(|id| self.graph.get_node(id))
            .collect();
        let point = |n: &RouteNode| [n.position.x, n.position.y];
        let here = [x, y];
        // A pair of route nodes the graph holds no link for is driven straight.
        let leg = |i: usize| {
            let (from, to) = (nodes.get(i)?, nodes.get(i + 1)?);
            Some(self.graph.shape(&from.id, &to.id).map_or_else(
                || {
                    Cow::Owned(LinkShape {
                        points: vec![point(from), point(to)],
                        length: distance(&point(from), &point(to)),
                    })
                },
                Cow::Borrowed,
            ))
        };
        let legs = nodes.len().saturating_sub(1);
        let links_from = |first: usize, way: &mut Vec<[f64; 2]>| {
            for i in first..legs {
                if let Some(shape) = leg(i) {
                    way.extend(shape.points.iter().skip(1));
                }
            }
        };
        let approach = || {
            let mut way = vec![here];
            way.extend(nodes.first().copied().map(point));
            links_from(0, &mut way);
            way
        };
        let along = |i: usize| {
            let mut way = vec![here];
            if let Some(shape) = leg(i) {
                way.extend(shape.ahead_of(x, y).into_iter().skip(1));
            }
            links_from(i + 1, &mut way);
            way
        };
        // Where two lines pass as near, the earlier: a robot on a node ends one
        // link and starts the next. None for a route of one node.
        let nearest = || {
            (0..legs)
                .filter_map(|i| Some((i, leg(i)?.distance_to(x, y))))
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .map(|(i, _)| i)
        };
        let by_position = || nearest().map_or_else(&approach, &along);

        // An index counts only where every route node is known to the graph.
        let ways = match progress {
            RouteProgress::Next(0) if nodes.len() == route.len() => vec![approach()],
            RouteProgress::Next(k) if nodes.len() == route.len() => {
                if k < nodes.len() {
                    vec![along(k - 1)]
                } else {
                    Vec::new()
                }
            }
            RouteProgress::Unsaid { approaching: true } => {
                let mut ways = vec![approach()];
                ways.extend(nearest().map(&along));
                ways
            }
            RouteProgress::Next(_) | RouteProgress::Unsaid { approaching: false } => {
                vec![by_position()]
            }
        };
        let mut ahead: Vec<String> = Vec::new();
        for way in &ways {
            for zone in self.first_entered(way, current) {
                if !ahead.contains(&zone) {
                    ahead.push(zone);
                }
            }
        }
        ahead
    }

    /// The zones `way` enters first, leaving out those in `current`: usually
    /// one, more where zone edges meet at the point it crosses.
    fn first_entered(&self, way: &[[f64; 2]], current: &[&str]) -> Vec<String> {
        let entries: Vec<(f64, &Zone)> = self
            .zones
            .iter()
            .filter(|z| !current.contains(&z.id.as_str()))
            .filter_map(|z| z.polygon.entry_along_path(way).map(|m| (m, z)))
            .collect();
        let Some(first) = entries.iter().map(|(m, _)| *m).min_by(f64::total_cmp) else {
            return Vec::new();
        };
        entries
            .iter()
            .filter(|(m, _)| m - first <= SAME_ENTRY_M)
            .map(|(_, zone)| zone.id.clone())
            .collect()
    }
}

/// How far along its route the fleet knows a robot to be, for reading the
/// zones ahead of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RouteProgress {
    /// The robot says it drives to the route node at this index next: 0 while it
    /// heads for the first, the route's length once it has reached the last.
    Next(usize),
    /// The robot does not say. `approaching`: it may still be driving to the
    /// route's first node, which its position cannot tell from driving the
    /// first link.
    Unsaid { approaching: bool },
}

/// Where a robot holding a move last made progress, and since when (sim ms).
/// A new route's task starts the count again.
#[derive(Debug, Clone, Copy)]
struct DriveWatch {
    task: Option<Uuid>,
    x: f64,
    y: f64,
    theta: f64,
    since_ms: u64,
}

/// Whose a robot's route is and where the robot stood when given it, beside
/// the route itself.
#[derive(Debug, Clone, Copy)]
struct RouteHead {
    /// The task the route was planned for: a robot's word on how far it has got
    /// counts only for that task, not for one it reports a frame late.
    task: Uuid,
    /// Where the robot stood when given the route. A robot that does not say how
    /// far it has got drives from here straight to the route's first node.
    from: [f64; 2],
    /// Whether the robot has been seen past the route's first node: at it, or
    /// off the straight way to it by more than [`APPROACH_SLACK_M`]. Once seen, it
    /// stays so for the route.
    past_first: bool,
}

/// How far off the straight way to a route's first node a robot that does not
/// say how far it has got may stand and still be driving to that node, in
/// metres: a robot heading for a point keeps within a few centimetres of the
/// line to it, so a quarter of a metre off it, it has left that node behind.
const APPROACH_SLACK_M: f64 = 0.25;

/// How close two zone entries along a robot's way are taken as one crossing,
/// in metres: edges drawn to meet, apart only by rounding.
const SAME_ENTRY_M: f64 = 1e-6;

fn distance(a: &[f64; 2], b: &[f64; 2]) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

/// One zone's live occupancy and reservation, as [`FleetCore::zone_states`]
/// reports it for the fanout. Domain-side shape; [`crate::wire::ZoneLive`] is the
/// client-facing mirror assembled in `serve`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ZoneState {
    /// World/overlay zone id.
    pub zone_id: String,
    /// Robots physically inside the polygon.
    pub occupants: Vec<Uuid>,
    /// Robots granted entry that have not crossed in yet.
    pub reserved: Vec<Uuid>,
}

/// Producer label for emitted events.
const PRODUCER: &str = "fleet";

/// The system clock in Unix ms; 0 for a clock set before the epoch.
fn system_wall_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

/// How many resolved orders stay in the fanout after they finish.
///
/// By count, not by age: a paused clock would strand time-based retention, and
/// dropping an order the tick it completes makes the row vanish before the
/// operator reads why it ended.
const TERMINAL_ORDER_RETENTION: usize = 20;

/// When a finished order leaves the core.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Retirement {
    /// No ledger: beyond the newest [`TERMINAL_ORDER_RETENTION`] finished orders.
    ByCount,
    /// Once the ledger writer reports its final state committed (ADR-077 ⑧).
    /// Until then the order and its missions stay, since its ledger row is
    /// still written from them.
    OnCommit,
}

/// Alarm codes and grades for order-lane alarms.
///
/// An order that ended badly (failed, partly done, overran its deadline) is a
/// one-off fact with nothing that would clear it, so it is noted on the
/// timeline and not counted as an alarm. An order held over its payload is a
/// condition: it stands in the `AlarmManager` until the hold resumes or is
/// settled. See ADR-050 and ADR-079.
///
/// The grade strings mirror `probe_robot::AlarmGrade`'s Display. The
/// `AlarmRaised` lane is stringly-typed by design (decoupled from the domain
/// enum), so the fleet needs no dependency on it — but the two must not drift,
/// hence the single definition here.
mod order_alarm {
    /// A payload outstayed its exposure limit — Danger: the payload may be
    /// spoiling or breaching a quality window.
    pub const DEADLINE_CODE: &str = "order_deadline_exceeded";
    pub const DEADLINE_GRADE: &str = "Danger";
    /// Every mission of an order failed — Warning: the work did not complete,
    /// but it is not a safety stop.
    pub const FAILED_CODE: &str = "order_failed";
    /// Some missions completed, some did not — Warning: the operator must
    /// notice that part of the payload did not move.
    pub const PARTIAL_CODE: &str = "order_partially_completed";
    pub const FAILED_GRADE: &str = "Warning";
    /// An order's robot stopped while it may carry the payload, so the order is
    /// held open — Warning: a person may have to settle it.
    pub const HELD_CODE: &str = "order_payload_held";
}

/// A robot's own report is internally inconsistent — the control plane raises
/// this, not the robot. The contract's `alarms` field declares the invariant
/// "non-empty ⟺ fault ≠ None" but the robot does not enforce it; the classic
/// break is a robot reading healthy (no fault) while an emergency-stop alarm
/// stands. A `Danger` that a person must look into; it clears on its own once
/// the report agrees with itself again. See ADR-055.
const MISMATCH_CODE: &str = "robot_state_mismatch";

/// A robot reports a task the fleet cannot let it go on with: one it does not
/// hold (`unknown`), one pinned to another robot (`taken`), or one that ended and
/// the robot keeps after being told to stop (`ended_kept`). See ADR-051.
const TASK_MISMATCH_CODE: &str = "robot_task_mismatch";

/// Ended tasks remembered after their work leaves memory.
const ENDED_TASK_RETENTION: usize = 4096;

/// How long a robot may still report a task it was told to stop before it is
/// for a person (sim ms).
pub const ENDED_TASK_GRACE_MS: u64 = 5_000;

/// How long a robot may report holding still otherwise than traffic holds it
/// before it is sent the hold again, and how often after that (sim ms): past
/// the frame that may still precede a Pause or Resume just sent, sparse enough
/// not to flood the log. See ADR-088 D5.
const HOLD_RESEND_EVERY_MS: u64 = 1_000;

/// Docking and undocking around a handshake a robot runs to its end after it
/// was told to stop (sim ms), on top of the handshake's own longest run.
const HANDSHAKE_STOP_MARGIN_MS: u64 = 60_000;

/// How long a robot may run a handshake to its end after it was told to stop
/// when the fleet cannot read the port's protocol (sim ms): longer than any
/// transfer the standard protocols allow.
const HANDSHAKE_STOP_FALLBACK_MS: u64 = 15 * 60_000;

/// A robot stands farther from the route network than its tolerance, so the
/// fleet cannot route it and holds it out of assignment. The control plane
/// judges this, not the robot; it clears on its own once the robot's reported
/// position is back within the tolerance (the robot is the authority on where
/// it is). A `Warning`: the robot is sound, only unusable to the fleet.
const OFF_GRAPH_CODE: &str = "off_graph";

/// A robot standing on a link, off any node, that can set off for no node
/// without turning on the spot: no link it stands on drives the way it faces.
/// Turning mid-link is more dangerous than backing, so the fleet plans it no
/// route and holds it out of assignment until a person moves it to a node or
/// turns it; it clears on its own then. A `Warning`: the robot is sound, only
/// unusable to the fleet. Judged on a robot the fleet holds no route for.
const STRANDED_ON_LINK_CODE: &str = "robot_stranded_on_link";

/// A robot that reported before has been quiet past the offline threshold. The
/// fleet judges it from report age, since a robot that cannot reach us cannot
/// raise it. The robot is held out of assignment and keeps the work it holds:
/// handing a loaded robot's mission to another would lose where the load is.
/// It clears on its own with the next report.
const COMMS_LOST_CODE: &str = "robot_comms_lost";

/// A robot announced a conduit contract version this fleet gives no work to.
/// It clears once the robot announces one it does. See ADR-088.
pub const CONTRACT_UNSUPPORTED_CODE: &str = "robot_contract_unsupported";

/// A robot's clock stands past the warning tolerance from the fleet's: a
/// `Caution` while it keeps its work, a `Warning` past the error tolerance,
/// where it is given none. It clears with a frame inside the tolerance.
pub const CLOCK_OFF_CODE: &str = "robot_clock_off";

/// A robot keeps local time at another offset from UTC than the fleet host.
/// Nothing is held back: every judgement runs on UTC.
pub const UTC_OFFSET_MISMATCH_CODE: &str = "robot_utc_offset_mismatch";

/// The roster gives a robot a fitted capability its announcement does not
/// list. Work that needs it is not given to the robot until the roster or the
/// robot is put right.
pub const CAPABILITY_MISSING_CODE: &str = "robot_capability_missing";

/// A robot a finished order left carrying its payload is down to the charge at
/// which the fleet sends a robot to charge, and is not sent: it does not dock at
/// a charger with a payload aboard. A drop pinned to it, or a person taking the
/// payload off, lets it charge. It clears once the robot is charged or empty.
///
/// A `Warning` at first, it rises to a `Danger` at [`CHARGE_HELD_DANGER_SOC`]
/// and no further, since it stops nothing and clears once the robot charges.
/// See ADR-035.
pub const CHARGE_HELD_LADEN_CODE: &str = "robot_charge_held_laden";

/// The robot's own safety policy stopped its charge (`charge_stopped`), so the
/// fleet does not send it to charge again until [`CHARGE_RETRY_FIRST_MS`] has
/// passed, doubling with each stop up to [`CHARGE_RETRY_MAX_MS`], and then tries
/// another free charger first: what stopped it may be the charger's. Sent again
/// at once, a robot whose alarm still stands would dock, stop and leave over and
/// over. It clears once the robot charges to the end. Its grade rises with the
/// charge as [`CHARGE_HELD_LADEN_CODE`]'s does. See ADR-085.
pub const CHARGE_STOPPED_CODE: &str = "robot_charge_stopped";

/// People moved the robot off a charger while its contacts touched, without
/// letting the charge end first. The robot ended the charge at once; noted on
/// the timeline so the operator sees how often it happens on site. Nothing
/// later would clear it, so it stands as no alarm. See ADR-085.
pub const PULLED_OFF_CHARGER_CODE: &str = "robot_pulled_off_charger";

/// A robot needs charging and no charger of the world can take it: each is
/// worked over the robot's own PIO module, and the robot lacks a charge
/// contactor or the module the port's protocol medium asks for, or every one it
/// fits stands on a node no robot may be sent to. Chargers that fit but are
/// taken are only waited for. Its grade rises with the charge as
/// [`CHARGE_HELD_LADEN_CODE`]'s does. See ADR-085.
pub const CHARGE_HELD_UNFIT_CODE: &str = "robot_charge_held_unfit";

/// A robot's charge cycle failed for a reason other than its own safety policy:
/// the drive to the charger, the docking or the handshake with the charger
/// failed. The fleet does not send it to charge again until
/// [`CHARGE_FAILED_RETRY_FIRST_MS`] has passed, doubling with each failure up to
/// [`CHARGE_FAILED_RETRY_MAX_MS`], and then tries another free charger first.
/// Sent again at once, a robot whose drive or charger keeps failing is sent
/// several times a second for good. It clears once the robot charges to the
/// end. Its grade rises with the charge as [`CHARGE_HELD_LADEN_CODE`]'s does.
/// See ADR-085.
pub const CHARGE_FAILED_CODE: &str = "robot_charge_failed";

/// The first wait before a robot whose charge its safety policy stopped is sent
/// to charge again. See [`CHARGE_STOPPED_CODE`].
const CHARGE_RETRY_FIRST_MS: u64 = 5 * 60 * 1000;

/// The longest wait before a robot whose charge keeps being stopped is sent to
/// charge again. See [`CHARGE_STOPPED_CODE`].
const CHARGE_RETRY_MAX_MS: u64 = 30 * 60 * 1000;

/// The first wait before a robot whose charge cycle failed is sent to charge
/// again. Shorter than a stop's: what failed is more often passing, such as a
/// blocked aisle or a busy charger, and the robot still needs the charge. See
/// [`CHARGE_FAILED_CODE`].
const CHARGE_FAILED_RETRY_FIRST_MS: u64 = 30 * 1000;

/// The longest wait before a robot whose charge cycles keep failing is sent to
/// charge again. See [`CHARGE_FAILED_CODE`].
const CHARGE_FAILED_RETRY_MAX_MS: u64 = 5 * 60 * 1000;

/// A robot's load sensor reads the opposite of the payload the fleet expects
/// aboard it, while it has no work under way: a payload the fleet does not know
/// of (`unexpected`), or none where it remembers one (`missing`). It is given no
/// new work, pinned or not, and clears once the two agree. See ADR-035
/// Amendment 2.
pub const PAYLOAD_MISMATCH_CODE: &str = "robot_payload_mismatch";

/// The charge (0.0–1.0) at which [`CHARGE_HELD_LADEN_CODE`] becomes a `Danger`:
/// where a robot by default starts driving at half speed for its battery.
pub const CHARGE_HELD_DANGER_SOC: f64 = 0.15;

/// Alarm code standing on a robot held at its service point because its software
/// update failed. A person installs again or gives the update up.
pub const SW_UPDATE_FAILED_CODE: &str = "sw_update_failed";

/// Alarm code standing on a robot held for a software update that has gone past
/// its time limit with no outcome from Solution.
pub const SW_UPDATE_OVERDUE_CODE: &str = "sw_update_overdue";

/// How long a held update waits for an outcome before
/// [`SW_UPDATE_OVERDUE_CODE`] stands, unless the site sets another.
pub const DEFAULT_SW_UPDATE_TIMEOUT_MS: u64 =
    crate::sw_update_config::DEFAULT_TIMEOUT_MINS * 60 * 1000;

/// Alarm code standing on a robot that holds a move and has made no progress
/// for the drive-stall limit: a stop nothing else names. See ADR-085.
pub const DRIVE_STALLED_CODE: &str = "robot_drive_stalled";

/// How long a robot holding a move may make no progress before
/// [`DRIVE_STALLED_CODE`] stands, unless the site sets another.
pub const DEFAULT_DRIVE_STALL_TIMEOUT_MS: u64 = crate::drive_stall_config::DEFAULT_TIMEOUT_S * 1000;

/// Metres a robot's position must change to count as progress: past the jitter
/// of a robot's localization standing still.
const STALL_MOVE_M: f64 = 0.02;

/// Radians a robot's heading must change to count as progress, two degrees:
/// turning on the spot is driving too.
const STALL_TURN_RAD: f64 = 2.0 * std::f64::consts::PI / 180.0;

/// How often (sim ms) the readiness of a held update with no outcome is signalled
/// again. Solution takes a repeat for an update it already has as the same one.
const SW_UPDATE_RESIGNAL_MS: u64 = 30_000;

/// How a software update ended short of an install, as Solution reports it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateOutcome {
    /// The install failed, for this reason. The robot stays held for a person.
    Failed(String),
    /// A person cancelled the update. Its order is cancelled, not failed, and
    /// the robot returns.
    Cancelled,
}

/// A software update whose robot is held at its service point, as the fleet
/// waits on it.
#[derive(Debug, Clone)]
struct UpdateWatch {
    robot: Uuid,
    signal: UpdateReadySignal,
    /// Fleet sim time (ms) the hold began, or the watch was taken up again after a
    /// restart.
    since_ms: u64,
    /// Fleet sim time (ms) readiness was last signalled; `None` until it is.
    signaled_ms: Option<u64>,
    /// Why the install failed, once Solution said so.
    failure: Option<String>,
}

/// Alarm code of an order ledger that is not taking writes. See ADR-077.
pub const LEDGER_STALLED_CODE: &str = "fleet_ledger_stalled";

/// Alarm code standing while a drive is held back because no route reaches its
/// target from where its robot is. Admission found a route, so the world has
/// changed since (a node or link switched off) or the robot starts where none
/// begins; the drive is planned again every tick rather than failed, so the
/// order is not lost to something that may pass.
pub const ROUTE_UNAVAILABLE_CODE: &str = "fleet_route_unavailable";

/// Alarm code standing while a task at an equipment port is held back because
/// the port has the robot run a protocol the world carries no body for. Sending
/// it would put the robot into the equipment without its handshake, so it waits
/// for a world that carries the body.
pub const PORT_PROTOCOL_MISSING_CODE: &str = "fleet_port_protocol_missing";

/// Alarm code standing while a pick or drop is held back because the robot its
/// mission is bound to lacks the PIO module the port's protocol medium asks
/// for. A world swapped in after the robot was bound can bring a protocol it
/// cannot run. The work is not handed to another robot: the payload may be
/// aboard this one, so a person settles it.
pub const ROBOT_PIO_MISSING_CODE: &str = "fleet_robot_pio_missing";

/// Raised for a robot that has kept refusing work sent to it for
/// [`REFUSAL_ALARM_AFTER_MS`]: the work waits, and its order stays open, until the
/// robot takes it or a person ends the order. Clears once nothing it refused is
/// still offered to it.
pub const DISPATCH_REFUSED_CODE: &str = "fleet_dispatch_refused";

/// A restore left unfinished orders in the ledger that this fleet version could
/// not read; it stands until a person settles each.
pub const UNREADABLE_ORDERS_CODE: &str = "fleet_unreadable_orders";

/// The alarm text for the unfinished orders a restore could not read: they stay
/// in the ledger untouched, and nobody drives them until a person looks. `None`
/// when there are none.
#[must_use]
pub fn unreadable_orders_alarm(unreadable: &[Uuid]) -> Option<FleetAlarmText> {
    if unreadable.is_empty() {
        return None;
    }
    let shown: Vec<String> = unreadable.iter().take(5).map(Uuid::to_string).collect();
    Some((
        UNREADABLE_ORDERS_CODE,
        format!(
            "{} unfinished order(s) in the ledger could not be read by this fleet version and \
             are not driven: {}",
            unreadable.len(),
            shown.join(", ")
        ),
        alarm_params([
            ("count", unreadable.len().to_string()),
            ("orders", shown.join(", ")),
        ]),
    ))
}

/// How long a robot may keep refusing work before [`DISPATCH_REFUSED_CODE`]
/// stands: a robot taking its handover or fetching its layout refuses for a
/// moment and then takes the work, which is not a person's matter.
const REFUSAL_ALARM_AFTER_MS: u64 = 10_000;

/// The wait before work a robot refused is sent to it again, doubling on each
/// refusal up to [`REFUSAL_RETRY_MAX_MS`]: a robot that refuses for good is not
/// asked several times a second.
const REFUSAL_RETRY_FIRST_MS: u64 = 1_000;

/// The longest wait between sends of refused work.
const REFUSAL_RETRY_MAX_MS: u64 = 30_000;

/// How many live (non-terminal) orders the fleet holds before refusing more
/// (ADR-034 `QueueOverflow`) at least, when the site sets no limit of its own.
///
/// A guard, not a capacity plan: too low and it refuses ordinary load, too high
/// and it is not a guard at all. The point of the limit is that the upstream
/// *hears* about a diverging queue instead of the backlog growing silently. It is
/// a per-core setting (`FLEET_MAX_LIVE_ORDERS`) because a fixed value that suits a
/// small fleet is a guard smaller than a large fleet it guards. See ADR-043.
pub const DEFAULT_MAX_LIVE_ORDERS: usize = 200;

/// The live-order guard for `robots` when the site sets none: twice the fleet, and
/// never below [`DEFAULT_MAX_LIVE_ORDERS`]. See ADR-043.
#[must_use]
pub const fn default_max_live_orders(robots: usize) -> usize {
    let scaled = robots.saturating_mul(2);
    if scaled > DEFAULT_MAX_LIVE_ORDERS {
        scaled
    } else {
        DEFAULT_MAX_LIVE_ORDERS
    }
}

/// Summary of one tick's effects (observability / tests).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct TickReport {
    /// Simulated time after this tick (ms).
    pub sim_time_ms: u64,
    /// Allocations the scheduler produced.
    pub allocations: usize,
    /// Tasks actually dispatched (adapter accepted).
    pub dispatched: usize,
    /// Missions that completed this tick.
    pub missions_completed: usize,
}

/// Everything a world brings with it: its topology, a planner built on that
/// topology, and the charge stations its charger equipment stands for.
pub struct WorldParts {
    /// Route graph.
    pub graph: RouteGraph,
    /// Zones.
    pub zones: Vec<Zone>,
    /// Ports.
    pub ports: Vec<Port>,
    /// Equipment placements.
    pub equipments: Vec<Equipment>,
    /// The protocol versions the solution pinned.
    pub protocols: Vec<PinnedProtocol>,
    /// The map `graph` is drawn on.
    pub map: String,
    /// Planner built on `graph`.
    pub planner: Box<dyn PlannerPort>,
    /// Charge stations.
    pub chargers: Vec<Box<dyn ChargerPort>>,
}

/// Why restored work no robot reclaimed failed.
const UNCLAIMED: &str = "no robot reclaimed this work after the fleet restarted";

/// Why work its robot came back without failed.
const LOST: &str = "the robot came back without this work";

/// The tasks a tick held back instead of dispatching, by why.
#[derive(Default)]
struct HeldBack {
    /// Drives no route reaches.
    unroutable: Vec<(Uuid, PlanError)>,
    /// Tasks at a port whose protocol body the world lacks.
    unworkable: Vec<(Uuid, MissingProtocol)>,
    /// Picks and drops whose robot lacks the port's PIO module.
    unequipped: Vec<(Uuid, &'static str)>,
}

/// A world waiting to replace the current one (ADR-039 Amendment 4).
struct ReservedWorld {
    world: WorldContext,
    planner: Box<dyn PlannerPort>,
    chargers: Vec<Box<dyn ChargerPort>>,
}

/// Restored missions under way that no robot has reclaimed by reporting them
/// yet (ADR-051).
#[derive(Debug)]
struct UnclaimedWork {
    /// Sim time at which work still unclaimed fails; `None` until the handover,
    /// when the window starts.
    deadline_ms: Option<u64>,
    /// Each restored mission and the robot it was bound to, if any.
    missions: HashMap<MissionId, Option<Uuid>>,
}

/// Orders of restored work that no robot reclaimed within the claim window.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ReclaimOutcome {
    /// Held for a person: the robot may carry the payload (exception wait).
    pub held: usize,
    /// Failed and reported upstream.
    pub failed: usize,
}

/// What still runs on the current world while a swap is reserved.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SwapBlockers {
    /// Missions under way (some task has left `Pending`), sorted.
    pub missions: Vec<Uuid>,
    /// Robots in a fleet-managed charge cycle, sorted.
    pub charging: Vec<Uuid>,
    /// Robots being moved onto the new route network before the swap, sorted.
    pub parking: Vec<Uuid>,
}

impl SwapBlockers {
    /// Whether nothing runs on the current world.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.missions.is_empty() && self.charging.is_empty() && self.parking.is_empty()
    }
}

/// What a graceful stop does with work that has not started.
/// Upstream systems differ on what they want, so the site chooses.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum UnstartedOnStop {
    /// Cancel it and tell the upstream (the order ends cancelled).
    #[default]
    Cancel,
    /// Keep it without running it: the fleet holds the order and runs it once
    /// the next solution starts.
    Hold,
}

/// An idle robot the fleet sends to a node outside any mission: before a
/// reserved swap, to a node that stands on the new route network (ADR-039
/// Amendment 4), or once charged, off its charger to a wait node (ADR-095).
#[derive(Debug, Clone)]
struct ParkMove {
    /// The synthetic navigate task's id.
    task: Uuid,
    /// The node it drives to.
    node: String,
    /// Whether the robot accepted the dispatch (until then it is re-emitted).
    accepted: bool,
}

/// One robot's contribution to a tick, gathered by the I/O layer before the
/// core decides from wherever the robot's
/// [`RobotSession`](crate::session::RobotSession) lives.
#[derive(Debug, Clone)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "available, silent, tripped and localized are independent facts with \
    different judges (the robot's report, the fleet's silence check, the \
    breaker, the localizer); an enum over them would enumerate their product"
)]
pub struct RobotInput {
    /// Robot identifier (boundary `Uuid`).
    pub robot_id: Uuid,
    /// The robot's master-data name (`robot_instances.serial_number`), when the
    /// fleet knows it. An order names a robot by this — the stable site name —
    /// not by the ephemeral session [`robot_id`](Self::robot_id), so pinning an
    /// order to a robot ([`OrderIntent::pinned_robot`]) resolves through here.
    /// `None` for a robot that connected without one; it simply cannot be pinned.
    pub serial_number: Option<String>,
    /// The robot's declared capabilities.
    pub capabilities: Capabilities,
    /// Whether the robot can take new work right now (healthy + idle).
    pub available: bool,
    /// Whether the robot reported before and has since been quiet past the
    /// offline threshold. Such a robot is never `available`; this says why, so
    /// the fleet can raise the comms alarm.
    pub silent: bool,
    /// Whether the circuit breaker has tripped this robot (excluded from dispatch).
    pub tripped: bool,
    /// The robot's latest state of charge (0.0–1.0) — drives the fleet energy
    /// policy's low-`SoC` detection.
    pub battery: f64,
    /// The robot's latest 2D position (metres) — used to snap to a route node
    /// and to compute zone occupancy for per-hop traffic.
    pub position: (f64, f64),
    /// Whether `position` means anything yet (`agvPosition.localized`).
    /// A robot that has never localized is not standing at the origin; it is
    /// nowhere the fleet can route from, which is why order admission checks it
    /// (ADR-034 `PositionUnknown`).
    pub localized: bool,
    /// Whether the robot reports holding still on a Pause. A restarted fleet
    /// reads it to take back the traffic holds it no longer remembers, so a
    /// later grant resumes the robot.
    pub paused: bool,
    /// Task events drained from the robot since the last tick.
    pub task_events: Vec<RobotTaskEvent>,
    /// The task the robot **reports** it is executing, from its state snapshot
    /// (`RobotStateUpdated::executing_task`), when it names one.
    ///
    /// Distinct from the binding the fleet built at dispatch: after a restart the
    /// fleet has forgotten `task_robot`, but the robot keeps driving and re-reports
    /// its task here, letting [`begin_tick`](FleetCore::begin_tick) reconstruct the
    /// binding (ADR-051). `None` for an idle robot or an adapter that does not
    /// report it.
    pub reported_task: Option<Uuid>,
    /// The task the robot's latest report names as executing, exactly as
    /// reported: `None` when that report named none.
    ///
    /// [`reported_task`](Self::reported_task) is the fleet's memory of the
    /// robot's task and is not cleared by a report of "nothing", so it cannot
    /// tell a robot that came back without its work. See ADR-088.
    pub reported_executing: Option<Uuid>,
    /// How far along the route of [`reported_executing`](Self::reported_executing)
    /// the robot says it has got: the index of the route node it drives to next.
    /// `None` when it does not say. See ADR-051.
    pub route_next: Option<usize>,
    /// The robot's latest heading (rad): turning on the spot is progress too.
    pub theta: f64,
    /// What the robot reports it is doing. One working at a place stands
    /// still by design, and its own step limits watch it.
    pub run_state: RobotRunState,
    /// The mission the robot **reports** it is executing
    /// (`RobotStateUpdated::executing_mission`). See ADR-051.
    ///
    /// Reconstructs the `mission_robot` binding after a restart even when the
    /// robot is momentarily between tasks (so [`reported_task`](Self::reported_task)
    /// is `None`). `None` when idle or the adapter does not report it.
    pub reported_mission: Option<Uuid>,
    /// Tasks of its current mission the robot **reports** it has already finished
    /// (`RobotStateUpdated::completed_tasks`). See ADR-051.
    ///
    /// The robot holds the execution truth, so this advances the fleet's mission
    /// frontier on a restart: listed tasks are marked done so their successors
    /// dispatch and the fleet does not re-run work the robot completed while it
    /// was down. Empty in the common case (nothing to reconcile).
    pub reported_completed: Vec<Uuid>,
    /// The robot's **current** active-alarm set — the detail behind
    /// [`reported_fault`](Self::reported_fault). A snapshot, not a delta:
    /// [`begin_tick`](FleetCore::begin_tick) reconciles it into the fleet's
    /// `AlarmManager` (new codes raise, dropped codes clear), so the robot stays
    /// the authority on its own alarms. Empty when the robot has none. See ADR-054.
    pub reported_alarms: Vec<ReportedAlarm>,
    /// The robot's reported fault axis (`RobotStateUpdated::fault`), paired with
    /// [`reported_alarms`](Self::reported_alarms) so the fleet can check the
    /// invariant the contract only *declares* — alarms non-empty ⟺ fault ≠ None
    /// (ADR-055). A report that breaks it (healthy yet alarming, or faulted
    /// with no alarm) is a `robot_state_mismatch` the control plane raises.
    pub reported_fault: RobotFaultState,
    /// The robot's load sensor as its latest report gives it: `Some(true)` a
    /// payload on board, `Some(false)` none, `None` not reported.
    pub reported_load: Option<bool>,
    /// The robot model's longer footprint side (m), from the declaration; `None`
    /// when not entered. Sets the off-graph tolerance.
    pub longer_side_m: Option<f64>,
    /// The robot's side of the handover. See ADR-088.
    pub handover: HandoverInput,
}

/// A task the core decided to dispatch this tick, for the I/O layer to deliver.
#[derive(Debug, Clone)]
pub struct DispatchIntent {
    /// Robot to receive the task.
    pub robot_id: Uuid,
    /// The task's boundary id (for [`FleetCore::confirm_dispatch`]).
    pub task_uuid: Uuid,
    /// The dispatch DTO to hand to the robot's interface.
    pub spec: TaskSpec,
}

/// A change an ending order made to what the fleet remembers aboard a robot,
/// for the robot payload ledger. See ADR-035 Amendment 2.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PayloadMark {
    /// The robot.
    pub robot: Uuid,
    /// Whether it carries a payload from here on.
    pub aboard: bool,
    /// The order whose ending made the change.
    pub order: Uuid,
}

/// A robot's payload cannot be settled by hand now: its work's own evidence
/// says where the payload is, so a person settles that work instead.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum PayloadBusy {
    /// A mission of the robot is held: the hold is settled on the hold.
    #[error("the robot's work is held; settle the hold instead")]
    Held,
    /// The robot has work under way.
    #[error("the robot has work under way, which says where its payload is")]
    UnderWay,
}

impl PayloadBusy {
    /// The refusal's code, for a console to word it and to point at the work.
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::Held => "held",
            Self::UnderWay => "under_way",
        }
    }
}

/// A robot the fleet parked for a software update is ready, for the I/O layer to
/// hand to Solution. See ADR-048.
///
/// Emitted once, when the robot's `software-update` hold task is first dispatched
/// — that is the moment it has arrived at its service point and is held out of
/// the pool. Carries only what the fleet knows and Solution needs: the robot's
/// serial (Solution resolves by it) and the release the order asked for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateReadySignal {
    /// The robot's master-data serial — the stable name Solution resolves it by.
    pub robot_serial: String,
    /// The release the order asked this robot to run.
    pub release_id: String,
    /// The hold this signal is for: the hold task's id. Every repeat carries it,
    /// a restart keeps it (the task comes back from the ledger), and Solution's
    /// outcome names it back, so a late repeat or an old outcome is never taken
    /// for another hold of the same robot and release. See ADR-084.
    pub hold_ticket: Uuid,
}

/// An interrupt the core decided to send this tick (per-hop traffic gating:
/// `Pause` a robot held at a zone boundary, `Resume` one that was granted).
#[derive(Debug, Clone)]
pub struct InterruptIntent {
    /// Robot to receive the interrupt.
    pub robot_id: Uuid,
    /// The interrupt to deliver.
    pub interrupt: Interrupt,
}

/// What the core decided this tick: time advanced, allocation count, the
/// dispatch intents the I/O layer must deliver (then confirm those accepted),
/// and the traffic-gating interrupts to deliver.
#[derive(Debug, Clone)]
pub struct TickDecision {
    /// Simulated time after this tick (ms).
    pub sim_time_ms: u64,
    /// Allocations the scheduler produced.
    pub allocations: usize,
    /// Tasks to dispatch; deliver each, then [`FleetCore::confirm_dispatch`] the accepted ones.
    pub dispatches: Vec<DispatchIntent>,
    /// Traffic-gating interrupts (Pause/Resume) to deliver to robots.
    pub interrupts: Vec<InterruptIntent>,
    /// Robots that parked for a software update and are ready — hand each to
    /// Solution. Empty on ticks with no fresh parking.
    pub signals: Vec<UpdateReadySignal>,
    /// Robots whose held work resumed by itself this tick: clear their circuit
    /// breakers.
    pub resumed: Vec<Uuid>,
    /// Tasks the fleet ended this tick for a robot that no longer holds them, as
    /// `(robot, task)`: the robot's session forgets each, or the robot would read
    /// as busy with work it does not have.
    pub released: Vec<(Uuid, Uuid)>,
    /// Handovers to send, at most one per robot. The runtime completes each into
    /// an `InitRobot`. See ADR-088.
    pub inits: Vec<InitIntent>,
}

/// What became of one inbound order after `FleetCore::process_order` judged
/// and (if accepted) stood it up.
///
/// The host-drain loop discards this — an upstream learns the same facts over
/// its status channel. The console command path ([`FleetCore::submit_console_order`])
/// returns it so the operator who typed the order in gets the verdict **now**,
/// which is what lets the console dialog show a rejection in place instead of
/// waiting for it to surface a tick later.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProcessOutcome {
    /// Admitted and converted — the order stands with these missions (empty is
    /// possible for kinds whose steps come later, but software updates name at
    /// least one).
    Accepted {
        /// Probe-issued order id, for the receipt.
        order_id: OrderId,
        /// Missions the order became (Order:Mission is 1:N for software updates).
        mission_ids: Vec<MissionId>,
    },
    /// Judged inadmissible (ADR-034) — recorded as `Rejected`, no missions.
    Rejected {
        /// Probe-issued order id (the rejected order still stands in the ledger).
        order_id: OrderId,
        /// Why the world refused it — the console reads this to the operator.
        reason: RejectionReason,
    },
    /// Taken in but could not be stood up (an internal error, e.g. a plan with
    /// no tasks). Closed as `Failed` and reported, never left silent (ADR-077).
    Failed {
        /// Probe-issued order id.
        order_id: OrderId,
        /// What went wrong, for the upstream and the console.
        detail: String,
    },
}

/// One order as the fleet's ledger stores it (ADR-077): the record, the
/// missions it became, and the bindings a restart could not rebuild from robot
/// reports.
#[derive(Debug, Clone, PartialEq)]
pub struct OrderLedgerRow {
    /// Probe-issued order id.
    pub order_id: Uuid,
    /// The upstream's identifier.
    pub external_id: String,
    /// Where the order came from.
    pub source: OrderSource,
    /// Lifecycle state.
    pub state: OrderState,
    /// How far it had got when withdrawn, once it was.
    pub cancel_kind: Option<CancelKind>,
    /// The [`OrderRecord`] as JSON.
    pub record: serde_json::Value,
    /// The order's missions as JSON, in link order.
    pub missions: serde_json::Value,
    /// `{"missions": {mission: robot}, "tasks": {task: robot}}` for the robots
    /// that cannot recover a binding on their own (ADR-052).
    pub bindings: serde_json::Value,
}

/// Stage of one robot's fleet-managed charge cycle. The fleet pins charging to
/// the specific low-`SoC` robot by driving it directly here, outside the
/// operator-mission scheduler path.
///
/// ```text
/// Dispatching → EnRoute → Docking → Charging → Releasing → (done)
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ChargeStage {
    /// Charger reserved; the nav-to-dock dispatch is (re)emitted until accepted.
    Dispatching,
    /// Nav accepted; the robot is driving to the dock.
    EnRoute,
    /// Arrived; the charge dispatch is (re)emitted until accepted.
    Docking,
    /// Charger delivering; waiting for `SoC` to reach target.
    Charging,
    /// Target reached; charger released + stop sent, awaiting the robot to free
    /// itself (its `CancelTask` ack) so the synthetic charge task's event is
    /// absorbed here rather than surfacing as a mission failure.
    Releasing,
}

/// Work a robot refused, and when to offer it again.
#[derive(Debug, Clone)]
struct Refusal {
    robot: Uuid,
    /// The robot's reason, as it last gave it.
    reason: String,
    /// Sim time of the first refusal in this run of them.
    since_ms: u64,
    /// The wait after the last refusal.
    wait_ms: u64,
    /// Sim time the work may go out again.
    next_ms: u64,
}

/// One robot's fleet-managed charging cycle.
#[derive(Debug, Clone)]
struct ChargeAssignment {
    /// The charger reserved for this robot.
    charger: ChargerId,
    /// Current stage of the cycle.
    stage: ChargeStage,
    /// Synthetic nav-to-dock task id (not part of any mission DAG).
    nav_task: Uuid,
    /// Synthetic charge task id.
    charge_task: Uuid,
    /// `SoC` (0.0–1.0) at which to stop charging.
    target_soc: f64,
    /// Route node nearest the charger (nav destination), if a world is configured.
    dock_node: Option<String>,
    /// Charger world position (nav `target_x`/`target_y` for the sim).
    dock_xy: (f64, f64),
    /// The charger's port, when the robot works it over its own PIO and runs
    /// the charger's protocol there. The fleet then never commands the charger
    /// to charge: the protocol asks for power. `None` for a charger the fleet
    /// commands. Resolved once, when the cycle starts: no world goes in while a
    /// cycle runs. See ADR-085.
    step: Option<EquipmentStep>,
    /// Sim time the fleet told the robot to stop, once in `Releasing`.
    releasing_since_ms: Option<u64>,
}

/// A robot whose last charge ended short, waiting to be sent to charge again.
/// See [`CHARGE_STOPPED_CODE`] and [`CHARGE_FAILED_CODE`].
#[derive(Debug, Clone)]
struct ChargeWait {
    /// The charger it last ended at, passed over while another is free.
    charger: ChargerId,
    /// What the robot reported the charge ended on.
    reason: String,
    /// The wait after the last end.
    wait_ms: u64,
    /// Sim time it may be sent to charge again.
    next_ms: u64,
}

/// Why an order ended and where its payload is. No reason on a
/// plain completion.
#[derive(Debug, Clone)]
struct Ending {
    reason: Option<EndReason>,
    place: PayloadPlace,
    /// The failed equipment handshake it ended on, if one ended it.
    equipment: Option<HostEquipmentFailure>,
}

/// The Fleet decision core: orchestration plugins + missions + event log.
pub struct FleetCore {
    scheduler: Box<dyn SchedulerPort>,
    planner: Box<dyn PlannerPort>,
    traffic: Box<dyn TrafficPort>,
    missions: Vec<Mission>,
    event_log: EventLog,
    /// Charge stations the fleet energy policy can reserve and command.
    chargers: Vec<Box<dyn ChargerPort>>,
    /// A world waiting for the current one to empty (ADR-039 Amendment 4).
    reserved_world: Option<ReservedWorld>,
    /// Restored missions whose robot has not reclaimed them yet (ADR-051).
    unclaimed: Option<UnclaimedWork>,
    /// Orders of restored work no robot reclaimed: held for a person, or failed.
    reclaim_held: HashSet<Uuid>,
    reclaim_failed: HashSet<Uuid>,
    /// See [`set_claim_window_ms`](Self::set_claim_window_ms).
    claim_window_ms: u64,
    /// Robots standing off the route network this tick, held out of assignment.
    off_graph: HashSet<Uuid>,
    /// Robots standing on a link they can leave by no way without turning this
    /// tick, held out of assignment. See [`STRANDED_ON_LINK_CODE`].
    stranded: HashSet<Uuid>,
    /// See [`set_off_graph_tolerance`](Self::set_off_graph_tolerance).
    off_graph_default_m: f64,
    /// See [`set_off_graph_tolerance`](Self::set_off_graph_tolerance).
    off_graph_factor: f64,
    /// Idle robots being moved onto the new route network before a swap, by robot.
    park_moves: HashMap<Uuid, ParkMove>,
    /// Charged robots being moved off their chargers to a wait node, by robot
    /// (ADR-095).
    wait_moves: HashMap<Uuid, ParkMove>,
    /// See [`set_park_limit_m`](Self::set_park_limit_m).
    park_limit_m: f64,
    /// Stopping for the solution it serves: no order is taken and
    /// no new work starts until [`resume_service`](Self::resume_service).
    stopping: bool,
    /// Booted and waiting for its solution's handover: robots
    /// report, nothing is taken in or assigned, and the claim window waits.
    awaiting_handover: bool,
    /// See [`set_unstarted_on_stop`](Self::set_unstarted_on_stop).
    unstarted_on_stop: UnstartedOnStop,
    /// Active fleet-managed charge cycles, keyed by robot id.
    charge_assignments: HashMap<Uuid, ChargeAssignment>,
    /// Robots whose charge their safety policy stopped, until one charges to
    /// the end. See [`CHARGE_STOPPED_CODE`].
    stopped_charges: BTreeMap<Uuid, ChargeWait>,
    /// Robots whose charge cycle failed, until one charges to the end. See
    /// [`CHARGE_FAILED_CODE`].
    failed_charges: BTreeMap<Uuid, ChargeWait>,
    /// `SoC` at or below which an idle robot is sent to charge.
    low_soc: f64,
    /// `SoC` at which charging stops.
    target_soc: f64,
    /// Simulation clock — the sim-time authority (ADR-015). Supports rate
    /// scaling and pause for accelerated / frozen operation.
    clock: SimClock,
    /// Topology for planner/traffic auto-wiring; `None` disables both.
    world: Option<WorldContext>,
    /// The live `enabled` layer, held **here** rather than inside the world.
    /// Two reasons. Robots are an override kind with no design layer and no place
    /// in the topology, so a fleet with no world configured would otherwise drop
    /// "this robot is out of service". And replacing the world must not lose what
    /// the site has switched off, which it would if the layer lived only in the
    /// thing being replaced. See ADR-068.
    overrides: crate::overrides::Overrides,
    /// The sender's change count of [`Self::overrides`]: a `SyncFleet` carrying a
    /// lower one arrived late and is not installed. See [`Self::set_overrides_in_order`].
    overrides_generation: u64,
    /// Planned route (node ids) per robot with an in-flight task; drives per-hop
    /// traffic and is cleared when the task resolves.
    routes: HashMap<Uuid, Vec<String>>,
    /// Whose each route in [`Self::routes`] is and where its robot stood when
    /// given it: set, replaced and dropped with the route.
    route_heads: HashMap<Uuid, RouteHead>,
    /// Robots currently paused by traffic gating (so we only Pause/Resume on edges).
    paused: HashSet<Uuid>,
    /// Since when (sim ms) each robot has reported holding still otherwise than
    /// traffic holds it, or when it was last sent the hold again for that.
    hold_mismatch_since: HashMap<Uuid, u64>,
    /// Robots whose route ended while traffic held them. The robot still holds
    /// that Pause and no later verdict would lift it (a next route granted at once
    /// sends no Resume), so each is sent one on the next tick unless traffic holds
    /// it again by then.
    released: BTreeSet<Uuid>,
    /// The zones each robot was most recently granted entry to (more than one
    /// where it crosses into several at one point), so a `Grant` is recorded
    /// once per zone entry rather than every tick it re-requests.
    last_grant: HashMap<Uuid, Vec<String>>,
    /// Which robot each in-flight task was dispatched to (task uuid → robot
    /// uuid), so a hard cancel can interrupt the executing robot.
    task_robot: HashMap<Uuid, Uuid>,
    /// The robot a mission is bound to once its first task is dispatched.
    ///
    /// A transport's second leg carries what its first leg picked up, so the
    /// legs cannot be split across robots. Nothing in [`AllocationContext`] can
    /// say "this task, that robot", so the binding is honoured here — the same
    /// place and for the same reason the charge cycle pins its robot.
    /// Cleared when the mission reaches a terminal state.
    mission_robot: HashMap<MissionId, Uuid>,
    /// Missions held because their robot may carry the payload. A
    /// held mission stays `Running`, its order stays open and its robot takes
    /// no other work.
    held: BTreeMap<MissionId, Hold>,
    /// Held missions a person sent on to another place, under way again until
    /// they arrive and their order ends there.
    redirects: BTreeMap<MissionId, Redirect>,
    /// Unreadable orders a person already settled: the ledger still lists one
    /// until its ending commits, so a second settle must be refused here.
    settled_unreadable: HashSet<Uuid>,
    /// The unfinished orders the ledger holds that this fleet could not read,
    /// as the restore found them.
    unreadable: Vec<Uuid>,
    /// Why each failed task failed, noted when the failure lands and read when
    /// its mission ends.
    failure_causes: HashMap<Uuid, EndReason>,
    /// The failed equipment handshakes robots reported with their failed tasks,
    /// by task id, until the task's mission is resolved.
    handshake_failures: HashMap<Uuid, HandshakeFailure>,
    /// Failed tasks the robot failed before reporting it had started them: the
    /// leg did not move, which the payload judgement needs.
    failed_unstarted: HashSet<Uuid>,
    /// Why each order is ending and where its payload is, noted where its
    /// mission ends and read when the order's final report goes out.
    endings: HashMap<OrderId, Ending>,
    /// The site's payload-hold options (`InitFleet.policy_json`).
    site: SitePolicy,
    /// A graceful stop under [`HeldOnStop::Wait`] is under way: it has not
    /// drained while anything is held.
    stop_waits_on_held: bool,
    /// Software-update hold tasks already signalled ready to Solution, so a robot
    /// parked for an update is announced once, not every tick its hold task waits
    /// to be confirmed. Keyed on the hold task's uuid.
    signaled_holds: HashSet<Uuid>,
    /// Software updates whose robot is held, by hold task.
    sw_updates: BTreeMap<Uuid, UpdateWatch>,
    /// How long (sim ms) a held update may go without an outcome before
    /// [`SW_UPDATE_OVERDUE_CODE`] stands.
    sw_update_timeout_ms: u64,
    /// Where each watched robot last made progress, and since when.
    drive_watch: HashMap<Uuid, DriveWatch>,
    /// The robots traffic holds this tick, each with the zones it waits for
    /// and the robots standing in them.
    traffic_waits: HashMap<Uuid, Vec<(String, Vec<Uuid>)>>,
    /// How long (sim ms) a robot holding a move may make no progress before
    /// [`DRIVE_STALLED_CODE`] stands.
    drive_stall_timeout_ms: u64,
    /// Drives held back last tick for want of a route, so each is logged once
    /// when it starts waiting.
    unroutable: HashSet<Uuid>,
    /// Tasks at an equipment port held back last tick because the world carries
    /// no body for the protocol the robot would run there.
    unworkable: HashSet<Uuid>,
    /// Chargers no charge cycle starts at this tick because the robot would run
    /// a protocol at their port this world carries no body for. They stand with
    /// the held tasks under the same alarm.
    unworkable_chargers: BTreeSet<String>,
    /// Work a robot refused, by task. See [`refuse_dispatch`](Self::refuse_dispatch).
    refusals: BTreeMap<Uuid, Refusal>,
    /// Robots [`DISPATCH_REFUSED_CODE`] stands for.
    refusing: BTreeSet<Uuid>,
    /// Picks and drops held back last tick because their robot lacks the PIO
    /// module the port asks for.
    unequipped: HashSet<Uuid>,
    /// Missions whose robot reports none of their work, with the sim time that
    /// was first seen. See [`watch_lost_work`](Self::watch_lost_work).
    lost_work: HashMap<MissionId, u64>,
    /// Which announcement each robot was answered for. See ADR-088.
    handovers: HandoverTracker,
    /// The boot each robot last reported running.
    robot_boot: HashMap<Uuid, String>,
    /// Robots a finished mission left carrying its payload: its last pick or
    /// drop was a pick. They keep it between orders until a drop takes it off or
    /// a person settles it, and take only work pinned to them meanwhile. See
    /// ADR-035 Amendment 2.
    laden: HashSet<Uuid>,
    /// Changes an ending order made to [`laden`](Self::laden) since the last
    /// [`take_payload_marks`](Self::take_payload_marks), for the robot payload
    /// ledger a restart reads back.
    payload_marks: Vec<PayloadMark>,
    /// Robots known to be empty on evidence, not memory alone: their last drop
    /// ran the equipment's handshake, or a person said nothing is aboard. Only
    /// these start a task told they are empty. See ADR-099.
    confirmed_empty: HashSet<Uuid>,
    /// This tick's judgement of each robot by what it announced and reports.
    /// See [`judge_readiness`](Self::judge_readiness).
    readiness: HashMap<Uuid, Readiness>,
    /// How far a robot's clock may stand from the fleet's.
    clock_tolerance: ClockTolerance,
    /// Per robot, the last frame whose clock was judged and how far off it was:
    /// an alarm takes two frames in a row, so one frame that waited on its way
    /// raises none.
    clock_frames: HashMap<Uuid, ClockFrame>,
    /// Per robot, the sim time its clock was first judged past the error
    /// tolerance in the run of frames that still are.
    clock_error_since: HashMap<Uuid, u64>,
    /// The boot each dispatched task went out to: a robot that has booted since
    /// cannot hold it, so its loss is known without waiting out the claim
    /// window.
    task_boot: HashMap<Uuid, String>,
    /// Tasks ended this tick for a robot that no longer holds them, handed out
    /// in [`TickDecision::released`].
    forgotten: Vec<(Uuid, Uuid)>,
    /// Orders accepted from the upstream system and their link to missions.
    orders: OrderManager,
    /// Job templates a `JobTemplate` order expands into.
    /// Delivered at `InitFleet` alongside the roster; empty until then, so a
    /// `JobTemplate` order arriving before delivery is refused, not misplanned.
    templates: TemplateRegistry,
    /// Per-payload-type maximum exposure time. Delivered at `InitFleet`
    /// alongside the roster and templates; empty until then, so an order whose
    /// payload type is not (yet) delivered simply carries no deadline. A transport
    /// order's deadline is stamped from this at intake.
    payload_deadlines: PayloadDeadlines,
    /// The declared payload types and what each robot carries: who may take a
    /// transport's work. Empty until a solution sends its declaration, and then
    /// payload types are not judged. See ADR-086.
    payload_facts: PayloadFacts,
    /// Live-order intake guard (ADR-034 `QueueOverflow`) — see
    /// [`DEFAULT_MAX_LIVE_ORDERS`].
    max_live_orders: usize,
    /// The upstream system (MES/WMS or the Order Simulation server), if wired.
    host: Option<Box<dyn HostInterfacePort>>,
    /// Orders the ledger accepted before a restart that no tick took in; the
    /// next intake takes them first (ADR-077 ⑧).
    restored_intake: Vec<(OrderSource, HostOrder)>,
    /// Withdrawals asked of an order no tick has taken in yet, by upstream id.
    /// Each is carried out once its order is in: dropping one would let an
    /// order the upstream was told is withdrawn run.
    waiting_withdrawals: Vec<String>,
    /// See [`Retirement`].
    retirement: Retirement,
    /// Orders retired on commit, newest last, kept for the console's order lane
    /// only (at most [`TERMINAL_ORDER_RETENTION`]).
    recent: std::collections::VecDeque<OrderRecord>,
    /// Reads the wall clock (Unix ms). Only exposure deadlines use it, to keep
    /// their wall instant across a restart; the decisions run on the sim clock.
    wall_clock: fn() -> u64,
    /// Tasks of work that ended and left memory, oldest first (at most
    /// [`ENDED_TASK_RETENTION`]): a robot still on one is told to stop rather
    /// than taken for a stranger. The ledger seeds it at a restore.
    ended_tasks: (std::collections::VecDeque<Uuid>, HashSet<Uuid>),
    /// When (sim ms) each robot was told to stop an ended task it reported.
    ended_stops: HashMap<(Uuid, Uuid), u64>,
    /// Standing active-alarm store — the robot fault axis. See ADR-054.
    ///
    /// Each tick reconciles every robot's reported alarm set into it, so it always
    /// mirrors what is active across the fleet. Its raise/clear transitions become
    /// `AlarmRaised`/`AlarmCleared` events, and its active set feeds
    /// `FleetUpdate.alarms` and each robot's roster grade. Order alarms stay events
    /// (ADR-050); this holds only standing conditions.
    alarms: AlarmManager,
}

/// An alarm about the fleet itself: its code, the fallback sentence and the
/// values the console words it with.
pub type FleetAlarmText = (&'static str, String, BTreeMap<String, String>);

/// An off-graph verdict's fallback sentence and the values the console words it with.
type OffGraphText = (String, BTreeMap<String, String>);

/// The values an alarm sentence is filled with, from `(name, value)` pairs.
#[must_use]
pub fn alarm_params<const N: usize>(pairs: [(&str, String); N]) -> BTreeMap<String, String> {
    pairs.into_iter().map(|(k, v)| (k.to_owned(), v)).collect()
}

/// An offset from UTC in seconds east as a person reads it: `+09:00`.
fn utc_offset_text(seconds: i32) -> String {
    let sign = if seconds < 0 { '-' } else { '+' };
    let minutes = seconds.unsigned_abs() / 60;
    format!("{sign}{:02}:{:02}", minutes / 60, minutes % 60)
}

/// Translate a robot's reported alarm (contract types) into the domain [`Alarm`]
/// the `AlarmManager` holds. See ADR-054.
///
/// The contract carries its own `AlarmGrade`/`AlarmRecovery` (the contract crate
/// takes no `probe-robot` dependency), so the fleet maps them here — one place,
/// so a new grade cannot drift between the two enums unnoticed.
fn to_domain_alarm(source: &str, reported: &ReportedAlarm, now_ms: u64) -> Alarm {
    Alarm::new(
        reported.code.clone(),
        wire_grade_to_domain(reported.grade),
        reported.message.clone(),
        source,
        now_ms,
    )
    .with_recovery(wire_recovery_to_domain(reported.recovery))
    .with_category(category_name(reported.category))
}

/// The wire spelling of a reported alarm's classification; a robot that does not
/// say is filed under `other`, as the contract states (ADR-079 D5).
fn category_name(category: Option<WireAlarmCategory>) -> String {
    serde_json::to_value(category.unwrap_or(WireAlarmCategory::Other))
        .ok()
        .and_then(|v| v.as_str().map(str::to_owned))
        .unwrap_or_else(|| "other".to_owned())
}

// The catch-all repeats an explicit arm's body on purpose: the mapping is total
// today, and the `_` exists only for the `#[non_exhaustive]` future. Merging it
// into that arm would hide which grade the fallback chose.
#[allow(clippy::match_same_arms)]
fn wire_grade_to_domain(grade: WireAlarmGrade) -> AlarmGrade {
    match grade {
        WireAlarmGrade::Caution => AlarmGrade::Caution,
        WireAlarmGrade::Warning => AlarmGrade::Warning,
        WireAlarmGrade::Danger => AlarmGrade::Danger,
        WireAlarmGrade::Emergency => AlarmGrade::Emergency,
        WireAlarmGrade::Critical => AlarmGrade::Critical,
        // The contract enum is `#[non_exhaustive]`; a future grade this fleet
        // build does not know reads as `Warning` — a non-stop caution that still
        // surfaces on the panel rather than being silently dropped or over-stopped.
        _ => AlarmGrade::Warning,
    }
}

// Same reason as `wire_grade_to_domain`: the `_` arm names its fallback.
#[allow(clippy::match_same_arms)]
fn wire_recovery_to_domain(recovery: WireAlarmRecovery) -> AlarmRecovery {
    match recovery {
        WireAlarmRecovery::Auto => AlarmRecovery::Auto,
        WireAlarmRecovery::Manual => AlarmRecovery::Manual,
        WireAlarmRecovery::None => AlarmRecovery::None,
        // `#[non_exhaustive]` — an unknown recovery kind falls back to `Auto`
        // (assume self-clearing rather than sending a person on a false errand).
        _ => AlarmRecovery::Auto,
    }
}

impl std::fmt::Debug for FleetCore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FleetCore")
            .field("missions", &self.missions.len())
            .field("sim_time_ms", &self.clock.sim_time_ms())
            .finish_non_exhaustive()
    }
}

impl FleetCore {
    /// Build a decision core from its three orchestration plugins.
    #[must_use]
    pub fn new(
        scheduler: Box<dyn SchedulerPort>,
        planner: Box<dyn PlannerPort>,
        traffic: Box<dyn TrafficPort>,
    ) -> Self {
        Self {
            scheduler,
            planner,
            traffic,
            missions: Vec::new(),
            event_log: EventLog::new(),
            chargers: Vec::new(),
            reserved_world: None,
            unclaimed: None,
            reclaim_held: HashSet::new(),
            reclaim_failed: HashSet::new(),
            claim_window_ms: DEFAULT_CLAIM_WINDOW_MS,
            off_graph: HashSet::new(),
            stranded: HashSet::new(),
            off_graph_default_m: DEFAULT_OFF_GRAPH_TOLERANCE_M,
            off_graph_factor: DEFAULT_OFF_GRAPH_SIZE_FACTOR,
            park_moves: HashMap::new(),
            wait_moves: HashMap::new(),
            park_limit_m: DEFAULT_PARK_LIMIT_M,
            stopping: false,
            awaiting_handover: false,
            unstarted_on_stop: UnstartedOnStop::Cancel,
            charge_assignments: HashMap::new(),
            stopped_charges: BTreeMap::new(),
            failed_charges: BTreeMap::new(),
            low_soc: DEFAULT_LOW_SOC,
            target_soc: DEFAULT_TARGET_SOC,
            clock: SimClock::new(DeterminismLevel::FullyDeterministic, DEFAULT_TICK_DT_MS),
            world: None,
            overrides: crate::overrides::Overrides::default(),
            overrides_generation: 0,
            routes: HashMap::new(),
            route_heads: HashMap::new(),
            paused: HashSet::new(),
            released: BTreeSet::new(),
            hold_mismatch_since: HashMap::new(),
            last_grant: HashMap::new(),
            task_robot: HashMap::new(),
            mission_robot: HashMap::new(),
            held: BTreeMap::new(),
            redirects: BTreeMap::new(),
            settled_unreadable: HashSet::new(),
            unreadable: Vec::new(),
            failure_causes: HashMap::new(),
            handshake_failures: HashMap::new(),
            failed_unstarted: HashSet::new(),
            endings: HashMap::new(),
            site: SitePolicy::default(),
            stop_waits_on_held: false,
            signaled_holds: HashSet::new(),
            sw_updates: BTreeMap::new(),
            sw_update_timeout_ms: DEFAULT_SW_UPDATE_TIMEOUT_MS,
            drive_watch: HashMap::new(),
            traffic_waits: HashMap::new(),
            drive_stall_timeout_ms: DEFAULT_DRIVE_STALL_TIMEOUT_MS,
            unroutable: HashSet::new(),
            unworkable: HashSet::new(),
            unworkable_chargers: BTreeSet::new(),
            refusals: BTreeMap::new(),
            refusing: BTreeSet::new(),
            unequipped: HashSet::new(),
            lost_work: HashMap::new(),
            handovers: HandoverTracker::default(),
            robot_boot: HashMap::new(),
            laden: HashSet::new(),
            payload_marks: Vec::new(),
            confirmed_empty: HashSet::new(),
            readiness: HashMap::new(),
            clock_tolerance: ClockTolerance::default(),
            clock_frames: HashMap::new(),
            clock_error_since: HashMap::new(),
            task_boot: HashMap::new(),
            forgotten: Vec::new(),
            orders: OrderManager::new(),
            templates: TemplateRegistry::new(),
            payload_deadlines: PayloadDeadlines::new(),
            payload_facts: PayloadFacts::default(),
            max_live_orders: DEFAULT_MAX_LIVE_ORDERS,
            host: None,
            restored_intake: Vec::new(),
            waiting_withdrawals: Vec::new(),
            retirement: Retirement::ByCount,
            recent: std::collections::VecDeque::new(),
            wall_clock: system_wall_ms,
            ended_tasks: (std::collections::VecDeque::new(), HashSet::new()),
            ended_stops: HashMap::new(),
            alarms: AlarmManager::new(),
        }
    }

    /// Replace the wall clock (tests pin it).
    /// The fleet's wall clock now, Unix ms.
    #[must_use]
    pub fn wall_ms(&self) -> u64 {
        (self.wall_clock)()
    }

    pub fn set_wall_clock(&mut self, clock: fn() -> u64) {
        self.wall_clock = clock;
    }

    /// The sim and wall clocks read now.
    fn clock_reading(&self) -> ClockReading {
        ClockReading {
            sim_ms: self.clock.sim_time_ms(),
            wall_ms: (self.wall_clock)(),
            rate: self.clock.rate(),
        }
    }

    /// Size the live-order intake guard (ADR-034 `QueueOverflow`) to the site —
    /// a large fleet needs more standing orders than the default guard admits.
    /// Zero is rejected at the serve edge, not here.
    pub fn set_max_live_orders(&mut self, limit: usize) {
        self.max_live_orders = limit;
    }

    /// The live-order intake guard in force.
    #[must_use]
    pub fn max_live_orders(&self) -> usize {
        self.max_live_orders
    }

    /// Wire the upstream system this fleet takes orders from. See ADR-006.
    #[must_use]
    pub fn with_host(mut self, host: Box<dyn HostInterfacePort>) -> Self {
        self.set_host(host);
        self
    }

    /// Wire (or replace) the upstream system in place.
    pub fn set_host(&mut self, host: Box<dyn HostInterfacePort>) {
        self.host = Some(host);
    }

    /// Bring back the work in progress a restart read from the ledger (ADR-051,
    /// ADR-077 ⑧): orders the tick had taken in with their missions and pins,
    /// and orders accepted but not yet taken in, which the next tick takes in.
    /// With them come the withdrawals acknowledged before the restart, carried
    /// out by the next tick that holds their order, and the tasks of orders
    /// that ended lately.
    ///
    /// Added to what the core holds rather than replacing it, so a ledger that
    /// connects after boot restores into a running fleet; an order already held
    /// is not added twice. A withdrawal is taken as given: one a tick already
    /// carried out must not be handed over again, or it ends the hold that
    /// tick may have put the order on. Restored missions under way wait for
    /// their robot to reclaim them within the claim window.
    pub fn restore(&mut self, snapshot: FleetPersistSnapshot) {
        let FleetPersistSnapshot {
            mut orders,
            missions,
            task_robot,
            mission_robot,
            holds,
            redirects,
            received,
            withdrawals,
            ended_tasks,
            laden,
            confirmed_empty,
        } = snapshot;
        self.note_ended_tasks(ended_tasks);
        self.laden.extend(laden);
        self.confirmed_empty.extend(confirmed_empty);
        for external_id in withdrawals {
            if !self.waiting_withdrawals.contains(&external_id) {
                self.waiting_withdrawals.push(external_id);
            }
        }
        // A deadline is a sim instant of the process that wrote it; this one's
        // clock started over, so it is moved to the same wall instant.
        let now = self.clock_reading();
        for record in &mut orders {
            if !record.rebase_deadline(now) {
                tracing::warn!(
                    "restored order {} keeps its old exposure deadline: the ledger row has no \
                     wall instant for it",
                    record.external_id()
                );
            }
        }
        self.orders.restore(orders);
        let restored: HashSet<MissionId> = missions
            .iter()
            .map(Mission::id)
            .filter(|id| !self.missions.iter().any(|m| m.id() == *id))
            .collect();
        self.missions
            .extend(missions.into_iter().filter(|m| restored.contains(&m.id())));
        self.task_robot.extend(task_robot);
        self.mission_robot.extend(mission_robot);
        // A held mission stays held and its robot locked; it is not restored work
        // for a robot to reclaim.
        for (mission, hold) in holds {
            // A quarantined mission may hold no robot.
            if !hold.robot.is_nil() {
                self.mission_robot.insert(mission, hold.robot);
            }
            self.held.insert(mission, hold);
        }
        self.redirects.extend(redirects);
        let restored: HashSet<MissionId> = restored
            .into_iter()
            .filter(|m| !self.held.contains_key(m))
            .collect();
        let held: HashSet<Uuid> = self
            .orders
            .records()
            .iter()
            .map(|r| r.order().id().as_uuid())
            .chain(self.restored_intake.iter().filter_map(|(_, o)| o.order_id))
            .collect();
        self.restored_intake.extend(
            received
                .into_iter()
                .filter(|(_, order)| order.order_id.is_none_or(|id| !held.contains(&id))),
        );
        self.watch_restored_missions(&restored);
    }

    /// Note the restored missions under way. The robot holds their execution
    /// truth (ADR-051 D2); one that never reclaims them would leave them running
    /// forever. A mission that has not started is left out: an order that named
    /// its robot pins it at intake and it rightly waits for that robot.
    fn watch_restored_missions(&mut self, restored: &HashSet<MissionId>) {
        let missions: HashMap<MissionId, Option<Uuid>> = self
            .missions
            .iter()
            .filter(|m| restored.contains(&m.id()) && Self::under_way(m))
            .map(|m| {
                let robot = self.mission_robot.get(&m.id()).copied().or_else(|| {
                    m.dag()
                        .tasks()
                        .iter()
                        .find_map(|t| self.task_robot.get(&t.id().as_uuid()).copied())
                });
                (m.id(), robot)
            })
            .collect();
        if missions.is_empty() {
            return;
        }
        // Before the handover no robot has been told where it is, so the window
        // would run out on robots that are fine.
        let deadline_ms = (!self.awaiting_handover).then(|| self.claim_deadline_ms());
        match &mut self.unclaimed {
            Some(unclaimed) => unclaimed.missions.extend(missions),
            None => {
                self.unclaimed = Some(UnclaimedWork {
                    deadline_ms,
                    missions,
                });
            }
        }
    }

    /// Drop the restored missions that ended or that a robot reclaimed, and once
    /// the claim window closes fail the rest.
    fn settle_unclaimed_work(&mut self, inputs: &[RobotInput]) {
        let Some(mut unclaimed) = self.unclaimed.take() else {
            return;
        };
        unclaimed
            .missions
            .retain(|mission, robot| !self.settled_or_reclaimed(*mission, *robot, inputs));
        if unclaimed.missions.is_empty() {
            return;
        }
        if unclaimed
            .deadline_ms
            .is_none_or(|deadline| self.clock.sim_time_ms() < deadline)
        {
            self.unclaimed = Some(unclaimed);
            return;
        }
        // Sorted: the emitted event order must not depend on `HashMap` order.
        let mut lost: Vec<(MissionId, Option<Uuid>)> = unclaimed.missions.into_iter().collect();
        lost.sort_unstable_by_key(|(mission, _)| mission.as_uuid());
        for (mission, robot) in lost {
            self.end_unclaimed_mission(mission, robot, inputs, UNCLAIMED);
        }
    }

    /// Whether a restored mission ended, or a robot reports being on it (the
    /// mission, or a task of it executing or done). A bound mission counts only
    /// its own robot's report; an unbound one any robot's.
    fn settled_or_reclaimed(
        &self,
        mission: MissionId,
        robot: Option<Uuid>,
        inputs: &[RobotInput],
    ) -> bool {
        if !self
            .missions
            .iter()
            .any(|m| m.id() == mission && !m.state().is_terminal())
        {
            return true;
        }
        inputs
            .iter()
            .filter(|i| robot.is_none_or(|r| r == i.robot_id))
            .any(|input| {
                input.reported_mission == Some(mission.as_uuid())
                    || input
                        .reported_task
                        .iter()
                        .chain(&input.reported_completed)
                        .any(|task| self.mission_of_task(*task) == Some(mission))
            })
    }

    /// End a mission no robot reclaimed: held for a person when the payload may
    /// be aboard, failed otherwise. The robot may still hold the payload or stand
    /// on the route, so the work is not handed to another robot: the order
    /// reports how it ended upstream. `why` is the failure's error text.
    fn end_unclaimed_mission(
        &mut self,
        mission: MissionId,
        robot: Option<Uuid>,
        inputs: &[RobotInput],
        why: &str,
    ) {
        let order = self.order_of_mission(mission.as_uuid());
        if self
            .try_hold(
                mission,
                EndReason::RestoredUnclaimed,
                HeldOutcome::MissionFailed,
            )
            .is_some()
        {
            self.reclaim_held.extend(order);
            return;
        }
        let Some(idx) = self.missions.iter().position(|m| m.id() == mission) else {
            return;
        };
        self.reclaim_failed.extend(order);
        let mut in_flight: Vec<Uuid> = self.missions[idx]
            .dag()
            .tasks()
            .iter()
            .filter(|t| !matches!(t.state(), TaskState::Pending | TaskState::Failed))
            .filter(|t| !t.state().is_terminal())
            .map(|t| t.id().as_uuid())
            .collect();
        in_flight.sort_unstable();
        for task_uuid in in_flight {
            if let Some(task) = self.find_task_mut(task_uuid) {
                task.reconcile_state(TaskState::Failed);
            }
            let Some(holder) = self.task_robot.remove(&task_uuid) else {
                continue;
            };
            let envelope = self.envelope();
            self.append(ProbeEvent::TaskFailed {
                envelope,
                task_id: task_uuid.to_string(),
                robot_id: holder.to_string(),
                error: why.into(),
            });
        }
        // An absent robot's route is stale; a present one may already drive new work.
        if let Some(robot) = robot
            && !inputs.iter().any(|i| i.robot_id == robot)
        {
            self.clear_route(robot);
        }
        self.note_ending(mission, EndReason::RestoredUnclaimed);
        if self.missions[idx].fail().is_ok() {
            let envelope = self.envelope();
            self.append(ProbeEvent::MissionFailed {
                envelope,
                mission_id: mission.to_string(),
                error: why.into(),
            });
            self.release_mission(mission, false);
        }
        tracing::warn!(%mission, robot = ?robot, why, "no robot reclaimed the work: mission failed");
    }

    /// How the restored work no robot reclaimed ended, by order, since boot.
    #[must_use]
    pub fn reclaim_outcome(&self) -> ReclaimOutcome {
        ReclaimOutcome {
            held: self.reclaim_held.len(),
            failed: self.reclaim_failed.len(),
        }
    }

    /// How far a robot may stand from the route network: `factor` times its
    /// model's longer side, or `default_m` when the model has no size.
    pub fn set_off_graph_tolerance(&mut self, default_m: f64, factor: f64) {
        self.off_graph_default_m = default_m;
        self.off_graph_factor = factor;
    }

    /// What a graceful stop does with work that has not started.
    pub fn set_unstarted_on_stop(&mut self, policy: UnstartedOnStop) {
        self.unstarted_on_stop = policy;
    }

    /// Stop for the solution this fleet serves. From here no order
    /// is taken (`FleetNotReady`), no new work or charge cycle starts, and a
    /// reserved world swap is withdrawn. Graceful: missions under way and charge
    /// cycles finish; work that has not started is cancelled and reported, or held
    /// ([`UnstartedOnStop`]). Immediate: every mission is cancelled — the caller
    /// also stops every robot. Returns the `(robot, task)` pairs to interrupt.
    pub fn begin_stop(&mut self, immediate: bool) -> Vec<(Uuid, Uuid)> {
        self.stopping = true;
        self.reserved_world = None;
        self.stop_waits_on_held = !immediate && self.site.on_stop == HeldOnStop::Wait;
        if !immediate && self.unstarted_on_stop == UnstartedOnStop::Hold {
            return Vec::new();
        }
        let doomed: HashSet<MissionId> = self
            .missions
            .iter()
            .filter(|m| {
                !m.state().is_terminal()
                    && !self.held.contains_key(&m.id())
                    && (immediate || !Self::under_way(m))
            })
            .map(Mission::id)
            .collect();
        // An order whose every live mission goes is withdrawn as a whole, the way
        // an upstream cancellation is; the rest lose only their doomed missions.
        let withdrawn: Vec<(OrderId, String, Vec<MissionId>)> = self
            .orders
            .records()
            .iter()
            .filter(|r| !r.order().state().is_terminal())
            .filter(|r| {
                r.missions().iter().all(|m| {
                    doomed.contains(m)
                        || self
                            .missions
                            .iter()
                            .any(|live| live.id() == *m && live.state().is_terminal())
                })
            })
            .map(|r| {
                (
                    r.order().id(),
                    r.external_id().to_owned(),
                    r.missions().to_vec(),
                )
            })
            .collect();
        let mut pairs = Vec::new();
        let mut handled: HashSet<MissionId> = HashSet::new();
        for (order_id, external_id, missions) in withdrawn {
            handled.extend(missions.iter().copied());
            pairs.extend(
                self.withdraw_order(order_id, &external_id, missions, EndReason::SolutionStop)
                    .into_iter()
                    .filter_map(|i| match i.interrupt {
                        Interrupt::CancelTask { task_id } => Some((i.robot_id, task_id)),
                        _ => None,
                    }),
            );
        }
        let mut rest: Vec<MissionId> = doomed.difference(&handled).copied().collect();
        rest.sort_unstable_by_key(MissionId::as_uuid);
        for mission in rest {
            if let Some(held) =
                self.try_hold(mission, EndReason::SolutionStop, HeldOutcome::MissionFailed)
            {
                pairs.extend(held);
                continue;
            }
            self.note_ending(mission, EndReason::SolutionStop);
            if let Ok(cancelled) = self.withdraw_mission(mission) {
                pairs.extend(cancelled);
            }
        }
        tracing::info!(
            immediate,
            cancelled_missions = doomed.len(),
            "the fleet is stopping"
        );
        pairs
    }

    /// Whether a stop has drained: nothing runs, charges or is being moved.
    /// Work held under [`UnstartedOnStop::Hold`] does not count, nor do held
    /// missions unless the site's policy has the stop wait for them
    /// ([`HeldOnStop::Wait`]).
    #[must_use]
    pub fn stop_drained(&self) -> bool {
        let blockers = self.swap_blockers();
        self.stopping && blockers.is_empty() && (!self.stop_waits_on_held || self.held.is_empty())
    }

    /// Whether the fleet is stopping or stopped for its solution.
    #[must_use]
    pub fn is_stopping(&self) -> bool {
        self.stopping
    }

    /// Serve again: the next solution has started. Held work runs.
    pub fn resume_service(&mut self) {
        self.stopping = false;
    }

    /// Wait for the solution's handover before taking in or assigning anything
    ///. Call before [`restore`](Self::restore), so the claim window
    /// of restored work starts at the handover rather than at boot.
    pub fn await_handover(&mut self) {
        self.awaiting_handover = true;
    }

    /// The handover is in (or the fleet goes on without one): orders are taken
    /// in, work is assigned, and the claim window of restored work starts now.
    pub fn end_handover(&mut self) {
        if !std::mem::take(&mut self.awaiting_handover) {
            return;
        }
        let deadline_ms = self.claim_deadline_ms();
        if let Some(unclaimed) = &mut self.unclaimed {
            unclaimed.deadline_ms.get_or_insert(deadline_ms);
        }
    }

    /// Whether the fleet is waiting for its solution's handover.
    #[must_use]
    pub fn awaiting_handover(&self) -> bool {
        self.awaiting_handover
    }

    /// Whether restored work still waits for its robots to reclaim it.
    #[must_use]
    pub fn reclaiming(&self) -> bool {
        self.unclaimed.is_some()
    }

    fn claim_deadline_ms(&self) -> u64 {
        self.clock
            .sim_time_ms()
            .saturating_add(self.claim_window_ms)
    }

    /// How far (route length on the current world) an idle robot may be moved
    /// before a reserved swap. A robot farther from the new network is left where
    /// it is and meets the off-graph check after the swap.
    pub fn set_park_limit_m(&mut self, limit_m: f64) {
        self.park_limit_m = limit_m;
    }

    /// How long (sim time) a restored mission waits for its robot to reclaim it
    /// before it fails. Takes effect at the next [`restore`](Self::restore).
    pub fn set_claim_window_ms(&mut self, window_ms: u64) {
        self.claim_window_ms = window_ms;
    }

    /// How far a robot's clock may stand from the fleet's; the next tick
    /// judges by it.
    pub fn set_clock_tolerance(&mut self, tolerance: ClockTolerance) {
        self.clock_tolerance = tolerance;
    }

    /// The robots that rebuild their own bindings from their reports after a
    /// restart (ADR-052), so the ledger leaves their bindings out. Orders and
    /// mission DAGs are kept in full: a report says which robot is on a task, not
    /// the graph it runs.
    fn self_recovering(inputs: &[RobotInput]) -> HashSet<Uuid> {
        inputs
            .iter()
            .filter(|i| recovery_policy_for(&i.capabilities) == RecoveryPolicy::UpstreamResubmit)
            .map(|i| i.robot_id)
            .collect()
    }

    /// Every order the core holds, shaped for the ledger (ADR-077). Only the
    /// bindings of robots that cannot rebuild them are kept (see
    /// `self_recovering`).
    #[must_use]
    pub fn order_ledger_rows(&self, inputs: &[RobotInput]) -> Vec<OrderLedgerRow> {
        let self_recovering = Self::self_recovering(inputs);
        self.orders
            .records()
            .iter()
            .map(|record| {
                let order = record.order();
                let mission_ids = record.missions();
                let missions: Vec<&Mission> = mission_ids
                    .iter()
                    .filter_map(|id| self.missions.iter().find(|m| m.id() == *id))
                    .collect();
                let mission_bindings: BTreeMap<String, String> = mission_ids
                    .iter()
                    .filter_map(|id| {
                        self.mission_robot
                            .get(id)
                            .filter(|robot| !self_recovering.contains(robot))
                            .map(|robot| (id.to_string(), robot.to_string()))
                    })
                    .collect();
                let task_bindings: BTreeMap<String, String> = missions
                    .iter()
                    .flat_map(|m| m.dag().tasks())
                    .filter_map(|task| {
                        let task_id = task.id().as_uuid();
                        self.task_robot
                            .get(&task_id)
                            .filter(|robot| !self_recovering.contains(robot))
                            .map(|robot| (task_id.to_string(), robot.to_string()))
                    })
                    .collect();
                // Kept whatever the robot: a restart must not unlock a robot
                // that may carry the payload.
                let holds: BTreeMap<String, &Hold> = mission_ids
                    .iter()
                    .filter_map(|id| self.held.get(id).map(|hold| (id.to_string(), hold)))
                    .collect();
                let redirects: BTreeMap<String, &Redirect> = mission_ids
                    .iter()
                    .filter_map(|id| self.redirects.get(id).map(|r| (id.to_string(), r)))
                    .collect();
                OrderLedgerRow {
                    order_id: order.id().as_uuid(),
                    external_id: record.external_id().to_owned(),
                    source: order.source(),
                    state: order.state(),
                    cancel_kind: order.cancellation(),
                    record: serde_json::to_value(record).unwrap_or_default(),
                    missions: serde_json::to_value(&missions).unwrap_or_default(),
                    bindings: serde_json::json!({
                        "missions": mission_bindings,
                        "tasks": task_bindings,
                        "holds": holds,
                        "redirects": redirects,
                    }),
                }
            })
            .collect()
    }

    /// Configure the topology (route graph + zones) that enables in-tick
    /// planner routing and per-hop traffic gating. Without it the tick is a
    /// pure allocator + dispatcher.
    ///
    /// The planner plugin keeps its own graph, so the caller should pass the same
    /// graph it built the planner from; nothing here checks that they match.
    #[must_use]
    pub fn with_world(mut self, graph: RouteGraph, zones: Vec<Zone>) -> Self {
        self.set_world(graph, zones);
        self
    }

    /// Configure (or replace) the topology in place. See [`with_world`](Self::with_world).
    pub fn set_world(&mut self, graph: RouteGraph, zones: Vec<Zone>) {
        self.install_world(WorldContext::new(graph, zones));
    }

    /// Configure the topology including the site's ports, so an order endpoint
    /// may name a port. See [`set_world`](Self::set_world).
    pub fn set_world_with_ports(&mut self, graph: RouteGraph, zones: Vec<Zone>, ports: &[Port]) {
        self.install_world(WorldContext::with_ports(graph, zones, ports));
    }

    /// Configure the topology including the placements the ports belong to.
    /// See [`set_world_with_ports`](Self::set_world_with_ports).
    pub fn set_world_with_ports_and_equipment(
        &mut self,
        graph: RouteGraph,
        zones: Vec<Zone>,
        ports: &[Port],
        equipments: &[Equipment],
    ) {
        self.install_world(WorldContext::with_ports_and_equipment(
            graph, zones, ports, equipments,
        ));
    }

    /// Take a freshly built world and hand it the live layer already in force.
    /// A new world arrives on its design values, but the site's repairs did not
    /// end because the topology was reloaded.
    fn install_world(&mut self, mut world: WorldContext) {
        world.set_overrides(self.overrides.clone());
        self.world = Some(world);
    }

    /// Install the live `enabled` layer (ADR-068), replacing what stands, and
    /// rebuild the world the planner walks.
    ///
    /// Returns what changed, so the caller's reply and log say whether the
    /// snapshot did anything. The layer is kept even with no world configured,
    /// because robot availability does not need one.
    pub fn set_overrides(
        &mut self,
        overrides: crate::overrides::Overrides,
    ) -> crate::overrides::OverrideDiff {
        let diff = self.overrides.diff(&overrides);
        self.overrides = overrides;
        if let Some(world) = self.world.as_mut() {
            world.set_overrides(self.overrides.clone());
        }
        if let Some(reserved) = self.reserved_world.as_mut() {
            reserved.world.set_overrides(self.overrides.clone());
        }
        diff
    }

    /// Install the live layer the sender counted as `generation`, unless a later
    /// one is already in force: `None` then, and nothing changes.
    ///
    /// Sends of the whole layer are independent calls, so an older one can arrive
    /// after a newer one; installing it would bring back what the site has since
    /// switched off while the sender records the newer layer as delivered. A
    /// session's first hand-over (`handover`) installs whatever it carries and
    /// sets the count: a fresh process or another solution starts the count
    /// again (ADR-084 D4). `generation` 0 is a sender that does not count,
    /// installed as it comes.
    pub fn set_overrides_in_order(
        &mut self,
        overrides: crate::overrides::Overrides,
        generation: u64,
        handover: bool,
    ) -> Option<crate::overrides::OverrideDiff> {
        if !handover && generation != 0 && generation < self.overrides_generation {
            return None;
        }
        self.overrides_generation = if handover {
            generation
        } else {
            self.overrides_generation.max(generation)
        };
        Some(self.set_overrides(overrides))
    }

    /// The live layer as it stands — the console reads it to mark the objects it
    /// must still draw but grey out, and robot allocation reads it to skip the
    /// ones the site took out of service.
    #[must_use]
    pub fn overrides(&self) -> &crate::overrides::Overrides {
        &self.overrides
    }

    /// Install the job templates a `JobTemplate` order expands into.
    /// Delivered at `InitFleet` and by `SyncFleet`; a whole-snapshot swap, the
    /// same discipline the roster follows. Returns whether the set changed.
    pub fn set_templates(&mut self, templates: TemplateRegistry) -> bool {
        let changed = self.templates != templates;
        self.templates = templates;
        changed
    }

    /// Install the per-payload-type exposure deadlines. Delivered at `InitFleet`
    /// and by `SyncFleet`; a whole-snapshot swap, the same discipline the roster
    /// follows. From here on, a transport order's deadline is stamped from this at
    /// intake. Returns whether the set changed.
    pub fn set_payload_deadlines(&mut self, deadlines: PayloadDeadlines) -> bool {
        let changed = self.payload_deadlines != deadlines;
        self.payload_deadlines = deadlines;
        changed
    }

    /// Install the declared payload types and what each robot carries in place.
    /// Returns whether they changed.
    pub fn set_payload_facts(&mut self, facts: PayloadFacts) -> bool {
        let changed = self.payload_facts != facts;
        self.payload_facts = facts;
        changed
    }

    /// The payload facts in force.
    #[cfg(test)]
    pub(crate) const fn payload_facts(&self) -> &PayloadFacts {
        &self.payload_facts
    }

    /// Register a charge station the energy policy can reserve.
    #[must_use]
    pub fn with_charger(mut self, charger: Box<dyn ChargerPort>) -> Self {
        self.register_charger(charger);
        self
    }

    /// Register a charge station in place. See [`with_charger`](Self::with_charger).
    pub fn register_charger(&mut self, charger: Box<dyn ChargerPort>) {
        self.chargers.push(charger);
    }

    /// Replace every charge station with `chargers`: a new world brings its own.
    pub fn replace_chargers(&mut self, chargers: Vec<Box<dyn ChargerPort>>) {
        self.chargers = chargers;
    }

    /// Replace the planner plugin. It keeps its own graph, so a new world needs a
    /// planner built on that world's graph.
    pub fn set_planner(&mut self, planner: Box<dyn PlannerPort>) {
        self.planner = planner;
        // Routes name nodes of the old graph.
        self.routes.clear();
        self.route_heads.clear();
    }

    /// Reserve `parts` to replace the current world once nothing runs on it
    /// (ADR-039 Amendment 4). A newer reservation replaces an older one.
    ///
    /// While reserved, no mission starts and no charge cycle begins; missions
    /// under way and charge cycles finish on the current world. Orders keep
    /// arriving and are judged on the reserved world, which is where they will
    /// run. The swap itself happens at the start of a tick.
    pub fn reserve_world(&mut self, parts: WorldParts) {
        let mut world = WorldContext::with_ports_and_equipment(
            parts.graph,
            parts.zones,
            &parts.ports,
            &parts.equipments,
        )
        .with_protocols(parts.protocols)
        .on_map(&parts.map);
        world.set_overrides(self.overrides.clone());
        self.reserved_world = Some(ReservedWorld {
            world,
            planner: parts.planner,
            chargers: parts.chargers,
        });
    }

    /// Drop the reservation and keep running on the current world. Returns
    /// whether there was one.
    pub fn withdraw_world(&mut self) -> bool {
        self.reserved_world.take().is_some()
    }

    /// Whether a world swap is reserved.
    #[must_use]
    pub fn world_reserved(&self) -> bool {
        self.reserved_world.is_some()
    }

    /// The layout bundle of the current world.
    #[must_use]
    pub fn layout(&self) -> Option<&BundleRef> {
        self.world.as_ref()?.layout()
    }

    /// The current world's layout, as a dispatch names it.
    fn layout_ref(&self) -> Option<probe_fleet_interface::LayoutRef> {
        self.layout()
            .map(|layout| probe_fleet_interface::LayoutRef {
                map: layout.map.clone(),
                hash: layout.hash.clone(),
            })
    }

    /// The layout bundle of the world reserved to replace the current one.
    #[must_use]
    pub fn reserved_layout(&self) -> Option<&BundleRef> {
        self.reserved_world.as_ref()?.world.layout()
    }

    /// The bundle with this hash, current or reserved: a robot fetches the
    /// reserved one ahead of the swap. `None` for any other hash.
    #[must_use]
    pub fn layout_bundle(&self, hash: &str) -> Option<LayoutBundle> {
        [
            self.world.as_ref(),
            self.reserved_world.as_ref().map(|r| &r.world),
        ]
        .into_iter()
        .flatten()
        .find(|w| w.layout().is_some_and(|l| l.hash == hash))
        .and_then(WorldContext::layout_bundle)
    }

    /// What still runs on the current world.
    #[must_use]
    pub fn swap_blockers(&self) -> SwapBlockers {
        let mut missions: Vec<Uuid> = self
            .missions
            .iter()
            .filter(|m| {
                Self::under_way(m)
                    && !self.held.contains_key(&m.id())
                    && !self.waits_on_the_reserved_world(m)
            })
            .map(|m| m.id().as_uuid())
            .collect();
        missions.sort_unstable();
        let mut charging = self.charging_robots();
        charging.sort_unstable();
        let mut parking: Vec<Uuid> = self
            .park_moves
            .keys()
            .chain(self.wait_moves.keys())
            .copied()
            .collect();
        parking.sort_unstable();
        SwapBlockers {
            missions,
            charging,
            parking,
        }
    }

    /// Put the reserved world in place if nothing runs on the current one and no
    /// idle robot must first be moved onto the new network. Returns whether it did.
    /// With no current world nothing runs on one, so it goes in at once: work
    /// brought back by a restart waits on the world, not the other way round.
    pub fn try_swap_world(&mut self, inputs: &[RobotInput]) -> bool {
        if self.reserved_world.is_none()
            || (self.world.is_some()
                && (!self.swap_blockers().is_empty() || self.needs_parking(inputs)))
        {
            return false;
        }
        let Some(reserved) = self.reserved_world.take() else {
            return false;
        };
        self.install_world(reserved.world);
        self.set_planner(reserved.planner);
        self.chargers = reserved.chargers;
        self.drop_missions_the_world_lost();
        tracing::info!("the reserved world is in place");
        true
    }

    /// While a world swap is reserved, the tasks of missions that have not
    /// started wait: they start on the new world. Missions under way keep going
    /// so the swap can come.
    fn hold_back_unstarted(&self, free_tasks: Vec<TaskView>) -> Vec<TaskView> {
        if self.reserved_world.is_none() && !self.stopping {
            return free_tasks;
        }
        free_tasks
            .into_iter()
            .filter(|view| {
                self.mission_of_task(view.task_id)
                    .and_then(|id| self.missions.iter().find(|m| m.id() == id))
                    .is_some_and(Self::under_way)
            })
            .collect()
    }

    /// Whether `mission` stands still only for want of a protocol body or a port
    /// pose, in a way the reserved world can end: nothing of it is out with a
    /// robot, a task of it is held back for the body or the pose, and the
    /// reserved world still has every place it has left to go, each at the node
    /// it resolves to now.
    ///
    /// Such a mission must not block the swap. The alarm tells the operator to
    /// promote again so the body or the pose travels; the promoted world is
    /// reserved, and a swap that waited on this mission would wait forever. A reserved world
    /// that drops one of its places still waits: the swap would cancel a
    /// mission that may already carry the payload. So does one that moves a
    /// port's contact node: the drive that brought the robot there is done, and
    /// nothing would bring it to the new one before the work at the port went
    /// out. See ADR-085.
    fn waits_on_the_reserved_world(&self, mission: &Mission) -> bool {
        let (Some(reserved), Some(current)) = (self.reserved_world.as_ref(), self.world.as_ref())
        else {
            return false;
        };
        let tasks = mission.dag().tasks();
        tasks.iter().all(|t| {
            !matches!(
                t.state(),
                TaskState::Assigned | TaskState::Dispatched | TaskState::InProgress
            )
        }) && tasks.iter().any(|t| {
            let task = t.id().as_uuid();
            self.unworkable.contains(&task)
        }) && tasks
            .iter()
            .filter(|t| !t.state().is_terminal())
            .filter_map(Task::target)
            .all(|place| {
                let (now, then) = (reserved.world.node_of(place), current.node_of(place));
                // The same id is not the same node once it moved: the robot
                // stands where the old one was.
                let at = |world: &WorldContext, node: &str| {
                    world
                        .graph
                        .get_node(node)
                        .map(|n| (n.position.x, n.position.y))
                };
                reserved.world.knows_place(place)
                    && now == then
                    && at(&reserved.world, now) == at(current, then)
            })
    }

    /// A mission is under way once any of its tasks has left `Pending`.
    fn under_way(mission: &Mission) -> bool {
        !mission.state().is_terminal()
            && mission
                .dag()
                .tasks()
                .iter()
                .any(|t| t.state() != TaskState::Pending)
    }

    /// Cancel the waiting missions whose targets the new world does not have.
    /// They were admitted on the old world; their orders are cancelled for the
    /// swap rather than sending a robot to a place that no longer exists.
    fn drop_missions_the_world_lost(&mut self) {
        let Some(world) = self.world.as_ref() else {
            return;
        };
        let lost: Vec<(Uuid, String)> = self
            .missions
            .iter()
            .filter(|m| !m.state().is_terminal())
            .filter_map(|m| {
                m.dag()
                    .tasks()
                    .iter()
                    .filter(|t| !t.state().is_terminal())
                    .filter_map(Task::target)
                    .find(|place| !world.knows_place(place) || world.forbids_ending_at(place))
                    .map(|place| (m.id().as_uuid(), place.to_owned()))
            })
            .collect();
        for (mission, place) in lost {
            tracing::warn!(
                %mission,
                %place,
                "the new world has no such place to stand on: mission cancelled"
            );
            self.note_ending(MissionId::from_uuid(mission), EndReason::WorldSwap);
            let _ = self.withdraw_mission(MissionId::from_uuid(mission));
        }
    }

    /// While a swap is reserved, an order is judged and built on the reserved
    /// world, where it will run. Lends it into `self.world` for the call.
    fn process_order_on_admission_world(
        &mut self,
        source: OrderSource,
        host_order: HostOrder,
        inputs: &[RobotInput],
    ) -> ProcessOutcome {
        let lent = self.swap_in_reserved_world();
        let outcome = self.process_order(source, host_order, inputs);
        if lent {
            self.swap_in_reserved_world();
        }
        outcome
    }

    /// Exchange the current and the reserved world. Returns whether it did.
    fn swap_in_reserved_world(&mut self) -> bool {
        let (Some(reserved), Some(current)) = (self.reserved_world.as_mut(), self.world.as_mut())
        else {
            return false;
        };
        std::mem::swap(current, &mut reserved.world);
        true
    }

    /// Number of registered charge stations.
    #[must_use]
    pub fn charger_count(&self) -> usize {
        self.chargers.len()
    }

    /// Snapshot of every registered charger (id + live readout) — for operator
    /// status and fanout.
    #[must_use]
    pub fn charger_readouts(&self) -> Vec<(ChargerId, probe_charger::ChargerReadout)> {
        self.chargers
            .iter()
            .map(|c| (c.id().clone(), c.readout()))
            .collect()
    }

    /// Robots with an active fleet-managed charge cycle, at any stage
    /// (reserved / navigating to the dock / drawing power).
    ///
    /// The console groups all three as charging: from an operator's view the robot
    /// is committed to charging the moment the policy claims it, and the
    /// synthetic nav task it runs meanwhile is not operator work.
    #[must_use]
    pub fn charging_robots(&self) -> Vec<Uuid> {
        self.charge_assignments.keys().copied().collect()
    }

    /// Whether the fleet remembers a payload aboard `robot` between orders: left
    /// there by an order that ended on a pick, or put there by a person. See
    /// ADR-035.
    #[must_use]
    pub fn remembers_payload(&self, robot: Uuid) -> bool {
        self.laden.contains(&robot)
    }

    /// The planned node chain for a robot's in-flight routed task, for the fanout.
    #[must_use]
    pub fn route_of(&self, robot_id: Uuid) -> Option<&[String]> {
        self.routes.get(&robot_id).map(Vec::as_slice)
    }

    /// The robot each charge station is currently working for (reserved,
    /// docking, charging or releasing), keyed by charger id, for the fanout.
    #[must_use]
    pub fn charger_occupants(&self) -> HashMap<String, Uuid> {
        self.charge_assignments
            .iter()
            .map(|(robot_id, a)| (a.charger.to_string(), *robot_id))
            .collect()
    }

    /// Zone occupancy and reservation per configured zone, for the fanout.
    ///
    /// Occupant = the robot's pose is inside the polygon. Reserved = traffic granted
    /// the robot entry (`last_grant`) but its pose has not crossed in yet. Zones
    /// with neither are omitted — "empty" is the reader's default, so the frame
    /// scales with activity rather than layout size. No world → empty.
    #[must_use]
    pub fn zone_states(&self, positions: &[(Uuid, f64, f64)]) -> Vec<ZoneState> {
        let Some(world) = self.world.as_ref() else {
            return Vec::new();
        };
        let mut states: Vec<ZoneState> = Vec::new();
        let mut push = |zone_id: &str, robot_id: Uuid, reserved: bool| {
            let index = states
                .iter()
                .position(|s| s.zone_id == zone_id)
                .unwrap_or_else(|| {
                    states.push(ZoneState {
                        zone_id: zone_id.to_string(),
                        occupants: Vec::new(),
                        reserved: Vec::new(),
                    });
                    states.len() - 1
                });
            let state = &mut states[index];
            if reserved {
                state.reserved.push(robot_id);
            } else {
                state.occupants.push(robot_id);
            }
        };
        for &(robot_id, x, y) in positions {
            let current = world.zones_of(x, y);
            for zone_id in &current {
                push(zone_id, robot_id, false);
            }
            for granted in self.last_grant.get(&robot_id).into_iter().flatten() {
                if !current.contains(&granted.as_str()) {
                    push(granted, robot_id, true);
                }
            }
        }
        states
    }

    /// Set the energy-policy `SoC` thresholds: charge an idle robot at or below
    /// `low_soc`, stop at `target_soc`. Both are clamped to `[0.0, 1.0]` and
    /// `low_soc` is held strictly below `target_soc`.
    #[must_use]
    pub fn with_energy_policy(mut self, low_soc: f64, target_soc: f64) -> Self {
        self.set_energy_policy(low_soc, target_soc);
        self
    }

    /// Set the energy-policy `SoC` thresholds in place. See
    /// [`with_energy_policy`](Self::with_energy_policy).
    pub fn set_energy_policy(&mut self, low_soc: f64, target_soc: f64) {
        let target = target_soc.clamp(0.0, 1.0);
        // Keep low strictly below target so a charge cycle always makes progress.
        let low = low_soc.clamp(0.0, target).min(target - f64::EPSILON);
        self.low_soc = low.max(0.0);
        self.target_soc = target;
    }

    /// Active missions.
    #[must_use]
    pub fn missions(&self) -> &[Mission] {
        &self.missions
    }

    /// The robot a task is pinned to **while it is in flight**.
    ///
    /// `None` once the task completes — the pin is removed with it, so
    /// after-the-fact attribution has to come from the task events of the
    /// same tick (event enrichment).
    #[must_use]
    pub fn robot_of_task(&self, task: Uuid) -> Option<Uuid> {
        self.task_robot.get(&task).copied()
    }

    /// The missions held because their robot may carry the payload.
    #[must_use]
    pub fn held(&self) -> &BTreeMap<MissionId, Hold> {
        &self.held
    }

    /// The robots a held mission locks: they take no other work.
    fn held_robots(&self) -> HashSet<Uuid> {
        self.held.values().map(|h| h.robot).collect()
    }

    /// The robots that may carry a payload: bound to an unfinished mission past
    /// its first leg, or held.
    fn carrying_robots(&self) -> HashSet<Uuid> {
        let mut robots = self.held_robots();
        robots.extend(self.laden.iter().copied());
        for mission in &self.missions {
            if mission.state().is_terminal() {
                continue;
            }
            if let Some(&robot) = self.mission_robot.get(&mission.id())
                && crate::payload_hold::judge(mission, robot, &self.failed_unstarted).0
                    != PayloadJudgement::Absent
            {
                robots.insert(robot);
            }
        }
        robots
    }

    /// The recorded event log.
    #[must_use]
    pub fn event_log(&self) -> &EventLog {
        &self.event_log
    }

    /// Take the events recorded since the last take. A long-running consumer
    /// that forwards them takes them, so the log does not grow for the life of
    /// the process.
    pub fn take_events(&mut self) -> Vec<ProbeEvent> {
        self.event_log.take()
    }

    /// Simulated time so far (ms).
    #[must_use]
    pub fn sim_time_ms(&self) -> u64 {
        self.clock.sim_time_ms()
    }

    /// The sim-clock tick interval (ms) — the per-tick sim-time step.
    #[must_use]
    pub fn tick_interval_ms(&self) -> u64 {
        self.clock.tick_interval_ms()
    }

    /// The clock playback rate (advisory; the runtime loop paces wall-time by it).
    #[must_use]
    pub fn rate(&self) -> f64 {
        self.clock.rate()
    }

    /// Whether the sim clock is paused (the runtime loop freezes ticking).
    #[must_use]
    pub fn is_paused(&self) -> bool {
        self.clock.is_paused()
    }

    /// Set the clock playback rate (e.g. 2.0 = twice real-time).
    ///
    /// # Errors
    /// Propagates [`probe_clock::ClockError`] for a non-positive rate.
    pub fn set_rate(&mut self, rate: f64) -> Result<(), probe_clock::ClockError> {
        self.clock.set_rate(rate)?;
        self.orders.anchor_deadlines(self.clock_reading());
        Ok(())
    }

    /// Pause the sim clock.
    ///
    /// # Errors
    /// Propagates [`probe_clock::ClockError`] if already paused.
    pub fn pause(&mut self) -> Result<(), probe_clock::ClockError> {
        self.clock.pause()
    }

    /// Resume the sim clock.
    ///
    /// # Errors
    /// Propagates [`probe_clock::ClockError`] if not paused.
    pub fn resume(&mut self) -> Result<(), probe_clock::ClockError> {
        self.clock.resume()?;
        self.orders.anchor_deadlines(self.clock_reading());
        Ok(())
    }

    /// Accept and start a mission.
    ///
    /// # Errors
    /// Returns the domain error if the mission cannot transition to `Running`.
    pub fn submit_mission(&mut self, mut mission: Mission) -> Result<(), crate::FleetDomainError> {
        mission.start()?;
        let event = ProbeEvent::MissionStarted {
            envelope: self.envelope(),
            mission_id: mission.id().to_string(),
        };
        self.append(event);
        self.missions.push(mission);
        Ok(())
    }

    // ── Order axis ──────────────────────────────────────────────────────────

    /// Accept an upstream order: record it, convert it to missions, start them.
    ///
    /// Emits `OrderReceived` at the instant the fleet takes ownership — that
    /// timestamp is the fleet's own clock reading and every later duration is
    /// measured from it, so it is recorded before any conversion work.
    ///
    /// # Errors
    /// Propagates the domain error if conversion or mission start fails.
    pub fn submit_order(
        &mut self,
        order: Order,
        external_id: impl Into<String>,
    ) -> Result<Vec<MissionId>, crate::FleetDomainError> {
        let order_id = order.id();
        let event = ProbeEvent::OrderReceived {
            envelope: self.envelope(),
            order_id: order_id.to_string(),
            source: order.source().as_wire().to_owned(),
        };
        self.append(event);

        let ports = self
            .world
            .as_ref()
            .map_or_else(PortMap::default, |w| w.ports().clone());
        let missions = plan_missions(&order, &ports)?;
        // Stamp the exposure deadline from the payload type's master data
        // before the order moves into the manager. The arrival clock the deadline
        // is measured from is this fleet's own reading — the same instant
        // `OrderReceived` was appended above.
        let deadline_ms = self.order_deadline(&order);
        self.orders.accept(order, external_id, deadline_ms);
        self.orders.anchor_deadline(order_id, self.clock_reading());

        let mut mission_ids = Vec::with_capacity(missions.len());
        for mission in missions {
            mission_ids.push(mission.id());
            self.submit_mission(mission)?;
        }
        self.orders.link(order_id, mission_ids.clone())?;
        Ok(mission_ids)
    }

    /// The absolute sim-time by which `order` must finish, or `None` when its
    /// payload type declares no exposure limit.
    ///
    /// Only transport orders carry a payload; the other kinds have nothing to
    /// over-expose, so they are never given a deadline. Measured from **now** —
    /// the fleet's clock at intake, the authority for every derived duration.
    fn order_deadline(&self, order: &Order) -> Option<u64> {
        let OrderIntent::Transport { payload_type, .. } = &order.spec().intent else {
            return None;
        };
        let secs = self.payload_deadlines.max_exposure_secs(payload_type)?;
        Some(
            self.clock
                .sim_time_ms()
                .saturating_add(secs.saturating_mul(1_000)),
        )
    }

    /// Orders the fleet is carrying, and finished ones not yet retired.
    #[must_use]
    pub fn orders(&self) -> &[OrderRecord] {
        self.orders.records()
    }

    /// Orders already retired, newest last, for the console's order lane: a
    /// finished order does not vanish from it the moment the ledger holds it.
    pub fn recent_orders(&self) -> impl Iterator<Item = &OrderRecord> {
        self.recent.iter()
    }

    /// Retire finished orders only once the ledger writer reports them
    /// committed ([`retire_finished`](Self::retire_finished)), instead of by
    /// count. For a core whose order changes go to a ledger.
    pub fn retire_on_commit(&mut self) {
        self.retirement = Retirement::OnCommit;
    }

    /// Let go of what only served work that is over (ADR-077 ⑧).
    ///
    /// With [`retire_on_commit`](Self::retire_on_commit), the finished orders in
    /// `committed` leave (to the console's recent window); the ledger answers for
    /// them from here on. Then every finished mission no held order names leaves
    /// with its robot pins, and so do its task pins.
    ///
    /// Called between ticks, not inside one: a mission that finished in the last
    /// tick has had its events described for the console by then.
    pub fn retire_finished(&mut self, committed: &[Uuid]) {
        if self.retirement == Retirement::OnCommit && !committed.is_empty() {
            let ids: HashSet<Uuid> = committed.iter().copied().collect();
            for record in self.orders.retire(&ids) {
                if self.recent.len() == TERMINAL_ORDER_RETENTION {
                    self.recent.pop_front();
                }
                self.recent.push_back(record);
            }
        }
        let named: HashSet<MissionId> = self
            .orders
            .records()
            .iter()
            .flat_map(|r| r.missions().iter().copied())
            .collect();
        let mut gone: Vec<Mission> = Vec::new();
        let mut kept = Vec::with_capacity(self.missions.len());
        for mission in std::mem::take(&mut self.missions) {
            if mission.state().is_terminal() && !named.contains(&mission.id()) {
                gone.push(mission);
            } else {
                kept.push(mission);
            }
        }
        self.missions = kept;
        for mission in gone {
            let id = mission.id();
            self.mission_robot.remove(&id);
            if let Some(unclaimed) = &mut self.unclaimed {
                unclaimed.missions.remove(&id);
            }
            for task in mission.dag().tasks() {
                let task = task.id().as_uuid();
                self.task_robot.remove(&task);
                self.signaled_holds.remove(&task);
                self.note_ended_tasks([task]);
            }
        }
    }

    /// Remember `tasks` as ended work, so a robot still reporting one is told
    /// to stop. The oldest are forgotten past [`ENDED_TASK_RETENTION`].
    fn note_ended_tasks(&mut self, tasks: impl IntoIterator<Item = Uuid>) {
        let (order, set) = &mut self.ended_tasks;
        for task in tasks {
            if !set.insert(task) {
                continue;
            }
            order.push_back(task);
            if order.len() > ENDED_TASK_RETENTION
                && let Some(old) = order.pop_front()
            {
                set.remove(&old);
            }
        }
    }

    /// Boundary kind to domain kind — the port must not depend on this crate.
    fn host_step_kind(kind: probe_host_interface::HostStepKind) -> StepKind {
        use probe_host_interface::HostStepKind;
        match kind {
            HostStepKind::Pick => StepKind::Pick,
            HostStepKind::Drop => StepKind::Drop,
            HostStepKind::WorkInstruction => StepKind::WorkInstruction,
            // `HostStepKind` is `#[non_exhaustive]`: a kind this build does not
            // know is a move to that node, never a payload action we invented.
            _ => StepKind::Move,
        }
    }

    /// Boundary step to domain step.
    fn host_step(step: probe_host_interface::HostOrderStep) -> OrderStep {
        OrderStep::new(Self::host_step_kind(step.kind), step.target)
    }

    /// The order aggregate under the id the intake already wrote to the ledger
    /// (ADR-077), or a fresh one when the order came in without it.
    fn new_order(source: OrderSource, spec: OrderSpec, minted: Option<Uuid>) -> Order {
        let order = Order::new(source, spec);
        match minted {
            Some(id) => order.with_id(OrderId::from_uuid(id)),
            None => order,
        }
    }

    /// The order aggregate for `host_order`'s intent alone (no steps, no pin).
    fn order_from_host(source: OrderSource, host_order: &HostOrder) -> Order {
        let spec = OrderSpec::from_intent(host_order.intent.clone())
            .with_priority(host_order.priority)
            .with_extra_json(host_order.extra_json.clone());
        Self::new_order(source, spec, host_order.order_id)
    }

    /// Close an order the fleet took in but could not stand up as `Failed`, so
    /// it is recorded and reported rather than left silent (ADR-077).
    fn fail_intake(&mut self, order: Order, external_id: &str, detail: String) -> ProcessOutcome {
        tracing::warn!("order {external_id} failed at intake: {detail}");
        let order_id = order.id();
        if !self
            .orders
            .records()
            .iter()
            .any(|r| r.order().id() == order_id)
        {
            self.orders.accept(order, external_id, None);
        }
        if let Err(e) = self.orders.fail_unstarted(order_id) {
            tracing::warn!("order {external_id} could not be closed as failed: {e}");
        }
        let event = ProbeEvent::OrderFailed {
            envelope: self.envelope(),
            order_id: order_id.to_string(),
            error: detail.clone(),
        };
        self.append(event);
        ProcessOutcome::Failed { order_id, detail }
    }

    /// Capabilities **one** robot must have for this sequence to be runnable.
    ///
    /// Read from the same place the planner reads it
    /// ([`StepKind::action_capability`]), so admission cannot come to a
    /// different conclusion than allocation.
    ///
    /// Navigation is always in: the first step always plans a drive (nothing is
    /// standing at its target yet). An order that names no steps therefore needs
    /// navigation alone.
    fn required_capabilities(steps: &[probe_host_interface::HostOrderStep]) -> Vec<&'static str> {
        let mut needed = vec![capability::NAVIGATION];
        for step in steps {
            if let Some(cap) = Self::host_step_kind(step.kind).action_capability()
                && !needed.contains(&cap)
            {
                needed.push(cap);
            }
        }
        needed
    }

    /// Drain the upstream system's pending orders and take them in — or refuse
    /// them, saying why (ADR-034).
    ///
    /// A failing upstream is logged and retried next tick: the tick must not
    /// stop because the system above us did.
    fn intake_orders(&mut self, inputs: &[RobotInput]) {
        // Before the handover an order would be judged on a world and roster
        // that are not there yet; it stays queued until they are.
        if self.awaiting_handover {
            return;
        }
        // Accepted before a restart, so taken in before anything newer, and only
        // once the fleet can judge it: `FleetNotReady` would be the restart's
        // timing, not the order's fault. A console order has no upstream to
        // report to, the same as when it was entered.
        let restored = if self.ready_to_judge(inputs) {
            std::mem::take(&mut self.restored_intake)
        } else {
            Vec::new()
        };
        for (source, host_order) in restored {
            let external_id = host_order.external_id.clone();
            let outcome = self.process_order_on_admission_world(source, host_order, inputs);
            if source != OrderSource::Console {
                self.report_outcome(&external_id, &outcome);
            }
        }
        let dt_ms = self.clock.tick_interval_ms();
        let (polled, source) = {
            let Some(host) = self.host.as_mut() else {
                return;
            };
            host.advance(dt_ms);
            // The source is the one the adapter declared, not one read per message.
            // Trusting each message would let a simulator call itself the MES, and the
            // ledger's source would become a self-report rather than evidence.
            let source = OrderSource::from(host.system());
            match host.poll_orders() {
                Ok(orders) => (orders, source),
                Err(e) => {
                    tracing::warn!("order poll failed: {e}");
                    return;
                }
            }
        };
        for host_order in polled {
            // Report the fate back to the upstream that polled us — the seam the
            // console path does **not** cross (see [`process_order`](Self::process_order)).
            // Keep the id: `process_order` consumes the order.
            let external_id = host_order.external_id.clone();
            let outcome = self.process_order_on_admission_world(source, host_order, inputs);
            self.report_outcome(&external_id, &outcome);
        }
    }

    /// Judge one inbound order and, if admitted, stand it up — the shared body
    /// behind both the host-drain loop ([`intake_orders`](Self::intake_orders))
    /// and the console command ([`submit_console_order`](Self::submit_console_order)),
    /// so an order typed at the console and one polled from order-sim are
    /// admitted by the very same rules and written to the ledger in one place.
    ///
    /// Records and the events the live view reads happen here for both callers;
    /// the upstream **status report** does not — that is the host-drain path's
    /// alone ([`report_outcome`](Self::report_outcome)), because a console order
    /// has no upstream to notify (the operator reads the returned
    /// [`ProcessOutcome`] directly).
    fn process_order(
        &mut self,
        source: OrderSource,
        mut host_order: HostOrder,
        inputs: &[RobotInput],
    ) -> ProcessOutcome {
        // A job template keeps its steps outside the order, so expand them **before**
        // admission and planning. Once filled in, admission's capability check reads
        // the steps, and from there on the order takes the same path as one whose
        // upstream supplied the steps. An unknown template or an unbound slot closes
        // as a rejection rather than flowing on as a silently empty plan.
        let expansion = match &host_order.intent {
            OrderIntent::JobTemplate {
                template_id,
                bindings,
            } => Some(self.templates.expand(template_id, bindings)),
            _ => None,
        };
        if let Some(result) = expansion {
            match result {
                Ok(steps) => host_order.steps = steps,
                Err(err) => {
                    let reason = match err {
                        TemplateError::Unknown => RejectionReason::UnknownJobTemplate,
                        TemplateError::Unbound { .. } => RejectionReason::UnboundTemplateBinding,
                    };
                    return self.reject_order(source, &host_order, reason);
                }
            }
        }
        // Admission, planning and the actions all read the places by the names the
        // site knows them by; a refusal keeps the order as the upstream wrote it.
        let named = self.with_canonical_places(&host_order);
        if let Err(reason) = self.admit(&named, inputs) {
            // Reject before building anything: the ledger records only the intent
            // (no steps, no pin).
            return self.reject_order(source, &host_order, reason);
        }
        host_order = named;
        // A software update is one independent mission per robot (Order:Mission 1:N),
        // each driving its robot to the nearest service point and holding it there.
        // The general path that expands transport steps cannot build that shape, so it
        // has its own path (pinned before dispatch, then park and hold).
        if matches!(host_order.intent, OrderIntent::SoftwareUpdate { .. }) {
            return self.intake_software_update(source, &host_order, inputs);
        }
        // If the order names a robot, bind the missions to it as soon as they stand. Waiting for `mission_robot` to fill at the first
        // dispatch would let any robot take the work in between and make the pin
        // meaningless. The name (serial) is resolved to a session id here and
        // pre-bound below. `admit` already rejects an unresolved robot, so a named
        // robot is `Some` here.
        let pinned = host_order
            .pinned_robot()
            .and_then(|serial| Self::resolve_robot(serial, inputs));
        let HostOrder {
            external_id,
            intent,
            priority,
            extra_json,
            steps,
            order_id: minted,
            ..
        } = host_order;
        // The intent crosses over whole, so a new order kind needs no change here.
        let spec = OrderSpec::from_intent(intent)
            .with_priority(priority)
            .with_extra_json(extra_json)
            .with_steps(steps.into_iter().map(Self::host_step).collect());
        let order = Self::new_order(source, spec, minted);
        let order_id = order.id();
        match self.submit_order(order.clone(), external_id.clone()) {
            Ok(mission_ids) => {
                // Pre-bind the named robot to the missions. With the entry already filled,
                // the later `or_insert` in `confirm_dispatch` is a no-op — dispatch does not
                // move the binding (the order chose the pin).
                if let Some(robot_id) = pinned {
                    for mission_id in &mission_ids {
                        self.mission_robot.entry(*mission_id).or_insert(robot_id);
                    }
                }
                ProcessOutcome::Accepted {
                    order_id,
                    mission_ids,
                }
            }
            Err(e) => self.fail_intake(
                order,
                &external_id,
                format!("order could not be taken in: {e}"),
            ),
        }
    }

    /// Take one order the operator entered at the console and return what
    /// happened, synchronously.
    ///
    /// The same `process_order` as an upstream order, but
    /// stamped [`OrderSource::Console`] and with no upstream status report — the
    /// operator gets the verdict as the return value, and the console's live view
    /// shows the order (or its rejection) from the records `process_order` wrote.
    pub fn submit_console_order(
        &mut self,
        host_order: HostOrder,
        inputs: &[RobotInput],
    ) -> ProcessOutcome {
        self.process_order_on_admission_world(OrderSource::Console, host_order, inputs)
    }

    /// Report an order's fate to the upstream that submitted it — the host-drain
    /// path's step, not the console's (a console order's submitter is the human
    /// reading the returned [`ProcessOutcome`], with no host to notify).
    fn report_outcome(&mut self, external_id: &str, outcome: &ProcessOutcome) {
        match outcome {
            ProcessOutcome::Accepted { order_id, .. } => {
                self.report_upstream(external_id, *order_id, HostOrderState::Processing, None);
            }
            ProcessOutcome::Rejected { order_id, reason } => {
                let sim_time_ms = self.clock.sim_time_ms();
                self.send_report(&OrderStatusReport::rejected(
                    external_id,
                    order_id.as_uuid(),
                    (*reason).into(),
                    sim_time_ms,
                ));
            }
            ProcessOutcome::Failed { order_id, detail } => {
                self.report_upstream(
                    external_id,
                    *order_id,
                    HostOrderState::Failed,
                    Some(detail.clone()),
                );
            }
        }
    }

    /// Resolve a software-update order's target robots to `(session id, serial,
    /// park node)` — the robot each serial names and the service point nearest it
    /// by graph distance.
    ///
    /// Used by **both** [`admit`](Self::admit) (to judge) and
    /// [`intake_software_update`](Self::intake_software_update) (to build), so the
    /// verdict and the missions cannot disagree — a target that admit accepted is
    /// a target intake can stand somewhere. `UnknownRobot` if a serial names no
    /// connected robot; `NoServicePoint` if a target cannot reach one.
    fn resolve_sw_update_targets(
        world: &WorldContext,
        robots: &[String],
        inputs: &[RobotInput],
    ) -> Result<Vec<(Uuid, String, String)>, RejectionReason> {
        robots
            .iter()
            .map(|serial| {
                let robot_id =
                    Self::resolve_robot(serial, inputs).ok_or(RejectionReason::UnknownRobot)?;
                let input = inputs
                    .iter()
                    .find(|i| i.robot_id == robot_id)
                    .ok_or(RejectionReason::UnknownRobot)?;
                // From each node it can set off for, the service point nearest that
                // node; the one nearest the robot by route wins.
                let park = world
                    .starts(input)
                    .into_iter()
                    .filter_map(|(from, lead)| {
                        let park = world.nearest_service_point(&from, follows_curves(input))?;
                        let route = if park == from {
                            0.0
                        } else {
                            world
                                .route_for(&from, park, follows_curves(input))
                                .ok()?
                                .total_cost
                        };
                        Some((lead + route, park.to_owned()))
                    })
                    .min_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(&b.1)))
                    .map(|(_, park)| park)
                    .ok_or(RejectionReason::NoServicePoint)?;
                Ok((robot_id, serial.clone(), park))
            })
            .collect()
    }

    /// The mission that parks one robot at its service point for a software
    /// update and then **holds** it there: a drive to `park`, then a
    /// `software-update` task that never self-completes — once dispatched it keeps
    /// the robot's `current_task` occupied, out of the dispatch pool, until
    /// Solution reports the install finished
    /// ([`complete_software_update`](Self::complete_software_update)). Pinned to the
    /// robot by the caller, so `allocate_pinned` hands both legs to it and no other
    /// — the shape charging uses, without a second exclusion map.
    fn software_update_mission(release_id: &str, serial: &str, park: &str) -> Mission {
        let nav = Task::new(NAVIGATE)
            .with_target(park)
            .with_capability(capability::NAVIGATION);
        let hold = Task::new(SOFTWARE_UPDATE)
            .with_target(park)
            .with_param("release_id", serde_json::json!(release_id))
            .with_dependency(nav.id());
        #[expect(
            clippy::expect_used,
            reason = "unreachable: two tasks with a single forward dependency cannot form a cycle."
        )]
        let dag = TaskDag::new(vec![nav, hold]).expect("linear two-task DAG is acyclic");
        let source = serde_json::json!({
            "kind": "software_update",
            "release_id": release_id,
            "robot": serial,
            "park": park,
        });
        Mission::new(
            MissionSpec::new(format!("SW update {release_id} → {serial}"))
                .with_name_code(
                    "sw_update_robot",
                    alarm_params([
                        ("release", release_id.to_owned()),
                        ("robot", serial.to_owned()),
                    ]),
                )
                .with_source(source),
            dag,
        )
    }

    /// Take in a software-update order: one **pinned park-and-hold** mission per
    /// target robot (Order:Mission 1:N). The pin is set the moment each mission is
    /// submitted — before the first dispatch — so the tick's `allocate_pinned`
    /// gives that mission's drive (and then its hold) to the named robot only.
    ///
    /// `admit` already proved every target resolves; the re-resolution here
    /// refuses rather than panicking if the world changed between admit and now.
    fn intake_software_update(
        &mut self,
        source: OrderSource,
        order: &HostOrder,
        inputs: &[RobotInput],
    ) -> ProcessOutcome {
        let OrderIntent::SoftwareUpdate { release_id, robots } = &order.intent else {
            return self.fail_intake(
                Self::order_from_host(source, order),
                &order.external_id,
                "not a software-update order".to_owned(),
            );
        };
        // Resolved to an owned result so the world borrow ends before the
        // refuse / submit mutations below.
        let resolved = self
            .world
            .as_ref()
            .map(|world| Self::resolve_sw_update_targets(world, robots, inputs));
        let Some(resolved) = resolved else {
            return self.fail_intake(
                Self::order_from_host(source, order),
                &order.external_id,
                "no world to park the robots in".to_owned(),
            );
        };
        let targets = match resolved {
            Ok(targets) => targets,
            Err(reason) => return self.reject_order(source, order, reason),
        };

        let spec = OrderSpec::from_intent(order.intent.clone())
            .with_priority(order.priority)
            .with_extra_json(order.extra_json.clone());
        let aggregate = Self::new_order(source, spec, order.order_id);
        let order_id = aggregate.id();
        let received = ProbeEvent::OrderReceived {
            envelope: self.envelope(),
            order_id: order_id.to_string(),
            source: aggregate.source().as_wire().to_owned(),
        };
        self.append(received);
        // No exposure deadline: a software-update order carries no payload, so
        // there is nothing to over-expose.
        self.orders
            .accept(aggregate, order.external_id.clone(), None);

        let mut mission_ids = Vec::with_capacity(targets.len());
        for (robot_id, serial, park) in &targets {
            let mission = Self::software_update_mission(release_id, serial, park);
            let mission_id = mission.id();
            // Pin before dispatch: bind the robot just before the mission is submitted,
            // so `begin_tick`'s partition sends this mission's tasks to `allocate_pinned` only.
            self.mission_robot.insert(mission_id, *robot_id);
            if let Err(e) = self.submit_mission(mission) {
                tracing::warn!("software-update mission for {serial} could not start: {e}");
                self.mission_robot.remove(&mission_id);
                continue;
            }
            mission_ids.push(mission_id);
        }
        if let Err(e) = self.orders.link(order_id, mission_ids.clone()) {
            tracing::warn!(
                "software-update order {} could not link its missions: {e}",
                order.external_id
            );
        }
        ProcessOutcome::Accepted {
            order_id,
            mission_ids,
        }
    }

    /// Judge an incoming order against the fleet's own world (ADR-034).
    ///
    /// The order of the checks is the meaning: what cannot be answered comes
    /// first (no world → nothing else is knowable), then the request's own
    /// properties, then the load guard, and only then the world queries that
    /// cost something.
    ///
    /// Only the **upstream** path is judged. [`submit_order`](Self::submit_order)
    /// stays unguarded: that is an operator or a test saying "take this", and
    /// admission is the answer to "should we", not "can we".
    /// Whether an order can be judged at all: a world, at least one robot, and
    /// not stopping for its solution (stopped, nothing is taken until the next
    /// solution starts). Otherwise the verdict is `FleetNotReady`.
    fn ready_to_judge(&self, inputs: &[RobotInput]) -> bool {
        self.world.is_some() && !self.stopping && !self.awaiting_handover && !inputs.is_empty()
    }

    /// `order` with every place it names written by the id the site knows it by,
    /// under the site's `order_targets` option.
    fn with_canonical_places(&self, order: &HostOrder) -> HostOrder {
        let mut order = order.clone();
        let Some(world) = self.world.as_ref() else {
            return order;
        };
        let naming = self.site.order_targets;
        let name = |place: &str| world.canonical_place(place, naming).to_owned();
        match &mut order.intent {
            OrderIntent::Transport {
                origin,
                destination,
                ..
            } => {
                *origin = name(origin.as_str());
                *destination = name(destination.as_str());
            }
            OrderIntent::Move { destination, .. } => *destination = name(destination.as_str()),
            _ => {}
        }
        for step in &mut order.steps {
            step.target = name(step.target.as_str());
        }
        order
    }

    /// The places of `steps` must all be somewhere a robot can stand now, and
    /// each must be reachable from the one before it: the order runs them in
    /// sequence. Every place is asked before any route, the verdicts' order.
    fn judge_step_places(
        world: &WorldContext,
        steps: &[probe_host_interface::HostOrderStep],
    ) -> Result<(), RejectionReason> {
        let nodes = steps
            .iter()
            .map(|step| world.place_node(&step.target))
            .collect::<Option<Vec<_>>>()
            .ok_or(RejectionReason::DestinationUnavailable)?;
        for leg in nodes.windows(2) {
            if leg[0] != leg[1] && world.route(leg[0], leg[1]).is_err() {
                return Err(RejectionReason::NoRoute);
            }
        }
        Ok(())
    }

    /// Refuses an order that moves a robot into a dock, by a port or a contact
    /// node, in a step or, without steps, as its destination. A move goes to a
    /// place, never into a dock: a robot goes into one only through a pick or drop
    /// at its port, with the handshake. See ADR-094.
    fn judge_moves(world: &WorldContext, order: &HostOrder) -> Result<(), RejectionReason> {
        let into_dock = |place: &str| world.dock_at(place).is_some();
        let into = if order.steps.is_empty() {
            matches!(&order.intent, OrderIntent::Move { destination, .. } if into_dock(destination))
        } else {
            order
                .steps
                .iter()
                .any(|s| Self::host_step_kind(s.kind) == StepKind::Move && into_dock(&s.target))
        };
        if into {
            return Err(RejectionReason::MoveIntoDock);
        }
        Ok(())
    }

    fn admit(&self, order: &HostOrder, inputs: &[RobotInput]) -> Result<(), RejectionReason> {
        let Some(world) = self.world.as_ref().filter(|_| self.ready_to_judge(inputs)) else {
            return Err(RejectionReason::FleetNotReady);
        };
        // A refused order was never taken, so re-issuing its id is the
        // upstream's valid next move — only orders we took count. With a ledger
        // the intake answers a taken id before the tick (a resend of the same
        // order gets its first receipt); this covers volatile intake, which keeps
        // no content to compare.
        if self.orders.holds(&order.external_id) {
            return Err(RejectionReason::ExternalIdConflict);
        }
        if self.orders.live_count() >= self.max_live_orders {
            return Err(RejectionReason::QueueOverflow);
        }
        // Either endpoint missing is the same fault: the order names a place
        // this world does not have. An endpoint may name a **port**, which
        // resolves to the contact node the robot stands on — routing stays node to
        // node either way.
        //
        // Steps, when the order has them, are what runs — the intent's endpoints
        // are not — so they are what is judged; a job template reaches here already
        // expanded into steps. Without steps each kind asks something different. A
        // transport needs both ends and a route between them, but a move has **one
        // destination** — with no origin there is nothing to ask "no route" about
        // (the robot starts from wherever it is now).
        let judged_by_steps = !order.steps.is_empty();
        if judged_by_steps {
            Self::judge_step_places(world, &order.steps)?;
        }
        match &order.intent {
            OrderIntent::Transport {
                origin,
                destination,
                ..
            } if !judged_by_steps => {
                let (Some(origin), Some(destination)) =
                    (world.place_node(origin), world.place_node(destination))
                else {
                    return Err(RejectionReason::DestinationUnavailable);
                };
                if world.route(origin, destination).is_err() {
                    return Err(RejectionReason::NoRoute);
                }
            }
            OrderIntent::Move { destination, .. } => {
                if !judged_by_steps && world.place_node(destination).is_none() {
                    return Err(RejectionReason::DestinationUnavailable);
                }
            }
            OrderIntent::SoftwareUpdate { robots, .. } => {
                // Every target robot needs a safe place to stand: if a named robot is not
                // in the fleet (`UnknownRobot`) or no service point is reachable from it
                // (`NoServicePoint`), the order does not start. The same resolver as intake
                // uses builds the missions, so the verdict and the build cannot disagree.
                Self::resolve_sw_update_targets(world, robots, inputs)?;
            }
            // A transport with steps and a job template were judged on their steps above.
            _ => {}
        }
        Self::judge_moves(world, order)?;
        // A named robot that is not in the fleet is refused. Silently handing the
        // work to any robot would make the pin meaningless while the ledger claims
        // it was honoured. With no robot named, the fleet chooses.
        if let Some(serial) = order.pinned_robot()
            && Self::resolve_robot(serial, inputs).is_none()
        {
            return Err(RejectionReason::UnknownRobot);
        }
        // One robot must field all of it, not one each: a mission's legs cannot
        // be split across robots (`mission_robot`), so "someone can drive,
        // someone else can lift" is not an answer to whether this can run.
        let mut needed = Self::required_capabilities(&order.steps);
        let mut handed_over = false;
        for step in &order.steps {
            // Only a pick or a drop runs the port's handshake; a work instruction
            // at the same port does not, as dispatch and `mission_pio` agree.
            let kind = Self::host_step_kind(step.kind);
            let hands_over = matches!(kind, StepKind::Pick | StepKind::Drop);
            if hands_over && !world.port_takes(&step.target, kind == StepKind::Pick) {
                return Err(RejectionReason::PortDirectionMismatch);
            }
            // The first pick or drop being a drop means the payload is already
            // aboard a robot. Which one only the upstream knows (ADR-035 A2-4).
            if hands_over
                && kind == StepKind::Drop
                && !handed_over
                && order.pinned_robot().is_none()
            {
                return Err(RejectionReason::DropWithoutRobot);
            }
            handed_over |= hands_over;
            if let Some(pio) = world.pio_capability_of(&step.target).filter(|_| hands_over)
                && !needed.contains(&pio)
            {
                needed.push(pio);
            }
        }
        // The docks it drives into count the same way: a robot whose model cannot
        // drive one of them cannot run it.
        let docks = Self::order_docks(world, order);
        // A transport names what it carries: a type the solution does not declare
        // is refused, and only a robot that carries it can run it. See ADR-086.
        let payload = Self::transport_payload(order);
        if payload.is_some_and(|p| self.payload_facts.unknown(p)) {
            return Err(RejectionReason::UnknownPayloadType);
        }
        // A named robot runs it alone, so it alone is judged: another robot that
        // could is no reason to give the work to one that cannot.
        let pinned = order.pinned_robot();
        if !inputs
            .iter()
            .filter(|robot| {
                pinned.is_none_or(|serial| robot.serial_number.as_deref() == Some(serial))
            })
            .any(|robot| {
                needed.iter().all(|cap| robot.capabilities.has(cap))
                    && Self::drives_docks(robot, docks.iter())
                    && payload.is_none_or(|p| {
                        self.payload_facts
                            .carries(robot.serial_number.as_deref(), p)
                    })
            })
        {
            return Err(RejectionReason::NoCapableRobot);
        }
        // Not "the robot for this order" — allocation has not happened yet.
        // If nobody knows where they are, nobody can be routed from anywhere.
        if !inputs.iter().any(|robot| robot.localized) {
            return Err(RejectionReason::PositionUnknown);
        }
        Ok(())
    }

    /// Record a refused order and emit `OrderRejected`, returning the verdict.
    ///
    /// The row is kept rather than dropped: a refusal the operator cannot see
    /// is indistinguishable from an order that never arrived. No `OrderReceived`
    /// is emitted — the fleet never took ownership. Telling the **upstream** why
    /// is the caller's ([`report_outcome`](Self::report_outcome)); a console
    /// order has none, so this stays report-free and returns the reason instead.
    fn reject_order(
        &mut self,
        source: OrderSource,
        host_order: &HostOrder,
        reason: RejectionReason,
    ) -> ProcessOutcome {
        // Reject before building anything: the ledger records only the intent
        // (no steps, no pin).
        let order = Self::order_from_host(source, host_order);
        let order_id = order.id();
        // No deadline: a rejected order is terminal at once (never started), so
        // the exposure clock never runs.
        self.orders
            .accept(order.clone(), host_order.external_id.as_str(), None);
        if let Err(e) = self.orders.reject(order_id, reason) {
            return self.fail_intake(
                order,
                &host_order.external_id,
                format!("order could not be refused: {e}"),
            );
        }
        let event = ProbeEvent::OrderRejected {
            envelope: self.envelope(),
            order_id: order_id.to_string(),
            reason: reason.name().to_string(),
        };
        self.append(event);
        ProcessOutcome::Rejected { order_id, reason }
    }

    /// Drain the upstream's cancellations and act on them (ADR-034).
    ///
    /// Returns the `CancelTask` interrupts the I/O layer must deliver — a
    /// withdrawn order whose robots keep driving is not withdrawn.
    fn intake_cancellations(&mut self) -> Vec<InterruptIntent> {
        let mut asked = std::mem::take(&mut self.waiting_withdrawals);
        if let Some(host) = self.host.as_mut() {
            match host.poll_cancellations() {
                Ok(ids) => asked.extend(ids),
                Err(e) => tracing::warn!("cancellation poll failed: {e}"),
            }
        }
        // A second withdrawal of a carried order settles its hold, so the same
        // one arriving twice in a tick (restored and sent again) must count once.
        let mut once = HashSet::new();
        asked.retain(|external_id| once.insert(external_id.clone()));
        let mut interrupts = Vec::new();
        for external_id in asked {
            let Some((order_id, missions)) = self
                .orders
                .records()
                .iter()
                .find(|r| r.external_id() == external_id && !r.order().state().is_terminal())
                .map(|r| (r.order().id(), r.missions().to_vec()))
            else {
                // A cancellation for an order that is unknown or already
                // finished is not an error: the upstream's view lags ours by
                // design. One whose order has yet to be taken in waits for it.
                if self.awaits_intake(&external_id)
                    && !self.waiting_withdrawals.contains(&external_id)
                {
                    self.waiting_withdrawals.push(external_id);
                }
                continue;
            };
            interrupts.extend(self.withdraw_order(
                order_id,
                &external_id,
                missions,
                EndReason::UpstreamCancel,
            ));
        }
        interrupts
    }

    /// Whether an order under `external_id` may still be on its way into the
    /// core: until the handover no order is taken in, and a restored one waits
    /// until the fleet can judge it.
    fn awaits_intake(&self, external_id: &str) -> bool {
        self.awaiting_handover
            || self
                .restored_intake
                .iter()
                .any(|(_, order)| order.external_id == external_id)
    }

    /// Hold the missions of an order ending for `cause` whose robot may carry
    /// the payload, and cancel the rest of its work; the order stays open until
    /// the held missions resume or are settled. `None` when nothing was held:
    /// the caller ends the order as before.
    fn hold_order(
        &mut self,
        missions: &[MissionId],
        cause: EndReason,
        outcome: HeldOutcome,
    ) -> Option<Vec<InterruptIntent>> {
        let to_intent = |(robot_id, task_id): (Uuid, Uuid)| InterruptIntent {
            robot_id,
            interrupt: Interrupt::CancelTask { task_id },
        };
        let mut interrupts = Vec::new();
        let mut held = false;
        for mission in missions {
            if let Some(pairs) = self.try_hold(*mission, cause, outcome) {
                held = true;
                interrupts.extend(pairs.into_iter().map(to_intent));
            }
        }
        if !held {
            return None;
        }
        for mission in missions {
            if self.held.contains_key(mission) {
                continue;
            }
            if let Ok(pairs) = self.withdraw_mission(*mission) {
                interrupts.extend(pairs.into_iter().map(to_intent));
            }
        }
        Some(interrupts)
    }

    /// Withdraw a live order: cancel it (in flight or before start), cancel its
    /// missions and tell the upstream. Returns the interrupts to deliver.
    fn withdraw_order(
        &mut self,
        order_id: OrderId,
        external_id: &str,
        missions: Vec<MissionId>,
        cause: EndReason,
    ) -> Vec<InterruptIntent> {
        // Already held: the upstream no longer wants the work, so the order ends
        // as withdrawn and where the payload went is the upstream's to handle.
        let settled: Vec<PayloadPlace> = missions
            .iter()
            .filter_map(|m| self.held.remove(m))
            .map(|hold| hold.place)
            .collect();
        if settled.is_empty() {
            let stage = if missions.iter().any(|m| self.mission_robot.contains_key(m)) {
                CancelKind::InFlight
            } else {
                CancelKind::BeforeStart
            };
            if let Some(interrupts) =
                self.hold_order(&missions, cause, HeldOutcome::Cancelled { stage })
            {
                return interrupts;
            }
        }
        let mut interrupts = Vec::new();
        // Only the fleet knows whether a robot took the work: `mission_robot`
        // holds the binding from the first dispatch onward. The order's own
        // state cannot tell — intake plans and links in one call, so
        // `Received` never lasts a tick.
        let carrier = missions
            .iter()
            .find_map(|m| self.mission_robot.get(m))
            .copied();
        let kind = if carrier.is_some() {
            CancelKind::InFlight
        } else {
            CancelKind::BeforeStart
        };
        if self.orders.cancel(order_id, kind).is_err() {
            return Vec::new();
        }
        let event = ProbeEvent::OrderCancelled {
            envelope: self.envelope(),
            order_id: order_id.to_string(),
            kind: kind.name().to_string(),
            robot_id: carrier.map(|id| id.to_string()),
        };
        self.append(event);

        // Taken before the loop consumes `missions`: the report names the
        // legs that existed when the withdrawal landed, which is what the
        // upstream needs to reconcile what it had already been told.
        let mission_uuids = missions.iter().map(MissionId::as_uuid).collect();
        let place = settled
            .into_iter()
            .next()
            .unwrap_or_else(|| self.order_place(&missions));

        // Planned-but-undispatched missions must go too, or the order is
        // withdrawn while its work is still queued. The order is already
        // terminal, so those missions resolving cannot re-resolve it into
        // `Failed`.
        for mission_id in missions {
            match self.withdraw_mission(mission_id) {
                Ok(pairs) => {
                    interrupts.extend(pairs.into_iter().map(|(robot_id, task_id)| {
                        InterruptIntent {
                            robot_id,
                            interrupt: Interrupt::CancelTask { task_id },
                        }
                    }));
                }
                Err(e) => tracing::warn!("mission cancel for {external_id}: {e}"),
            }
        }

        self.endings.remove(&order_id);
        let sim_time_ms = self.clock.sim_time_ms();
        self.send_report(
            &OrderStatusReport::cancelled(
                external_id,
                order_id.as_uuid(),
                kind.into(),
                sim_time_ms,
            )
            .with_missions(mission_uuids)
            .with_ending(Some(cause.into()), Some(place.into())),
        );
        interrupts
    }

    /// Expire the live orders whose payload outstayed its exposure limit,
    /// returning the interrupts the I/O layer must deliver — an overdue order
    /// whose robots keep driving is not withdrawn.
    ///
    /// The shape mirrors [`intake_cancellations`](Self::intake_cancellations):
    /// the trigger differs (the clock, not an upstream request) and the terminal
    /// state differs (`DeadlineExceeded`, not `Cancelled`), but end an order,
    /// interrupt its robots, and report upstream is the same three-step move.
    ///
    /// The `ProbeEvent` lane files this under `OrderFailed` — that lane has no
    /// deadline variant, the same reason a `PartiallyCompleted` order rides out
    /// as `OrderFailed` (see [`release_mission`](Self::release_mission)). The
    /// precise state travels the fanout row and the upstream report, where
    /// `DeadlineExceeded` is distinct. A `Danger` operator alarm is raised
    /// alongside it: an overrun is more urgent than a plain failure because the
    /// payload may be past a quality window.
    fn expire_overdue_orders(&mut self) -> Vec<InterruptIntent> {
        let now_ms = self.clock.sim_time_ms();
        let overdue = self.orders.overdue(now_ms);
        let mut interrupts = Vec::new();
        for (order_id, external_id, missions) in overdue {
            // A held order waits for its payload to be settled; the deadline
            // alarm was raised when it was held for it, or its hold says why.
            if missions
                .iter()
                .any(|m| self.held.contains_key(m) || self.redirects.contains_key(m))
            {
                continue;
            }
            // Held: the deadline alarm stands with the hold (`signal_order_holds`).
            if let Some(held) = self.hold_order(
                &missions,
                EndReason::DeadlineExceeded,
                HeldOutcome::DeadlineExceeded,
            ) {
                interrupts.extend(held);
                continue;
            }
            if self.orders.expire(order_id).is_err() {
                continue;
            }
            let place = self.order_place(&missions);
            let event = ProbeEvent::OrderFailed {
                envelope: self.envelope(),
                order_id: order_id.to_string(),
                error: "deadline exceeded".to_string(),
            };
            self.append(event);
            self.note_order_event(
                order_id,
                order_alarm::DEADLINE_CODE,
                order_alarm::DEADLINE_GRADE,
                format!("Order {external_id} passed its payload exposure deadline"),
                alarm_params([("order", external_id.clone())]),
            );

            // Planned-but-undispatched and in-flight missions both go: the order
            // is already terminal, so those missions resolving cannot re-resolve
            // it (`note_mission_finished` skips terminal orders).
            for mission_id in missions {
                match self.withdraw_mission(mission_id) {
                    Ok(pairs) => {
                        interrupts.extend(pairs.into_iter().map(|(robot_id, task_id)| {
                            InterruptIntent {
                                robot_id,
                                interrupt: Interrupt::CancelTask { task_id },
                            }
                        }));
                    }
                    Err(e) => tracing::warn!("mission cancel for overdue {external_id}: {e}"),
                }
            }
            self.endings.remove(&order_id);
            self.report_ended(
                &external_id,
                order_id,
                HostOrderState::DeadlineExceeded,
                Some("deadline exceeded".to_string()),
                Some(Ending {
                    reason: Some(EndReason::DeadlineExceeded),
                    place,
                    equipment: None,
                }),
            );
        }
        interrupts
    }

    /// Note a one-off fact about the fleet itself (source `fleet`), such as a
    /// run that ended unclean: on the timeline, not counted as an alarm, since
    /// nothing would clear it. See ADR-079.
    pub fn note_fleet_event(
        &mut self,
        code: &str,
        message: String,
        params: BTreeMap<String, String>,
    ) {
        self.note_event("fleet", code, order_alarm::FAILED_GRADE, message, params);
    }

    /// Raise a `Warning` about the fleet itself (source `fleet`) that stands
    /// while its condition lasts, or clear it with `None`.
    pub fn stand_fleet_alarm(
        &mut self,
        code: &str,
        text: Option<(String, BTreeMap<String, String>)>,
    ) {
        let now = self.clock.sim_time_ms();
        let alarm = text.map(|(message, params)| {
            Alarm::new(code, AlarmGrade::Warning, message, "fleet", now).with_params(params)
        });
        self.stand_alarm(code, "fleet", alarm);
    }

    /// Raise an alarm about `robot` (source = its id) that stands while a
    /// condition the runtime watches lasts, or clear it with `None`.
    pub fn stand_robot_alarm(
        &mut self,
        code: &str,
        robot: Uuid,
        grade: AlarmGrade,
        text: Option<(String, BTreeMap<String, String>)>,
    ) {
        let now = self.clock.sim_time_ms();
        let source = robot.to_string();
        let alarm = text.map(|(message, params)| {
            Alarm::new(code, grade, message, &source, now).with_params(params)
        });
        self.stand_alarm(code, &source, alarm);
    }

    /// The unfinished orders the ledger holds that this fleet could not read: a
    /// `Warning` stands while any is not settled ([`Self::settle_unreadable`]).
    pub fn note_unreadable_orders(&mut self, orders: Vec<Uuid>) {
        self.unreadable = orders;
        self.signal_unreadable();
    }

    fn signal_unreadable(&mut self) {
        let open: Vec<Uuid> = self
            .unreadable
            .iter()
            .copied()
            .filter(|order| !self.settled_unreadable.contains(order))
            .collect();
        let text = unreadable_orders_alarm(&open).map(|(_, message, params)| (message, params));
        self.stand_fleet_alarm(UNREADABLE_ORDERS_CODE, text);
    }

    /// Note an order that ended badly: on the timeline **alongside** the
    /// order's `OrderFailed`, with the grade its cause earns and the sentence the
    /// console words, but not counted as an alarm (see [`order_alarm`]).
    fn note_order_event(
        &mut self,
        order_id: OrderId,
        code: &str,
        grade: &str,
        message: String,
        params: BTreeMap<String, String>,
    ) {
        self.note_event(&order_id.to_string(), code, grade, message, params);
    }

    /// Appends a one-off fact about `source` as an `AlarmRaised` that does not
    /// stand: the control plane's own judgement, not a robot report (ADR-055).
    fn note_event(
        &mut self,
        source: &str,
        code: &str,
        grade: &str,
        message: String,
        params: BTreeMap<String, String>,
    ) {
        let envelope = self.envelope();
        self.append(ProbeEvent::AlarmRaised {
            envelope,
            source: source.to_owned(),
            alarm_code: code.to_owned(),
            grade: grade.to_owned(),
            message,
            origin: AlarmOrigin::Control.as_str().to_owned(),
            params,
            standing: false,
        });
    }

    /// Stand one alarm per order with a held mission, and the deadline alarm
    /// for one held because it overran; clear them once nothing of the order is
    /// held (resumed, settled, withdrawn or sent on). A person decides how a hold
    /// ends, but no reset releases it, so both read `Auto`.
    fn signal_order_holds(&mut self) {
        // order -> (external id, held as a restart suspect, held over its deadline)
        let mut held: BTreeMap<OrderId, (String, bool, bool)> = BTreeMap::new();
        for (mission, hold) in &self.held {
            let Some(record) = self
                .orders
                .records()
                .iter()
                .find(|r| r.missions().contains(mission))
            else {
                continue;
            };
            let entry = held
                .entry(record.order().id())
                .or_insert_with(|| (record.external_id().to_owned(), false, false));
            entry.1 |= hold.cause == EndReason::RestartSuspect;
            entry.2 |= hold.outcome == HeldOutcome::DeadlineExceeded;
        }
        let stale: Vec<(String, String)> = self
            .alarms
            .active_alarms()
            .filter(|a| {
                matches!(
                    a.code.as_str(),
                    order_alarm::HELD_CODE | order_alarm::DEADLINE_CODE
                )
            })
            .filter(|a| !held.keys().any(|order| order.to_string() == a.source))
            .map(|a| (a.code.to_string(), a.source.clone()))
            .collect();
        for (code, source) in stale {
            self.stand_alarm(&code, &source, None);
        }
        let now = self.clock.sim_time_ms();
        for (order_id, (external_id, restart_suspect, overdue)) in held {
            let source = order_id.to_string();
            let mut params = alarm_params([("order", external_id.clone())]);
            let message = if restart_suspect {
                params.insert("variant".to_owned(), "restart_suspect".to_owned());
                format!(
                    "Order {external_id} was under way when the fleet runs before kept dying — check it, then resume or settle it"
                )
            } else {
                format!(
                    "The robot of order {external_id} stopped while it may carry the payload — resume or settle it"
                )
            };
            let alarm = Alarm::new(
                order_alarm::HELD_CODE,
                AlarmGrade::Warning,
                message,
                &source,
                now,
            )
            .with_params(params)
            .with_recovery(AlarmRecovery::Auto);
            self.stand_alarm(order_alarm::HELD_CODE, &source, Some(alarm));
            let deadline = overdue.then(|| {
                Alarm::new(
                    order_alarm::DEADLINE_CODE,
                    AlarmGrade::Danger,
                    format!("Order {external_id} passed its payload exposure deadline"),
                    &source,
                    now,
                )
                .with_params(alarm_params([("order", external_id)]))
                .with_recovery(AlarmRecovery::Auto)
            });
            self.stand_alarm(order_alarm::DEADLINE_CODE, &source, deadline);
        }
    }

    /// Report an order's state to the upstream system (best effort).
    fn report_upstream(
        &mut self,
        external_id: &str,
        order_id: OrderId,
        state: HostOrderState,
        detail: Option<String>,
    ) {
        self.report_ended(external_id, order_id, state, detail, None);
    }

    /// Report an order's state with why it ended and where its payload is.
    fn report_ended(
        &mut self,
        external_id: &str,
        order_id: OrderId,
        state: HostOrderState,
        detail: Option<String>,
        ending: Option<Ending>,
    ) {
        let sim_time_ms = self.clock.sim_time_ms();
        // Read at report time rather than passed in: every caller of this would
        // otherwise have to remember to look the missions up, and the one that
        // forgot would report an order with no legs.
        let mission_ids = self
            .orders
            .missions_of(order_id)
            .iter()
            .map(MissionId::as_uuid)
            .collect();
        let (reason, place, equipment) = ending.map_or((None, None, None), |e| {
            (e.reason.map(Into::into), Some(e.place.into()), e.equipment)
        });
        let mut report =
            OrderStatusReport::new(external_id, order_id.as_uuid(), state, sim_time_ms)
                .with_missions(mission_ids)
                .with_ending(reason, place)
                .with_equipment_failure(equipment);
        report.detail = detail;
        self.send_report(&report);
    }

    /// Note why the order of `mission_id` is ending and where its payload is,
    /// unless a reason was noted first: the first cause is why it ended. The
    /// place is judged now, before the mission's tasks are cancelled.
    fn note_ending(&mut self, mission_id: MissionId, reason: EndReason) {
        let Some(order_id) = self
            .orders
            .records()
            .iter()
            .find(|r| r.missions().contains(&mission_id))
            .map(|r| r.order().id())
        else {
            return;
        };
        if self.endings.contains_key(&order_id) {
            return;
        }
        let place = self.ending_place(mission_id);
        let equipment = self
            .missions
            .iter()
            .find(|m| m.id() == mission_id)
            .and_then(|m| crate::payload_hold::reported_handshake(m, &self.handshake_failures))
            .map(|(step, report)| crate::payload_hold::host_equipment_failure(step, report));
        self.endings.insert(
            order_id,
            Ending {
                reason: Some(reason),
                place,
                equipment,
            },
        );
    }

    /// Where the payload of `mission_id` is as it ends without being held:
    /// the progress judgement, or the pickup when no robot took it.
    fn ending_place(&self, mission_id: MissionId) -> PayloadPlace {
        let Some(mission) = self.missions.iter().find(|m| m.id() == mission_id) else {
            return PayloadPlace::Unknown;
        };
        let robot = self.mission_robot.get(&mission_id).copied();
        let (_, place) = crate::payload_hold::judge_reported(
            mission,
            robot.unwrap_or_else(Uuid::nil),
            &self.failed_unstarted,
            &self.handshake_failures,
        );
        match place {
            PayloadPlace::OnRobot { .. } if robot.is_none() => PayloadPlace::Unknown,
            place => place,
        }
    }

    /// Where an order's payload is as the order ends without being held: that
    /// of its mission a robot took, else of its first.
    fn order_place(&self, missions: &[MissionId]) -> PayloadPlace {
        missions
            .iter()
            .find(|m| self.mission_robot.contains_key(m))
            .or_else(|| missions.first())
            .map_or(PayloadPlace::Origin { target: None }, |m| {
                self.ending_place(*m)
            })
    }

    /// The first and last targets of `mission`: its pickup and destination.
    fn end_targets(&self, mission: MissionId) -> (Option<String>, Option<String>) {
        let targets: Vec<Option<String>> = self
            .missions
            .iter()
            .find(|m| m.id() == mission)
            .map(|m| {
                let dag = m.dag();
                dag.topological_order()
                    .unwrap_or_default()
                    .into_iter()
                    .filter_map(|id| dag.task(id))
                    .map(|t| t.target().map(str::to_owned))
                    .collect()
            })
            .unwrap_or_default();
        (
            targets.first().cloned().flatten(),
            targets.last().cloned().flatten(),
        )
    }

    /// Hand one status report to the upstream; a dead link is logged, not fatal.
    fn send_report(&mut self, report: &OrderStatusReport) {
        let Some(host) = self.host.as_mut() else {
            return;
        };
        if let Err(e) = host.report_status(report) {
            tracing::warn!("status report for {} failed: {e}", report.external_id);
        }
    }

    /// Cancel an active mission (operator request, ADR-015): mark it
    /// `Cancelled` so it is no longer allocated, cancel its in-flight tasks, and
    /// return the `(robot_uuid, task_uuid)` pairs the I/O layer should interrupt
    /// (`CancelTask`) for a hard cancel — robots stop their current task instead
    /// of finishing it.
    ///
    /// # Errors
    /// [`FleetDomainError::MissionNotFound`](crate::FleetDomainError) if no
    /// active mission has that id, or `InvalidMissionTransition` if it is already
    /// terminal.
    pub fn cancel_mission(
        &mut self,
        mission_uuid: Uuid,
    ) -> Result<Vec<(Uuid, Uuid)>, crate::FleetDomainError> {
        let mission_id = MissionId::from_uuid(mission_uuid);
        let interrupts = self.stop_mission(mission_id)?;
        // A person cancelled it: when it was the order's last mission, the order
        // ends cancelled, not failed (the upstream still hears it).
        self.release_cancelled_mission(mission_id);
        Ok(interrupts)
    }

    /// End a mission the fleet takes away itself (a solution stop, a world
    /// swap, a withdrawn or expired order, the siblings of a held mission):
    /// cancelled like a person's cancel, the reason noted beforehand by the
    /// caller. A withdrawn or expired order is already terminal and stays as it
    /// ended.
    fn withdraw_mission(
        &mut self,
        mission_id: MissionId,
    ) -> Result<Vec<(Uuid, Uuid)>, crate::FleetDomainError> {
        let interrupts = self.stop_mission(mission_id)?;
        self.release_cancelled_mission(mission_id);
        Ok(interrupts)
    }

    /// Mark a mission `Cancelled` and cancel its in-flight tasks, dropping their
    /// robots' bindings and traffic state. Returns the `(robot, task)` pairs to
    /// interrupt; the order behind the mission is left to the caller.
    fn stop_mission(
        &mut self,
        mission_id: MissionId,
    ) -> Result<Vec<(Uuid, Uuid)>, crate::FleetDomainError> {
        let idx = self
            .missions
            .iter()
            .position(|m| m.id() == mission_id)
            .ok_or(crate::FleetDomainError::MissionNotFound(mission_id))?;
        self.missions[idx].cancel()?;
        // Noted before its tasks are cancelled, which the place judgement reads.
        self.note_ending(mission_id, EndReason::OperatorCancel);

        let task_uuids: Vec<Uuid> = {
            let mission = &mut self.missions[idx];
            let in_flight: Vec<TaskId> = mission
                .dag()
                .tasks()
                .iter()
                .filter(|t| !t.state().is_terminal())
                .map(Task::id)
                .collect();
            for task_id in &in_flight {
                if let Some(task) = mission.dag_mut().task_mut(*task_id) {
                    let _ = task.cancel();
                }
            }
            in_flight.iter().map(TaskId::as_uuid).collect()
        };

        let interrupts: Vec<(Uuid, Uuid)> = task_uuids
            .into_iter()
            .filter_map(|task| self.task_robot.remove(&task).map(|robot| (robot, task)))
            .collect();
        // Drop the cancelled robots' route / pause / grant state so the next
        // tick doesn't run phantom per-hop traffic for a robot with no task
        // (parity with the TaskCompleted / TaskFailed paths).
        for (robot, _) in &interrupts {
            self.clear_route(*robot);
        }
        Ok(interrupts)
    }

    /// Plan a route via the held planner plugin (Tier 1 routing).
    ///
    /// # Errors
    /// Propagates [`PlanError`] from the planner.
    pub fn plan_route(&mut self, req: &PlanRequest) -> Result<ExecutionPlan, PlanError> {
        self.planner.plan(req)
    }

    /// Arbitrate zone entry via the held traffic plugin.
    pub fn evaluate_traffic(&mut self, ctx: &TrafficContext) -> Vec<TrafficDecision> {
        self.traffic.evaluate(ctx)
    }

    // ── Tick (decision half) ────────────────────────────────────────────────

    /// Fold every robot's reported alarm set into the standing `AlarmManager`.
    /// See ADR-054.
    ///
    /// The robot is the authority — its report is the current set, so a code it
    /// no longer names clears. Transitions become `AlarmRaised`/`AlarmCleared`
    /// events; the active set feeds `FleetUpdate.alarms` and the per-robot roster
    /// grade. An empty report is meaningful — it clears the robot's stale alarms.
    fn fold_reported_alarms(&mut self, inputs: &[RobotInput]) {
        let now_ms = self.clock.sim_time_ms();
        for input in inputs {
            self.reconcile_robot_alarms(input.robot_id, &input.reported_alarms, now_ms);
        }
    }

    /// Fold one robot's reported alarm set into the standing `AlarmManager` and
    /// emit the resulting transitions as events. See ADR-054.
    ///
    /// `reconcile_source` raises new/changed codes and clears ones the robot no
    /// longer reports; each transition maps to an `AlarmRaised` (raised /
    /// escalated / degraded — all mean "this is active at this grade") or an
    /// `AlarmCleared`. The grade rides the wire as a string (ADR-050), so the
    /// event lane stays decoupled from the domain enum.
    fn reconcile_robot_alarms(&mut self, robot_id: Uuid, reported: &[ReportedAlarm], now_ms: u64) {
        let source = robot_id.to_string();
        let domain: Vec<Alarm> = reported
            .iter()
            .map(|a| to_domain_alarm(&source, a, now_ms))
            .collect();
        for transition in self.alarms.reconcile_source(&source, domain, now_ms) {
            self.emit_alarm_transition(transition);
        }
    }

    /// Turn one [`AlarmTransition`] into its fanout event — `AlarmRaised` for a
    /// raise/escalate/degrade (all mean "active at this grade"), `AlarmCleared`
    /// for a clear. The robot-alarm reconcile and the control-plane mismatch
    /// detector both go through here so they carry `origin` the same way (ADR-055).
    fn emit_alarm_transition(&mut self, transition: AlarmTransition) {
        match transition {
            AlarmTransition::Raised(a)
            | AlarmTransition::Escalated { alarm: a, .. }
            | AlarmTransition::Degraded { alarm: a, .. } => {
                let envelope = self.envelope();
                self.append(ProbeEvent::AlarmRaised {
                    envelope,
                    source: a.source.clone(),
                    alarm_code: a.code.to_string(),
                    grade: a.grade.to_string(),
                    message: a.message.clone(),
                    origin: a.origin.as_str().to_owned(),
                    params: a.params.clone(),
                    standing: true,
                });
            }
            AlarmTransition::Cleared { code, source, .. } => {
                let envelope = self.envelope();
                self.append(ProbeEvent::AlarmCleared {
                    envelope,
                    source,
                    alarm_code: code.to_string(),
                });
            }
        }
    }

    /// Check each robot's report against the invariant the contract only
    /// *declares* — an alarm that stops the robot (Emergency, Critical) ⟺ `fault` ≠
    /// `None` — and raise/clear a `Control`-origin
    /// [`robot_state_mismatch`](MISMATCH_CODE). Below a stop the robot still runs,
    /// so a slowing or pausing alarm with no fault is consistent. See ADR-055 and
    /// ADR-079 Amendment 8.
    ///
    /// A robot reading healthy while an emergency-stop alarm stands (or a fault
    /// with no alarm to explain it) is a contradiction the control plane must
    /// surface — *"someone check this robot"*. It **coexists** with the adapter
    /// deriving fault from alarms (`from_pb_state`): that keeps operation moving
    /// so an e-stopped robot never reads as Ready; this leaves a separate standing
    /// alarm saying the raw report disagreed with itself. Raise is idempotent (no
    /// event while it already stands); the alarm clears once the report is
    /// consistent again.
    fn detect_state_mismatches(&mut self, inputs: &[RobotInput]) {
        let now_ms = self.clock.sim_time_ms();
        for input in inputs {
            let source = input.robot_id.to_string();
            let has_alarms = input.reported_alarms.iter().any(|a| {
                matches!(
                    a.grade,
                    WireAlarmGrade::Emergency | WireAlarmGrade::Critical
                )
            });
            let has_fault = !input.reported_fault.is_clear();
            if has_alarms == has_fault {
                // Report is self-consistent — retire any standing mismatch.
                if let Some(t) = self
                    .alarms
                    .clear(&AlarmCode::new(MISMATCH_CODE), &source, now_ms)
                {
                    self.emit_alarm_transition(t);
                }
                continue;
            }
            let (detail, variant) = if has_alarms {
                (
                    "The robot reported no fault (fault=None) with an alarm that stops it — check it",
                    "alarms_without_fault",
                )
            } else {
                (
                    "The robot reported a fault with no active alarm — check it",
                    "fault_without_alarms",
                )
            };
            let alarm = Alarm::new(MISMATCH_CODE, AlarmGrade::Danger, detail, &source, now_ms)
                .with_recovery(AlarmRecovery::Auto)
                .with_origin(AlarmOrigin::Control)
                .with_params(alarm_params([("variant", variant.to_owned())]));
            if let Some(t) = self.alarms.raise(alarm) {
                self.emit_alarm_transition(t);
            }
        }
    }

    /// How far a robot may stand from the route network: the model's longer side
    /// times the factor, or the default for a model with no size.
    fn off_graph_tolerance(&self, input: &RobotInput) -> f64 {
        input
            .longer_side_m
            .map_or(self.off_graph_default_m, |side| {
                side * self.off_graph_factor
            })
    }

    /// Move idle robots onto the new route network before a reserved swap
    /// (ADR-039 Amendment 4). A robot within its tolerance of the new network
    /// stays. One farther off drives, on the current world, to the nearest node
    /// that stands on the new network, when that route is within the park limit;
    /// the swap waits for it. A robot beyond the limit is left for the off-graph
    /// check after the swap. Moves not yet accepted are re-emitted.
    fn park_for_swap(&mut self, inputs: &[RobotInput]) -> Vec<DispatchIntent> {
        self.park_moves.retain(|robot, _| {
            inputs
                .iter()
                .find(|i| i.robot_id == *robot)
                .is_none_or(|i| !i.tripped)
        });
        let mut resend: Vec<(Uuid, ParkMove)> = self
            .park_moves
            .iter()
            .filter(|(_, park)| !park.accepted)
            .map(|(robot, park)| (*robot, park.clone()))
            .collect();
        resend.sort_unstable_by_key(|(robot, _)| *robot);
        if self.reserved_world.is_some() {
            let busy = self.busy_robots();
            for input in inputs {
                if !Self::park_candidate(input, &busy) {
                    continue;
                }
                if let Some(node) = self.park_node_for(input) {
                    let park = ParkMove {
                        task: Uuid::new_v4(),
                        node,
                        accepted: false,
                    };
                    self.park_moves.insert(input.robot_id, park.clone());
                    resend.push((input.robot_id, park));
                }
            }
        }
        resend
            .into_iter()
            .map(|(robot, park)| DispatchIntent {
                robot_id: robot,
                task_uuid: park.task,
                spec: self.park_spec(&park, robot, inputs),
            })
            .collect()
    }

    /// Robots with work, a charge cycle, a park move or a move to a wait node:
    /// not free to be moved.
    fn busy_robots(&self) -> HashSet<Uuid> {
        self.task_robot
            .values()
            .chain(self.mission_robot.values())
            .chain(self.charge_assignments.keys())
            .chain(self.park_moves.keys())
            .chain(self.wait_moves.keys())
            .copied()
            .collect()
    }

    /// Whether a robot is idle and free to be moved before a swap.
    fn park_candidate(input: &RobotInput, busy: &HashSet<Uuid>) -> bool {
        input.available && !input.tripped && !busy.contains(&input.robot_id)
    }

    /// Whether some idle robot must first be moved onto the new network.
    fn needs_parking(&self, inputs: &[RobotInput]) -> bool {
        let busy = self.busy_robots();
        inputs
            .iter()
            .any(|input| Self::park_candidate(input, &busy) && self.park_node_for(input).is_some())
    }

    /// The node an idle robot should be moved to before the swap, if any: the
    /// nearest (by route on the current world) node that stands on the new
    /// network, within the park limit, and is not inside a dock. `None` when the
    /// robot is already on the new network, has not localized, or no such node is
    /// near enough.
    ///
    /// A contact node is left out: a robot parked there stands in the equipment
    /// with no handshake under way. See ADR-094. So is a node a move may not end
    /// on, and one inside a zone routes keep out of.
    fn park_node_for(&self, input: &RobotInput) -> Option<String> {
        if !input.localized {
            return None;
        }
        let next = &self.reserved_world.as_ref()?.world.graph;
        let world = self.world.as_ref()?;
        let current = &world.graph;
        let (x, y) = input.position;
        let tolerance = self.off_graph_tolerance(input);
        if next.distance_to_network(x, y)? <= tolerance {
            return None;
        }
        let starts = world.starts(input);
        current
            .nodes()
            .filter(|n| n.ends_moves() && !n.has_constraint(node_constraint::DOCK))
            .filter(|n| !world.kept_out(&n.id, false))
            .filter(|n| {
                next.distance_to_network(n.position.x, n.position.y)
                    .is_some_and(|d| d <= tolerance)
            })
            .filter_map(|n| {
                let length = starts
                    .iter()
                    .filter_map(|(start, lead)| {
                        let route = if *start == n.id {
                            0.0
                        } else {
                            world
                                .route_for(start, &n.id, follows_curves(input))
                                .ok()?
                                .total_cost
                        };
                        Some(lead + route)
                    })
                    .min_by(f64::total_cmp)?;
                Some((length, n.id.clone()))
            })
            .filter(|(length, _)| *length <= self.park_limit_m)
            .min_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(&b.1)))
            .map(|(_, id)| id)
    }

    /// The navigate spec of a park move, routed on the current world.
    fn park_spec(&mut self, park: &ParkMove, robot: Uuid, inputs: &[RobotInput]) -> TaskSpec {
        let position = self
            .world
            .as_ref()
            .and_then(|w| w.graph.get_node(&park.node))
            .map(|n| (n.position.x, n.position.y));
        let mut spec =
            TaskSpec::new(park.task, "navigate").with_target(TaskBinding::node(park.node.clone()));
        if let Some((x, y)) = position {
            spec = spec
                .with_param("target_x", serde_json::json!(x))
                .with_param("target_y", serde_json::json!(y));
        }
        self.plan_and_attach_route(robot, spec, inputs)
    }

    /// Sends each robot that stands on a charger with no work, and no cycle of
    /// the fleet's, to the nearest free wait node, when the site says so
    /// (ADR-095). Moves not yet accepted are re-emitted. A robot with no free
    /// wait node stays where it is and is tried again next tick; a layout short
    /// of wait nodes is the promotion gate's to point out, not an alarm's.
    ///
    /// None starts while a swap is reserved, the fleet stops or a hand-over is
    /// awaited, as with charge cycles, nor for a robot `given` work this tick.
    fn send_charged_to_wait(
        &mut self,
        inputs: &[RobotInput],
        given: &HashSet<Uuid>,
    ) -> Vec<DispatchIntent> {
        self.wait_moves.retain(|robot, _| {
            inputs
                .iter()
                .find(|i| i.robot_id == *robot)
                .is_none_or(|i| !i.tripped)
        });
        let mut resend: Vec<(Uuid, ParkMove)> = self
            .wait_moves
            .iter()
            .filter(|(_, wait)| !wait.accepted)
            .map(|(robot, wait)| (*robot, wait.clone()))
            .collect();
        resend.sort_unstable_by_key(|(robot, _)| *robot);
        if self.site.charge_done == ChargeDone::WaitNode
            && self.reserved_world.is_none()
            && !self.stopping
            && !self.awaiting_handover
        {
            let busy = self.busy_robots();
            let mut sorted: Vec<&RobotInput> = inputs.iter().collect();
            sorted.sort_unstable_by_key(|i| i.robot_id);
            for input in sorted {
                if !Self::park_candidate(input, &busy)
                    || given.contains(&input.robot_id)
                    || !self.on_a_charger(input)
                {
                    continue;
                }
                if let Some(node) = self.free_wait_node(input, inputs) {
                    let wait = ParkMove {
                        task: Uuid::new_v4(),
                        node,
                        accepted: false,
                    };
                    self.wait_moves.insert(input.robot_id, wait.clone());
                    resend.push((input.robot_id, wait));
                }
            }
        }
        resend
            .into_iter()
            .map(|(robot, wait)| DispatchIntent {
                robot_id: robot,
                task_uuid: wait.task,
                spec: self.park_spec(&wait, robot, inputs),
            })
            .collect()
    }

    /// Whether `input`'s robot stands on one of the fleet's chargers.
    fn on_a_charger(&self, input: &RobotInput) -> bool {
        self.chargers.iter().any(|c| {
            let step = self
                .world
                .as_ref()
                .and_then(|w| w.charger_step(c.id().as_str()).ok().flatten());
            let (node, xy) = self.charger_stand(c.id(), step.as_ref());
            self.stands_on(input, node.as_deref(), xy)
        })
    }

    /// The wait node nearest `input`'s robot by route that no other robot stands
    /// on or is being sent to, if any. A charger's own place is never one: the
    /// move is there to clear the charger. Another robot is being sent to a node
    /// when its route, of whatever work, ends there.
    fn free_wait_node(&self, input: &RobotInput, inputs: &[RobotInput]) -> Option<String> {
        self.free_wait_node_where(input, inputs, |_, _| true)
    }

    /// [`Self::free_wait_node`] among the wait nodes `allowed` lets through.
    fn free_wait_node_where(
        &self,
        input: &RobotInput,
        inputs: &[RobotInput],
        allowed: impl Fn(&WorldContext, &RouteNode) -> bool,
    ) -> Option<String> {
        let world = self.world.as_ref()?;
        let starts = world.starts(input);
        if starts.is_empty() {
            return None;
        }
        let chargers: Vec<String> = self
            .chargers
            .iter()
            .filter_map(|c| {
                let step = world.charger_step(c.id().as_str()).ok().flatten();
                self.charger_stand(c.id(), step.as_ref()).0
            })
            .collect();
        world
            .wait_nodes()
            .into_iter()
            .filter(|n| !chargers.contains(&n.id) && allowed(world, n))
            .filter(|n| {
                !inputs.iter().any(|other| {
                    other.robot_id != input.robot_id
                        && self.keeps(other, Some(&n.id), (n.position.x, n.position.y))
                })
            })
            .filter(|n| !self.wait_moves.values().any(|wait| wait.node == n.id))
            .filter(|n| {
                !self
                    .routes
                    .iter()
                    .any(|(robot, route)| *robot != input.robot_id && route.last() == Some(&n.id))
            })
            .filter_map(|n| {
                let cost = starts
                    .iter()
                    .filter_map(|(start, lead)| {
                        let route = if *start == n.id {
                            0.0
                        } else {
                            world
                                .route_for(start, &n.id, follows_curves(input))
                                .ok()?
                                .total_cost
                        };
                        Some(lead + route)
                    })
                    .min_by(f64::total_cmp)?;
                Some((cost, n.id.clone()))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(&b.1)))
            .map(|(_, id)| id)
    }

    /// Judge each localized robot's distance from the route network and raise or
    /// clear the `Control`-origin [`off_graph`](OFF_GRAPH_CODE) alarm. A robot off
    /// the graph is held out of assignment: a route planned from there would cut
    /// straight across the site to the nearest node. A robot that has not
    /// localized is not judged; it is nowhere yet (ADR-034 `PositionUnknown`).
    fn detect_off_graph(&mut self, inputs: &[RobotInput]) {
        let now_ms = self.clock.sim_time_ms();
        let verdicts: Vec<(Uuid, Option<OffGraphText>)> = inputs
            .iter()
            .map(|input| {
                let detail = self.world.as_ref().filter(|_| input.localized).and_then(|w| {
                    let (x, y) = input.position;
                    let distance = w.graph.distance_to_network(x, y)?;
                    let tolerance = self.off_graph_tolerance(input);
                    (distance > tolerance).then(|| {
                        let nearest = w.graph.nearest_node(x, y).map_or("-", |n| n.id.as_str());
                        (
                            format!(
                                "{distance:.1} m off the route network (allowed {tolerance:.1} m, nearest node {nearest}) — move it onto the network or localize it again"
                            ),
                            alarm_params([
                                ("distance", format!("{distance:.1}")),
                                ("tolerance", format!("{tolerance:.1}")),
                                ("nearest", nearest.to_owned()),
                            ]),
                        )
                    })
                });
                (input.robot_id, detail)
            })
            .collect();
        self.off_graph.clear();
        for (robot, detail) in verdicts {
            let source = robot.to_string();
            let Some((detail, params)) = detail else {
                if let Some(t) = self
                    .alarms
                    .clear(&AlarmCode::new(OFF_GRAPH_CODE), &source, now_ms)
                {
                    self.emit_alarm_transition(t);
                }
                continue;
            };
            self.off_graph.insert(robot);
            let alarm = Alarm::new(OFF_GRAPH_CODE, AlarmGrade::Warning, detail, &source, now_ms)
                .with_recovery(AlarmRecovery::Auto)
                .with_origin(AlarmOrigin::Control)
                .with_params(params);
            if let Some(t) = self.alarms.raise(alarm) {
                self.emit_alarm_transition(t);
            }
        }
    }

    /// Raise or clear [`STRANDED_ON_LINK_CODE`] on each localized robot, on the
    /// network, that the fleet holds no route for and that is not working at a
    /// place: stranded where [`WorldContext::starts`] finds no node it can set off
    /// for. A robot with a route is driving it, or held on it by traffic, and is
    /// not judged; nor is one off the graph, which its own alarm names.
    fn detect_stranded(&mut self, inputs: &[RobotInput]) {
        let now_ms = self.clock.sim_time_ms();
        let code = AlarmCode::new(STRANDED_ON_LINK_CODE);
        let verdicts: Vec<(Uuid, Option<String>)> = inputs
            .iter()
            .map(|input| {
                let judged = input.localized
                    && input.run_state != RobotRunState::Working
                    && !self.off_graph.contains(&input.robot_id)
                    && !self.routes.contains_key(&input.robot_id);
                let nearest = self.world.as_ref().filter(|_| judged).and_then(|world| {
                    (!world.can_set_off(input)).then(|| {
                        let (x, y) = input.position;
                        world
                            .graph
                            .nearest_node(x, y)
                            .map_or_else(|| "-".to_owned(), |n| n.id.clone())
                    })
                });
                (input.robot_id, nearest)
            })
            .collect();
        self.stranded.clear();
        for (robot, nearest) in verdicts {
            let source = robot.to_string();
            let Some(nearest) = nearest else {
                if let Some(t) = self.alarms.clear(&code, &source, now_ms) {
                    self.emit_alarm_transition(t);
                }
                continue;
            };
            self.stranded.insert(robot);
            let alarm = Alarm::new(
                STRANDED_ON_LINK_CODE,
                AlarmGrade::Warning,
                format!(
                    "the robot stands on a link, off any node, facing no way a link it stands on drives (nearest node {nearest}) — it does not turn mid-link; turn it or move it to a node"
                ),
                &source,
                now_ms,
            )
            .with_recovery(AlarmRecovery::Auto)
            .with_origin(AlarmOrigin::Control)
            .with_params(alarm_params([("nearest", nearest)]));
            if let Some(t) = self.alarms.raise(alarm) {
                self.emit_alarm_transition(t);
            }
        }
    }

    /// Raises [`LEDGER_STALLED_CODE`] while the order ledger is not taking writes
    /// or robot commands wait on it, and clears it once they do not. The tick is
    /// its one owner, so the writer, the check and the command gate never race
    /// one another over it.
    pub fn judge_ledger(&mut self, stalled: bool) {
        let now_ms = self.clock.sim_time_ms();
        let transition = if stalled {
            self.alarms.raise(
                Alarm::new(
                    LEDGER_STALLED_CODE,
                    AlarmGrade::Warning,
                    "the order ledger is not taking writes — new orders are refused and robot \
                     commands for unwritten orders wait; it clears once the fleet database answers",
                    "fleet",
                    now_ms,
                )
                .with_recovery(AlarmRecovery::Auto)
                .with_origin(AlarmOrigin::Control),
            )
        } else {
            self.alarms
                .clear(&AlarmCode::new(LEDGER_STALLED_CODE), "fleet", now_ms)
        };
        if let Some(t) = transition {
            self.emit_alarm_transition(t);
        }
    }

    /// Raises [`COMMS_LOST_CODE`] for every silent robot and clears it for every
    /// robot heard from again.
    fn detect_comms_lost(&mut self, inputs: &[RobotInput]) {
        let now_ms = self.clock.sim_time_ms();
        let code = AlarmCode::new(COMMS_LOST_CODE);
        for input in inputs {
            let source = input.robot_id.to_string();
            let transition = if input.silent {
                self.alarms.raise(
                    Alarm::new(
                        COMMS_LOST_CODE,
                        AlarmGrade::Warning,
                        "no report from the robot past the offline threshold — check its power and network; its work waits for it",
                        &source,
                        now_ms,
                    )
                    .with_recovery(AlarmRecovery::Auto)
                    .with_origin(AlarmOrigin::Control),
                )
            } else {
                self.alarms.clear(&code, &source, now_ms)
            };
            if let Some(t) = transition {
                self.emit_alarm_transition(t);
            }
        }
    }

    /// Judges each robot by what it announced and reports against what the
    /// fleet holds: the contract, the layout, the clock and the fitted
    /// capabilities. New work and the resumption of held work read it; work a
    /// robot already holds goes on. See [`crate::readiness`].
    fn judge_readiness(&mut self, inputs: &[RobotInput]) {
        let layout = self.layout().cloned();
        let tolerance = self.clock_tolerance;
        let now = self.clock.sim_time_ms();
        self.clock_error_since
            .retain(|robot, _| inputs.iter().any(|i| i.robot_id == *robot));
        self.readiness = inputs
            .iter()
            .map(|input| {
                let mut judged = crate::readiness::judge(
                    &input.handover,
                    &input.capabilities,
                    layout.as_ref(),
                    tolerance,
                );
                self.hold_clock_error(input.robot_id, &mut judged, now);
                judged.unready.extend(crate::readiness::judge_payload(
                    self.expected_payload(input),
                    input.reported_load,
                ));
                (input.robot_id, judged)
            })
            .collect();
    }

    /// Keeps a clock past the error tolerance from holding `robot` back until it
    /// has been so for [`CLOCK_ERROR_HOLDS_AFTER_MS`]: a frame held up on its way
    /// reads as a clock that far off, and Solution resyncs a clock that is.
    fn hold_clock_error(&mut self, robot: Uuid, judged: &mut Readiness, now: u64) {
        let off = judged
            .clock
            .is_some_and(|c| c.level == crate::readiness::ClockLevel::Error);
        if !off {
            self.clock_error_since.remove(&robot);
            return;
        }
        let since = *self.clock_error_since.entry(robot).or_insert(now);
        if now.saturating_sub(since) < crate::readiness::CLOCK_ERROR_HOLDS_AFTER_MS {
            judged
                .unready
                .retain(|u| !matches!(u, crate::readiness::Unready::Clock(_)));
        }
    }

    /// Whether the fleet expects a payload aboard `input`'s robot, to read its
    /// load sensor against; `None` while it has work under way, where the two
    /// part for a moment by design and the work's own evidence speaks (ADR-085).
    ///
    /// A finished order left it carrying, or an order pinned to it waits to
    /// start with a drop: its upstream says the payload is aboard.
    fn expected_payload(&self, input: &RobotInput) -> Option<bool> {
        let robot = input.robot_id;
        if input.reported_task.is_some() || self.held.values().any(|h| h.robot == robot) {
            return None;
        }
        let mut drop_first = false;
        for mission in &self.missions {
            if mission.state().is_terminal()
                || self.mission_robot.get(&mission.id()) != Some(&robot)
            {
                continue;
            }
            if Self::under_way(mission) {
                return None;
            }
            drop_first |= crate::payload_hold::judge(mission, robot, &self.failed_unstarted).0
                == PayloadJudgement::Present;
        }
        Some(self.laden.contains(&robot) || drop_first)
    }

    /// Whether this tick's judgement lets the fleet give `robot` new work.
    fn takes_work(&self, robot: Uuid) -> bool {
        self.readiness.get(&robot).is_none_or(Readiness::takes_work)
    }

    /// Raises and clears the alarms of this tick's judgement. A silent robot's
    /// stand as they are: what the fleet holds of it is the last thing it said.
    fn signal_readiness(&mut self, inputs: &[RobotInput]) {
        let now = self.clock.sim_time_ms();
        let robots: HashSet<Uuid> = inputs.iter().map(|i| i.robot_id).collect();
        self.clock_frames.retain(|robot, _| robots.contains(robot));
        for input in inputs {
            if input.silent {
                continue;
            }
            let Some(readiness) = self.readiness.get(&input.robot_id).cloned() else {
                continue;
            };
            let source = input.robot_id.to_string();

            let contract = readiness.unready.iter().find_map(|u| match u {
                Unready::Contract(version) => Some(*version),
                _ => None,
            });
            let alarm = contract.map(|version| {
                Alarm::new(
                    CONTRACT_UNSUPPORTED_CODE,
                    AlarmGrade::Warning,
                    "the robot speaks a conduit contract this fleet gives no work to \
                     — update the robot or the fleet so they match",
                    &source,
                    now,
                )
                .with_params(alarm_params([
                    ("contract", version.to_string()),
                    (
                        "accepted",
                        format!(
                            "{}-{}",
                            probe_fleet_interface::ACCEPTED_CONTRACTS.start(),
                            probe_fleet_interface::ACCEPTED_CONTRACTS.end()
                        ),
                    ),
                ]))
            });
            self.stand_alarm(CONTRACT_UNSUPPORTED_CODE, &source, alarm);

            self.signal_clock(input.robot_id, &readiness, &source);

            let alarm = readiness.offset_mismatch.map(|(robot, fleet)| {
                Alarm::new(
                    UTC_OFFSET_MISMATCH_CODE,
                    AlarmGrade::Caution,
                    "the robot keeps local time at another UTC offset than the fleet host \
                     — its logs read off by the difference; set its time zone",
                    &source,
                    now,
                )
                .with_params(alarm_params([
                    ("robot", utc_offset_text(robot)),
                    ("fleet", utc_offset_text(fleet)),
                ]))
            });
            self.stand_alarm(UTC_OFFSET_MISMATCH_CODE, &source, alarm);

            let alarm = (!readiness.missing.is_empty()).then(|| {
                Alarm::new(
                    CAPABILITY_MISSING_CODE,
                    AlarmGrade::Warning,
                    "the roster gives the robot a fitted capability it does not announce \
                     — work that needs it waits; fit it or correct the roster",
                    &source,
                    now,
                )
                .with_params(alarm_params([(
                    "capabilities",
                    readiness.missing.join(", "),
                )]))
            });
            self.stand_alarm(CAPABILITY_MISSING_CODE, &source, alarm);

            let expected = readiness.unready.iter().find_map(|u| match u {
                Unready::Payload { expected } => Some(*expected),
                _ => None,
            });
            let alarm = expected.map(|expected| {
                Alarm::new(
                    PAYLOAD_MISMATCH_CODE,
                    AlarmGrade::Warning,
                    "the robot's load sensor disagrees with the payload the fleet expects                      aboard — it is given no new work until a person settles it",
                    &source,
                    now,
                )
                .with_params(alarm_params([(
                    "variant",
                    if expected { "missing" } else { "unexpected" }.to_owned(),
                )]))
            });
            self.stand_alarm(PAYLOAD_MISMATCH_CODE, &source, alarm);
        }
    }

    /// Raises or clears the clock alarm of `robot` on a new frame, and leaves
    /// it as it stands on the frame already judged.
    ///
    /// The alarm takes a level on two frames in a row. One frame that waited on
    /// its way, such as a retained one met on connecting, reads as a clock off by
    /// that wait, and the next frame says otherwise. Holding the robot back from
    /// work takes one frame, as the next one releases it.
    fn signal_clock(&mut self, robot: Uuid, readiness: &Readiness, source: &str) {
        let Some(reading) = readiness.clock else {
            self.clock_frames.remove(&robot);
            self.stand_alarm(CLOCK_OFF_CODE, source, None);
            return;
        };
        let previous = self.clock_frames.insert(robot, reading);
        if previous.is_some_and(|p| p.heard_ms == reading.heard_ms) {
            return;
        }
        let level = previous.map_or(ClockLevel::Ok, |p| p.level.min(reading.level));
        let (grade, variant) = match level {
            ClockLevel::Ok => {
                self.stand_alarm(CLOCK_OFF_CODE, source, None);
                return;
            }
            ClockLevel::Warn => (AlarmGrade::Caution, "warn"),
            ClockLevel::Error => (AlarmGrade::Warning, "error"),
        };
        let alarm = Alarm::new(
            CLOCK_OFF_CODE,
            grade,
            "the robot's clock stands off the fleet's \
                 — Solution resyncs its host past the error tolerance; still past it \
                 after three minutes, it is given no new work",
            source,
            self.clock.sim_time_ms(),
        )
        .with_params(alarm_params([
            ("variant", variant.to_owned()),
            ("offset_ms", reading.skew_ms.to_string()),
        ]));
        self.stand_alarm(CLOCK_OFF_CODE, source, Some(alarm));
    }

    /// Raises [`CHARGE_HELD_LADEN_CODE`] for each robot left carrying a payload
    /// whose charge is down to where it would be sent to charge, and clears it
    /// for any other. A silent robot's stands as it is.
    ///
    /// The grade only rises while the alarm stands: a robot carrying a payload
    /// is not charging, so a reading that climbs back is the sensor's noise, and
    /// a grade that fell back on it would ring again on the next reading.
    fn signal_charge_held(&mut self, inputs: &[RobotInput]) {
        let now = self.clock.sim_time_ms();
        for input in inputs.iter().filter(|i| !i.silent) {
            let source = input.robot_id.to_string();
            let low = input.battery.is_finite() && input.battery <= self.low_soc;
            let grade = self.held_charge_grade(CHARGE_HELD_LADEN_CODE, &source, input.battery);
            let alarm = (low && self.laden.contains(&input.robot_id)).then(|| {
                Alarm::new(
                    CHARGE_HELD_LADEN_CODE,
                    grade,
                    "the robot needs charging and carries a payload, so it is not sent \
                     to a charger — send a drop pinned to it or take the payload off",
                    &source,
                    now,
                )
                .with_params(alarm_params([(
                    "battery",
                    format!("{:.0}", input.battery * 100.0),
                )]))
            });
            self.stand_alarm(CHARGE_HELD_LADEN_CODE, &source, alarm);
        }
    }

    /// The grade of `code` on a robot that needs charging and is not charging:
    /// a `Warning`, a `Danger` at [`CHARGE_HELD_DANGER_SOC`]. It only rises while
    /// the alarm stands, as [`signal_charge_held`](Self::signal_charge_held) says
    /// why.
    ///
    /// Never an `Emergency`: that grade means a stop and a latch a person
    /// releases, and the fleet's alarm stops nothing and clears once the robot
    /// charges. The robot's own state-of-charge alarm stops it when the battery
    /// itself runs out.
    fn held_charge_grade(&self, code: &str, source: &str, battery: f64) -> AlarmGrade {
        let grade = if battery <= CHARGE_HELD_DANGER_SOC {
            AlarmGrade::Danger
        } else {
            AlarmGrade::Warning
        };
        self.alarms
            .active_alarms()
            .find(|a| a.code.as_str() == code && a.source == source)
            .map_or(grade, |a| a.grade.max(grade))
    }

    /// Raises, for each robot, what its last charge ended on or what keeps it
    /// from any charger: [`CHARGE_STOPPED_CODE`], [`CHARGE_FAILED_CODE`],
    /// [`PULLED_OFF_CHARGER_CODE`] and [`CHARGE_HELD_UNFIT_CODE`], and clears each
    /// once it no longer holds. A
    /// silent robot's stand as they are.
    fn signal_charge_trouble(&mut self, inputs: &[RobotInput]) {
        let now = self.clock.sim_time_ms();
        let stands: Vec<(Option<EquipmentStep>, bool)> = self
            .chargers
            .iter()
            .filter_map(|c| {
                let step = self
                    .world
                    .as_ref()
                    .map_or(Ok(None), |w| w.charger_step(c.id().as_str()))
                    .ok()?;
                let open = self.charger_open(c.id(), step.as_ref());
                Some((step, open))
            })
            .collect();
        for input in inputs.iter().filter(|i| !i.silent) {
            let robot = input.robot_id;
            let source = robot.to_string();
            // A robot standing on an alarm that refuses work is not sent to charge
            // again once the wait is over: it waits for its own alarm to be cleared,
            // most often by a person on the spot, so the wait is not promised then.
            let held = !input.reported_fault.is_clear()
                || input
                    .reported_alarms
                    .iter()
                    .any(ReportedAlarm::refuses_work);
            let again = if held {
                "it is sent to charge again once the robot's own alarm is cleared, to \
                 another charger first"
            } else {
                "it is sent to charge again after a wait, to another charger first"
            };
            let with_variant = |mut params: BTreeMap<String, String>| {
                if held {
                    params.insert("variant".to_owned(), "held".to_owned());
                }
                params
            };

            let grade = self.held_charge_grade(CHARGE_STOPPED_CODE, &source, input.battery);
            let alarm = self.stopped_charges.get(&robot).map(|stopped| {
                Alarm::new(
                    CHARGE_STOPPED_CODE,
                    grade,
                    format!(
                        "the robot stopped its charge on its own safety policy — check its \
                         battery alarms and the charger; {again}"
                    ),
                    &source,
                    now,
                )
                .with_params(with_variant(alarm_params([
                    ("charger", stopped.charger.to_string()),
                    ("wait_s", (stopped.wait_ms / 1000).to_string()),
                ])))
            });
            self.stand_alarm(CHARGE_STOPPED_CODE, &source, alarm);

            let grade = self.held_charge_grade(CHARGE_FAILED_CODE, &source, input.battery);
            let alarm = self.failed_charges.get(&robot).map(|failed| {
                Alarm::new(
                    CHARGE_FAILED_CODE,
                    grade,
                    format!(
                        "the robot's charge cycle failed — check what it failed on and the \
                         charger; {again}"
                    ),
                    &source,
                    now,
                )
                .with_params(with_variant(alarm_params([
                    ("charger", failed.charger.to_string()),
                    ("reason", failed.reason.clone()),
                    ("wait_s", (failed.wait_ms / 1000).to_string()),
                ])))
            });
            self.stand_alarm(CHARGE_FAILED_CODE, &source, alarm);

            let alarm = self.unfit_for_chargers(input, &stands, now);
            self.stand_alarm(CHARGE_HELD_UNFIT_CODE, &source, alarm);
        }
    }

    /// The [`CHARGE_HELD_UNFIT_CODE`] alarm for `input`'s robot when it needs
    /// charging and no charger of `stands` — each charger's step and whether its
    /// stand is [open](Self::charger_open) — can take it. A robot fitted for a
    /// charger yet kept from every one is barred either by the docks or, when
    /// every charger it fits stands where no robot may be sent, by where they
    /// stand; the alarm says which rather than send someone to refit it.
    fn unfit_for_chargers(
        &self,
        input: &RobotInput,
        stands: &[(Option<EquipmentStep>, bool)],
        now: u64,
    ) -> Option<Alarm> {
        let robot = input.robot_id;
        let needs = input.battery.is_finite()
            && input.battery <= self.low_soc
            && !self.laden.contains(&robot)
            && !self.charge_assignments.contains_key(&robot)
            && !stands.is_empty();
        if !needs {
            return None;
        }
        let fitting: Vec<bool> = stands
            .iter()
            .filter(|(step, _)| self.charger_fits(input, step.as_ref()))
            .map(|(_, open)| *open)
            .collect();
        if fitting.contains(&true) {
            return None;
        }
        let docks_bar = stands
            .iter()
            .any(|(step, _)| self.charger_equipped(input, step.as_ref()));
        let source = robot.to_string();
        let grade = self.held_charge_grade(CHARGE_HELD_UNFIT_CODE, &source, input.battery);
        let mut params = alarm_params([("battery", format!("{:.0}", input.battery * 100.0))]);
        let message = if !fitting.is_empty() {
            params.insert("variant".to_owned(), "closed".to_owned());
            "the robot needs charging and no charger can take it — every charger it fits \
             stands on a node switched off, drawn no-stop or inside a safety zone; switch the \
             node on or redraw it, or move the charger"
        } else if docks_bar {
            params.insert("variant".to_owned(), "dock".to_owned());
            "the robot needs charging and no charger fits it — its model cannot drive into \
             and out of the dock of any charger it is fitted for; check the postures the \
             chargers' entry and back links are drawn with against how the robot drives"
        } else {
            "the robot needs charging and no charger fits it — it lacks a charge contactor \
             or the PIO module the chargers' protocol asks for; fit it or correct the roster"
        };
        Some(Alarm::new(CHARGE_HELD_UNFIT_CODE, grade, message, &source, now).with_params(params))
    }

    /// Raises `alarm` for `source` under `code` from the control plane, or
    /// clears what stands there when there is none.
    fn stand_alarm(&mut self, code: &str, source: &str, alarm: Option<Alarm>) {
        let now = self.clock.sim_time_ms();
        let transition = match alarm {
            Some(alarm) => self.alarms.raise(alarm.with_origin(AlarmOrigin::Control)),
            None => self.alarms.clear(&AlarmCode::new(code), source, now),
        };
        if let Some(t) = transition {
            self.emit_alarm_transition(t);
        }
    }

    /// The standing active-alarm set across the fleet — what the always-on alarm
    /// panel shows. Borrowed for the wire layer to project into
    /// `FleetUpdate.alarms`. See ADR-054.
    pub fn active_alarms(&self) -> impl Iterator<Item = &Alarm> {
        self.alarms.active_alarms()
    }

    /// The highest active alarm grade for one robot, or `None` if it has none —
    /// the per-robot roster grade. See ADR-054.
    #[must_use]
    pub fn robot_alarm_grade(&self, robot_id: Uuid) -> Option<AlarmGrade> {
        self.alarms.highest_grade_for_source(&robot_id.to_string())
    }

    /// The decision of a tick on a paused clock: nothing but the handovers.
    fn frozen_tick(&self, inits: Vec<InitIntent>) -> TickDecision {
        TickDecision {
            sim_time_ms: self.clock.sim_time_ms(),
            allocations: 0,
            dispatches: Vec::new(),
            interrupts: Vec::new(),
            signals: Vec::new(),
            resumed: Vec::new(),
            released: Vec::new(),
            inits,
        }
    }

    /// Decision half of a tick (ADR-015): advance the clock, fold robot
    /// events into the mission domain (Reconcile), arbitrate per-hop traffic for
    /// robots already en route, then allocate ready tasks to available robots
    /// (Decide), planning a route for each new dispatch. Returns the
    /// [`TickDecision`] for the I/O layer to dispatch and to deliver the gating
    /// interrupts; tasks are *not* marked dispatched until the caller confirms
    /// acceptance via [`confirm_dispatch`](Self::confirm_dispatch).
    pub fn begin_tick(&mut self, inputs: &[RobotInput]) -> TickDecision {
        // Handovers are answered even while the clock is paused: a robot that
        // connects then still learns the fleet's state, and why it is given no
        // work.
        self.judge_readiness(inputs);
        let inits = self.plan_handovers(inputs);
        // Advance sim time by one tick. A paused clock returns `Err` and does
        // not advance: the fleet is frozen — no reconcile, decide, or dispatch
        // this tick (so pause() freezes every driver, not just the serve loop).
        if self.clock.tick().is_err() {
            return self.frozen_tick(inits);
        }

        let report_stops = self.reconcile_reports(inputs);

        // Fold each robot's reported alarm set into the standing `AlarmManager`,
        // then check each report against the alarms⟺fault invariant (ADR-055).
        self.fold_reported_alarms(inputs);
        self.detect_state_mismatches(inputs);
        // A reserved world goes in before orders enter: they meet the world they
        // run on, and so does the off-graph check.
        self.try_swap_world(inputs);
        self.detect_off_graph(inputs);
        self.detect_stranded(inputs);
        self.detect_comms_lost(inputs);
        self.signal_readiness(inputs);

        // Orders enter before anything else this tick, so an order that arrives
        // now can be allocated in the same tick rather than idling one period.
        self.intake_orders(inputs);
        // Withdrawals follow immediately: an order can arrive and be cancelled
        // in the same tick, and the interrupts ride out with this tick's.
        let cancel_interrupts = self.intake_cancellations();
        // Orders whose payload outstayed its exposure limit end here too — the
        // clock advanced above, so the check reads this tick's time. Their
        // interrupts ride out with the withdrawals'.
        let deadline_interrupts = self.expire_overdue_orders();

        for input in inputs {
            for event in &input.task_events {
                // An earlier try's report is dropped first: it says nothing of
                // the try out now, nor of the hold that try may stand under.
                if self.is_stale_failure(event)
                    || self.take_late_event(input.robot_id, event)
                    || self.is_cancel_answer(event)
                {
                    continue;
                }
                if let RobotTaskEvent::TaskFailed {
                    task_id, handshake, ..
                } = event
                {
                    // Only a failure the task can take now is evidence of this run. A
                    // copy that lands while the task already failed (held, say) would
                    // outlive the hold and speak for the run a person resumes.
                    if let Some(handshake) = handshake
                        && self
                            .find_task_mut(*task_id)
                            .is_some_and(|t| t.state().can_transition_to(TaskState::Failed))
                    {
                        self.handshake_failures.insert(*task_id, handshake.clone());
                    }
                    if self.find_task_mut(*task_id).is_some_and(|t| {
                        matches!(t.state(), TaskState::Assigned | TaskState::Dispatched)
                    }) {
                        self.failed_unstarted.insert(*task_id);
                    }
                    let cause = if input.reported_fault == RobotFaultState::EmergencyStop {
                        EndReason::EmergencyStop
                    } else {
                        EndReason::TaskFailed
                    };
                    self.failure_causes.insert(*task_id, cause);
                }
                self.apply_robot_event(event);
            }
        }

        self.fail_tripped_robots_work(inputs);
        self.learn_load_of_holds(inputs);
        let resumed = self.watch_holds(inputs);
        self.signal_order_holds();

        // Per-hop traffic gating for robots already moving along a route, after
        // the routes a restart lost are taken back.
        let (mut interrupts, unroutable) = self.restore_routes(inputs);
        interrupts.extend(self.traffic(inputs));
        interrupts.extend(self.release_ended_pauses());
        interrupts.extend(report_stops);
        interrupts.extend(cancel_interrupts);
        interrupts.extend(deadline_interrupts);

        // Energy policy: advance in-flight charge cycles and start new ones for
        // idle low-`SoC` robots. Runs before allocation so a robot just sent to
        // charge is excluded from operator work this tick.
        let (mut dispatches, energy_interrupts) = self.energy_tick(inputs);
        self.signal_charge_held(inputs);
        self.signal_charge_trouble(inputs);
        interrupts.extend(energy_interrupts);
        // Before a reserved swap, idle robots the new network would leave off the
        // graph are moved onto it, and the swap waits for them.
        dispatches.extend(self.park_for_swap(inputs));

        let (allocations, mut signals, left) = self.allocate(inputs, &mut dispatches, unroutable);
        // A robot charged and idle on its charger leaves it, as the site says,
        // after work had its turn: one called back for work takes the work, not
        // another move.
        let given: HashSet<Uuid> = dispatches.iter().map(|d| d.robot_id).collect();
        dispatches.extend(self.send_charged_to_wait(inputs, &given));
        interrupts.extend(self.call_back_from_wait(inputs, &left));
        self.pace_refused(&mut dispatches);
        signals.extend(self.watch_software_updates());
        for dispatch in &mut dispatches {
            dispatch.spec.load = self.load_at_start(dispatch.robot_id, dispatch.task_uuid);
        }

        TickDecision {
            sim_time_ms: self.clock.sim_time_ms(),
            allocations,
            dispatches,
            interrupts,
            signals,
            resumed,
            released: std::mem::take(&mut self.forgotten),
            inits,
        }
    }

    /// Allocates this tick's work and turns it into dispatches, each with its
    /// route; settles what is held back. Returns how many allocations were made,
    /// the update-ready signals the dispatches raise, and the free tasks no robot
    /// took. `unroutable` = drives whose restored route found no way.
    fn allocate(
        &mut self,
        inputs: &[RobotInput],
        dispatches: &mut Vec<DispatchIntent>,
        unroutable: Vec<(Uuid, PlanError)>,
    ) -> (usize, Vec<UpdateReadySignal>, Vec<TaskView>) {
        // A mission already under way keeps its robot: the second leg of a
        // transport carries what the first leg picked up. Those tasks never
        // reach the scheduler — first-fit would hand them to whichever robot is
        // listed first, and the payload would be left behind.
        let views = if self.awaiting_handover {
            Vec::new()
        } else {
            self.gather_task_views()
        };
        let (pinned_tasks, free_tasks): (Vec<TaskView>, Vec<TaskView>) = views
            .into_iter()
            .partition(|view| self.pinned_robot(view.task_id).is_some());
        let mut allocations = self.allocate_pinned(&pinned_tasks, inputs);
        let claimed: HashSet<Uuid> = allocations.iter().map(|a| a.robot_id).collect();

        let free_tasks = self.hold_back_unstarted(free_tasks);
        let context = AllocationContext {
            tasks: free_tasks.clone(),
            robots: self
                .gather_robot_views(inputs)
                .into_iter()
                .filter(|robot| !claimed.contains(&robot.robot_id))
                .collect(),
        };
        allocations.extend(self.scheduler.allocate(&context));

        let mut held = HeldBack {
            unroutable,
            ..HeldBack::default()
        };
        let mut signals = self.dispatch_allocations(&allocations, inputs, dispatches, &mut held);
        signals.extend(self.offer_elsewhere(
            &free_tasks,
            inputs,
            &mut allocations,
            dispatches,
            &mut held,
        ));
        let planned: HashSet<Uuid> = allocations.iter().map(|a| a.task_id).collect();
        self.judge_held(&held, &planned);
        let left = free_tasks
            .into_iter()
            .filter(|t| !planned.contains(&t.task_id))
            .collect();
        (allocations.len(), signals, left)
    }

    /// Calls back robots on their way to a wait node that could take work no
    /// free robot took this tick: their move is cancelled, and once a robot has
    /// let it go the work is allocated to it as to any idle robot. One robot is
    /// called back for each task left. See ADR-095.
    ///
    /// The fit is judged on capabilities, as the scheduler judges it, rather
    /// than by asking the scheduler: allocation may keep state, and a robot
    /// called back may still be passed over for another when it stops.
    fn call_back_from_wait(
        &self,
        inputs: &[RobotInput],
        left: &[TaskView],
    ) -> Vec<InterruptIntent> {
        if left.is_empty() || self.wait_moves.is_empty() {
            return Vec::new();
        }
        let mut waiting: Vec<RobotView> = self
            .robot_views(inputs, true)
            .into_iter()
            .filter(|r| self.wait_moves.get(&r.robot_id).is_some_and(|w| w.accepted))
            .collect();
        waiting.sort_unstable_by_key(|r| r.robot_id);
        let mut called = Vec::new();
        for task in left {
            let Some(at) = waiting.iter().position(|r| {
                task.required_capabilities
                    .iter()
                    .all(|cap| r.capabilities.has(cap.as_str()))
            }) else {
                continue;
            };
            let robot = waiting.swap_remove(at);
            called.push(InterruptIntent {
                robot_id: robot.robot_id,
                interrupt: Interrupt::CancelTask {
                    task_id: self.wait_moves[&robot.robot_id].task,
                },
            });
        }
        called
    }

    /// Build the update-ready signal for a dispatched `software-update` hold
    /// task: the robot's serial and the release the hold carries. `None` if the
    /// robot has no serial (it cannot be named to Solution) or the task carries
    /// no release id (it always should — the mission builder sets it).
    fn update_ready_signal(
        spec: &TaskSpec,
        hold: Uuid,
        robot_id: Uuid,
        inputs: &[RobotInput],
    ) -> Option<UpdateReadySignal> {
        let robot_serial = inputs
            .iter()
            .find(|i| i.robot_id == robot_id)?
            .serial_number
            .clone()?;
        let release_id = spec.parameters.get("release_id")?.as_str()?.to_owned();
        Some(UpdateReadySignal {
            robot_serial,
            release_id,
            hold_ticket: hold,
        })
    }

    /// The hold task of the software update parking `robot_serial` for
    /// `release_id`, if one holds it now.
    ///
    /// The mission source records the (serial, release) the park-and-hold was for;
    /// the hold task is the one still occupying the robot: `Dispatched` once it
    /// arrived, `InProgress` once it reported the hold started. A robot that has
    /// not begun holding has nothing to settle.
    ///
    /// With a `ticket` only the hold task of that id answers, and only while its
    /// mission still names the same serial and release: an outcome for an earlier
    /// hold of the same pair finds nothing. Without one (a Solution older than
    /// tickets) any hold of the pair answers. See ADR-084.
    fn held_update(
        &self,
        robot_serial: &str,
        release_id: &str,
        ticket: Option<Uuid>,
    ) -> Option<Uuid> {
        self.missions.iter().find_map(|m| {
            if m.state() != MissionState::Running {
                return None;
            }
            let src = &m.spec().source;
            let is_this = src.get("kind").and_then(|v| v.as_str()) == Some("software_update")
                && src.get("robot").and_then(|v| v.as_str()) == Some(robot_serial)
                && src.get("release_id").and_then(|v| v.as_str()) == Some(release_id);
            if !is_this {
                return None;
            }
            m.dag()
                .tasks()
                .iter()
                .find(|t| {
                    t.task_type() == SOFTWARE_UPDATE
                        && matches!(t.state(), TaskState::Dispatched | TaskState::InProgress)
                        && ticket.is_none_or(|ticket| t.id().as_uuid() == ticket)
                })
                .map(|t| t.id().as_uuid())
        })
    }

    /// Take in how a held software update ended short of an install. Matched on
    /// the ticket, or (serial, release) without one, like
    /// [`complete_software_update`](Self::complete_software_update); `false` when
    /// nothing is held for it.
    ///
    /// A failed install keeps the robot held and raises [`SW_UPDATE_FAILED_CODE`]
    /// for a person: the host agent rolled itself back, but what half-ran is for a
    /// person to judge before the robot drives again. A cancelled update cancels
    /// its hold task and mission the way a person cancels any mission, so the
    /// order ends cancelled rather than failed and the robot returns to the pool. Solution repeats an outcome until the fleet answers, so a
    /// repeat changes nothing.
    pub fn settle_software_update(
        &mut self,
        robot_serial: &str,
        release_id: &str,
        ticket: Option<Uuid>,
        outcome: UpdateOutcome,
    ) -> bool {
        let Some(hold_id) = self.held_update(robot_serial, release_id, ticket) else {
            return false;
        };
        match outcome {
            UpdateOutcome::Failed(reason) => {
                let robot = self.task_robot.get(&hold_id).copied();
                let now_ms = self.clock.sim_time_ms();
                let watch = self
                    .sw_updates
                    .entry(hold_id)
                    .or_insert_with(|| UpdateWatch {
                        robot: robot.unwrap_or_default(),
                        signal: UpdateReadySignal {
                            robot_serial: robot_serial.to_owned(),
                            release_id: release_id.to_owned(),
                            hold_ticket: hold_id,
                        },
                        since_ms: now_ms,
                        signaled_ms: Some(now_ms),
                        failure: None,
                    });
                watch.failure = Some(reason.clone());
                let source = watch.robot.to_string();
                tracing::warn!(robot = %robot_serial, release = %release_id, %reason, "software update failed: the robot stays held for a person");
                let raised = self.alarms.raise(
                    Alarm::new(
                        SW_UPDATE_FAILED_CODE,
                        AlarmGrade::Warning,
                        "the robot's software update failed and it stays at its service point — install again or cancel the update in Software, update history",
                        &source,
                        now_ms,
                    )
                    .with_params(alarm_params([
                        ("release", release_id.to_owned()),
                        ("reason", reason),
                    ]))
                    .with_recovery(AlarmRecovery::Manual)
                    .with_origin(AlarmOrigin::Control),
                );
                let cleared =
                    self.alarms
                        .clear(&AlarmCode::new(SW_UPDATE_OVERDUE_CODE), &source, now_ms);
                for t in [raised, cleared].into_iter().flatten() {
                    self.emit_alarm_transition(t);
                }
            }
            UpdateOutcome::Cancelled => self.cancel_update(hold_id),
        }
        true
    }

    /// Cancel a held update's hold task and its mission because a person
    /// cancelled the update, the same way [`cancel_mission`](Self::cancel_mission)
    /// cancels any mission: nothing fails. The robot returns to the pool. A robot
    /// still reporting the hold task is told to cancel it by the reconnect check.
    fn cancel_update(&mut self, hold_id: Uuid) {
        self.end_update_watch(hold_id);
        let Some(mission) = self.mission_of_task(hold_id) else {
            return;
        };
        if self.stop_mission(mission).is_err() {
            return;
        }
        self.release_cancelled_mission(mission);
        tracing::info!(%mission, "software update cancelled: the robot returns to the pool");
    }

    /// Stop watching a held update and lower its alarms.
    fn end_update_watch(&mut self, hold_id: Uuid) {
        let Some(watch) = self.sw_updates.remove(&hold_id) else {
            return;
        };
        let now_ms = self.clock.sim_time_ms();
        let source = watch.robot.to_string();
        for code in [SW_UPDATE_FAILED_CODE, SW_UPDATE_OVERDUE_CODE] {
            if let Some(t) = self.alarms.clear(&AlarmCode::new(code), &source, now_ms) {
                self.emit_alarm_transition(t);
            }
        }
    }

    /// How long (sim ms) a held update may go without an outcome before
    /// [`SW_UPDATE_OVERDUE_CODE`] stands.
    pub fn set_sw_update_timeout_ms(&mut self, timeout_ms: u64) {
        self.sw_update_timeout_ms = timeout_ms;
    }

    /// Keep each held update moving: signal readiness again while no outcome has
    /// come, raise [`SW_UPDATE_OVERDUE_CODE`] past the time limit, and drop the
    /// watches whose hold ended. Returns the readiness signals to send again.
    ///
    /// A hold the fleet holds with no watch, as after a restart, is taken up again
    /// and signalled at once: Solution answers a repeat for an update it already
    /// has by reporting that update's outcome again, so a restarted fleet learns a
    /// failure it forgot.
    fn watch_software_updates(&mut self) -> Vec<UpdateReadySignal> {
        let now_ms = self.clock.sim_time_ms();
        self.adopt_held_updates(now_ms);

        let ended: Vec<Uuid> = self
            .sw_updates
            .keys()
            .copied()
            .filter(|task| {
                !self
                    .missions
                    .iter()
                    .filter(|m| !m.state().is_terminal())
                    .any(|m| {
                        m.dag()
                            .task(TaskId::from_uuid(*task))
                            .is_some_and(|t| !t.state().is_terminal())
                    })
            })
            .collect();
        for task in ended {
            self.end_update_watch(task);
        }

        let mut resend = Vec::new();
        let mut overdue = Vec::new();
        for watch in self.sw_updates.values_mut() {
            if watch.failure.is_some() {
                continue;
            }
            if watch
                .signaled_ms
                .is_none_or(|at| now_ms.saturating_sub(at) >= SW_UPDATE_RESIGNAL_MS)
            {
                watch.signaled_ms = Some(now_ms);
                resend.push(watch.signal.clone());
            }
            overdue.push((
                watch.robot,
                watch.signal.release_id.clone(),
                now_ms.saturating_sub(watch.since_ms) >= self.sw_update_timeout_ms,
            ));
        }
        self.judge_overdue_updates(overdue, now_ms);
        resend
    }

    /// Watch the held updates the fleet holds with no watch: after a restart
    /// the hold came back from the ledger, the watch did not.
    fn adopt_held_updates(&mut self, now_ms: u64) {
        let mut adopted = Vec::new();
        for mission in self.missions.iter().filter(|m| !m.state().is_terminal()) {
            let source = &mission.spec().source;
            if source.get("kind").and_then(|v| v.as_str()) != Some("software_update") {
                continue;
            }
            let Some(serial) = source.get("robot").and_then(|v| v.as_str()) else {
                continue;
            };
            for task in mission.dag().tasks() {
                let task_uuid = task.id().as_uuid();
                if task.task_type() != SOFTWARE_UPDATE
                    || !matches!(task.state(), TaskState::Dispatched | TaskState::InProgress)
                    || self.sw_updates.contains_key(&task_uuid)
                {
                    continue;
                }
                let (Some(robot), Some(release)) = (
                    self.task_robot.get(&task_uuid).copied(),
                    task.parameters().get("release_id").and_then(|v| v.as_str()),
                ) else {
                    continue;
                };
                adopted.push((
                    task_uuid,
                    UpdateWatch {
                        robot,
                        signal: UpdateReadySignal {
                            robot_serial: serial.to_owned(),
                            release_id: release.to_owned(),
                            hold_ticket: task_uuid,
                        },
                        since_ms: now_ms,
                        signaled_ms: None,
                        failure: None,
                    },
                ));
            }
        }
        self.sw_updates.extend(adopted);
    }

    /// Raise [`SW_UPDATE_OVERDUE_CODE`] on each robot whose update is `late`, and
    /// clear it on the others.
    fn judge_overdue_updates(&mut self, updates: Vec<(Uuid, String, bool)>, now_ms: u64) {
        for (robot, release, late) in updates {
            let source = robot.to_string();
            let transition = if late {
                self.alarms.raise(
                    Alarm::new(
                        SW_UPDATE_OVERDUE_CODE,
                        AlarmGrade::Warning,
                        "the robot has waited at its service point past the update time limit with no word from Solution — check Software, update history and the host agent",
                        &source,
                        now_ms,
                    )
                    .with_params(alarm_params([("release", release)]))
                    .with_recovery(AlarmRecovery::Auto)
                    .with_origin(AlarmOrigin::Control),
                )
            } else {
                self.alarms
                    .clear(&AlarmCode::new(SW_UPDATE_OVERDUE_CODE), &source, now_ms)
            };
            if let Some(t) = transition {
                self.emit_alarm_transition(t);
            }
        }
    }

    /// Close the fleet's hold on a robot whose software update Solution finished
    /// installing — the reverse of the readiness signal
    /// (`update_ready_signal`). The signal handed the
    /// robot to Solution parked-and-held; this releases that hold so
    /// [`finish_tick`](Self::finish_tick) completes the mission and the robot
    /// returns to the dispatch pool.
    ///
    /// Matched on the ticket the signal carried (the hold task's id) and the
    /// (serial, release) recorded in the park-and-hold mission's source; on the
    /// pair alone when the outcome carries no ticket. `Ok(false)` when nothing is
    /// held for it: a stale or duplicate loopback closes nothing rather than
    /// completing the wrong task.
    ///
    /// # Errors
    /// A message when a matched hold task could not be transitioned to complete
    /// (it was in an unexpected state) — the loopback found the hold but the
    /// task machine refused, which the caller surfaces rather than swallowing.
    pub fn complete_software_update(
        &mut self,
        robot_serial: &str,
        release_id: &str,
        ticket: Option<Uuid>,
    ) -> Result<bool, String> {
        let Some(hold_id) = self.held_update(robot_serial, release_id, ticket) else {
            return Ok(false);
        };

        // Complete the hold exactly as a robot's `TaskCompleted` would
        // (`apply_robot_event` parity): start it first if it is still
        // `Dispatched`, so `complete()` is valid whether or not the robot
        // reported the hold started. The next `finish_tick` sees all tasks done,
        // completes the mission, and `release_mission` drops the pin — the robot
        // is back in the pool.
        let robot = self.task_robot.get(&hold_id).copied();
        let task = self
            .find_task_mut(hold_id)
            .ok_or_else(|| "the hold task vanished before it could be released".to_owned())?;
        if task.state() == TaskState::Dispatched {
            let _ = task.start();
        }
        task.complete()
            .map_err(|e| format!("could not release the hold task: {e}"))?;
        self.task_robot.remove(&hold_id);
        self.end_update_watch(hold_id);
        if let Some(robot) = robot {
            self.clear_route(robot);
        }
        let envelope = self.envelope();
        self.append(ProbeEvent::TaskCompleted {
            envelope,
            task_id: hold_id.to_string(),
            robot_id: robot.map(|r| r.to_string()).unwrap_or_default(),
        });
        Ok(true)
    }

    // ── Energy policy ───────────────────────────────────────────────────────

    /// Fleet-managed charging (housekeeping, distinct from operator missions).
    /// Each tick: advance every in-flight charge cycle, then start a cycle for
    /// any idle, healthy, low-`SoC` robot if a charger is free. The fleet pins the
    /// cycle to *that* robot by dispatching to it directly, bypassing the
    /// scheduler (which would not guarantee the right robot, BR-008).
    ///
    /// Returns the charge dispatches (nav-to-dock / charge) to deliver and any
    /// stop interrupts (a `CancelTask` once a robot reaches target `SoC`).
    fn energy_tick(
        &mut self,
        inputs: &[RobotInput],
    ) -> (Vec<DispatchIntent>, Vec<InterruptIntent>) {
        let mut dispatches = Vec::new();
        let mut interrupts = Vec::new();
        self.judge_charger_ports();
        if self.chargers.is_empty() {
            return (dispatches, interrupts);
        }

        // 1) Advance existing assignments. Sorted: `HashMap` iteration order is
        // per-instance random, and the emitted charge events must not depend on
        // it (determinism gate).
        let mut assigned: Vec<Uuid> = self.charge_assignments.keys().copied().collect();
        assigned.sort_unstable();
        for robot_id in assigned {
            // The runtime and `FleetServer` pass every registered robot each tick,
            // so only a caller that drives the core directly (tests) omits one.
            // The cycle is held.
            let Some(input) = inputs.iter().find(|i| i.robot_id == robot_id) else {
                continue;
            };
            let assignment = self.charge_assignments[&robot_id].clone();
            // A robot whose circuit breaker tripped mid-cycle cannot finish
            // charging: release its charger and abandon the cycle so the station
            // is not stranded `Reserved`.
            if input.tripped {
                let _ = self.command_charger(&assignment.charger, ChargeCommand::Idle);
                self.charge_assignments.remove(&robot_id);
                self.clear_route(robot_id);
                continue;
            }
            match assignment.stage {
                ChargeStage::Dispatching => {
                    // (Re)emit the nav-to-dock dispatch until the robot accepts.
                    let (spec, unrouted) = self.charge_nav_spec(&assignment, robot_id, inputs);
                    if let Some(why) = unrouted {
                        self.charge_assignments.remove(&robot_id);
                        self.drop_unrouted_charge(robot_id, &assignment.charger, &why);
                        continue;
                    }
                    dispatches.push(DispatchIntent {
                        robot_id,
                        task_uuid: assignment.nav_task,
                        spec,
                    });
                }
                ChargeStage::Docking => {
                    // (Re)emit the charge dispatch until the robot accepts.
                    dispatches.push(DispatchIntent {
                        robot_id,
                        task_uuid: assignment.charge_task,
                        spec: self.charge_task_spec(&assignment),
                    });
                }
                ChargeStage::Charging => {
                    if input.battery >= assignment.target_soc {
                        // Target reached: release the charger, stop the robot,
                        // and record the completion. Keep the assignment in
                        // `Releasing` so the robot's CancelTask event is absorbed
                        // by `apply_charge_event` rather than read as a failure.
                        let _ = self.command_charger(&assignment.charger, ChargeCommand::Idle);
                        let now_ms = self.clock.sim_time_ms();
                        if let Some(a) = self.charge_assignments.get_mut(&robot_id) {
                            a.stage = ChargeStage::Releasing;
                            a.releasing_since_ms = Some(now_ms);
                        }
                        self.charged(robot_id, &assignment.charger);
                        interrupts.push(InterruptIntent {
                            robot_id,
                            interrupt: Interrupt::CancelTask {
                                task_id: assignment.charge_task,
                            },
                        });
                    }
                }
                // Releasing waits for the robot to end the charge task, in
                // `apply_charge_event`; one that never does is let go here.
                ChargeStage::Releasing => self.watch_release(robot_id, &assignment),
                // EnRoute waits for the arrival, in `apply_charge_event`.
                ChargeStage::EnRoute => {}
            }
        }

        // A reserved world swap starts no cycle: it would dock at a charger the new
        // world may not have, and hold the swap back until it ends. A stop starts
        // none either: it would hold the stop back.
        if self.reserved_world.is_some() || self.stopping || self.awaiting_handover {
            return (dispatches, interrupts);
        }
        self.start_charge_cycles(inputs, &mut dispatches);
        (dispatches, interrupts)
    }

    /// Starts cycles for idle, healthy, low-`SoC` robots without one, while a
    /// free charger is left. A robot between the legs of a mission, or held, may
    /// carry its payload and does not leave for the charger with it.
    fn start_charge_cycles(&mut self, inputs: &[RobotInput], dispatches: &mut Vec<DispatchIntent>) {
        let carrying = self.carrying_robots();
        let now = self.clock.sim_time_ms();
        for input in inputs {
            if self.charge_assignments.contains_key(&input.robot_id)
                || [&self.stopped_charges, &self.failed_charges]
                    .iter()
                    .filter_map(|waits| waits.get(&input.robot_id))
                    .any(|wait| now < wait.next_ms)
                || carrying.contains(&input.robot_id)
                || input.tripped
                || !input.available
                || self.off_graph.contains(&input.robot_id)
                || self.stranded.contains(&input.robot_id)
                || self.park_moves.contains_key(&input.robot_id)
                || self.wait_moves.contains_key(&input.robot_id)
                // A non-finite SoC reading (NaN/inf from a malformed driver) is
                // not "low" — `NaN > low_soc` is false, which would otherwise
                // trigger a spurious charge cycle on an unknown battery.
                || !input.battery.is_finite()
                || input.battery > self.low_soc
            {
                continue;
            }
            // None free that fits this robot — another may fit, or next tick.
            let Some((charger, step)) = self.reserve_free_charger(input, inputs) else {
                continue;
            };
            let (dock_node, dock_xy) = self.charger_stand(&charger, step.as_ref());
            // On the charger already: it charges there, with no drive. See ADR-095.
            let in_place = self.stands_on(input, dock_node.as_deref(), dock_xy);
            let assignment = ChargeAssignment {
                charger,
                stage: if in_place {
                    ChargeStage::Docking
                } else {
                    ChargeStage::Dispatching
                },
                nav_task: Uuid::new_v4(),
                charge_task: Uuid::new_v4(),
                target_soc: self.target_soc,
                dock_node,
                dock_xy,
                step,
                releasing_since_ms: None,
            };
            let (task_uuid, spec) = if in_place {
                (assignment.charge_task, self.charge_task_spec(&assignment))
            } else {
                let (spec, unrouted) = self.charge_nav_spec(&assignment, input.robot_id, inputs);
                if let Some(why) = unrouted {
                    self.drop_unrouted_charge(input.robot_id, &assignment.charger, &why);
                    continue;
                }
                (assignment.nav_task, spec)
            };
            dispatches.push(DispatchIntent {
                robot_id: input.robot_id,
                task_uuid,
                spec,
            });
            let (robot_id, charger, direct) = (
                input.robot_id,
                assignment.charger.clone(),
                assignment.step.is_some(),
            );
            self.charge_assignments.insert(robot_id, assignment);
            if in_place {
                self.reached_charger(robot_id, &charger, direct);
            }
        }
    }

    /// Where a robot stands to charge at `charger`: the contact node of its port
    /// when the robot works the charger over its own PIO, else the charger's own
    /// place and the node nearest it.
    fn charger_stand(
        &self,
        charger: &ChargerId,
        step: Option<&EquipmentStep>,
    ) -> (Option<String>, (f64, f64)) {
        match step {
            Some(step) => self.contact_node_dock(step),
            None => self.charger_dock(charger),
        }
    }

    /// Whether `input`'s robot stands on a place: reached `node` (nearest it and
    /// within its arrival radius), or without a world within
    /// [`CHARGER_STAND_M`] of `xy`. What counts for this robot's own moves —
    /// charging where it stands, leaving a charger — since driving is skipped on
    /// it. A robot that does not know where it is stands nowhere.
    fn stands_on(&self, input: &RobotInput, node: Option<&str>, xy: (f64, f64)) -> bool {
        if !input.localized {
            return false;
        }
        let (x, y) = input.position;
        match (node, self.world.as_ref()) {
            (Some(node), Some(world)) => world.reached(node, x, y),
            _ => (x - xy.0).hypot(y - xy.1) <= CHARGER_STAND_M,
        }
    }

    /// Whether `input`'s robot keeps a place from other robots: `node` is the
    /// node nearest it, or without a world it is within [`CHARGER_STAND_M`] of
    /// `xy`. Wider than [`stands_on`](Self::stands_on) on purpose: a robot on
    /// its way onto or off a place still holds it.
    fn keeps(&self, input: &RobotInput, node: Option<&str>, xy: (f64, f64)) -> bool {
        if !input.localized {
            return false;
        }
        let (x, y) = input.position;
        match (node, self.world.as_ref()) {
            (Some(node), Some(world)) => world.nearest_node_id(x, y) == Some(node),
            _ => (x - xy.0).hypot(y - xy.1) <= CHARGER_STAND_M,
        }
    }

    /// The cycle has its robot on the charger: power is asked for and the cycle
    /// waits for the robot to take the charge. A charger the robot works over its
    /// own PIO is asked for power by the protocol, not by the fleet.
    fn reached_charger(&mut self, robot_id: Uuid, charger: &ChargerId, direct: bool) {
        if !direct {
            let _ = self.command_charger(charger, ChargeCommand::Charge);
        }
        if let Some(a) = self.charge_assignments.get_mut(&robot_id) {
            a.stage = ChargeStage::Docking;
        }
        // The nav route has served its purpose; drop it so the parked, charging
        // robot stops taking part in per-hop traffic gating.
        self.clear_route(robot_id);
        let envelope = self.envelope();
        self.append(ProbeEvent::ChargingStarted {
            envelope,
            robot_id: robot_id.to_string(),
            charger_id: charger.to_string(),
        });
    }

    /// Reserve a free charger `input`'s robot fits, commanding it `Reserve`.
    /// Returns its id and the step at its port when the robot works it over its
    /// own PIO, or `None` if none is free. The charger the robot stands on comes
    /// first; then the first in order. The charger the robot's last charge
    /// stopped at is passed over while another is free.
    ///
    /// A charger is free only if it reports assignable, no active assignment
    /// still references it, **and** no other robot stands on it. A robot in
    /// `Releasing` has commanded its charger `Idle` but may still be docked, and
    /// one whose cycle has ended may stay on its charger (ADR-095), so a charger
    /// reporting `Idle` is not enough. A charger whose port cannot be worked
    /// ([`judge_charger_ports`](Self::judge_charger_ports)) or whose stand no
    /// robot may be sent to ([`charger_open`](Self::charger_open)) is passed over.
    fn reserve_free_charger(
        &self,
        input: &RobotInput,
        inputs: &[RobotInput],
    ) -> Option<(ChargerId, Option<EquipmentStep>)> {
        let mut free: Vec<_> = self
            .chargers
            .iter()
            .filter_map(|c| {
                let free = c.readout().status.is_assignable()
                    && !self
                        .charge_assignments
                        .values()
                        .any(|a| a.charger == *c.id());
                if !free {
                    return None;
                }
                let step = self
                    .world
                    .as_ref()
                    .map_or(Ok(None), |w| w.charger_step(c.id().as_str()))
                    .ok()?;
                let (node, xy) = self.charger_stand(c.id(), step.as_ref());
                let taken = inputs.iter().any(|other| {
                    other.robot_id != input.robot_id && self.keeps(other, node.as_deref(), xy)
                });
                let here = self.stands_on(input, node.as_deref(), xy);
                (!taken
                    && self.charger_fits(input, step.as_ref())
                    && self.charger_open(c.id(), step.as_ref()))
                .then_some((c, step, here))
            })
            .collect();
        let ended_at: Vec<&ChargerId> = [&self.stopped_charges, &self.failed_charges]
            .iter()
            .filter_map(|waits| waits.get(&input.robot_id))
            .map(|wait| &wait.charger)
            .collect();
        free.sort_by_key(|(_, _, here)| !here);
        let pick = free
            .iter()
            .position(|(c, _, _)| !ended_at.contains(&c.id()))
            .unwrap_or(0);
        if free.is_empty() {
            return None;
        }
        let (charger, step, _) = free.swap_remove(pick);
        // Reserve it (best-effort; a driver that rejects is skipped next tick).
        charger.set_desired(ChargeCommand::Reserve).ok()?;
        Some((charger.id().clone(), step))
    }

    /// Whether `input`'s robot can charge at a charger whose port has it run
    /// `step`: it is [fitted](Self::charger_equipped) for it and its model can
    /// [drive into](Self::charger_drivable) the port's dock.
    fn charger_fits(&self, input: &RobotInput, step: Option<&EquipmentStep>) -> bool {
        self.charger_equipped(input, step) && self.charger_drivable(input, step)
    }

    /// Whether `input`'s robot carries what a charger whose port has it run `step`
    /// asks for: one it works over its own PIO module asks for a charge contactor
    /// and the module the protocol's medium speaks. Any robot fits a charger the
    /// fleet commands.
    fn charger_equipped(&self, input: &RobotInput, step: Option<&EquipmentStep>) -> bool {
        let Some(step) = step else {
            return true;
        };
        let pio = self
            .world
            .as_ref()
            .and_then(|w| w.pio_capability_of(&step.port));
        let fitted = self.usable_capabilities(input);
        fitted.has(capability::CHARGE_CONTACTOR) && pio.is_none_or(|cap| fitted.has(cap))
    }

    /// Whether `input`'s robot's model can drive into the dock of the port a
    /// charger has it run `step` at and back out: a robot sent to one it cannot
    /// drive refuses the charge, and the next charger it is sent to may be the
    /// same kind. Which face meets the charger is not asked: where a model carries
    /// its charge contacts is the robot's own business (see [`dock_fit::can_drive`]).
    /// A charger the fleet commands, one whose port is not in a dock, or a robot
    /// that does not say how it drives asks nothing. See ADR-094.
    fn charger_drivable(&self, input: &RobotInput, step: Option<&EquipmentStep>) -> bool {
        let Some(step) = step else {
            return true;
        };
        let dock = self
            .world
            .as_ref()
            .and_then(|w| w.dock_at(&step.port).map(|(_, dock)| dock));
        let drive = input
            .handover
            .announce
            .as_ref()
            .and_then(|announce| announce.drive.as_ref());
        match (drive, dock) {
            (Some(drive), Some(dock)) => dock_fit::can_drive(drive, &dock),
            _ => true,
        }
    }

    /// The capabilities `input`'s robot can be given work by: its roster, less the
    /// fitted ones its boot did not announce. A robot not yet judged keeps its
    /// roster. See ADR-088.
    fn usable_capabilities(&self, input: &RobotInput) -> Capabilities {
        self.readiness.get(&input.robot_id).map_or_else(
            || input.capabilities.clone(),
            |r| r.capabilities(&input.capabilities),
        )
    }

    /// Records that `robot_id` charged to the end at `charger`, which settles
    /// what an earlier stopped, failed or pulled-off charge left standing.
    fn charged(&mut self, robot_id: Uuid, charger: &ChargerId) {
        let envelope = self.envelope();
        self.append(ProbeEvent::ChargingCompleted {
            envelope,
            robot_id: robot_id.to_string(),
            charger_id: charger.to_string(),
        });
        self.stopped_charges.remove(&robot_id);
        self.failed_charges.remove(&robot_id);
    }

    /// Takes what ended a charge task short of its end, and returns whether it
    /// was one of the two ends noted here. A stop by the robot's safety policy
    /// holds the robot back from charging for a wait ([`CHARGE_STOPPED_CODE`]),
    /// in place of a wait an earlier failure set; a robot people moved off the
    /// charger is noted for the operator ([`PULLED_OFF_CHARGER_CODE`]) and sent
    /// again at once, as people are handling it. A robot from before the
    /// moved-off cause reports that as docked outside its tolerance mid-charge.
    fn note_charge_end(
        &mut self,
        robot_id: Uuid,
        charger: &ChargerId,
        error: &str,
        handshake: Option<&HandshakeFailure>,
    ) -> bool {
        if error == probe_fleet_interface::CHARGE_STOPPED {
            let wait = self.next_charge_wait(
                self.stopped_charges.get(&robot_id),
                charger,
                error,
                CHARGE_RETRY_FIRST_MS,
                CHARGE_RETRY_MAX_MS,
            );
            tracing::warn!(
                robot = %robot_id,
                %charger,
                wait_s = wait.wait_ms / 1000,
                "the robot stopped its charge on its safety policy: it is sent to charge again after the wait"
            );
            self.stopped_charges.insert(robot_id, wait);
            self.failed_charges.remove(&robot_id);
            return true;
        }
        let moved_off = handshake.is_some_and(|h| match h.cause {
            Some(HandshakeCause::MovedOff) => true,
            Some(HandshakeCause::PoseTolerance) => h.phase == TransferPhase::During,
            _ => false,
        });
        if moved_off {
            tracing::warn!(robot = %robot_id, %charger, "people moved the robot off the charger mid-charge");
            self.note_event(
                &robot_id.to_string(),
                PULLED_OFF_CHARGER_CODE,
                "Warning",
                "people moved the robot off the charger while its contacts touched — \
                 take it out of automatic at the charger and let the charger let go before \
                 moving it"
                    .to_owned(),
                alarm_params([("charger", charger.to_string())]),
            );
        }
        moved_off
    }

    /// Holds `robot_id` back from charging for a wait after its charge cycle
    /// failed on `error`. See [`CHARGE_FAILED_CODE`].
    fn note_failed_charge(&mut self, robot_id: Uuid, charger: &ChargerId, error: &str) {
        let wait = self.next_charge_wait(
            self.failed_charges.get(&robot_id),
            charger,
            error,
            CHARGE_FAILED_RETRY_FIRST_MS,
            CHARGE_FAILED_RETRY_MAX_MS,
        );
        tracing::warn!(
            robot = %robot_id,
            %charger,
            %error,
            wait_s = wait.wait_ms / 1000,
            "the robot's charge cycle failed: it is sent to charge again after the wait"
        );
        self.failed_charges.insert(robot_id, wait);
    }

    /// The wait after a charge that ended short at `charger`: `first_ms` after
    /// the first, and twice the `last` one after each further, up to `max_ms`.
    fn next_charge_wait(
        &self,
        last: Option<&ChargeWait>,
        charger: &ChargerId,
        reason: &str,
        first_ms: u64,
        max_ms: u64,
    ) -> ChargeWait {
        let wait_ms = last.map_or(first_ms, |w| (w.wait_ms * 2).min(max_ms));
        ChargeWait {
            charger: charger.clone(),
            reason: reason.to_owned(),
            wait_ms,
            next_ms: self.clock.sim_time_ms() + wait_ms,
        }
    }

    /// Sorts the chargers by whether a cycle can start at their port, for
    /// [`judge_unworkable`](Self::judge_unworkable) to alarm on along with the
    /// held tasks. A charger whose port has the robot run a protocol this world
    /// carries no body for would send the robot in without the handshake the
    /// charger waits for. Each is logged once when it starts to be passed over.
    fn judge_charger_ports(&mut self) {
        let mut unworkable = BTreeSet::new();
        if let Some(world) = &self.world {
            for charger in &self.chargers {
                let id = charger.id().as_str();
                if let Err(Unworkable::Protocol(_)) = world.charger_step(id) {
                    unworkable.insert(id.to_owned());
                }
            }
        }
        for charger in unworkable.difference(&self.unworkable_chargers) {
            tracing::warn!(
                %charger,
                "charger passed over: the world carries no body for the protocol its port runs"
            );
        }
        self.unworkable_chargers = unworkable;
    }

    /// The contact node of a charger's port and its position: where the robot's
    /// drive ends. The robot stops short of it at the entry node when the port
    /// runs a protocol, and the protocol's docking stage drives the entry link.
    /// See ADR-094.
    fn contact_node_dock(&self, step: &EquipmentStep) -> (Option<String>, (f64, f64)) {
        let xy = self
            .world
            .as_ref()
            .and_then(|w| w.graph.get_node(&step.contact_node))
            .map(|n| (n.position.x, n.position.y))
            .unwrap_or_default();
        (Some(step.contact_node.clone()), xy)
    }

    /// Lets go of a cycle whose robot was told to stop and has not ended the
    /// charge task within the time the stop can take: a robot charging over its
    /// own PIO first runs the charger's protocol to its end, so the bound is the
    /// longest pass of it; any other answers at once, and a margin covers a slow
    /// link. The charger is released, and the task counts as ended: a robot
    /// still on it is told to stop again and then left for a person, as with
    /// any task it keeps after being told to stop.
    fn watch_release(&mut self, robot_id: Uuid, assignment: &ChargeAssignment) {
        let Some(since) = assignment.releasing_since_ms else {
            return;
        };
        let bound = assignment
            .step
            .as_ref()
            .and_then(|step| step.protocol.as_ref())
            .map_or(0, |p| p.body.longest_pass_s() * 1000)
            + HANDSHAKE_STOP_MARGIN_MS;
        if self.clock.sim_time_ms().saturating_sub(since) <= bound {
            return;
        }
        tracing::warn!(
            robot = %robot_id,
            charger = %assignment.charger,
            "the robot did not end its charge after being told to stop: the charger is let go"
        );
        let _ = self.command_charger(&assignment.charger, ChargeCommand::Idle);
        self.charge_assignments.remove(&robot_id);
        self.clear_route(robot_id);
        self.note_ended_tasks([assignment.charge_task]);
    }

    /// The node a charger stands on, if a world is configured, and its world
    /// position: the node of the world as drawn nearest it, switched on or not.
    ///
    /// The robot charges on that node and no other: a node further off is not
    /// where the charger's contacts are. A charger whose node no robot may be
    /// sent to is passed over ([`charger_open`](Self::charger_open)) rather than
    /// another node taken in its place.
    fn charger_dock(&self, charger_id: &ChargerId) -> (Option<String>, (f64, f64)) {
        let Some(charger) = self.charger(charger_id) else {
            return (None, (0.0, 0.0));
        };
        let xy = charger.position();
        let node = self.world.as_ref().and_then(|w| {
            w.design
                .graph
                .nodes()
                .map(|n| ((n.position.x - xy.0).hypot(n.position.y - xy.1), &n.id))
                .min_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(b.1)))
                .map(|(_, id)| id.clone())
        });
        (node, xy)
    }

    /// Whether a robot may be sent to `charger`'s stand to charge, as
    /// [`WorldContext::charges_on`] judges its node. Without a world, every
    /// charger may.
    fn charger_open(&self, charger: &ChargerId, step: Option<&EquipmentStep>) -> bool {
        match (self.charger_stand(charger, step).0, self.world.as_ref()) {
            (Some(node), Some(world)) => world.charges_on(&node),
            _ => true,
        }
    }

    /// Build the nav-to-dock spec for a charge cycle, planning + attaching a
    /// route (and storing it for per-hop gating) when a world is configured, with
    /// the planner's failure beside it: a drive no route reaches does not go out
    /// ([`drop_unrouted_charge`](Self::drop_unrouted_charge)).
    ///
    /// The drive carries the charger's step when the robot runs its protocol, so
    /// the robot stops at the entry node for the handshake. See ADR-094.
    fn charge_nav_spec(
        &mut self,
        assignment: &ChargeAssignment,
        robot_id: Uuid,
        inputs: &[RobotInput],
    ) -> (TaskSpec, Option<PlanError>) {
        let mut spec = TaskSpec::new(assignment.nav_task, "navigate")
            .with_param("target_x", serde_json::json!(assignment.dock_xy.0))
            .with_param("target_y", serde_json::json!(assignment.dock_xy.1));
        if let Some(node) = &assignment.dock_node {
            spec = spec.with_target(TaskBinding::node(node.clone()));
        }
        if let Some(step) = &assignment.step {
            spec = spec.with_equipment(step.clone());
        }
        self.try_plan_route(robot_id, spec, inputs)
    }

    /// Ends a charge cycle whose drive to `charger` no route reaches before
    /// anything goes out for it: the charger is let go and the cycle counts as
    /// failed, so the robot waits and then tries another charger first. A drive
    /// sent without its route would reach the charger by whatever way the robot
    /// takes, through what the world keeps it out of. See
    /// [`CHARGE_FAILED_CODE`].
    fn drop_unrouted_charge(&mut self, robot_id: Uuid, charger: &ChargerId, why: &PlanError) {
        let _ = self.command_charger(charger, ChargeCommand::Idle);
        self.clear_route(robot_id);
        self.note_failed_charge(
            robot_id,
            charger,
            &format!("no route reaches the charger: {why}"),
        );
    }

    /// Build the parked-charge spec. At a charger the robot works over its own
    /// PIO it carries the port's step, bound to the port, and the robot runs the
    /// charger's protocol from the entry node, driving the entry link the layout
    /// the spec names draws. See ADR-094.
    /// At a charger the robot works over its own PIO the robot stays on the
    /// contact once the protocol's signals are down, whatever the site does with
    /// charged robots: its next move leaves by the reverse link. A site that
    /// sends them to a wait node sends one from the charger it stands on, and one
    /// with no free wait node waits on its charger, not on the dock's entry node,
    /// where it would block the way in. See ADR-095.
    fn charge_task_spec(&self, assignment: &ChargeAssignment) -> TaskSpec {
        let mut spec = TaskSpec::new(assignment.charge_task, "charge");
        spec.layout = self.layout_ref();
        match &assignment.step {
            Some(step) => {
                let mut spec = spec
                    .with_target(TaskBinding::Port {
                        equipment_id: Some(step.equipment_id.clone()),
                        port: step.port.clone(),
                    })
                    .with_equipment(step.clone());
                spec.stay_docked = true;
                spec
            }
            None => spec,
        }
    }

    /// Command a charger by id (interior-mutable `&self`).
    fn command_charger(
        &self,
        charger_id: &ChargerId,
        command: ChargeCommand,
    ) -> Result<(), probe_charger::ChargerError> {
        match self.charger(charger_id) {
            Some(c) => c.set_desired(command),
            None => Err(probe_charger::ChargerError::Unavailable(
                charger_id.to_string(),
            )),
        }
    }

    fn charger(&self, charger_id: &ChargerId) -> Option<&dyn ChargerPort> {
        self.chargers
            .iter()
            .find(|c| c.id() == charger_id)
            .map(|boxed| &**boxed)
    }

    fn is_charge_task(&self, robot_id: Uuid, task_uuid: Uuid) -> bool {
        self.charge_assignments
            .get(&robot_id)
            .is_some_and(|a| a.nav_task == task_uuid || a.charge_task == task_uuid)
    }

    /// Whether `task` is one the fleet drives `robot_id` with outside any
    /// mission: a step of its charge cycle, its park move before a swap, or its
    /// move to a wait node.
    fn is_own_task(&self, robot_id: Uuid, task: Uuid) -> bool {
        self.is_charge_task(robot_id, task)
            || [&self.park_moves, &self.wait_moves]
                .iter()
                .any(|moves| moves.get(&robot_id).is_some_and(|park| park.task == task))
    }

    /// Takes the fleet's own tasks a robot lists as finished on its state
    /// stream, as the task event a robot of the other kind sends. Without this a
    /// robot that reports completion only there never arrives at the charger
    /// and never finishes a park move, so the cycle and the swap wait for good.
    /// The list repeats every frame; a task taken once is no longer the fleet's
    /// own or no longer awaited, so a repeat changes nothing.
    fn take_own_task_endings(&mut self, input: &RobotInput) {
        let finished: Vec<Uuid> = input
            .reported_completed
            .iter()
            .copied()
            .filter(|task| self.is_own_task(input.robot_id, *task))
            .collect();
        for task_id in finished {
            self.apply_robot_event(&RobotTaskEvent::TaskCompleted {
                robot_id: input.robot_id,
                task_id,
            });
        }
    }

    /// Fold a charge-task event into the energy state machine (arrival at the
    /// dock → command Charge; nav/charge failure or the stop ack → release +
    /// drop the assignment). Synthetic charge tasks never enter the mission
    /// stream, so these events are absorbed here.
    fn apply_charge_event(&mut self, event: &RobotTaskEvent) {
        let robot_id = event.robot_id();
        let task_id = event.task_id();
        let Some(assignment) = self.charge_assignments.get(&robot_id) else {
            return;
        };
        let charger = assignment.charger.clone();
        let nav_task = assignment.nav_task;
        let direct = assignment.step.is_some();
        let assignment = assignment.clone();
        let driving = matches!(
            assignment.stage,
            ChargeStage::Dispatching | ChargeStage::EnRoute
        );

        match event {
            // Arrived at the dock → start delivering power and park the cycle.
            // Only once: the arrival a robot repeats in its state frames is the
            // same arrival.
            RobotTaskEvent::TaskCompleted { .. } if task_id == nav_task && !driving => {}
            RobotTaskEvent::TaskCompleted { .. } if task_id == nav_task => {
                self.reached_charger(robot_id, &charger, direct);
            }
            // The robot freed itself (the stop ack, or a nav/charge failure):
            // release the charger and end the cycle. A completion the fleet
            // decided on was recorded when it told the robot to stop; one the
            // charger decided on (it reported done) is recorded here.
            RobotTaskEvent::TaskFailed { .. } | RobotTaskEvent::TaskCompleted { .. } => {
                if matches!(event, RobotTaskEvent::TaskCompleted { .. })
                    && task_id == assignment.charge_task
                    && assignment.stage == ChargeStage::Charging
                {
                    self.charged(robot_id, &charger);
                }
                // A failure answering the fleet's own stop is the end it asked for.
                if let RobotTaskEvent::TaskFailed {
                    error, handshake, ..
                } = event
                {
                    let noted = task_id == assignment.charge_task
                        && self.note_charge_end(robot_id, &charger, error, handshake.as_ref());
                    if !noted && assignment.stage != ChargeStage::Releasing {
                        self.note_failed_charge(robot_id, &charger, error);
                    }
                }
                let _ = self.command_charger(&charger, ChargeCommand::Idle);
                self.charge_assignments.remove(&robot_id);
                self.clear_route(robot_id);
            }
            // Started / progress events for synthetic charge tasks are
            // absorbed — as is any future event kind (`RobotTaskEvent` is
            // `#[non_exhaustive]`, see ADR-019): only completion/failure
            // moves the charge state machine.
            _ => {}
        }
    }

    /// Takes back the traffic state a restart lost for robots still driving work
    /// the fleet holds: the route each one accepted and the Pause it reports
    /// holding. See ADR-051.
    ///
    /// A robot is routed when it reports a live task bound to it that has a
    /// target, and the fleet holds no route for it. This is checked every tick,
    /// not only after a restart: a bound drive must always have a route, or
    /// traffic neither asks for its zones nor pauses it. The route recorded on
    /// the task comes first, because it is the path the robot drives; another
    /// route of the same length may cross other zones. A task stored without one
    /// is routed again from where the robot stands.
    ///
    /// A robot that reports holding still is taken as held by traffic, so a later
    /// grant resumes it; one with no zone left to ask for is let go at once.
    /// The report cannot say who paused the robot: one paused at the vehicle is
    /// resumed the same way, as it would be after any wait for a zone.
    ///
    /// A robot no route can be found for is paused rather than left driving past
    /// the traffic gate, and is tried again next tick. Returns the Pauses to send
    /// and the drives held for want of a route.
    fn restore_routes(
        &mut self,
        inputs: &[RobotInput],
    ) -> (Vec<InterruptIntent>, Vec<(Uuid, PlanError)>) {
        let mut pauses = Vec::new();
        let mut unroutable = Vec::new();
        if self.world.is_none() {
            return (pauses, unroutable);
        }
        for input in inputs {
            let robot_id = input.robot_id;
            let Some(task_uuid) = input.reported_task else {
                continue;
            };
            if self.routes.contains_key(&robot_id)
                || self.task_robot.get(&task_uuid) != Some(&robot_id)
            {
                continue;
            }
            let Some((target, recorded)) = self.driving_task(task_uuid) else {
                continue;
            };
            let route = if recorded.is_empty() {
                self.plan_from(input, task_uuid, &target)
            } else {
                Ok(recorded)
            };
            match route {
                Ok(route) => {
                    tracing::info!(robot = %robot_id, task = %task_uuid, "route taken back for a robot driving restored work");
                    self.take_route(robot_id, task_uuid, route, input.position);
                    let (x, y) = input.position;
                    let progress = self.route_progress(input);
                    let zone_ahead = match (self.world.as_ref(), self.routes.get(&robot_id)) {
                        (Some(world), Some(route)) => progress.is_some_and(|progress| {
                            !world
                                .next_hop_zones(route, x, y, &world.zones_of(x, y), progress)
                                .is_empty()
                        }),
                        _ => false,
                    };
                    if input.paused {
                        if zone_ahead {
                            self.paused.insert(robot_id);
                        } else {
                            self.released.insert(robot_id);
                        }
                    }
                }
                Err(why) => {
                    unroutable.push((task_uuid, why));
                    if self.paused.insert(robot_id) {
                        pauses.push(InterruptIntent {
                            robot_id,
                            interrupt: Interrupt::Pause,
                        });
                    }
                }
            }
        }
        (pauses, unroutable)
    }

    /// The target and recorded route of a task under way, if it moves a robot
    /// somewhere: dispatched or started, with a target, in a mission not ended.
    fn driving_task(&self, task_uuid: Uuid) -> Option<(String, Vec<String>)> {
        let task_id = TaskId::from_uuid(task_uuid);
        self.missions
            .iter()
            .filter(|m| !m.state().is_terminal())
            .find_map(|m| m.dag().task(task_id))
            .filter(|t| matches!(t.state(), TaskState::Dispatched | TaskState::InProgress))
            .and_then(|t| Some((t.target()?.to_owned(), t.route().to_vec())))
    }

    /// A route from where `input` stands ([`WorldContext::start_toward`]) to
    /// `target`, a node or a port: to a port, the route ends at the node it
    /// stands at, the robot driving the rest of the work itself. A robot that is
    /// not localized stands nowhere to route from.
    fn plan_from(
        &mut self,
        input: &RobotInput,
        task_id: Uuid,
        target: &str,
    ) -> Result<Vec<String>, PlanError> {
        let req = self
            .world
            .as_ref()
            .filter(|_| input.localized)
            .and_then(|w| {
                let (origin, _) = w.start_toward(input, target)?;
                Some(w.plan_request(
                    task_id,
                    input.robot_id,
                    origin,
                    w.ports.node_of(target).to_owned(),
                    follows_curves(input),
                ))
            })
            .ok_or_else(|| {
                PlanError::UnknownNode(format!("where robot {} stands", input.robot_id))
            })?;
        self.planner.plan(&req).map(|plan| plan.waypoints)
    }

    /// Per-hop traffic gating (ADR-015, only when a world is configured):
    /// each robot occupies the zone under its pose and requests the next zone
    /// along its route. The traffic plugin arbitrates; a `Wait`/`Deny` `Pause`s
    /// the robot at the boundary, a `Grant` `Resume`s a previously-paused one.
    ///
    /// A held robot whose route asks for no zone this tick has nothing left to
    /// wait for and is resumed (ADR-051 Am.3), however it came to be held.
    /// This tick's traffic interrupts: the gate's verdicts, and the hold sent
    /// again to a robot that does not hold still as traffic holds it.
    fn traffic(&mut self, inputs: &[RobotInput]) -> Vec<InterruptIntent> {
        let mut interrupts = self.gate_traffic(inputs);
        let again = self.reassert_holds(inputs, &interrupts);
        interrupts.extend(again);
        self.watch_drive_stalls(inputs);
        interrupts
    }

    /// How long (sim ms) a robot holding a move may make no progress before
    /// [`DRIVE_STALLED_CODE`] stands.
    pub fn set_drive_stall_timeout_ms(&mut self, timeout_ms: u64) {
        self.drive_stall_timeout_ms = timeout_ms;
    }

    /// Raise [`DRIVE_STALLED_CODE`] on each robot that holds a move and has made
    /// no progress for the limit, and lower it once the robot moves again or
    /// stops being watched. See ADR-085.
    ///
    /// Watched = the fleet holds a route for the robot. Left out while the robot
    /// works at a place (it stands there by design, and its own step limits
    /// watch the handshake), is faulted or raises an alarm that refuses work
    /// (that alarm already names the stop), or is silent (the comms alarm
    /// does). Progress = its position moves by more than [`STALL_MOVE_M`] or its
    /// heading by more than [`STALL_TURN_RAD`].
    ///
    /// A wait traffic holds the robot in counts: nothing ends it but another
    /// robot leaving, so the alarm names the zones it waits for and the robots
    /// standing in them, for the operator to clear.
    fn watch_drive_stalls(&mut self, inputs: &[RobotInput]) {
        let now_ms = self.clock.sim_time_ms();
        let names: HashMap<Uuid, String> = inputs
            .iter()
            .map(|i| {
                let name = i
                    .serial_number
                    .clone()
                    .unwrap_or_else(|| i.robot_id.to_string());
                (i.robot_id, name)
            })
            .collect();
        let mut stalled = Vec::new();
        let mut lower = Vec::new();
        for input in inputs {
            let robot = input.robot_id;
            let watched = self.routes.contains_key(&robot)
                && input.run_state != RobotRunState::Working
                && !input.silent
                && input.reported_fault == RobotFaultState::None
                && !input
                    .reported_alarms
                    .iter()
                    .any(ReportedAlarm::refuses_work);
            if !watched {
                self.drive_watch.remove(&robot);
                lower.push(robot);
                continue;
            }
            let (x, y) = input.position;
            let here = DriveWatch {
                task: self.route_heads.get(&robot).map(|head| head.task),
                x,
                y,
                theta: input.theta,
                since_ms: now_ms,
            };
            let watch = self.drive_watch.entry(robot).or_insert(here);
            let turn = input.theta - watch.theta;
            let turned = turn.sin().atan2(turn.cos()).abs();
            if watch.task != here.task
                || (x - watch.x).hypot(y - watch.y) > STALL_MOVE_M
                || turned > STALL_TURN_RAD
            {
                *watch = here;
                lower.push(robot);
            } else if now_ms.saturating_sub(watch.since_ms) >= self.drive_stall_timeout_ms {
                stalled.push(robot);
            } else {
                lower.push(robot);
            }
        }
        let gone: Vec<Uuid> = self
            .drive_watch
            .keys()
            .filter(|robot| !names.contains_key(robot))
            .copied()
            .collect();
        for robot in gone {
            self.drive_watch.remove(&robot);
            lower.push(robot);
        }

        let code = AlarmCode::new(DRIVE_STALLED_CODE);
        for robot in lower {
            if let Some(t) = self.alarms.clear(&code, &robot.to_string(), now_ms) {
                self.emit_alarm_transition(t);
            }
        }
        for robot in stalled {
            let alarm = self.drive_stall_alarm(robot, &names, now_ms);
            if let Some(t) = self.alarms.raise(alarm) {
                self.emit_alarm_transition(t);
            }
        }
    }

    /// The [`DRIVE_STALLED_CODE`] alarm for `robot`, naming what traffic holds
    /// it for when it does: the zones it waits for and the robots, by `names`,
    /// standing in them.
    fn drive_stall_alarm(&self, robot: Uuid, names: &HashMap<Uuid, String>, now_ms: u64) -> Alarm {
        let limit_s = (self.drive_stall_timeout_ms / 1000).to_string();
        let name = |id: &Uuid| names.get(id).cloned().unwrap_or_else(|| id.to_string());
        let (message, params) = match self.traffic_waits.get(&robot) {
            Some(waits) => {
                let zones: Vec<&str> = waits.iter().map(|(zone, _)| zone.as_str()).collect();
                let mut holders: Vec<String> = waits
                    .iter()
                    .flat_map(|(_, held)| held.iter().map(name))
                    .collect();
                holders.dedup();
                // No robot stands there: one granted entry has yet to cross.
                let (variant, message) = if holders.is_empty() {
                    (
                        "traffic_reserved",
                        "the robot holds a move but has not moved past the drive-stall limit: traffic holds it for zones another robot was let into and has not entered — check that robot",
                    )
                } else {
                    (
                        "traffic",
                        "the robot holds a move but has not moved past the drive-stall limit: traffic holds it for zones others stand in — move those robots or the work that keeps them there",
                    )
                };
                (
                    message,
                    alarm_params([
                        ("limit_s", limit_s),
                        ("variant", variant.to_owned()),
                        ("zones", zones.join(", ")),
                        ("holders", holders.join(", ")),
                    ]),
                )
            }
            None => (
                "the robot holds a move but has not moved past the drive-stall limit — check what stops it on site and in its alarms",
                alarm_params([("limit_s", limit_s)]),
            ),
        };
        Alarm::new(
            DRIVE_STALLED_CODE,
            AlarmGrade::Warning,
            message,
            robot.to_string(),
            now_ms,
        )
        .with_params(params)
        .with_recovery(AlarmRecovery::Auto)
        .with_origin(AlarmOrigin::Control)
    }

    /// Send the hold again to a robot whose report disagrees with it (ADR-088
    /// D5): a Pause to one traffic holds that is not holding still, a Resume to
    /// one traffic let go that still is. A Pause or Resume goes out only when
    /// the hold changes, so one lost on the way, or a late copy of a handover
    /// that carried another, would leave the robot driving into a zone it is
    /// kept out of, or standing for good. It is sent once the robot has
    /// disagreed for [`HOLD_RESEND_EVERY_MS`], and again at that pace, so the
    /// frame that may still precede a hold just sent is not taken for a
    /// refusal. A silent robot is left to the offline path: it cannot hear.
    fn reassert_holds(
        &mut self,
        inputs: &[RobotInput],
        sent: &[InterruptIntent],
    ) -> Vec<InterruptIntent> {
        let now_ms = self.clock.sim_time_ms();
        self.hold_mismatch_since
            .retain(|robot, _| inputs.iter().any(|i| i.robot_id == *robot));
        let mut again = Vec::new();
        for input in inputs {
            let robot = input.robot_id;
            let held = self.paused.contains(&robot);
            let changing = self.released.contains(&robot)
                || sent.iter().any(|i| {
                    i.robot_id == robot
                        && matches!(i.interrupt, Interrupt::Pause | Interrupt::Resume)
                });
            if held == input.paused || input.silent || changing {
                self.hold_mismatch_since.remove(&robot);
                continue;
            }
            match self.hold_mismatch_since.get(&robot) {
                None => {
                    self.hold_mismatch_since.insert(robot, now_ms);
                }
                Some(since) if now_ms.saturating_sub(*since) >= HOLD_RESEND_EVERY_MS => {
                    self.hold_mismatch_since.insert(robot, now_ms);
                    let interrupt = if held {
                        Interrupt::Pause
                    } else {
                        Interrupt::Resume
                    };
                    tracing::warn!(%robot, ?interrupt, "a robot does not hold still as traffic holds it: sent again");
                    again.push(InterruptIntent {
                        robot_id: robot,
                        interrupt,
                    });
                }
                Some(_) => {}
            }
        }
        again
    }

    fn gate_traffic(&mut self, inputs: &[RobotInput]) -> Vec<InterruptIntent> {
        self.traffic_waits.clear();
        let progress: HashMap<Uuid, RouteProgress> = inputs
            .iter()
            .filter_map(|input| Some((input.robot_id, self.route_progress(input)?)))
            .collect();
        // Phase 1 — build occupancy + per-hop requests (immutable world borrow).
        // The guard and the borrow are the same statement, so there is no gap
        // between "we checked" and "we took it" for an edit to slip into.
        let (occupancy, requests, clear_ahead) = {
            let Some(world) = self.world.as_ref() else {
                return Vec::new();
            };
            let mut occupancy = Vec::new();
            let mut requests = Vec::new();
            let mut clear_ahead = Vec::new();
            for input in inputs {
                let (x, y) = input.position;
                let current = world.zones_of(x, y);
                occupancy.extend(current.iter().map(|zone_id| ZoneOccupancy {
                    zone_id: (*zone_id).to_string(),
                    robot_id: input.robot_id,
                }));
                if let (Some(route), Some(&progress)) = (
                    self.routes.get(&input.robot_id),
                    progress.get(&input.robot_id),
                ) {
                    let ahead = world.next_hop_zones(route, x, y, &current, progress);
                    if ahead.is_empty() {
                        clear_ahead.push(input.robot_id);
                    }
                    requests.extend(ahead.into_iter().map(|zone_id| ZoneRequest {
                        robot_id: input.robot_id,
                        zone_id,
                    }));
                }
            }
            (occupancy, requests, clear_ahead)
        };

        // Before the early return below: a tick with no requests at all is the
        // one where the last held robot runs out of zones.
        let mut interrupts = self.resume_clear_ahead(clear_ahead);
        if requests.is_empty() {
            return interrupts;
        }

        // Phase 2 — arbitrate and turn verdicts into Pause/Resume edges + events.
        // A robot about to cross into several zones at one point (their edges
        // meet where it crosses) asks for each and goes once all are granted.
        let mut asked: Vec<(Uuid, Vec<String>)> = Vec::new();
        for request in &requests {
            match asked
                .iter_mut()
                .find(|(robot, _)| *robot == request.robot_id)
            {
                Some((_, zones)) => zones.push(request.zone_id.clone()),
                None => asked.push((request.robot_id, vec![request.zone_id.clone()])),
            }
        }
        let granted = self.arbitrate_bundles(&occupancy, &asked);
        let mut held = Vec::new();
        // Fail-closed floor: motion needs no grant — only a Pause stops a
        // robot — so a robot goes only when every zone it asked for was
        // granted. A Wait, a Deny, an unknown verdict or no answer at all
        // holds it, and it asks again every tick, so a later Grant resumes it.
        for (robot_id, zones) in asked {
            let all_granted = granted
                .get(&robot_id)
                .is_some_and(|got| zones.iter().all(|zone| got.contains(zone)));
            if !all_granted {
                if self.paused.insert(robot_id) {
                    interrupts.push(InterruptIntent {
                        robot_id,
                        interrupt: Interrupt::Pause,
                    });
                }
                held.push((robot_id, zones));
                continue;
            }
            // Record each grant once per new zone entry: the robot asks for the
            // same zones every tick until it physically crosses.
            let before = self.last_grant.get(&robot_id).cloned().unwrap_or_default();
            if before != zones {
                for zone_id in zones.iter().filter(|zone| !before.contains(zone)) {
                    let envelope = self.envelope();
                    self.append(ProbeEvent::ZoneEntryGranted {
                        envelope,
                        robot_id: robot_id.to_string(),
                        zone_id: zone_id.clone(),
                    });
                }
                self.last_grant.insert(robot_id, zones);
            }
            if self.paused.remove(&robot_id) {
                interrupts.push(InterruptIntent {
                    robot_id,
                    interrupt: Interrupt::Resume,
                });
            }
        }
        self.record_traffic_waits(&occupancy, &held);
        self.push_idle_blockers(inputs, &occupancy, &held);
        interrupts
    }

    /// Keep, for each robot traffic holds this tick, the zones it waits for and
    /// the robots standing in each, for the stall alarm to name.
    fn record_traffic_waits(&mut self, occupancy: &[ZoneOccupancy], held: &[(Uuid, Vec<String>)]) {
        for (robot, zones) in held {
            let waits = zones
                .iter()
                .map(|zone| {
                    let mut holders: Vec<Uuid> = occupancy
                        .iter()
                        .filter(|o| o.zone_id == *zone && o.robot_id != *robot)
                        .map(|o| o.robot_id)
                        .collect();
                    holders.sort_unstable();
                    holders.dedup();
                    (zone.clone(), holders)
                })
                .collect();
            self.traffic_waits.insert(*robot, waits);
        }
    }

    /// Moves each idle robot standing in a zone a held robot waits for to the
    /// nearest free wait node that clears the way: outside every zone the held
    /// robot asked for and off its route. An idle robot only stands, so the
    /// held one would otherwise wait for good. The move is an ordinary wait
    /// move, judged by traffic like any other, so an idle robot in its way is
    /// moved in turn and a row of them clears one after another; one already
    /// on its way is not moved again, and a node another robot is sent to is
    /// never picked, so the row ends. With no such node the robot stays and
    /// the held one waits. See ADR-097.
    ///
    /// None is moved while a swap is reserved, the fleet stops or a hand-over
    /// is awaited, as with the wait move after a charge.
    fn push_idle_blockers(
        &mut self,
        inputs: &[RobotInput],
        occupancy: &[ZoneOccupancy],
        held: &[(Uuid, Vec<String>)],
    ) {
        if held.is_empty()
            || self.reserved_world.is_some()
            || self.stopping
            || self.awaiting_handover
        {
            return;
        }
        for (waiting, zones) in held {
            let mut blockers: Vec<Uuid> = occupancy
                .iter()
                .filter(|o| o.robot_id != *waiting && zones.contains(&o.zone_id))
                .map(|o| o.robot_id)
                .collect();
            blockers.sort_unstable();
            blockers.dedup();
            let route: Vec<String> = self.routes.get(waiting).cloned().unwrap_or_default();
            for blocker in blockers {
                let busy = self.busy_robots();
                let Some(input) = inputs.iter().find(|i| i.robot_id == blocker) else {
                    continue;
                };
                if !Self::park_candidate(input, &busy) {
                    continue;
                }
                let Some(node) = self.free_wait_node_where(input, inputs, |world, n| {
                    !route.contains(&n.id)
                        && !world.zones.iter().any(|z| {
                            zones.contains(&z.id)
                                && z.polygon.contains_point(n.position.x, n.position.y)
                        })
                }) else {
                    continue;
                };
                tracing::info!(robot = %blocker, waiting = %waiting, node = %node, "moving an idle robot out of the way");
                self.wait_moves.insert(
                    blocker,
                    ParkMove {
                        task: Uuid::new_v4(),
                        node,
                        accepted: false,
                    },
                );
            }
        }
    }

    /// Judges the zones each robot asks for as one bundle, so that no robot
    /// keeps part of one.
    ///
    /// A strategy may reserve a zone it grants for the rest of the tick. A
    /// robot short of one of its zones does not go, so a zone granted to it
    /// would sit reserved for nobody and could keep the robot standing in
    /// that zone from leaving, every tick alike. So robots are taken in
    /// input order, each judged together with the requests of those taken
    /// before it: it is taken only when it gets all it asked for and those
    /// before it keep all theirs, and otherwise its requests are left out.
    ///
    /// Returns the zones granted, by robot, to the robots taken.
    fn arbitrate_bundles(
        &mut self,
        occupancy: &[ZoneOccupancy],
        asked: &[(Uuid, Vec<String>)],
    ) -> HashMap<Uuid, Vec<String>> {
        let mut taken: Vec<ZoneRequest> = Vec::new();
        let mut granted: HashMap<Uuid, Vec<String>> = HashMap::new();
        for (robot_id, zones) in asked {
            let mut ctx = TrafficContext {
                occupancy: occupancy.to_vec(),
                requests: taken.clone(),
            };
            ctx.requests.extend(zones.iter().map(|zone_id| ZoneRequest {
                robot_id: *robot_id,
                zone_id: zone_id.clone(),
            }));
            let decisions = self.traffic.evaluate(&ctx);
            let trial = ctx.requests;
            let mut got: HashMap<Uuid, Vec<String>> = HashMap::new();
            for decision in decisions {
                match decision {
                    TrafficDecision::Grant { robot_id, zone_id } => {
                        got.entry(robot_id).or_default().push(zone_id);
                    }
                    // Only this robot's own: those taken before it were judged in
                    // their own round.
                    TrafficDecision::Deny {
                        robot_id: denied,
                        zone_id,
                        reason,
                    } if denied == *robot_id => {
                        let envelope = self.envelope();
                        self.append(ProbeEvent::ZoneEntryDenied {
                            envelope,
                            robot_id: denied.to_string(),
                            zone_id,
                            reason,
                        });
                    }
                    // `TrafficDecision` is `#[non_exhaustive]` (see ADR-019): a
                    // `Wait`, or a verdict this server does not know, grants
                    // nothing, and the floor below holds the robot.
                    _ => {}
                }
            }
            let all_kept = trial.iter().all(|r| {
                got.get(&r.robot_id)
                    .is_some_and(|zones| zones.contains(&r.zone_id))
            });
            if all_kept {
                taken = trial;
                granted = got;
            }
        }
        granted
    }

    /// Resumes the held robots among `robots`, whose routes ask for no zone
    /// this tick.
    fn resume_clear_ahead(&mut self, robots: Vec<Uuid>) -> Vec<InterruptIntent> {
        let mut resumes = Vec::new();
        for robot_id in robots {
            let nothing_to_wait_for = self.paused.remove(&robot_id);
            if nothing_to_wait_for {
                // The Resume goes out here; a release queued for it would be a second one.
                self.released.remove(&robot_id);
                resumes.push(InterruptIntent {
                    robot_id,
                    interrupt: Interrupt::Resume,
                });
            }
        }
        resumes
    }

    /// Turns this tick's allocations into dispatches, each with its route, and
    /// returns the update-ready signals the dispatches raise.
    ///
    /// A drive no route reaches is not sent: the task stays pending, is held, and
    /// is allocated and planned again next tick. A task at an
    /// equipment port whose protocol body the world lacks is held the same way, and
    /// so is a pick or drop whose robot lacks the port's PIO module; `held` sorts
    /// them by why.
    fn dispatch_allocations(
        &mut self,
        allocations: &[Allocation],
        inputs: &[RobotInput],
        dispatches: &mut Vec<DispatchIntent>,
        held: &mut HeldBack,
    ) -> Vec<UpdateReadySignal> {
        let mut signals = Vec::new();
        for allocation in allocations {
            let spec = match self.pending_task_spec(allocation.task_id) {
                None => continue,
                Some(Err(Unworkable::Protocol(missing))) => {
                    held.unworkable.push((allocation.task_id, missing));
                    continue;
                }
                Some(Ok(spec)) => spec,
            };
            if let Some(pio) = self.pio_missing(allocation, inputs) {
                held.unequipped.push((allocation.task_id, pio));
                continue;
            }
            // The route is stored for per-hop gating and its waypoints ride on the spec.
            let (spec, failed) = self.try_plan_route(allocation.robot_id, spec, inputs);
            if let Some(why) = failed
                && spec.task_type == NAVIGATE
            {
                held.unroutable.push((allocation.task_id, why));
                continue;
            }
            // A software-update hold task reaching dispatch means the robot has
            // arrived at its service point and is now held — tell Solution it is
            // ready, once. Dedup on the task id: until `confirm_dispatch` the hold task
            // re-appears as pending each tick.
            if spec.task_type == SOFTWARE_UPDATE
                && self.signaled_holds.insert(allocation.task_id)
                && let Some(signal) = Self::update_ready_signal(
                    &spec,
                    allocation.task_id,
                    allocation.robot_id,
                    inputs,
                )
            {
                let now_ms = self.clock.sim_time_ms();
                self.sw_updates.insert(
                    allocation.task_id,
                    UpdateWatch {
                        robot: allocation.robot_id,
                        signal: signal.clone(),
                        since_ms: now_ms,
                        signaled_ms: Some(now_ms),
                        failure: None,
                    },
                );
                signals.push(signal);
            }
            dispatches.push(DispatchIntent {
                robot_id: allocation.robot_id,
                task_uuid: allocation.task_id,
                spec,
            });
        }
        signals
    }

    /// Offers unbound work that no route reaches from the robot it was given to
    /// the robots left, one at a time, until one reaches it or none is left.
    ///
    /// The scheduler does not plan routes, so it gives a task to the first robot
    /// that can perform it. Without this a robot listed first that stands where
    /// no route begins would take the same work every tick and never reach it,
    /// while a robot that can stands idle. Work bound to a robot is not offered:
    /// its payload is on that robot.
    fn offer_elsewhere(
        &mut self,
        free: &[TaskView],
        inputs: &[RobotInput],
        allocations: &mut Vec<Allocation>,
        dispatches: &mut Vec<DispatchIntent>,
        held: &mut HeldBack,
    ) -> Vec<UpdateReadySignal> {
        let unreached =
            |held: &HeldBack, task: Uuid| held.unroutable.iter().any(|(t, _)| *t == task);
        // The robots each task was given and could not reach it from. Every
        // other robot given work this tick is busy.
        let mut tried: HashMap<Uuid, HashSet<Uuid>> = HashMap::new();
        for allocation in allocations.iter() {
            if free.iter().any(|v| v.task_id == allocation.task_id)
                && unreached(held, allocation.task_id)
            {
                tried
                    .entry(allocation.task_id)
                    .or_default()
                    .insert(allocation.robot_id);
            }
        }
        let mut signals = Vec::new();
        for view in free {
            while unreached(held, view.task_id) {
                let Some(tried_here) = tried.get(&view.task_id) else {
                    break;
                };
                let busy: HashSet<Uuid> = allocations
                    .iter()
                    .filter(|a| {
                        !tried
                            .get(&a.task_id)
                            .is_some_and(|r| r.contains(&a.robot_id))
                    })
                    .map(|a| a.robot_id)
                    .collect();
                let robots: Vec<RobotView> = self
                    .gather_robot_views(inputs)
                    .into_iter()
                    .filter(|r| !busy.contains(&r.robot_id) && !tried_here.contains(&r.robot_id))
                    .collect();
                let context = AllocationContext {
                    tasks: vec![view.clone()],
                    robots,
                };
                let Some(allocation) = self.scheduler.allocate(&context).into_iter().next() else {
                    break;
                };
                held.unroutable.retain(|(t, _)| *t != view.task_id);
                signals.extend(self.dispatch_allocations(&[allocation], inputs, dispatches, held));
                allocations.push(allocation);
                if unreached(held, view.task_id) {
                    tried
                        .entry(view.task_id)
                        .or_default()
                        .insert(allocation.robot_id);
                }
            }
        }
        signals
    }

    /// Settle what this tick held back: each kind keeps its tasks and its alarm.
    fn judge_held(&mut self, held: &HeldBack, planned: &HashSet<Uuid>) {
        self.judge_unroutable(&held.unroutable, planned);
        self.judge_unworkable(&held.unworkable, planned);
        self.judge_unequipped(&held.unequipped, planned);
    }

    /// Raises [`ROUTE_UNAVAILABLE_CODE`] while any drive is held back for want of
    /// a route, logging each drive once when it starts waiting, and clears it when
    /// none is.
    ///
    /// A drive held earlier that this tick did not plan (`planned` = the tasks
    /// allocated this tick) has found no route either, so it keeps waiting while
    /// it is still pending; only a planned attempt, or the task leaving pending
    /// (dispatched, cancelled, failed), takes it off.
    fn judge_unroutable(&mut self, held: &[(Uuid, PlanError)], planned: &HashSet<Uuid>) {
        for (task, why) in held {
            if !self.unroutable.contains(task) {
                tracing::warn!(%task, %why, "drive held: no route reaches its target");
            }
        }
        self.unroutable = self.still_held(&self.unroutable, held.iter().map(|(t, _)| *t), planned);
        let now_ms = self.clock.sim_time_ms();
        let transition = if self.unroutable.is_empty() {
            self.alarms
                .clear(&AlarmCode::new(ROUTE_UNAVAILABLE_CODE), "fleet", now_ms)
        } else {
            self.alarms.raise(
                Alarm::new(
                    ROUTE_UNAVAILABLE_CODE,
                    AlarmGrade::Warning,
                    "a robot's drive has no route to its target and waits — check nodes and \
                     links switched off since the order was taken; it clears once a route is found",
                    "fleet",
                    now_ms,
                )
                .with_recovery(AlarmRecovery::Auto)
                .with_origin(AlarmOrigin::Control),
            )
        };
        if let Some(t) = transition {
            self.emit_alarm_transition(t);
        }
    }

    /// Raises [`PORT_PROTOCOL_MISSING_CODE`] while any task at an equipment port is
    /// held back for want of its protocol body, and clears it when none is. Held
    /// tasks are kept the way [`judge_unroutable`](Self::judge_unroutable) keeps
    /// held drives.
    fn judge_unworkable(&mut self, held: &[(Uuid, MissingProtocol)], planned: &HashSet<Uuid>) {
        for (task, missing) in held {
            if !self.unworkable.contains(task) {
                tracing::warn!(
                    %task,
                    port = %missing.port,
                    protocol = %missing.protocol_id,
                    "task held: the world carries no body for the protocol its port runs"
                );
            }
        }
        self.unworkable = self.still_held(&self.unworkable, held.iter().map(|(t, _)| *t), planned);
        let now_ms = self.clock.sim_time_ms();
        let transition = if self.unworkable.is_empty() && self.unworkable_chargers.is_empty() {
            self.alarms
                .clear(&AlarmCode::new(PORT_PROTOCOL_MISSING_CODE), "fleet", now_ms)
        } else {
            self.alarms.raise(
                Alarm::new(
                    PORT_PROTOCOL_MISSING_CODE,
                    AlarmGrade::Warning,
                    "a task at an equipment port waits: the port has the robot run a protocol \
                     this world carries no body for — promote the solution again so the body \
                     travels with it; it clears once the world carries it",
                    "fleet",
                    now_ms,
                )
                .with_recovery(AlarmRecovery::Auto)
                .with_origin(AlarmOrigin::Control),
            )
        };
        if let Some(t) = transition {
            self.emit_alarm_transition(t);
        }
    }

    /// Raises [`ROBOT_PIO_MISSING_CODE`] while any pick or drop is held back for
    /// want of the robot's PIO module, and clears it when none is. Held tasks are
    /// kept the way [`judge_unroutable`](Self::judge_unroutable) keeps held drives.
    fn judge_unequipped(&mut self, held: &[(Uuid, &'static str)], planned: &HashSet<Uuid>) {
        for (task, pio) in held {
            if !self.unequipped.contains(task) {
                tracing::warn!(
                    %task,
                    module = %pio,
                    "task held: its robot lacks the PIO module the port's protocol asks for"
                );
            }
        }
        self.unequipped = self.still_held(&self.unequipped, held.iter().map(|(t, _)| *t), planned);
        let now_ms = self.clock.sim_time_ms();
        let transition = if self.unequipped.is_empty() {
            self.alarms
                .clear(&AlarmCode::new(ROBOT_PIO_MISSING_CODE), "fleet", now_ms)
        } else {
            self.alarms.raise(
                Alarm::new(
                    ROBOT_PIO_MISSING_CODE,
                    AlarmGrade::Warning,
                    "a pick or drop waits: its robot lacks the PIO module the port's protocol \
                     asks for — fit the module or settle the order; the payload may be aboard, \
                     so the work does not move to another robot",
                    "fleet",
                    now_ms,
                )
                .with_recovery(AlarmRecovery::Auto)
                .with_origin(AlarmOrigin::Control),
            )
        };
        if let Some(t) = transition {
            self.emit_alarm_transition(t);
        }
    }

    /// The PIO module `allocation`'s robot lacks for its task: a pick or drop at
    /// a port whose protocol the robot runs, against the world in force. `None`
    /// when the robot carries it or the task needs none.
    ///
    /// Admission and the first allocation already ask for the module, but only
    /// of the world in force then; a robot bound to the mission is not asked
    /// again when a later world brings a protocol.
    fn pio_missing(&self, allocation: &Allocation, inputs: &[RobotInput]) -> Option<&'static str> {
        let world = self.world.as_ref()?;
        let task_id = TaskId::from_uuid(allocation.task_id);
        let task = self.missions.iter().find_map(|m| m.dag().task(task_id))?;
        let acts = [StepKind::Pick, StepKind::Drop].map(StepKind::action_task_type);
        if !acts.contains(&Some(task.task_type())) {
            return None;
        }
        let pio = world.pio_capability_of(task.target()?)?;
        let robot = inputs.iter().find(|i| i.robot_id == allocation.robot_id)?;
        (!robot.capabilities.has(pio)).then_some(pio)
    }

    /// The tasks held after this tick: those `held` now, and those held before
    /// that this tick did not offer again and that still wait to start.
    fn still_held(
        &self,
        before: &HashSet<Uuid>,
        held: impl Iterator<Item = Uuid>,
        planned: &HashSet<Uuid>,
    ) -> HashSet<Uuid> {
        let waiting: Vec<Uuid> = before
            .iter()
            .copied()
            .filter(|task| !planned.contains(task) && self.waits_to_start(*task))
            .collect();
        held.chain(waiting).collect()
    }

    /// Whether `task_uuid` is a pending task of a running mission: work that will
    /// still be offered for allocation. A cancelled mission can leave its
    /// unstarted tasks pending; they wait for nothing.
    fn waits_to_start(&self, task_uuid: Uuid) -> bool {
        let task_id = TaskId::from_uuid(task_uuid);
        self.missions.iter().any(|mission| {
            mission.state() == MissionState::Running
                && mission
                    .dag()
                    .task(task_id)
                    .is_some_and(|task| task.state() == TaskState::Pending)
        })
    }

    /// Plan a route for a freshly-allocated task (when a world is configured):
    /// snap the robot pose to an origin node, route to the task's target node,
    /// store the waypoints for per-hop gating, and attach them to the dispatched
    /// spec. On no world / no target / planner failure the spec passes through
    /// unchanged.
    fn plan_and_attach_route(
        &mut self,
        robot_id: Uuid,
        spec: TaskSpec,
        inputs: &[RobotInput],
    ) -> TaskSpec {
        self.try_plan_route(robot_id, spec, inputs).0
    }

    /// [`plan_and_attach_route`](Self::plan_and_attach_route), with the planner's
    /// failure handed back beside the unchanged spec. Nothing to plan from (no
    /// world, no target, a robot not reporting or not near the network) is not a
    /// failure.
    fn try_plan_route(
        &mut self,
        robot_id: Uuid,
        mut spec: TaskSpec,
        inputs: &[RobotInput],
    ) -> (TaskSpec, Option<PlanError>) {
        let req = {
            let Some(world) = self.world.as_ref() else {
                return (spec, None);
            };
            let Some(target) = spec.target.as_ref().map(|t| t.place().to_owned()) else {
                return (spec, None);
            };
            let Some(input) = inputs.iter().find(|i| i.robot_id == robot_id) else {
                return (spec, None);
            };
            let Some((origin, link_from)) = world.start_toward(input, &target) else {
                // Standing where it can set off for no node without turning: the
                // stranded alarm names it; no route is better than one that turns.
                return (
                    spec,
                    Some(PlanError::UnknownNode(format!(
                        "where robot {robot_id} stands, it can set off for no node without turning"
                    ))),
                );
            };
            // A robot that joins links is told the link it stands on: the route
            // starts at that link's start node, already behind it.
            let joined = link_from.filter(|_| joins_links(input));
            let req = world.plan_request(
                spec.task_id,
                robot_id,
                origin,
                target,
                follows_curves(input),
            );
            Some((req, input.position, joined))
        };
        let Some((req, from, joined)) = req else {
            return (spec, None);
        };

        let mut plan = match self.planner.plan(&req) {
            Ok(plan) => plan,
            Err(why) => return (spec, Some(why)),
        };
        spec.starts_on_link = joined.is_some();
        if let Some(behind) = joined {
            plan.waypoints.insert(0, behind);
        }
        self.take_route(robot_id, spec.task_id, plan.waypoints.clone(), from);
        if spec.starts_on_link
            && let Some(head) = self.route_heads.get_mut(&robot_id)
        {
            head.past_first = true;
        }
        // The node-id chain is the fleet-side truth (per-hop gating, the
        // fanout); the coordinate chain rides along for adapters that can follow
        // waypoints (the stub sim) — ids alone are useless to a robot that has no
        // world to resolve them against.
        //
        // No world means no coordinates to resolve the id chain into — the ids
        // above are the fleet-side truth either way, so an empty point list is the
        // honest answer rather than a panic. Reaching this with
        // `self.world == None` needs a planner that routed without one.
        //
        // Each link is laid out along its shape, so a curved one is followed as a
        // polyline rather than cut across (ADR-096 D6).
        let points: Vec<[f64; 2]> = self.world.as_ref().map_or_else(Vec::new, |world| {
            let graph = &world.graph;
            let mut points: Vec<[f64; 2]> = plan
                .waypoints
                .first()
                .and_then(|id| graph.get_node(id))
                .map(|n| vec![[n.position.x, n.position.y]])
                .unwrap_or_default();
            for pair in plan.waypoints.windows(2) {
                match graph.shape(&pair[0], &pair[1]) {
                    Some(shape) => points.extend(shape.points.iter().skip(1)),
                    None => points.extend(
                        graph
                            .get_node(&pair[1])
                            .map(|n| [n.position.x, n.position.y]),
                    ),
                }
            }
            points
        });
        spec.route.clone_from(&plan.waypoints);
        // A robot refuses a route without the layout it was planned on. See ADR-087.
        spec.layout = self.layout_ref();
        spec.parameters
            .insert("route".to_string(), serde_json::json!(plan.waypoints));
        spec.parameters
            .insert("route_points".to_string(), serde_json::json!(points));
        (spec, None)
    }

    /// Confirm a dispatched task was accepted: move it `Pending → Assigned →
    /// Dispatched` and record which robot is executing it (for hard cancel).
    pub fn confirm_dispatch(&mut self, task_uuid: Uuid, robot_id: Uuid) {
        self.refusals.remove(&task_uuid);
        if let Some(boot) = self.robot_boot.get(&robot_id) {
            self.task_boot.insert(task_uuid, boot.clone());
        }
        for moves in [&mut self.park_moves, &mut self.wait_moves] {
            if let Some(park) = moves.get_mut(&robot_id)
                && park.task == task_uuid
            {
                park.accepted = true;
                return;
            }
        }
        // Charge cycle: a confirmed dispatch advances the stage past its
        // awaiting-acceptance gate (so it stops being re-emitted next tick).
        if let Some(a) = self.charge_assignments.get_mut(&robot_id) {
            if a.nav_task == task_uuid && a.stage == ChargeStage::Dispatching {
                a.stage = ChargeStage::EnRoute;
                return;
            }
            if a.charge_task == task_uuid && a.stage == ChargeStage::Docking {
                a.stage = ChargeStage::Charging;
                return;
            }
        }
        let planned = self.routes.get(&robot_id).cloned();
        // A drive to a dock's contact node with no pick or drop there is sent to
        // the dock's entry node instead (see `pending_task_spec`).
        let task_id = TaskId::from_uuid(task_uuid);
        let entry = self
            .missions
            .iter()
            .find_map(|m| m.dag().task(task_id))
            .and_then(Task::target)
            .and_then(|target| self.world.as_ref()?.dock_entry(target))
            .map(str::to_owned);
        if let Some(task) = self.find_task_mut(task_uuid)
            && task.assign().is_ok()
        {
            let _ = task.dispatch();
            // The route held for the robot is this task's when it ends where the
            // task was sent; it is kept on the task so a restart takes back the
            // same one.
            if let Some(route) = planned
                && let Some(end) = route.last().map(String::as_str)
                && (task.target() == Some(end) || entry.as_deref() == Some(end))
            {
                task.record_route(route);
            }
            self.task_robot.insert(task_uuid, robot_id);
            // First accepted dispatch binds the mission to this robot; later
            // legs follow it (`or_insert` — the binding never moves mid-mission).
            // The entry may already be set if the order pinned a robot at intake;
            // `or_insert` respects that binding.
            if let Some(mission_id) = self.mission_of_task(task_uuid) {
                self.mission_robot.entry(mission_id).or_insert(robot_id);
            }
        }
    }

    /// Reconstruct a task→robot binding from a robot's **reported** execution,
    /// not from a dispatch we sent. See ADR-051.
    ///
    /// The binding (`task_robot`/`mission_robot`) is built at [`confirm_dispatch`]
    /// and lives only in memory, so a reconnect leaves the fleet holding the task
    /// with no record of who is driving it. When the robot re-reports the task it
    /// is executing, this re-pins it — but **only fills a gap**: an existing
    /// binding is never moved, so a stale or lying report cannot steal a task the
    /// fleet already pinned at intake or dispatch (the same rule
    /// [`confirm_dispatch`]'s `or_insert` keeps). Nor does it bind a task that
    /// has ended or that the fleet does not hold: a robot may keep naming a task
    /// the fleet already failed, and binding it would hand the robot work that is
    /// over. Returns whether it reconstructed a binding that was missing.
    ///
    /// [`reconcile_mission_progress`](Self::reconcile_mission_progress) calls it
    /// with the task the robot names in `RobotStateUpdated::executing_task`.
    ///
    /// [`confirm_dispatch`]: Self::confirm_dispatch
    #[must_use]
    pub fn reconcile_binding(&mut self, task_uuid: Uuid, robot_id: Uuid) -> bool {
        if self.task_robot.contains_key(&task_uuid)
            || self.find_task_mut(task_uuid).is_none_or(|task| {
                matches!(
                    task.state(),
                    TaskState::Completed | TaskState::Failed | TaskState::Cancelled
                )
            })
        {
            return false;
        }
        self.task_robot.insert(task_uuid, robot_id);
        if let Some(mission_id) = self.mission_of_task(task_uuid) {
            self.mission_robot.entry(mission_id).or_insert(robot_id);
        }
        true
    }

    /// A tripped robot is excluded from dispatch and cannot be relied on to
    /// report a terminal event for what it already holds — without this sweep
    /// its in-flight task (and the `task_robot` entry pinning it) leaks forever
    /// and the owning mission can never resolve. Parity with the energy path,
    /// which abandons a tripped robot's charge cycle in `energy_tick`.
    fn fail_tripped_robots_work(&mut self, inputs: &[RobotInput]) {
        for input in inputs {
            if !input.tripped {
                continue;
            }
            // Sorted: `HashMap` iteration order is per-instance random and the
            // emitted event order must not depend on it (determinism gate).
            let mut held: Vec<Uuid> = self
                .task_robot
                .iter()
                .filter(|(_, robot)| **robot == input.robot_id)
                .map(|(task, _)| *task)
                .collect();
            held.sort_unstable();
            for task_uuid in held {
                if let Some(task) = self.find_task_mut(task_uuid) {
                    let _ = task.fail();
                }
                self.failure_causes
                    .insert(task_uuid, EndReason::CircuitBreaker);
                self.task_robot.remove(&task_uuid);
                self.clear_route(input.robot_id);
                let envelope = self.envelope();
                self.append(ProbeEvent::TaskFailed {
                    envelope,
                    task_id: task_uuid.to_string(),
                    robot_id: input.robot_id.to_string(),
                    error: "robot circuit breaker tripped".into(),
                });
            }
        }
    }

    /// A robot re-reporting its execution rebuilds the mission state lost on a
    /// restart, before the tick's decisions read it (ADR-051): the
    /// `task_robot`/`mission_robot` bindings the fleet forgot, and the frontier it
    /// missed (tasks the robot finished while the fleet was down). Gap-fill and
    /// forward-only, so a stale report cannot move a pinned task or un-complete
    /// one; a report of a mission the fleet no longer holds is skipped (the
    /// upstream-resubmit aggregate problem). For a robot that reports completion
    /// on the state stream (conduit) this is also the normal completion path; for
    /// one that sends task events the list is empty and this is inert.
    /// Restored work no robot reclaims fails once the claim window closes.
    fn reconcile_reports(&mut self, inputs: &[RobotInput]) -> Vec<InterruptIntent> {
        let mut stops = Vec::new();
        for input in inputs {
            self.take_own_task_endings(input);
            stops.extend(self.judge_reported_task(input.robot_id, input.reported_task));
            self.reconcile_mission_progress(
                input.robot_id,
                input.reported_task,
                input.reported_mission,
                &input.reported_completed,
            );
        }
        self.settle_unclaimed_work(inputs);
        self.watch_lost_work(inputs);
        stops
    }

    /// End the work a robot came back without (ADR-088): a mission bound to a
    /// robot with a task out with it, while the robot is on none of the
    /// mission's tasks and lists none of those out as finished, for a whole
    /// claim window. It ends the way restored work no robot
    /// reclaims does (ADR-051 Amendment 1) — held for a person when the payload
    /// may be aboard, failed and reported upstream otherwise — and the robot's
    /// session forgets the lost tasks.
    ///
    /// Only a robot whose state is full fidelity counts: for any other, saying
    /// nothing is not saying it holds nothing. The window absorbs the frames a
    /// robot sends before it has taken a dispatch in.
    fn watch_lost_work(&mut self, inputs: &[RobotInput]) {
        if self.awaiting_handover {
            return;
        }
        let now = self.clock.sim_time_ms();
        let mut seen: HashSet<MissionId> = HashSet::new();
        let mut lost: Vec<(MissionId, Uuid, Vec<Uuid>)> = Vec::new();
        for input in inputs
            .iter()
            .filter(|i| !i.silent && i.capabilities.has(capability::FULL_FIDELITY_STATE))
        {
            for (mission_id, robot) in &self.mission_robot {
                if *robot != input.robot_id || self.held.contains_key(mission_id) {
                    continue;
                }
                let Some(mission) = self
                    .missions
                    .iter()
                    .find(|m| m.id() == *mission_id && !m.state().is_terminal())
                else {
                    continue;
                };
                let out: Vec<Uuid> = mission
                    .dag()
                    .tasks()
                    .iter()
                    .filter(|t| matches!(t.state(), TaskState::Dispatched | TaskState::InProgress))
                    .map(|t| t.id().as_uuid())
                    .filter(|t| self.task_robot.get(t) == Some(robot))
                    .collect();
                if out.is_empty() {
                    continue;
                }
                // Known = the robot is on a task of the mission, or lists a task
                // that is out as finished. A leg it finished earlier, or the mission
                // id alone, says nothing of the task now out.
                let of_mission = |task: &Uuid| self.mission_of_task(*task) == Some(*mission_id);
                let knows = input.reported_executing.iter().any(of_mission)
                    || input.reported_completed.iter().any(|t| out.contains(t));
                if knows {
                    continue;
                }
                seen.insert(*mission_id);
                let since = *self.lost_work.entry(*mission_id).or_insert(now);
                let booted_since = input.handover.report.boot_id.as_ref().is_some_and(|boot| {
                    out.iter()
                        .any(|task| self.task_boot.get(task).is_some_and(|sent| sent != boot))
                });
                if booted_since || now.saturating_sub(since) >= self.claim_window_ms {
                    lost.push((*mission_id, input.robot_id, out));
                }
            }
        }
        self.lost_work.retain(|mission, _| seen.contains(mission));
        let bound = &self.task_robot;
        self.task_boot.retain(|task, _| bound.contains_key(task));
        lost.sort_unstable_by_key(|(mission, _, _)| mission.as_uuid());
        for (mission, robot, tasks) in lost {
            self.lost_work.remove(&mission);
            tracing::warn!(%mission, %robot, "the robot came back without its work");
            self.end_unclaimed_mission(mission, Some(robot), inputs, LOST);
            self.forgotten
                .extend(tasks.into_iter().map(|task| (robot, task)));
            self.clear_route(robot);
        }
    }

    /// Compare the task `robot_id` reports it is on with what the fleet holds,
    /// the other half of taking a robot's report back (ADR-051). The same live
    /// task, or none: nothing to do. Work that ended: the robot is told to stop,
    /// once, and one that keeps it past [`ENDED_TASK_GRACE_MS`] is for a person.
    /// A task the fleet does not hold, or one pinned to another robot: a
    /// person's (`robot_task_mismatch`); the robot stays out of assignment while
    /// it reports a task.
    fn judge_reported_task(
        &mut self,
        robot_id: Uuid,
        executing: Option<Uuid>,
    ) -> Option<InterruptIntent> {
        let now_ms = self.clock.sim_time_ms();
        let source = robot_id.to_string();
        self.ended_stops
            .retain(|(robot, task), _| *robot != robot_id || Some(*task) == executing);
        let variant = executing.and_then(|task| self.reported_task_variant(robot_id, task));
        let (variant, stop) = match (variant, executing) {
            (Some("ended"), Some(task)) => match self.ended_stops.get(&(robot_id, task)) {
                None => {
                    self.ended_stops.insert((robot_id, task), now_ms);
                    let stop = InterruptIntent {
                        robot_id,
                        interrupt: Interrupt::CancelTask { task_id: task },
                    };
                    (None, Some(stop))
                }
                Some(told) if now_ms.saturating_sub(*told) > self.stop_grace_ms(robot_id, task) => {
                    (Some("ended_kept"), None)
                }
                Some(_) => (None, None),
            },
            (variant, _) => (variant, None),
        };
        let transition = match variant {
            None => self
                .alarms
                .clear(&AlarmCode::new(TASK_MISMATCH_CODE), &source, now_ms),
            Some(variant) => {
                let detail = match variant {
                    "taken" => "The robot reports a task another robot holds — check both",
                    "ended_kept" => {
                        "The robot keeps a task that ended after being told to stop — check it"
                    }
                    _ => "The robot reports a task the fleet does not hold — check it",
                };
                let task = executing.map(|t| t.to_string()).unwrap_or_default();
                self.alarms.raise(
                    Alarm::new(
                        TASK_MISMATCH_CODE,
                        AlarmGrade::Danger,
                        detail,
                        &source,
                        now_ms,
                    )
                    .with_recovery(AlarmRecovery::Auto)
                    .with_origin(AlarmOrigin::Control)
                    .with_params(alarm_params([
                        ("variant", variant.to_owned()),
                        ("task", task),
                    ])),
                )
            }
        };
        if let Some(t) = transition {
            self.emit_alarm_transition(t);
        }
        stop
    }

    /// What is wrong with `task` as the one `robot_id` reports it holds: `None`
    /// for its own live task or a live one bound to no robot, `"ended"` for one
    /// that ended, `"taken"` for one another robot holds, `"unknown"` for one
    /// the fleet does not hold.
    fn reported_task_variant(&self, robot_id: Uuid, task: Uuid) -> Option<&'static str> {
        if self.is_own_task(robot_id, task) {
            return None;
        }
        let task_id = TaskId::from_uuid(task);
        let live = self.missions.iter().find_map(|m| {
            m.dag()
                .task(task_id)
                .map(|t| !t.state().is_terminal() && !m.state().is_terminal())
        });
        match live {
            Some(true) => match self.task_robot.get(&task) {
                Some(holder) if *holder != robot_id => Some("taken"),
                _ => None,
            },
            Some(false) => Some("ended"),
            None if self.ended_tasks.1.contains(&task) => Some("ended"),
            None => Some("unknown"),
        }
    }

    /// Decides the handovers to send this tick: every announcement is answered,
    /// and one a robot has not taken is sent again. Notes the boot each robot
    /// runs, for [`watch_lost_work`](Self::watch_lost_work). See ADR-088.
    ///
    /// The verdict on the task the robot holds follows the reconnect table
    /// (ADR-051): its own live task carries on, one that ended is dropped, and
    /// one the fleet does not hold or another robot holds is held for a person.
    /// A frame of another boot than the announced one says nothing of what this
    /// boot holds, so it gives no verdict.
    fn plan_handovers(&mut self, inputs: &[RobotInput]) -> Vec<InitIntent> {
        let now = self.clock.sim_time_ms();
        let robots: HashSet<Uuid> = inputs.iter().map(|i| i.robot_id).collect();
        self.handovers.retain(&robots);
        self.robot_boot.retain(|robot, _| robots.contains(robot));
        let mut inits = Vec::new();
        for input in inputs {
            let handover = &input.handover;
            if let Some(boot) = &handover.report.boot_id {
                self.robot_boot.insert(input.robot_id, boot.clone());
            }
            let heard = !input.silent && handover.heard_wall_ms.is_some();
            if self
                .handovers
                .warn_unannounced(input.robot_id, handover, heard)
            {
                tracing::warn!(
                    robot = %input.robot_id,
                    "the robot does not announce itself: it runs without a handover",
                );
            }
            if !self.handovers.due(input.robot_id, handover, heard, now) {
                continue;
            }
            let Some(announce) = &handover.announce else {
                continue;
            };
            let this_boot = handover.report.boot_id.as_deref() == Some(announce.boot_id.as_str());
            let reclaim = input
                .reported_executing
                .filter(|_| this_boot)
                .map(|task| ReclaimVerdict {
                    task_id: task,
                    action: match self.reported_task_variant(input.robot_id, task) {
                        None => ReclaimAction::Continue,
                        Some("ended") => ReclaimAction::Cancel,
                        Some(_) => ReclaimAction::Hold,
                    },
                })
                .into_iter()
                .collect();
            inits.push(InitIntent {
                robot_id: input.robot_id,
                boot_id: announce.boot_id.clone(),
                reclaim,
                paused: self.paused.contains(&input.robot_id),
                not_ready: self
                    .readiness
                    .get(&input.robot_id)
                    .map(|r| r.unready.iter().map(|u| u.code().to_owned()).collect())
                    .unwrap_or_default(),
            });
        }
        inits
    }

    /// Reconstruct a robot's mission **execution progress** from its recovery
    /// report (ADR-051) — the increment above
    /// [`reconcile_binding`](Self::reconcile_binding).
    ///
    /// After a restart the fleet's mission frontier is stale: it forgot which
    /// robot drives which task, and it missed any task the robot completed while
    /// the fleet was down. The robot holds that truth and re-reports it. This
    /// applies the report to a mission the fleet **still holds**:
    ///
    /// - each task in `completed` the fleet holds and has not already finished is
    ///   forced to `Completed`, so its successors become ready and dispatch and the
    ///   fleet does not re-run it (an explicit list, so a fan-in mission recovers
    ///   too — inference from the executing task alone could not tell which of
    ///   several parallel branches were done);
    /// - the `executing` task is pinned to the robot and forced to `InProgress`,
    ///   so the fleet neither re-dispatches it (the robot is already on it) nor
    ///   waits on a binding it forgot — and a later real `TaskCompleted` for it is
    ///   a valid `InProgress → Completed` move;
    /// - the `mission` binding is gap-filled to the robot, covering the moment the
    ///   robot is between tasks and names no `executing` one.
    ///
    /// Forward-only and gap-fill: it never un-completes a task, never moves a live
    /// binding, and ignores any reported task/mission the fleet no longer holds —
    /// that mission was not restored (the upstream-resubmit aggregate problem, out
    /// of scope: the upstream re-issues it with fresh ids). Returns whether it
    /// changed anything. Runs every tick. For a robot that reports progress only on
    /// the state stream (conduit) this is how its tasks complete in normal
    /// operation too; an adapter that sends task events reports an empty
    /// `completed` list, so for it this is inert.
    pub fn reconcile_mission_progress(
        &mut self,
        robot_id: Uuid,
        executing: Option<Uuid>,
        mission: Option<Uuid>,
        completed: &[Uuid],
    ) -> bool {
        let mut changed = false;

        // Tasks the robot finished during the outage: advance the frontier. One
        // pinned to another robot is not this robot's to finish. A finished task's
        // route goes with it, as on a `TaskCompleted` event: a robot reporting
        // over the state stream sends no such event. A held mission's late ending
        // needs none: holding the mission let go of the route already.
        for &task_uuid in completed {
            if self.take_late_ending(robot_id, task_uuid, None) {
                changed = true;
                continue;
            }
            if self
                .task_robot
                .get(&task_uuid)
                .is_some_and(|holder| *holder != robot_id)
            {
                continue;
            }
            if let Some(task) = self.find_task_mut(task_uuid)
                && !task.state().is_terminal()
            {
                task.reconcile_state(TaskState::Completed);
                self.task_robot.remove(&task_uuid);
                self.end_route(robot_id, task_uuid);
                changed = true;
            }
        }

        // The task the robot is on now: pin it and mark it in-progress so it is
        // not re-offered. Only for a task the fleet still holds and no other
        // robot is pinned to.
        if let Some(task_uuid) = executing
            && self.mission_of_task(task_uuid).is_some()
            && self
                .task_robot
                .get(&task_uuid)
                .is_none_or(|holder| *holder == robot_id)
        {
            if self.reconcile_binding(task_uuid, robot_id) {
                changed = true;
            }
            if let Some(task) = self.find_task_mut(task_uuid)
                && matches!(
                    task.state(),
                    TaskState::Pending | TaskState::Assigned | TaskState::Dispatched
                )
            {
                task.reconcile_state(TaskState::InProgress);
                changed = true;
            }
        }

        // The mission binding, for a robot reporting a mission but no task (between
        // legs). Gap-fill only — never moves a binding already pinned.
        if let Some(mission_uuid) = mission {
            let mission_id = MissionId::from_uuid(mission_uuid);
            if self.missions.iter().any(|m| m.id() == mission_id)
                && !self.mission_robot.contains_key(&mission_id)
            {
                self.mission_robot.insert(mission_id, robot_id);
                changed = true;
            }
        }

        changed
    }

    /// Finish half of a tick: complete any missions whose tasks are all done,
    /// emitting `MissionCompleted`. Returns how many completed.
    pub fn finish_tick(&mut self) -> usize {
        let mut completed = 0;
        let mut resolved: Vec<(MissionId, bool)> = Vec::new();

        let mut failing: Vec<(MissionId, EndReason)> = Vec::new();
        let mut arrived: Vec<MissionId> = Vec::new();
        for i in 0..self.missions.len() {
            if self.missions[i].state() != MissionState::Running
                || self.held.contains_key(&self.missions[i].id())
            {
                continue;
            }
            if self.missions[i].is_completable() {
                if self.redirects.contains_key(&self.missions[i].id()) {
                    arrived.push(self.missions[i].id());
                    continue;
                }
                if self.missions[i].complete().is_ok() {
                    completed += 1;
                    let mission_id = self.missions[i].id();
                    let event = ProbeEvent::MissionCompleted {
                        envelope: self.envelope(),
                        mission_id: mission_id.to_string(),
                    };
                    self.append(event);
                    resolved.push((mission_id, true));
                }
                continue;
            }
            // A failed task is never re-offered (`gather_task_views` yields only
            // `Pending` tasks), so `is_completable` can never become true again:
            // the mission would sit `Running` forever and the order behind it
            // could never resolve. Fail it — or hold it, below.
            let cause = self.missions[i]
                .dag()
                .tasks()
                .iter()
                .find(|t| t.state() == TaskState::Failed)
                .map(|t| {
                    self.failure_causes
                        .get(&t.id().as_uuid())
                        .copied()
                        .unwrap_or(EndReason::TaskFailed)
                });
            if let Some(cause) = cause {
                failing.push((self.missions[i].id(), cause));
            }
        }
        for mission_id in arrived {
            self.end_redirected(mission_id);
        }
        // A failed mission whose robot may carry the payload is held, not ended.
        for (mission_id, cause) in failing {
            let held = self
                .try_hold(mission_id, cause, HeldOutcome::MissionFailed)
                .is_some();
            let Some(i) = self.missions.iter().position(|m| m.id() == mission_id) else {
                continue;
            };
            let failed: Vec<String> = self.missions[i]
                .dag()
                .tasks()
                .iter()
                .filter(|t| t.state() == TaskState::Failed)
                .map(|t| t.id().to_string())
                .collect();
            let tasks: Vec<Uuid> = self.missions[i]
                .dag()
                .tasks()
                .iter()
                .map(|t| t.id().as_uuid())
                .collect();
            for task in &tasks {
                self.failure_causes.remove(task);
                self.failed_unstarted.remove(task);
            }
            if !held {
                // Read by the ending's place and its equipment failure.
                self.note_ending(mission_id, cause);
                if self.missions[i].fail().is_ok() {
                    let mission_id = self.missions[i].id();
                    let event = ProbeEvent::MissionFailed {
                        envelope: self.envelope(),
                        mission_id: mission_id.to_string(),
                        error: format!("task failed: {}", failed.join(", ")),
                    };
                    self.append(event);
                    resolved.push((mission_id, false));
                }
            }
            for task in &tasks {
                self.handshake_failures.remove(task);
            }
        }

        for (mission_id, ok) in resolved {
            self.release_mission(mission_id, ok);
        }
        if self.retirement == Retirement::ByCount {
            self.orders.retain_recent_terminal(TERMINAL_ORDER_RETENTION);
        }
        // A failed mission is held here, after the tick's own reconcile.
        self.signal_order_holds();
        completed
    }

    /// A mission reached a terminal state: drop its robot binding and, if it
    /// belonged to an order, resolve that order when it was the last one.
    fn release_mission(&mut self, mission_id: MissionId, ok: bool) {
        let carrier = self.mission_robot.remove(&mission_id);
        if let Some(robot) = carrier {
            self.note_payload_left(mission_id, robot);
        }
        if let Some(outcome) = self.orders.note_mission_finished(mission_id, ok) {
            self.end_order(mission_id, carrier, &outcome);
        }
    }

    /// Notes what `mission`, ending, leaves on `robot`: its payload after a last
    /// pick, nothing after a last drop. A mission that handed nothing over
    /// leaves the robot as it was: a robot carrying a payload keeps it through
    /// work that does not take it off.
    fn note_payload_left(&mut self, mission_id: MissionId, robot: Uuid) {
        if let Some(step) = self.last_handover_step(mission_id) {
            let aboard = step.task_type() == "pick";
            let confirmed = self.handshake_confirms_drop(step);
            let order = self.order_of_mission(mission_id.as_uuid());
            self.remember_payload(robot, aboard, order, confirmed);
        }
    }

    /// Remembers whether `robot` carries a payload, marking a change that
    /// `order`'s ending made for the ledger. `confirmed` says an empty robot is
    /// known empty on evidence ([`confirmed_empty`](Self::confirmed_empty)).
    ///
    /// Evidence lost is a change too, though the robot was empty before and
    /// after: the ledger's last row would otherwise still be the person's word,
    /// read back on a restart as evidence the work since has overtaken.
    fn remember_payload(
        &mut self,
        robot: Uuid,
        aboard: bool,
        order: Option<Uuid>,
        confirmed: bool,
    ) {
        let lost_evidence = if !aboard && confirmed {
            self.confirmed_empty.insert(robot);
            false
        } else {
            self.confirmed_empty.remove(&robot)
        };
        let changed = if aboard {
            self.laden.insert(robot)
        } else {
            self.laden.remove(&robot)
        };
        if (changed || lost_evidence)
            && let Some(order) = order
        {
            self.payload_marks.push(PayloadMark {
                robot,
                aboard,
                order,
            });
        }
    }

    /// The changes ending orders made to what the fleet remembers aboard its
    /// robots since the last call, oldest first.
    pub fn take_payload_marks(&mut self) -> Vec<PayloadMark> {
        std::mem::take(&mut self.payload_marks)
    }

    /// A person says whether `robot` carries a payload: for a robot with no
    /// load sensor, the only way its memory is cleared, and for one whose
    /// sensor and memory disagree, how they are put back in line. The caller
    /// records the act with its author.
    ///
    /// # Errors
    /// [`PayloadBusy`] while the robot has work under way or held: that work's
    /// own evidence says where its payload is, and a hold is settled on the
    /// hold. See ADR-035 Amendment 2.
    pub fn settle_payload(&mut self, robot: Uuid, aboard: bool) -> Result<(), PayloadBusy> {
        if self.held.values().any(|h| h.robot == robot) {
            return Err(PayloadBusy::Held);
        }
        if self.missions.iter().any(|mission| {
            self.mission_robot.get(&mission.id()) == Some(&robot) && Self::under_way(mission)
        }) {
            return Err(PayloadBusy::UnderWay);
        }
        tracing::info!(%robot, aboard, "a person settled the payload aboard a robot");
        self.remember_payload(robot, aboard, None, true);
        Ok(())
    }

    /// Whether the last pick or drop `mission_id` finished was a pick; `None`
    /// when it finished neither.
    fn last_handover(&self, mission_id: MissionId) -> Option<bool> {
        self.last_handover_step(mission_id)
            .map(|t| t.task_type() == "pick")
    }

    /// The last pick or drop `mission_id` finished.
    fn last_handover_step(&self, mission_id: MissionId) -> Option<&Task> {
        let mission = self.missions.iter().find(|m| m.id() == mission_id)?;
        let dag = mission.dag();
        dag.topological_order()
            .unwrap_or_default()
            .into_iter()
            .rev()
            .filter_map(|id| dag.task(id))
            .find(|t| {
                t.state() == TaskState::Completed
                    && crate::payload_hold::HANDOVER_STEPS.contains(&t.task_type())
            })
    }

    /// Whether `step` is a finished drop whose port had the robot run the
    /// equipment's handshake: the equipment took the payload, which is evidence
    /// the robot was emptied (ADR-035 L2). A drop at a floor spot, or at a port
    /// whose protocol the world no longer has, is not.
    fn handshake_confirms_drop(&self, step: &Task) -> bool {
        step.task_type() == "drop"
            && step.target().is_some_and(|place| {
                self.world.as_ref().is_some_and(|world| {
                    world
                        .equipment_step(place, TransferDirection::Deliver)
                        .ok()
                        .flatten()
                        .is_some_and(|equipment| equipment.protocol.is_some())
                })
            })
    }

    /// What the fleet knows to be aboard `robot` as `task` starts. See
    /// ADR-099 and [`LoadAboard`].
    ///
    /// Within a mission, the last pick or drop it finished says: aboard after a
    /// pick, named by the order's payload type; empty after a drop only when the
    /// equipment's handshake confirmed it. A pick or drop that went out and did
    /// not finish may have moved the payload, so the robot's load is then not
    /// known. A mission that finished neither yet starts as the robot was left:
    /// laden when its first handover is a drop or the fleet remembers a load,
    /// empty only when [`confirmed_empty`](Self::confirmed_empty).
    fn load_at_start(&self, robot: Uuid, task: Uuid) -> LoadAboard {
        let between_orders = || {
            if self.laden.contains(&robot) {
                LoadAboard::Laden(Vec::new())
            } else if self.confirmed_empty.contains(&robot) {
                LoadAboard::Empty
            } else {
                LoadAboard::Unknown
            }
        };
        let Some(mission_id) = self.mission_of_task(task) else {
            return between_orders();
        };
        let Some(mission) = self.missions.iter().find(|m| m.id() == mission_id) else {
            return between_orders();
        };
        let named = || {
            self.payload_type_of(mission_id)
                .map_or_else(Vec::new, |payload| vec![payload])
        };
        let handovers: Vec<&Task> = mission
            .dag()
            .tasks()
            .iter()
            .filter(|t| crate::payload_hold::HANDOVER_STEPS.contains(&t.task_type()))
            .collect();
        let unsettled = handovers.iter().any(|t| {
            t.state() != TaskState::Completed
                && (t.state() != TaskState::Pending || t.attempt() > 1)
        });
        if unsettled {
            return LoadAboard::Unknown;
        }
        match self.last_handover_step(mission_id) {
            Some(step) if step.task_type() == "pick" => LoadAboard::Laden(named()),
            Some(step) if self.handshake_confirms_drop(step) => LoadAboard::Empty,
            Some(_) => LoadAboard::Unknown,
            None if crate::payload_hold::judge(mission, robot, &self.failed_unstarted).0
                == PayloadJudgement::Present =>
            {
                LoadAboard::Laden(named())
            }
            None => between_orders(),
        }
    }

    /// The payload type of the transport order `mission_id` serves, if any.
    fn payload_type_of(&self, mission_id: MissionId) -> Option<String> {
        self.orders
            .records()
            .iter()
            .find(|r| r.missions().contains(&mission_id))
            .and_then(|r| match &r.order().spec().intent {
                OrderIntent::Transport { payload_type, .. } => Some(payload_type.clone()),
                _ => None,
            })
    }

    /// A mission was cancelled: drop its robot binding and, if it was the last
    /// of its order, end the order. An order whose every mission was cancelled
    /// ends cancelled, as when the upstream withdraws it — in flight when a
    /// robot had any of them.
    fn release_cancelled_mission(&mut self, mission_id: MissionId) {
        let carrier = self.mission_robot.remove(&mission_id);
        if let Some(robot) = carrier {
            self.note_payload_left(mission_id, robot);
        }
        if let Some(outcome) = self
            .orders
            .note_mission_cancelled(mission_id, carrier.is_some())
        {
            self.end_order(mission_id, carrier, &outcome);
        }
    }

    /// Announce and report an order that just ended with its last mission,
    /// `mission_id`; `carrier` is the robot that mission had, for a cancelled
    /// order's event.
    fn end_order(&mut self, mission_id: MissionId, carrier: Option<Uuid>, outcome: &OrderOutcome) {
        if outcome.state == OrderState::Cancelled {
            let kind = self
                .orders
                .records()
                .iter()
                .find(|r| r.order().id() == outcome.order_id)
                .and_then(|r| r.order().cancellation())
                .unwrap_or(CancelKind::InFlight);
            let event = ProbeEvent::OrderCancelled {
                envelope: self.envelope(),
                order_id: outcome.order_id.to_string(),
                kind: kind.name().to_string(),
                robot_id: carrier.map(|id| id.to_string()),
            };
            self.append(event);
            let ending = self.endings.remove(&outcome.order_id);
            let sim_time_ms = self.clock.sim_time_ms();
            let mission_ids = self
                .orders
                .missions_of(outcome.order_id)
                .iter()
                .map(MissionId::as_uuid)
                .collect();
            let (reason, place, equipment) = ending.map_or((None, None, None), |e| {
                (e.reason.map(Into::into), Some(e.place.into()), e.equipment)
            });
            self.send_report(
                &OrderStatusReport::cancelled(
                    &outcome.external_id,
                    outcome.order_id.as_uuid(),
                    kind.into(),
                    sim_time_ms,
                )
                .with_missions(mission_ids)
                .with_ending(reason, place)
                .with_equipment_failure(equipment),
            );
            return;
        }
        let order_id = outcome.order_id.to_string();
        let envelope = self.envelope();
        // `ProbeEvent` has no partial-completion variant. A half-done order is
        // filed under `OrderFailed` rather than `OrderCompleted` because the
        // operator must notice that some payload did not move — the exact state
        // still rides the fanout row (`OrderLive.state`).
        let event = match outcome.state {
            OrderState::Completed => ProbeEvent::OrderCompleted { envelope, order_id },
            OrderState::PartiallyCompleted => ProbeEvent::OrderFailed {
                envelope,
                order_id,
                error: "partially completed".to_string(),
            },
            _ => ProbeEvent::OrderFailed {
                envelope,
                order_id,
                error: "all missions failed".to_string(),
            },
        };
        self.append(event);

        // A failed or partial order is noted with a Warning grade: the operator
        // must notice work that did not complete. A completed order notes none.
        match outcome.state {
            OrderState::Completed => {}
            OrderState::PartiallyCompleted => self.note_order_event(
                outcome.order_id,
                order_alarm::PARTIAL_CODE,
                order_alarm::FAILED_GRADE,
                format!("Order {} was only partly completed", outcome.external_id),
                alarm_params([("order", outcome.external_id.clone())]),
            ),
            _ => self.note_order_event(
                outcome.order_id,
                order_alarm::FAILED_CODE,
                order_alarm::FAILED_GRADE,
                format!("Order {} failed", outcome.external_id),
                alarm_params([("order", outcome.external_id.clone())]),
            ),
        }

        let host_state = match outcome.state {
            OrderState::Completed => HostOrderState::Completed,
            OrderState::PartiallyCompleted => HostOrderState::PartiallyCompleted,
            _ => HostOrderState::Failed,
        };
        let ending = self.endings.remove(&outcome.order_id);
        let ending = if outcome.state == OrderState::Completed {
            self.completed_ending(mission_id, carrier, ending)
        } else {
            ending
        };
        self.report_ended(
            &outcome.external_id,
            outcome.order_id,
            host_state,
            None,
            ending,
        );
    }

    /// How an order that completed with `mission_id`, run by `carrier`, ended:
    /// as a person settled it, or by the robots, with its payload at the
    /// destination, or aboard when the last handover was a pick.
    fn completed_ending(
        &self,
        mission_id: MissionId,
        carrier: Option<Uuid>,
        ending: Option<Ending>,
    ) -> Option<Ending> {
        let place = match carrier {
            Some(robot) if self.last_handover(mission_id) == Some(true) => {
                PayloadPlace::OnRobot { robot }
            }
            _ => PayloadPlace::Destination {
                target: self.end_targets(mission_id).1,
            },
        };
        ending
            .filter(|e| e.reason == Some(EndReason::SettledByPerson))
            .or(Some(Ending {
                reason: None,
                place,
                equipment: None,
            }))
    }

    /// Hold `mission` instead of ending it when its robot may carry the payload
    ///: a mission of an order, bound to a robot, past its first leg.
    /// Its in-flight tasks are cancelled so the robot stops; the returned
    /// `(robot, task)` pairs are the interrupts to deliver. `None` = not held;
    /// the caller ends the mission as before.
    fn try_hold(
        &mut self,
        mission_id: MissionId,
        cause: EndReason,
        outcome: HeldOutcome,
    ) -> Option<Vec<(Uuid, Uuid)>> {
        if self.held.contains_key(&mission_id) {
            return Some(Vec::new());
        }
        // Sent on by a person and stopped again: it still ends the way it was
        // held for, unless this stop is a new withdrawal or deadline.
        let outcome = match self.redirects.remove(&mission_id) {
            Some(redirect) if outcome == HeldOutcome::MissionFailed => redirect.hold.outcome,
            _ => outcome,
        };
        let robot = *self.mission_robot.get(&mission_id)?;
        let record = self
            .orders
            .records()
            .iter()
            .find(|r| r.missions().contains(&mission_id))?;
        // A software update carries no payload, nor does a move without a pick
        // or drop: nothing to hold. A move pinned to a robot can carry steps
        // that take a payload off it.
        let handles_payload = record
            .order()
            .spec()
            .steps
            .iter()
            .any(|step| matches!(step.kind, StepKind::Pick | StepKind::Drop));
        match record.order().spec().intent {
            OrderIntent::SoftwareUpdate { .. } => return None,
            OrderIntent::Move { .. } if !handles_payload => return None,
            _ => {}
        }
        let order = (record.order().id(), record.external_id().to_owned());
        let idx = self.missions.iter().position(|m| m.id() == mission_id)?;
        if self.missions[idx].state().is_terminal() {
            return None;
        }
        let (judgement, place) = crate::payload_hold::judge_reported(
            &self.missions[idx],
            robot,
            &self.failed_unstarted,
            &self.handshake_failures,
        );
        if judgement == PayloadJudgement::Absent {
            return None;
        }

        let in_flight: Vec<TaskId> = self.missions[idx]
            .dag()
            .tasks()
            .iter()
            .filter(|t| {
                matches!(
                    t.state(),
                    TaskState::Assigned | TaskState::Dispatched | TaskState::InProgress
                )
            })
            .map(Task::id)
            .collect();
        for task_id in &in_flight {
            if let Some(task) = self.missions[idx].dag_mut().task_mut(*task_id) {
                let _ = task.cancel();
            }
        }
        let interrupts: Vec<(Uuid, Uuid)> = in_flight
            .iter()
            .map(TaskId::as_uuid)
            .filter_map(|task| self.task_robot.remove(&task).map(|r| (r, task)))
            .collect();
        self.clear_route(robot);

        self.held.insert(
            mission_id,
            Hold {
                robot,
                cause,
                judgement,
                place: place.clone(),
                outcome,
                since_ms: self.clock.sim_time_ms(),
                resumable: false,
            },
        );
        let (order_id, external_id) = order;
        self.report_held(&external_id, order_id, cause, place);
        tracing::warn!(%mission_id, %robot, ?cause, ?judgement, "mission held: its robot may carry the payload");
        Some(interrupts)
    }

    /// The site's payload-hold options: the lowest evidence accepted that a
    /// held payload is still aboard (ADR-035; at L3 a cleared cause resumes the
    /// work by itself), whether the upstream hears of a hold, and whether a
    /// graceful stop waits for held missions.
    pub fn set_site_policy(&mut self, policy: SitePolicy) {
        self.site = policy;
    }

    /// Tell the upstream an order is held, where the site asks for it.
    fn report_held(
        &mut self,
        external_id: &str,
        order_id: OrderId,
        cause: EndReason,
        place: PayloadPlace,
    ) {
        if self.site.exception_report == ExceptionReport::Notify {
            self.report_ended(
                external_id,
                order_id,
                HostOrderState::Exception,
                None,
                Some(Ending {
                    reason: Some(cause),
                    place,
                    equipment: None,
                }),
            );
        }
    }

    /// Tell the upstream a held order's work runs again, where it was told of
    /// the hold.
    fn report_running_again(&mut self, order_id: OrderId) {
        if self.site.exception_report != ExceptionReport::Notify {
            return;
        }
        let Some(external_id) = self
            .orders
            .records()
            .iter()
            .find(|r| r.order().id() == order_id && !r.order().state().is_terminal())
            .map(|r| r.external_id().to_owned())
        else {
            return;
        };
        self.report_upstream(&external_id, order_id, HostOrderState::Processing, None);
    }

    /// Hold every live mission of `order` apart for a person, whatever its
    /// payload: the fleet runs before this boot kept dying while it was under
    /// way, and running it again may take this run down too. Nothing of it is
    /// assigned until a person resumes or settles it; a mission bound to no robot
    /// holds the nil robot. Returns how many missions it held.
    pub fn quarantine_order(&mut self, order: Uuid) -> usize {
        let order_id = OrderId::from_uuid(order);
        let missions = self.orders.missions_of(order_id).to_vec();
        let since_ms = self.clock.sim_time_ms();
        let mut held = 0;
        for mission_id in missions {
            if self.held.contains_key(&mission_id) {
                continue;
            }
            let Some(idx) = self.missions.iter().position(|m| m.id() == mission_id) else {
                continue;
            };
            if self.missions[idx].state().is_terminal() {
                continue;
            }
            let robot = self.mission_robot.get(&mission_id).copied();
            let (judgement, place) = robot.map_or(
                (PayloadJudgement::Unknown, PayloadPlace::Unknown),
                |robot| {
                    crate::payload_hold::judge(&self.missions[idx], robot, &self.failed_unstarted)
                },
            );
            let in_flight: Vec<TaskId> = self.missions[idx]
                .dag()
                .tasks()
                .iter()
                .filter(|t| {
                    matches!(
                        t.state(),
                        TaskState::Assigned | TaskState::Dispatched | TaskState::InProgress
                    )
                })
                .map(Task::id)
                .collect();
            for task_id in in_flight {
                if let Some(task) = self.missions[idx].dag_mut().task_mut(task_id) {
                    let _ = task.cancel();
                }
                self.task_robot.remove(&task_id.as_uuid());
            }
            if let Some(robot) = robot {
                self.clear_route(robot);
            }
            self.held.insert(
                mission_id,
                Hold {
                    robot: robot.unwrap_or_else(Uuid::nil),
                    cause: EndReason::RestartSuspect,
                    judgement,
                    place,
                    outcome: HeldOutcome::MissionFailed,
                    since_ms,
                    resumable: false,
                },
            );
            held += 1;
        }
        if held > 0 {
            let external_id = self
                .orders
                .records()
                .iter()
                .find(|r| r.order().id() == order_id)
                .map(|r| r.external_id().to_owned())
                .unwrap_or_default();
            self.report_held(
                &external_id,
                order_id,
                EndReason::RestartSuspect,
                PayloadPlace::Unknown,
            );
            tracing::warn!(%order_id, held, "order quarantined: the runs before kept dying with it under way");
        }
        held
    }

    /// The held missions as the console lists them, one row each.
    #[must_use]
    pub fn held_missions(&self) -> Vec<crate::wire::HeldMission> {
        let name = |value: serde_json::Value| {
            value
                .as_str()
                .or_else(|| value.get("kind").and_then(serde_json::Value::as_str))
                .unwrap_or_default()
                .to_owned()
        };
        self.held
            .iter()
            .filter_map(|(mission, hold)| {
                let record = self
                    .orders
                    .records()
                    .iter()
                    .find(|r| r.missions().contains(mission))?;
                Some(crate::wire::HeldMission {
                    order_id: record.order().id().to_string(),
                    external_id: record.external_id().to_owned(),
                    mission_id: mission.to_string(),
                    robot_id: hold.robot.to_string(),
                    cause: name(serde_json::to_value(hold.cause).unwrap_or_default()),
                    judgement: name(serde_json::to_value(hold.judgement).unwrap_or_default()),
                    outcome: name(serde_json::to_value(hold.outcome).unwrap_or_default()),
                    place: (&hold.place).into(),
                    since_ms: hold.since_ms,
                    resumable: hold.resumable,
                    can_resume: hold.outcome == HeldOutcome::MissionFailed,
                    can_redirect: self.redirect_leg(*mission).is_some(),
                })
            })
            .collect()
    }

    /// The order `task` belongs to; `None` for a task the fleet made itself
    /// (charging, parking) or does not hold.
    #[must_use]
    pub fn order_of_task(&self, task: Uuid) -> Option<Uuid> {
        self.order_of_mission(self.mission_of_task(task)?.as_uuid())
    }

    /// The order `mission` belongs to.
    #[must_use]
    pub fn order_of_mission(&self, mission: Uuid) -> Option<Uuid> {
        let mission = MissionId::from_uuid(mission);
        self.orders
            .records()
            .iter()
            .find(|r| r.missions().contains(&mission))
            .map(|r| r.order().id().as_uuid())
    }

    /// The held missions an act on `mission` covers: the mission itself and,
    /// once missions couple into groups (ADR-021 ⓓ), the members its coupling
    /// holds with it — a formation holds the whole group, a handoff or an
    /// independent group only that mission.
    fn hold_scope(&self, mission: MissionId) -> Vec<MissionId> {
        if self.held.contains_key(&mission) {
            vec![mission]
        } else {
            Vec::new()
        }
    }

    /// Resume a held mission: the same robot carries on from the leg that
    /// stopped. Returns the robot, whose circuit breaker the caller clears.
    ///
    /// # Errors
    /// [`HoldError::NotHeld`] for a mission not held;
    /// [`HoldError::NotResumable`] for one whose order was withdrawn or is overdue.
    pub fn resume_held(&mut self, mission: Uuid) -> Result<Uuid, HoldError> {
        let missions = self.hold_scope(MissionId::from_uuid(mission));
        let Some(first) = missions.first() else {
            return Err(HoldError::NotHeld);
        };
        if missions
            .iter()
            .any(|m| self.held[m].outcome != HeldOutcome::MissionFailed)
        {
            return Err(HoldError::NotResumable);
        }
        let robot = self.held[first].robot;
        let order_id = self.order_of_mission(mission).map(OrderId::from_uuid);
        self.run_again(&missions);
        if let Some(order_id) = order_id {
            self.report_running_again(order_id);
        }
        tracing::info!(%mission, %robot, "held mission resumed");
        Ok(robot)
    }

    /// Put held missions back to work: out of `held`, and every task not done
    /// back to `Pending` for the same robot.
    fn run_again(&mut self, missions: &[MissionId]) {
        for &mission_id in missions {
            self.held.remove(&mission_id);
            let Some(mission) = self.missions.iter_mut().find(|m| m.id() == mission_id) else {
                continue;
            };
            let stopped: Vec<TaskId> = mission
                .dag()
                .tasks()
                .iter()
                .filter(|t| t.state() != TaskState::Completed)
                .map(Task::id)
                .collect();
            for task_id in stopped {
                if let Some(task) = mission.dag_mut().task_mut(task_id) {
                    task.go_again();
                }
                self.failed_unstarted.remove(&task_id.as_uuid());
            }
        }
    }

    /// Send a held mission on to `place`: its robot drives there instead of the
    /// leg it was on, and on arrival the order ends as a settlement there would
    /// end it (see [`Redirect`]). Returns the robot, whose circuit breaker the
    /// caller clears. Any held mission can go on, a withdrawn or overdue one too:
    /// taking the payload back somewhere is how that work is wound up.
    ///
    /// # Errors
    /// [`HoldError::NotHeld`] for a mission not held;
    /// [`HoldError::UnknownPlace`] for a place the running world does not have
    /// or no move may end on ([`WorldContext::place_node`]);
    /// [`HoldError::NotRedirectable`] when more than one drive is left.
    pub fn redirect_held(&mut self, mission: Uuid, place: &str) -> Result<Uuid, HoldError> {
        let missions = self.hold_scope(MissionId::from_uuid(mission));
        let Some(&first) = missions.first() else {
            return Err(HoldError::NotHeld);
        };
        let node = self
            .world
            .as_ref()
            .and_then(|w| w.place_node(place))
            .map(str::to_owned)
            .ok_or(HoldError::UnknownPlace)?;
        let mut legs = Vec::new();
        for mission_id in &missions {
            let (leg, original) = self
                .redirect_leg(*mission_id)
                .ok_or(HoldError::NotRedirectable)?;
            legs.push((*mission_id, leg, original));
        }
        let robot = self.held[&first].robot;
        for (mission_id, leg, original) in legs {
            if let Some(task) = self
                .missions
                .iter_mut()
                .find(|m| m.id() == mission_id)
                .and_then(|m| m.dag_mut().task_mut(leg))
            {
                task.retarget(node.clone());
            }
            let hold = self.held[&mission_id].clone();
            self.redirects.insert(
                mission_id,
                Redirect {
                    hold,
                    place: place.to_owned(),
                    original,
                },
            );
        }
        self.run_again(&missions);
        if let Some(order_id) = self.order_of_mission(mission).map(OrderId::from_uuid) {
            self.report_running_again(order_id);
        }
        tracing::info!(%mission, %robot, place, "held mission sent on elsewhere");
        Ok(robot)
    }

    /// The leg a held mission would be sent on with, and where it drove to: the
    /// one task left, when it is a drive. A pick or a drop still to come has no
    /// single leg to send elsewhere.
    fn redirect_leg(&self, mission: MissionId) -> Option<(TaskId, Option<String>)> {
        let open: Vec<&Task> = self
            .missions
            .iter()
            .find(|m| m.id() == mission)?
            .dag()
            .tasks()
            .iter()
            .filter(|t| t.state() != TaskState::Completed)
            .collect();
        match open.as_slice() {
            [leg] if leg.task_type() == NAVIGATE => {
                Some((leg.id(), leg.target().map(str::to_owned)))
            }
            _ => None,
        }
    }

    /// A redirected mission arrived: end its order as a settlement at the place
    /// it went to would.
    fn end_redirected(&mut self, mission_id: MissionId) {
        let Some(redirect) = self.redirects.remove(&mission_id) else {
            return;
        };
        let arrived = self
            .missions
            .iter()
            .find(|m| m.id() == mission_id)
            .and_then(|m| m.dag().tasks().last())
            .and_then(Task::target)
            .map(str::to_owned);
        let settlement = if arrived.is_some() && arrived == redirect.original {
            Settlement::Delivered
        } else {
            Settlement::Elsewhere {
                place: redirect.place.clone(),
            }
        };
        self.held.insert(mission_id, redirect.hold);
        if let Err(e) = self.settle_held(mission_id.as_uuid(), &settlement) {
            tracing::warn!(%mission_id, "redirected mission could not end its order: {e}");
        }
    }

    /// Settle a held mission the way a person found it. Delivered completes its
    /// order; otherwise the order ends as it would have when it was held.
    /// Returns where the payload is.
    ///
    /// # Errors
    /// [`HoldError::NotHeld`] for a mission not held.
    pub fn settle_held(
        &mut self,
        mission: Uuid,
        settlement: &Settlement,
    ) -> Result<PayloadPlace, HoldError> {
        let missions = self.hold_scope(MissionId::from_uuid(mission));
        let Some(order_id) = self.order_of_mission(mission).map(OrderId::from_uuid) else {
            return Err(HoldError::NotHeld);
        };
        if missions.is_empty() {
            return Err(HoldError::NotHeld);
        }
        let place = self.settled_place(missions[0], settlement);
        let delivered = *settlement == Settlement::Delivered;
        self.close_hold(&missions, order_id, place.clone(), delivered);
        tracing::info!(%order_id, ?place, "held order settled");
        Ok(place)
    }

    /// End the held `missions` of `order_id` with the payload at `place`.
    /// Delivered completes the order; otherwise it ends as it would have when
    /// it was held, and a withdrawn or overdue order ends as such.
    fn close_hold(
        &mut self,
        missions: &[MissionId],
        order_id: OrderId,
        place: PayloadPlace,
        delivered: bool,
    ) {
        let Hold {
            outcome,
            cause,
            robot,
            ..
        } = self.held[&missions[0]];
        for mission in missions {
            self.held.remove(mission);
        }
        let ending = Ending {
            reason: Some(if delivered {
                EndReason::SettledByPerson
            } else {
                cause
            }),
            place,
            equipment: None,
        };
        if !delivered {
            self.close_withdrawn_or_overdue(order_id, outcome, &ending);
        }
        self.endings.insert(order_id, ending);
        for &mission_id in missions {
            self.end_settled_mission(mission_id, delivered);
        }
        self.endings.remove(&order_id);
        // A person settled where the payload is: not on the robot. Not evidence
        // the robot is empty: a redirected robot arrives here with its load.
        self.remember_payload(robot, false, Some(order_id.as_uuid()), false);
    }

    /// The pick or drop `task` of a held mission whose robot is `robot`, as the
    /// hold cancelled it: the step a robot keeps while its handshake runs to
    /// its end. See ADR-085.
    fn held_handover_step(&self, robot: Uuid, task: Uuid) -> Option<(MissionId, &Task)> {
        let task_id = TaskId::from_uuid(task);
        self.missions.iter().find_map(|mission| {
            let step = mission.dag().task(task_id)?;
            let hold = self.held.get(&mission.id())?;
            (hold.robot == robot
                && step.state() == TaskState::Cancelled
                && crate::payload_hold::HANDOVER_STEPS.contains(&step.task_type()))
            .then_some((mission.id(), step))
        })
    }

    /// How long `robot` may keep reporting `task` after it was told to stop it
    /// before a person is called (sim ms). A held mission's pick or drop runs
    /// its handshake to the end first (ADR-085): the longest pass of the port's
    /// protocol, as many times as the port lets it start over, and the docking
    /// around it.
    fn stop_grace_ms(&self, robot: Uuid, task: Uuid) -> u64 {
        let Some((_, step)) = self.held_handover_step(robot, task) else {
            return ENDED_TASK_GRACE_MS;
        };
        let direction = if step.task_type() == "pick" {
            TransferDirection::Receive
        } else {
            TransferDirection::Deliver
        };
        step.target()
            .and_then(|place| {
                self.world
                    .as_ref()?
                    .equipment_step(place, direction)
                    .ok()
                    .flatten()
            })
            .and_then(|equipment| {
                let passes = u64::from(equipment.retries) + 1;
                equipment
                    .protocol
                    .map(|p| p.body.longest_pass_s() * passes * 1000)
            })
            .map_or(HANDSHAKE_STOP_FALLBACK_MS, |run| {
                run + HANDSHAKE_STOP_MARGIN_MS
            })
    }

    /// [`take_late_ending`](Self::take_late_ending) for a task event: a step
    /// finished, or a failed handshake with its report.
    fn take_late_event(&mut self, robot: Uuid, event: &RobotTaskEvent) -> bool {
        match event {
            RobotTaskEvent::TaskCompleted { task_id, .. } => {
                self.take_late_ending(robot, *task_id, None)
            }
            RobotTaskEvent::TaskFailed {
                task_id,
                handshake: Some(report),
                ..
            } => self.take_late_ending(robot, *task_id, Some(report)),
            _ => false,
        }
    }

    /// Take the ending `robot` reports for a pick or drop of a held mission it
    /// was told to stop and ran to the end of its handshake (ADR-085): the
    /// ending says where the payload is, which the hold did not know. A
    /// finished pick leaves it aboard and a finished drop at the destination;
    /// a failed handshake (`failure`) is judged by its report. The hold closes
    /// once the payload is known not to be aboard; otherwise the upstream
    /// hears the new place. Returns whether the ending was taken.
    fn take_late_ending(
        &mut self,
        robot: Uuid,
        task: Uuid,
        failure: Option<&HandshakeFailure>,
    ) -> bool {
        let Some((mission_id, (judgement, place))) =
            self.held_handover_step(robot, task).map(|(mission, step)| {
                let judged = match failure {
                    Some(report) => crate::payload_hold::judge_handshake(step, report, robot),
                    None if step.task_type() == "pick" => {
                        (PayloadJudgement::Present, PayloadPlace::OnRobot { robot })
                    }
                    None => (
                        PayloadJudgement::Absent,
                        PayloadPlace::Destination {
                            target: step.target().map(str::to_owned),
                        },
                    ),
                };
                (mission, judged)
            })
        else {
            return false;
        };
        // Done is done: a person who resumes the work goes on from the next
        // step rather than picking up again.
        if failure.is_none()
            && let Some(step) = self.find_task_mut(task)
        {
            step.reconcile_state(TaskState::Completed);
        }
        tracing::info!(%robot, %task, %mission_id, ?place, "a held mission's robot ended the step it was told to stop");
        if judgement == PayloadJudgement::Absent {
            if let Some(order_id) = self
                .order_of_mission(mission_id.as_uuid())
                .map(OrderId::from_uuid)
            {
                let missions = self.hold_scope(mission_id);
                self.close_hold(&missions, order_id, place, false);
            }
            return true;
        }
        self.relocate_hold(mission_id, judgement, place);
        true
    }

    /// Moves `mission_id`'s hold to a payload now known to be at `place`, and
    /// tells the upstream when that changes where it is.
    fn relocate_hold(
        &mut self,
        mission_id: MissionId,
        judgement: PayloadJudgement,
        place: PayloadPlace,
    ) {
        let Some(hold) = self.held.get_mut(&mission_id) else {
            return;
        };
        if hold.place == place {
            return;
        }
        hold.judgement = judgement;
        hold.place = place.clone();
        let cause = hold.cause;
        let order = self
            .orders
            .records()
            .iter()
            .find(|r| r.missions().contains(&mission_id))
            .map(|r| (r.order().id(), r.external_id().to_owned()));
        if let Some((order_id, external_id)) = order {
            self.report_held(&external_id, order_id, cause, place);
        }
    }

    /// Learns from a held robot's own load sensor that its payload is aboard
    /// where the hold did not know it: a pick or drop withdrawn before its
    /// handshake began, or a drop withdrawn on its way, leaves the payload on
    /// the robot, which the mission's progress cannot tell from inside the step.
    ///
    /// Only a robot on no task is read: one still on its step may be mid
    /// transfer, and its ending says more (see
    /// [`take_late_ending`](Self::take_late_ending)). Only "aboard" is taken: an
    /// empty reading does not close the hold, since a wrong one would end the
    /// order with its payload unaccounted for; a person settles that.
    fn learn_load_of_holds(&mut self, inputs: &[RobotInput]) {
        let aboard: Vec<(MissionId, Uuid)> = self
            .held
            .iter()
            .filter(|(_, hold)| hold.judgement == PayloadJudgement::Unknown)
            .filter_map(|(mission, hold)| {
                inputs
                    .iter()
                    .find(|i| {
                        i.robot_id == hold.robot
                            && !i.silent
                            && i.reported_task.is_none()
                            && i.reported_load == Some(true)
                    })
                    .map(|i| (*mission, i.robot_id))
            })
            .collect();
        for (mission, robot) in aboard {
            tracing::info!(%mission, %robot, "a held robot reports its payload aboard");
            self.relocate_hold(
                mission,
                PayloadJudgement::Present,
                PayloadPlace::OnRobot { robot },
            );
        }
    }

    /// Settle by hand an unfinished order the ledger kept but this fleet could
    /// not read, so it never drove it: delivered completes it, anything else
    /// fails it as [`HostEndReason::UnreadableRecord`], and the upstream is
    /// told. Returns where the payload is.
    ///
    /// # Errors
    /// [`HoldError::NotHeld`] when the core holds the order (it was read) or a
    /// person already settled it.
    pub fn settle_unreadable(
        &mut self,
        order_id: Uuid,
        external_id: &str,
        settlement: &Settlement,
    ) -> Result<PayloadPlace, HoldError> {
        if self
            .orders
            .records()
            .iter()
            .any(|r| r.order().id().as_uuid() == order_id)
            || !self.settled_unreadable.insert(order_id)
        {
            return Err(HoldError::NotHeld);
        }
        let place = match settlement {
            Settlement::Delivered => PayloadPlace::Destination { target: None },
            Settlement::ReturnedToOrigin => PayloadPlace::Origin { target: None },
            Settlement::Elsewhere { place } => PayloadPlace::Named {
                place: place.clone(),
            },
            Settlement::Unknown => PayloadPlace::Unknown,
        };
        let (state, reason) = if *settlement == Settlement::Delivered {
            (HostOrderState::Completed, HostEndReason::SettledByPerson)
        } else {
            (HostOrderState::Failed, HostEndReason::UnreadableRecord)
        };
        let mut report =
            OrderStatusReport::new(external_id, order_id, state, self.clock.sim_time_ms());
        report.detail = Some("settled by a person: the fleet could not read its record".into());
        report.end_reason = Some(reason);
        report.payload_location = Some(place.clone().into());
        self.send_report(&report);
        self.signal_unreadable();
        Ok(place)
    }

    /// Where a settlement puts the payload of `mission`.
    fn settled_place(&self, mission: MissionId, settlement: &Settlement) -> PayloadPlace {
        let (origin, destination) = self.end_targets(mission);
        match settlement {
            Settlement::Delivered => PayloadPlace::Destination {
                target: destination,
            },
            Settlement::ReturnedToOrigin => PayloadPlace::Origin { target: origin },
            Settlement::Elsewhere { place } => PayloadPlace::Named {
                place: place.clone(),
            },
            Settlement::Unknown => PayloadPlace::Unknown,
        }
    }

    /// End an order held after it was withdrawn or overdue, and tell the upstream.
    fn close_withdrawn_or_overdue(
        &mut self,
        order_id: OrderId,
        outcome: HeldOutcome,
        ending: &Ending,
    ) {
        let external_id = self
            .orders
            .records()
            .iter()
            .find(|r| r.order().id() == order_id)
            .map(|r| r.external_id().to_owned())
            .unwrap_or_default();
        match outcome {
            HeldOutcome::Cancelled { stage } if self.orders.cancel(order_id, stage).is_ok() => {
                let sim_time_ms = self.clock.sim_time_ms();
                let mission_uuids = self
                    .orders
                    .missions_of(order_id)
                    .iter()
                    .map(MissionId::as_uuid)
                    .collect();
                self.send_report(
                    &OrderStatusReport::cancelled(
                        &external_id,
                        order_id.as_uuid(),
                        stage.into(),
                        sim_time_ms,
                    )
                    .with_missions(mission_uuids)
                    .with_ending(
                        ending.reason.map(Into::into),
                        Some(ending.place.clone().into()),
                    ),
                );
            }
            HeldOutcome::DeadlineExceeded if self.orders.expire(order_id).is_ok() => {
                self.report_ended(
                    &external_id,
                    order_id,
                    HostOrderState::DeadlineExceeded,
                    Some("deadline exceeded".to_string()),
                    Some(ending.clone()),
                );
            }
            _ => {}
        }
    }

    /// End a settled mission: completed when delivered, failed otherwise.
    fn end_settled_mission(&mut self, mission_id: MissionId, delivered: bool) {
        let Some(i) = self.missions.iter().position(|m| m.id() == mission_id) else {
            return;
        };
        let open: Vec<TaskId> = self.missions[i]
            .dag()
            .tasks()
            .iter()
            .filter(|t| t.state() != TaskState::Completed)
            .map(Task::id)
            .collect();
        for task_id in open {
            if let Some(task) = self.missions[i].dag_mut().task_mut(task_id) {
                task.reconcile_state(TaskState::Cancelled);
            }
            self.failed_unstarted.remove(&task_id.as_uuid());
        }
        let ended = if delivered {
            self.missions[i].complete().is_ok()
        } else {
            self.missions[i].fail().is_ok()
        };
        if !ended {
            return;
        }
        let envelope = self.envelope();
        self.append(if delivered {
            ProbeEvent::MissionCompleted {
                envelope,
                mission_id: mission_id.to_string(),
            }
        } else {
            ProbeEvent::MissionFailed {
                envelope,
                mission_id: mission_id.to_string(),
                error: "settled by a person".to_string(),
            }
        });
        self.release_mission(mission_id, delivered);
    }

    /// Mark the held missions whose cause cleared — the robot is back, healthy
    /// and free — and resume them when the site accepts inference as evidence.
    /// Returns the robots resumed, whose breakers the caller clears.
    fn watch_holds(&mut self, inputs: &[RobotInput]) -> Vec<Uuid> {
        let cleared: Vec<(MissionId, bool)> = self
            .held
            .iter()
            .filter(|(_, hold)| hold.clears_by_itself())
            .map(|(mission, hold)| {
                let back = inputs.iter().any(|i| {
                    i.robot_id == hold.robot
                        && i.available
                        && !i.tripped
                        && i.reported_fault == RobotFaultState::None
                        && self.takes_work(i.robot_id)
                });
                (*mission, back)
            })
            .collect();
        let mut ready: Vec<Uuid> = Vec::new();
        for (mission, back) in cleared {
            if let Some(hold) = self.held.get_mut(&mission) {
                hold.resumable = back;
            }
            if back
                && self.site.min_grade >= EvidenceGrade::L3
                && let Ok(robot) = self.resume_held(mission.as_uuid())
            {
                ready.push(robot);
            }
        }
        ready
    }

    // ── Helpers ─────────────────────────────────────────────────────────────

    fn gather_task_views(&self) -> Vec<TaskView> {
        let mut views = Vec::new();
        for mission in &self.missions {
            if mission.state() != MissionState::Running || self.held.contains_key(&mission.id()) {
                continue;
            }
            let completed: HashSet<TaskId> = mission
                .dag()
                .tasks()
                .iter()
                .filter(|t| t.state() == TaskState::Completed)
                .map(Task::id)
                .collect();
            // The robot that takes a mission's first task is held to the rest of
            // it, so it must field everything the rest asks for: a robot that can
            // drive but not lift, given the drive to a pick, would hold the pick
            // no one else may take. The PIO modules its ports ask for count too.
            let rest: Vec<CapabilityId> = if self.mission_robot.contains_key(&mission.id()) {
                Vec::new()
            } else {
                mission
                    .dag()
                    .tasks()
                    .iter()
                    .filter(|t| t.state() == TaskState::Pending)
                    .flat_map(|t| t.required_capabilities().iter().cloned())
                    .chain(self.mission_pio(mission).into_iter().map(CapabilityId::new))
                    .chain(
                        self.mission_docks(mission)
                            .into_iter()
                            .map(CapabilityId::new),
                    )
                    .chain(self.mission_payload(mission).map(CapabilityId::new))
                    .collect()
            };
            for task_id in mission.dag().ready_tasks(&completed) {
                if let Some(task) = mission.dag().task(task_id)
                    && task.state() == TaskState::Pending
                {
                    let mut required = task.required_capabilities().to_vec();
                    for cap in &rest {
                        if !required.iter().any(|c| c.as_str() == cap.as_str()) {
                            required.push(cap.clone());
                        }
                    }
                    views.push(TaskView {
                        task_id: task.id().as_uuid(),
                        required_capabilities: required,
                    });
                }
            }
        }
        views
    }

    /// The PIO modules the pending picks and drops of `mission` ask for, against
    /// the world in force.
    fn mission_pio(&self, mission: &Mission) -> Vec<&'static str> {
        let Some(world) = self.world.as_ref() else {
            return Vec::new();
        };
        let mut pio = Vec::new();
        for task in mission.dag().tasks() {
            if task.state() != TaskState::Pending || !Self::hands_over(task) {
                continue;
            }
            if let Some(cap) = task
                .target()
                .and_then(|place| world.pio_capability_of(place))
                && !pio.contains(&cap)
            {
                pio.push(cap);
            }
        }
        pio
    }

    /// The payload `mission` carries, as the capability a robot needs to be
    /// given it, when its type is judged. See ADR-086.
    fn mission_payload(&self, mission: &Mission) -> Option<String> {
        self.payload_type_of(mission.id())
            .filter(|p| self.payload_facts.judged(p))
            .map(|p| payload_fit::capability(&p))
    }

    /// The judged payloads of the running missions, each as its capability and
    /// its type.
    fn wanted_payloads(&self) -> Vec<(String, String)> {
        let mut wanted: Vec<(String, String)> = Vec::new();
        for mission in &self.missions {
            if mission.state() != MissionState::Running {
                continue;
            }
            if let Some(payload) = self
                .payload_type_of(mission.id())
                .filter(|p| self.payload_facts.judged(p))
                && !wanted.iter().any(|(_, p)| *p == payload)
            {
                wanted.push((payload_fit::capability(&payload), payload));
            }
        }
        wanted
    }

    /// Whether `task` is a pick or a drop: the only work that hands a payload
    /// over at a port, and so the only work that goes into a dock. See ADR-094.
    fn hands_over(task: &Task) -> bool {
        [StepKind::Pick, StepKind::Drop]
            .map(StepKind::action_task_type)
            .contains(&Some(task.task_type()))
    }

    /// The docks `mission`'s pending picks and drops go into, each as the
    /// capability a robot needs to be given them: only a robot whose model can
    /// drive the dock takes the mission. See ADR-094.
    fn mission_docks(&self, mission: &Mission) -> Vec<String> {
        let Some(world) = self.world.as_ref() else {
            return Vec::new();
        };
        let mut docks: Vec<String> = Vec::new();
        for task in mission.dag().tasks() {
            if task.state() != TaskState::Pending || !Self::hands_over(task) {
                continue;
            }
            if let Some((contact, _)) = task.target().and_then(|place| world.dock_at(place)) {
                let cap = dock_fit::capability(contact);
                if !docks.contains(&cap) {
                    docks.push(cap);
                }
            }
        }
        docks
    }

    /// The docks of the running missions' pending picks and drops, by the
    /// capability that names each.
    fn wanted_docks(&self) -> Vec<(String, Dock)> {
        let Some(world) = self.world.as_ref() else {
            return Vec::new();
        };
        let mut docks: Vec<(String, Dock)> = Vec::new();
        for mission in &self.missions {
            if mission.state() != MissionState::Running {
                continue;
            }
            for task in mission.dag().tasks() {
                if task.state() != TaskState::Pending || !Self::hands_over(task) {
                    continue;
                }
                if let Some((contact, dock)) = task.target().and_then(|place| world.dock_at(place))
                {
                    let cap = dock_fit::capability(contact);
                    if !docks.iter().any(|(c, _)| *c == cap) {
                        docks.push((cap, dock));
                    }
                }
            }
        }
        docks
    }

    /// The docks `order`'s picks and drops go into. Only a pick or a drop goes
    /// into a dock; other work at a dock's port is done at its entry node, and an
    /// order without steps only drives. See ADR-094.
    fn order_docks(world: &WorldContext, order: &HostOrder) -> Vec<Dock> {
        order
            .steps
            .iter()
            .filter(|s| {
                matches!(
                    Self::host_step_kind(s.kind),
                    StepKind::Pick | StepKind::Drop
                )
            })
            .filter_map(|s| world.dock_at(&s.target).map(|(_, dock)| dock))
            .collect()
    }

    /// The payload type a transport order names, if it names one.
    fn transport_payload(order: &HostOrder) -> Option<&str> {
        match &order.intent {
            OrderIntent::Transport { payload_type, .. } if !payload_type.is_empty() => {
                Some(payload_type.as_str())
            }
            _ => None,
        }
    }

    /// Whether `robot` can drive every dock in `docks`. A robot that does not
    /// say how it drives is not judged: it refuses a dock it cannot drive when
    /// it takes the work.
    fn drives_docks<'a>(robot: &RobotInput, mut docks: impl Iterator<Item = &'a Dock>) -> bool {
        let drive = robot
            .handover
            .announce
            .as_ref()
            .and_then(|announce| announce.drive.as_ref());
        drive.is_none_or(|drive| docks.all(|dock| dock_fit::can_work(drive, dock)))
    }

    /// The mission a task belongs to, if any.
    fn mission_of_task(&self, task_uuid: Uuid) -> Option<MissionId> {
        let task_id = TaskId::from_uuid(task_uuid);
        self.missions
            .iter()
            .find(|m| m.dag().task(task_id).is_some())
            .map(Mission::id)
    }

    /// Whether a pinned task goes to its robot even while the fleet gives that
    /// robot no new work: its mission is under way, and work a robot holds goes
    /// on, or it is a software update, which is how a robot the fleet holds
    /// back for its software is put right.
    fn goes_on_regardless(&self, task_uuid: Uuid) -> bool {
        let Some(mission_id) = self.mission_of_task(task_uuid) else {
            return false;
        };
        let under_way = self
            .missions
            .iter()
            .find(|m| m.id() == mission_id)
            .is_some_and(Self::under_way);
        under_way
            || self
                .orders
                .records()
                .iter()
                .find(|r| r.missions().contains(&mission_id))
                .is_some_and(|r| {
                    matches!(r.order().spec().intent, OrderIntent::SoftwareUpdate { .. })
                })
    }

    /// The robot a task's mission is bound to, if that binding exists.
    fn pinned_robot(&self, task_uuid: Uuid) -> Option<Uuid> {
        let mission_id = self.mission_of_task(task_uuid)?;
        self.mission_robot.get(&mission_id).copied()
    }

    /// Resolve an order's pinned-robot name (a serial) to the session `Uuid` the
    /// allocator keys on. `None` if no connected robot carries that serial.
    ///
    /// An order names a robot by its stable master-data serial
    /// ([`RobotInput::serial_number`]), never by the ephemeral session id it
    /// cannot know — this is where the two meet.
    fn resolve_robot(serial: &str, inputs: &[RobotInput]) -> Option<Uuid> {
        inputs
            .iter()
            .find(|input| input.serial_number.as_deref() == Some(serial))
            .map(|input| input.robot_id)
    }

    /// Allocate tasks whose mission is already bound to a robot, honouring the
    /// binding. A bound robot that is busy, tripped, charging, or out of service
    /// simply waits — the task stays pending and is offered again next tick,
    /// which is what a transport wants (the payload is on that robot and nowhere
    /// else). A switched-off robot is the same case: the work waits for it to
    /// come back rather than going to a robot the order did not name.
    fn allocate_pinned(&self, tasks: &[TaskView], inputs: &[RobotInput]) -> Vec<Allocation> {
        let mut claimed: HashSet<Uuid> = HashSet::new();
        let mut allocations = Vec::new();
        for view in tasks {
            let Some(robot_id) = self.pinned_robot(view.task_id) else {
                continue;
            };
            if !self.takes_work(robot_id) && !self.goes_on_regardless(view.task_id) {
                continue;
            }
            let free = inputs.iter().any(|input| {
                input.robot_id == robot_id
                    && input.available
                    && !input.tripped
                    && self.robot_in_service(input)
            }) && !self.charge_assignments.contains_key(&robot_id)
                && claimed.insert(robot_id);
            if free {
                allocations.push(Allocation {
                    task_id: view.task_id,
                    robot_id,
                });
            }
        }
        allocations
    }

    /// Re-arms the traffic edge of a Pause or Resume the robot did not take, so
    /// the next tick's same verdict sends it again.
    ///
    /// Both go out once, on the edge where the verdict changes. A lost Pause would
    /// leave the robot driving into a zone the fleet believes it is holding it out
    /// of; a lost Resume would leave it held after the zone was granted, with no
    /// edge left to send another. A Resume lost after the robot's route ended is
    /// a release and goes out again as one. Other interrupts are not traffic's: an
    /// ended task the robot keeps reporting is cancelled again by the reconnect
    /// check.
    pub fn interrupt_undelivered(&mut self, robot_id: Uuid, interrupt: &Interrupt) {
        match interrupt {
            Interrupt::Pause => {
                self.paused.remove(&robot_id);
            }
            Interrupt::Resume if self.routes.contains_key(&robot_id) => {
                self.paused.insert(robot_id);
            }
            Interrupt::Resume => {
                self.released.insert(robot_id);
            }
            _ => {}
        }
    }

    /// Resumes the robots whose route ended while traffic held them, except
    /// those this tick's traffic holds again.
    fn release_ended_pauses(&mut self) -> Vec<InterruptIntent> {
        std::mem::take(&mut self.released)
            .into_iter()
            .filter(|robot| !self.paused.contains(robot))
            .map(|robot_id| InterruptIntent {
                robot_id,
                interrupt: Interrupt::Resume,
            })
            .collect()
    }

    /// Drops a robot's route as its `task` ends, unless the robot is bound to
    /// other work now: then the route is that work's, and the report is a late
    /// copy of an earlier ending (MQTT delivers at least once).
    fn end_route(&mut self, robot_id: Uuid, task: Uuid) {
        if self
            .task_robot
            .iter()
            .any(|(other, robot)| *robot == robot_id && *other != task)
        {
            return;
        }
        self.clear_route(robot_id);
    }

    /// Store `route` as the one `robot_id` drives for `task`, given to it where
    /// it stands at `from`.
    fn take_route(&mut self, robot_id: Uuid, task: Uuid, route: Vec<String>, from: (f64, f64)) {
        self.routes.insert(robot_id, route);
        self.route_heads.insert(
            robot_id,
            RouteHead {
                task,
                from: [from.0, from.1],
                past_first: false,
            },
        );
    }

    /// How far along its route `input`'s robot is, as far as the fleet can
    /// tell; `None` for a robot with no route.
    ///
    /// The robot's word counts where it gives it for the route's own task.
    /// Otherwise its position shows it past the route's first node once it
    /// stands at that node or off the straight way there, and that is kept for
    /// the route. A route stored without its start, as no planned one is, is
    /// read from the position alone.
    fn route_progress(&mut self, input: &RobotInput) -> Option<RouteProgress> {
        let route = self.routes.get(&input.robot_id)?;
        let Some(head) = self.route_heads.get_mut(&input.robot_id) else {
            return Some(RouteProgress::Unsaid { approaching: false });
        };
        if let Some(next) = input.route_next
            && input.reported_executing == Some(head.task)
        {
            return Some(RouteProgress::Next(next));
        }
        if !head.past_first {
            let (x, y) = input.position;
            let world = self.world.as_ref();
            let first = route.first().and_then(|id| world?.graph.get_node(id));
            head.past_first = match (world, first) {
                (Some(world), Some(node)) => {
                    let to = [node.position.x, node.position.y];
                    let straight = LinkShape {
                        points: vec![head.from, to],
                        length: distance(&head.from, &to),
                    };
                    world.reached(&node.id, x, y) || straight.distance_to(x, y) > APPROACH_SLACK_M
                }
                _ => true,
            };
        }
        Some(RouteProgress::Unsaid {
            approaching: !head.past_first,
        })
    }

    /// Drop a robot's stored route and traffic-gating state when its task resolves.
    fn clear_route(&mut self, robot_id: Uuid) {
        self.routes.remove(&robot_id);
        self.route_heads.remove(&robot_id);
        if self.paused.remove(&robot_id) {
            self.released.insert(robot_id);
        }
        self.last_grant.remove(&robot_id);
    }

    /// Whether the site has this robot in service. See ADR-068.
    ///
    /// Robots are the one override kind with no design layer: `enabled` for a
    /// robot is the override or nothing, and nothing means available. The name
    /// is the **serial** — the stable site name an order pins by
    /// ([`RobotInput::serial_number`]), not the ephemeral session id; the serial
    /// is the only name the two sides share. A robot that connected without one
    /// therefore cannot be switched off: there is no name to switch.
    ///
    /// Switching a robot off does **not** interrupt what it is carrying. It stops
    /// being given *new* work, the same shape as upstream, where an override
    /// cannot recall an order already published.
    fn robot_in_service(&self, input: &RobotInput) -> bool {
        !self.off_graph.contains(&input.robot_id)
            && !self.stranded.contains(&input.robot_id)
            && input
                .serial_number
                .as_deref()
                .is_none_or(|serial| self.overrides.robot_available(serial))
    }

    fn gather_robot_views(&self, inputs: &[RobotInput]) -> Vec<RobotView> {
        self.robot_views(inputs, false)
    }

    /// The robots work can go to, as [`gather_robot_views`](Self::gather_robot_views)
    /// gathers them, and with `waiting` also those on their way to a wait node,
    /// which can be called back for it (ADR-095).
    fn robot_views(&self, inputs: &[RobotInput], waiting: bool) -> Vec<RobotView> {
        // A held mission's robot may carry its payload: no other work. A robot
        // a finished order left carrying takes only work pinned to it.
        let mut locked = self.held_robots();
        locked.extend(self.laden.iter().copied());
        let docks = self.wanted_docks();
        let payloads = self.wanted_payloads();
        inputs
            .iter()
            // Exclude tripped robots, any robot in a fleet-managed charge cycle
            // (it is reserved for charging, not operator work), and any the site
            // has taken out of service (ADR-068).
            .filter(|input| {
                !input.tripped
                    && !self.charge_assignments.contains_key(&input.robot_id)
                    && !self.park_moves.contains_key(&input.robot_id)
                    && (waiting || !self.wait_moves.contains_key(&input.robot_id))
                    && !locked.contains(&input.robot_id)
                    && self.robot_in_service(input)
                    && self.takes_work(input.robot_id)
            })
            .map(|input| {
                let mut capabilities = self.usable_capabilities(input);
                for (cap, dock) in &docks {
                    if Self::drives_docks(input, std::iter::once(dock)) {
                        capabilities.add(cap.clone());
                    }
                }
                for (cap, payload) in &payloads {
                    if self
                        .payload_facts
                        .carries(input.serial_number.as_deref(), payload)
                    {
                        capabilities.add(cap.clone());
                    }
                }
                RobotView {
                    robot_id: input.robot_id,
                    capabilities,
                    available: input.available,
                }
            })
            .collect()
    }

    fn apply_robot_event(&mut self, event: &RobotTaskEvent) {
        let robot_uuid = event.robot_id();
        // Synthetic charge tasks belong to the energy state machine, not the
        // mission DAG — absorb their events there so they never surface as
        // mission task events.
        if self.is_charge_task(robot_uuid, event.task_id()) {
            self.apply_charge_event(event);
            return;
        }
        // A park move before a swap, or a move to a wait node, ends when the
        // robot arrives or gives up; a robot that gives up a park move is judged
        // off the graph after the swap, one that gives up a wait move is sent
        // again from where it stands.
        let own = |moves: &HashMap<Uuid, ParkMove>| {
            moves
                .get(&robot_uuid)
                .is_some_and(|park| park.task == event.task_id())
        };
        let (park, wait) = (own(&self.park_moves), own(&self.wait_moves));
        if park || wait {
            if matches!(
                event,
                RobotTaskEvent::TaskCompleted { .. } | RobotTaskEvent::TaskFailed { .. }
            ) {
                if park {
                    self.park_moves.remove(&robot_uuid);
                } else {
                    self.wait_moves.remove(&robot_uuid);
                }
                self.clear_route(robot_uuid);
            }
            return;
        }
        let robot_id = robot_uuid.to_string();
        match event {
            RobotTaskEvent::TaskStarted { task_id, .. } => {
                if let Some(task) = self.find_task_mut(*task_id) {
                    let _ = task.start();
                }
                let envelope = self.envelope();
                self.append(ProbeEvent::TaskStarted {
                    envelope,
                    task_id: task_id.to_string(),
                    robot_id,
                });
            }
            RobotTaskEvent::TaskCompleted { task_id, .. } => {
                if let Some(task) = self.find_task_mut(*task_id) {
                    let _ = task.complete();
                }
                self.task_robot.remove(task_id);
                self.end_route(robot_uuid, *task_id);
                let envelope = self.envelope();
                self.append(ProbeEvent::TaskCompleted {
                    envelope,
                    task_id: task_id.to_string(),
                    robot_id,
                });
            }
            RobotTaskEvent::TaskFailed { task_id, error, .. } => {
                if let Some(task) = self.find_task_mut(*task_id) {
                    let _ = task.fail();
                }
                self.task_robot.remove(task_id);
                self.end_route(robot_uuid, *task_id);
                let envelope = self.envelope();
                self.append(ProbeEvent::TaskFailed {
                    envelope,
                    task_id: task_id.to_string(),
                    robot_id,
                    error: error.clone(),
                });
            }
            // Progress and any future event kind (`RobotTaskEvent` is
            // `#[non_exhaustive]`, see ADR-019) do not move mission state.
            _ => {}
        }
    }

    /// The dispatch of a pending task, typed against the world in force: its
    /// target bound to a node or a port, and a pick or drop at an equipment port
    /// carrying the work there. A drive to a contact node carries the work that
    /// waits there too, so the robot knows before it arrives whether to stop at
    /// the entry node for the handshake (ADR-094). `Some(Err)` for a task at a
    /// port whose protocol body the world lacks, and for the drive to it: a drive
    /// that carried no step would read as work without a handshake and go into
    /// the dock.
    fn pending_task_spec(&self, task_uuid: Uuid) -> Option<Result<TaskSpec, Unworkable>> {
        let task_id = TaskId::from_uuid(task_uuid);
        for mission in &self.missions {
            if let Some(task) = mission.dag().task(task_id) {
                // Carry the mission grouping and verbatim source on the dispatch
                // (ADR-052): a conduit robot receives which mission its task
                // serves and the original mission JSON — fidelity a flat VDA5050
                // Order drops. The task itself holds neither (the mission owns
                // the DAG); its dependencies it already carries via `to_task_spec`.
                return (task.state() == TaskState::Pending).then(|| {
                    let mut spec = task
                        .to_task_spec(|place| {
                            self.world.as_ref().map_or_else(
                                || TaskBinding::node(place),
                                |world| world.binding_of(place),
                            )
                        })
                        .with_mission(mission.id().as_uuid());
                    let source = &mission.spec().source;
                    if !source.is_null() {
                        spec = spec.with_mission_source(source.clone());
                    }
                    // Tag the dispatch with the upstream order it serves (ADR-052):
                    // VDA5050 collapses the order wrapper, a conduit dispatch carries it.
                    if let Some(external_id) = self.orders.external_id_for_mission(mission.id()) {
                        spec = spec.with_external_id(external_id);
                    }
                    let direction = match task.task_type() {
                        t if Some(t) == StepKind::Pick.action_task_type() => {
                            Some(TransferDirection::Receive)
                        }
                        t if Some(t) == StepKind::Drop.action_task_type() => {
                            Some(TransferDirection::Deliver)
                        }
                        _ => None,
                    };
                    if let (Some(direction), Some(place), Some(world)) =
                        (direction, task.target(), self.world.as_ref())
                        && let Some(step) = world.equipment_step(place, direction)?
                    {
                        spec = spec.with_equipment(step);
                    }
                    if task.task_type() == NAVIGATE
                        && let (Some(node), Some(world)) = (task.target(), self.world.as_ref())
                    {
                        match Self::work_ahead(mission, task_id, node, world)? {
                            Some(step) => spec = spec.with_equipment(step),
                            // No pick or drop at a dock's stand: what is done there,
                            // such as a work instruction, is done outside, at the
                            // entry node. See ADR-094.
                            None => {
                                if let Some(entry) = world.dock_entry(node) {
                                    spec.target = Some(TaskBinding::node(entry));
                                }
                            }
                        }
                    }
                    // The layout the dispatch is planned on, also for a task that
                    // does not drive: a robot with another switched on refuses it.
                    // See ADR-087.
                    spec.layout = self.layout_ref();
                    Ok(spec)
                });
            }
        }
        None
    }

    /// The work at an equipment port that the drive `nav` to `node` leads to: the
    /// pick or drop done at that stand, before the next drive, that works a port
    /// whose contact node is `node`. Other work at the stand ahead of it, such as a
    /// work instruction, does not part the drive from it: without the block the
    /// robot would drive on into the dock with no handshake. `Ok(None)` when the
    /// drive leads to no such work.
    ///
    /// # Errors
    /// As [`WorldContext::equipment_step`].
    fn work_ahead(
        mission: &Mission,
        nav: TaskId,
        node: &str,
        world: &WorldContext,
    ) -> Result<Option<EquipmentStep>, Unworkable> {
        let mut at_stand = vec![nav];
        let mut seen = 0;
        while seen < at_stand.len() {
            let done = at_stand[seen];
            seen += 1;
            for next in mission.dag().tasks() {
                if !next.dependencies().contains(&done) || next.task_type() == NAVIGATE {
                    continue;
                }
                let direction = match next.task_type() {
                    t if Some(t) == StepKind::Pick.action_task_type() => TransferDirection::Receive,
                    t if Some(t) == StepKind::Drop.action_task_type() => TransferDirection::Deliver,
                    _ => {
                        if !at_stand.contains(&next.id()) {
                            at_stand.push(next.id());
                        }
                        continue;
                    }
                };
                let Some(place) = next.target() else {
                    continue;
                };
                if let Some(step) = world.equipment_step(place, direction)?
                    && step.contact_node == node
                {
                    return Ok(Some(step));
                }
            }
        }
        Ok(None)
    }

    /// Whether `event` is a robot's failure report on an earlier try of a task
    /// that has gone out again since: that try is over, and a late copy of its
    /// report (MQTT delivers at least once) says nothing of the one now under
    /// way. A report that gives no attempt is taken: a robot that does not number
    /// its tries cannot be told apart.
    fn is_stale_failure(&self, event: &RobotTaskEvent) -> bool {
        let RobotTaskEvent::TaskFailed {
            task_id, attempt, ..
        } = event
        else {
            return false;
        };
        let current = self
            .missions
            .iter()
            .flat_map(|m| m.dag().tasks())
            .find(|t| t.id().as_uuid() == *task_id)
            .map(Task::attempt);
        let stale = *attempt != 0 && current.is_some_and(|now| *attempt < now);
        if stale {
            tracing::info!(
                task = %task_id,
                attempt,
                "a failure report of an earlier try is left: the task went out again since"
            );
        }
        stale
    }

    /// Whether `event` is a robot's answer to a cancel of work the fleet no
    /// longer runs: the task already ended here (cancelled with its mission,
    /// settled, or retired), so the robot stopping it is not a failure. A task
    /// still running that a robot ends as cancelled on its own is.
    fn is_cancel_answer(&self, event: &RobotTaskEvent) -> bool {
        let RobotTaskEvent::TaskFailed { task_id, error, .. } = event else {
            return false;
        };
        if error != probe_fleet_interface::CANCELLED {
            return false;
        }
        let id = TaskId::from_uuid(*task_id);
        match self.missions.iter().find_map(|m| m.dag().task(id)) {
            Some(task) => task.state().is_terminal(),
            None => self.ended_tasks.1.contains(task_id),
        }
    }

    /// Notes that `robot_id` refused the dispatch of `task_uuid`, giving
    /// `reason`. The work stays as it was, its order open: it is offered again
    /// once the wait is over, the wait doubling with each refusal, and a robot
    /// that keeps refusing raises [`DISPATCH_REFUSED_CODE`]. A robot refuses
    /// what it cannot run as sent, so sending again at once only repeats the
    /// refusal.
    pub fn refuse_dispatch(&mut self, task_uuid: Uuid, robot_id: Uuid, reason: &str) {
        let now = self.clock.sim_time_ms();
        let refusal = match self.refusals.get(&task_uuid) {
            Some(r) if r.robot == robot_id => Refusal {
                reason: reason.to_owned(),
                wait_ms: (r.wait_ms * 2).min(REFUSAL_RETRY_MAX_MS),
                ..r.clone()
            },
            _ => {
                tracing::warn!(robot = %robot_id, task = %task_uuid, %reason, "the robot refused the dispatch; offered again later");
                Refusal {
                    robot: robot_id,
                    reason: reason.to_owned(),
                    since_ms: now,
                    wait_ms: REFUSAL_RETRY_FIRST_MS,
                    next_ms: 0,
                }
            }
        };
        let next_ms = now + refusal.wait_ms;
        self.refusals
            .insert(task_uuid, Refusal { next_ms, ..refusal });
    }

    /// Holds back this tick's dispatches of work a robot refused until its
    /// wait is over, and keeps [`DISPATCH_REFUSED_CODE`]. A refusal is forgotten
    /// once its work is no longer offered to that robot: it went out, ended, or
    /// went to another robot.
    fn pace_refused(&mut self, dispatches: &mut Vec<DispatchIntent>) {
        let now = self.clock.sim_time_ms();
        let offered: HashMap<Uuid, Uuid> = dispatches
            .iter()
            .map(|d| (d.task_uuid, d.robot_id))
            .collect();
        self.refusals
            .retain(|task, r| offered.get(task) == Some(&r.robot));
        dispatches.retain(|d| {
            self.refusals
                .get(&d.task_uuid)
                .is_none_or(|r| now >= r.next_ms)
        });

        let mut refusing: BTreeMap<Uuid, (Uuid, String)> = BTreeMap::new();
        for (task, r) in &self.refusals {
            if now.saturating_sub(r.since_ms) >= REFUSAL_ALARM_AFTER_MS {
                refusing.insert(r.robot, (*task, r.reason.clone()));
            }
        }
        let cleared: Vec<Uuid> = self
            .refusing
            .iter()
            .filter(|robot| !refusing.contains_key(robot))
            .copied()
            .collect();
        for robot in cleared {
            if let Some(t) = self.alarms.clear(
                &AlarmCode::new(DISPATCH_REFUSED_CODE),
                &robot.to_string(),
                now,
            ) {
                self.emit_alarm_transition(t);
            }
        }
        for (robot, (task, reason)) in &refusing {
            let raised = self.alarms.raise(
                Alarm::new(
                    DISPATCH_REFUSED_CODE,
                    AlarmGrade::Warning,
                    "the robot keeps refusing work sent to it — the work waits and its \
                     order stays open until the robot takes it or a person ends the order",
                    robot.to_string(),
                    now,
                )
                .with_origin(AlarmOrigin::Control)
                .with_params(alarm_params([
                    ("task", task.to_string()),
                    ("reason", reason.clone()),
                ])),
            );
            if let Some(t) = raised {
                self.emit_alarm_transition(t);
            }
        }
        self.refusing = refusing.into_keys().collect();
    }

    fn find_task_mut(&mut self, task_uuid: Uuid) -> Option<&mut Task> {
        let task_id = TaskId::from_uuid(task_uuid);
        for mission in &mut self.missions {
            if mission.dag().task(task_id).is_some() {
                return mission.dag_mut().task_mut(task_id);
            }
        }
        None
    }

    fn envelope(&self) -> EventEnvelope {
        EventEnvelope::new(SimTime::from_ms(self.clock.sim_time_ms()), PRODUCER)
    }

    fn append(&mut self, event: ProbeEvent) {
        // EventLog only rejects out-of-order sim times; the fleet emits
        // monotonically per tick, so this cannot fail in practice.
        let _ = self.event_log.append(event);
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use probe_fleet_interface::{Capabilities, capability};
    use probe_host_interface::{
        HostCancelKind, HostEndReason, HostPayloadLocation, HostRejectionReason, HostSystem,
    };
    use probe_router_astar::AstarRouter;
    use probe_scheduler_greedy::GreedyScheduler;
    use probe_traffic_basic::BasicTrafficManager;
    use probe_world::{Polygon, Pose, RouteLink, RouteNode, Zone};

    use crate::mission::{Mission, MissionSpec};
    use crate::task::{Task, TaskDag};

    fn node(id: &str, x: f64, y: f64) -> RouteNode {
        RouteNode {
            enabled: true,
            id: id.to_string(),
            label: None,
            position: Pose::new(x, y, 0.0),
            constraints: vec![],
            service_point: false,
            arrival_radius: None,
        }
    }

    fn link(id: &str, from: &str, to: &str) -> RouteLink {
        RouteLink {
            trajectory: None,
            enabled: true,
            id: id.to_string(),
            from: from.to_string(),
            to: to.to_string(),
            speed_limit: None,
            cost: None,
            drive: None,
        }
    }

    /// A two-way corridor = two one-way links (ADR-072).
    fn two_way(id: &str, a: &str, b: &str) -> [RouteLink; 2] {
        [link(id, a, b), link(&format!("{id}~r"), b, a)]
    }

    fn square_zone(id: &str, x0: f64, x1: f64) -> Zone {
        Zone {
            enabled: true,
            id: id.to_string(),
            label: None,
            polygon: Polygon::new(vec![[x0, -5.0], [x1, -5.0], [x1, 5.0], [x0, 5.0]]),
            tags: vec![],
            rules_ref: None,
            work_instruction_ref: None,
        }
    }

    // ── Effective `enabled` (ADR-068) ───────────────────────────────────────
    //
    // The world IR carries the design values (editor → promotion) and the
    // fleet map lays overrides on top. **Effective = the override if there is
    // one, else the design value** — the tests below check that one sentence
    // on the graph, the zones and the ports.

    /// A disabled node leaves the route graph, and **so do the links that touch it**.
    /// Left in, A* would plan through the node that was closed.
    #[test]
    fn a_disabled_node_leaves_the_graph_with_its_links() {
        let mut middle = node("N2", 1.0, 0.0);
        middle.enabled = false;
        let graph = RouteGraph::from_nodes_and_links(
            vec![node("N1", 0.0, 0.0), middle, node("N3", 2.0, 0.0)],
            &[link("L1", "N1", "N2"), link("L2", "N2", "N3")],
        );
        let world = WorldContext::new(graph, vec![]);
        assert!(
            world.graph.get_node("N2").is_none(),
            "the closed node is gone"
        );
        assert!(
            world.graph.shortest_path("N1", "N3").is_err(),
            "and nothing routes through it"
        );
    }

    /// Only a disabled link leaves — both end nodes stay (the way is closed, not
    /// torn down).
    #[test]
    fn a_disabled_link_closes_the_way_but_keeps_its_nodes() {
        let mut cut = link("L1", "N1", "N2");
        cut.enabled = false;
        let graph = RouteGraph::from_nodes_and_links(
            vec![node("N1", 0.0, 0.0), node("N2", 1.0, 0.0)],
            &[cut],
        );
        let world = WorldContext::new(graph, vec![]);
        assert!(world.graph.get_node("N1").is_some());
        assert!(world.graph.get_node("N2").is_some());
        assert!(world.graph.shortest_path("N1", "N2").is_err(), "no traffic");
    }

    /// The live layer overrides the design **both ways** — it is not switch-off only.
    #[test]
    fn the_live_layer_overrides_the_design_both_ways() {
        let mut closed_by_design = link("L1", "N1", "N2");
        closed_by_design.enabled = false;
        let graph = RouteGraph::from_nodes_and_links(
            vec![
                node("N1", 0.0, 0.0),
                node("N2", 1.0, 0.0),
                node("N3", 2.0, 0.0),
            ],
            &[closed_by_design, link("L2", "N2", "N3")],
        );
        let mut world = WorldContext::new(graph, vec![]);
        assert!(
            world.graph.shortest_path("N1", "N2").is_err(),
            "design says closed"
        );

        // The site reopens it.
        world.set_overrides(Overrides::from_wire([("link", "L1", true)]));
        assert!(
            world.graph.shortest_path("N1", "N3").is_ok(),
            "the live layer reopened it"
        );

        // Then it switches something else off — a whole-snapshot swap, so the
        // earlier reopening is gone.
        world.set_overrides(Overrides::from_wire([("link", "L2", false)]));
        assert!(
            world.graph.shortest_path("N1", "N2").is_err(),
            "a whole-snapshot swap drops the previous override"
        );
    }

    /// A disabled zone **keeps its area and loses its rules**, so it drops out of
    /// zone lookup.
    #[test]
    fn a_disabled_zone_keeps_its_area_and_loses_its_rules() {
        let mut off = square_zone("Z-off", 0.0, 10.0);
        off.enabled = false;
        let world = WorldContext::new(RouteGraph::default(), vec![off]);
        assert!(world.zones_of(1.0, 1.0).is_empty(), "no rule applies there");
    }

    /// One equipment placement; these tests look only at `enabled`.
    fn equipment(id: &str) -> probe_world::Equipment {
        probe_world::Equipment {
            enabled: true,
            id: id.to_string(),
            equipment_id: None,
            label: None,
            equipment_type: "conveyor".to_string(),
            pose: Pose::new(0.0, 0.0, 0.0),
            properties: serde_json::Value::Null,
        }
    }

    /// A placement out of service **takes all of its ports with it**, even when
    /// the port itself is on.
    #[test]
    fn a_placement_out_of_service_takes_its_ports_with_it() {
        let graph = RouteGraph::from_nodes_and_links(vec![node("N1", 0.0, 0.0)], &[]);
        let port = probe_world::Port {
            enabled: true,
            id: "P1".to_string(),
            label: None,
            node_id: "N1".to_string(),
            level: None,
            direction: probe_world::PortDirection::default(),
            equip_id: Some("EQ1".to_string()),
            direct_comm: None,
            comm_id: None,
            workspace: None,
            contact_offset: None,
        };
        let mut placement = equipment("EQ1");
        placement.enabled = false;
        let world = WorldContext::with_ports_and_equipment(graph, vec![], &[port], &[placement]);
        // An order naming the port no longer knows it: `node_of` returns the name unchanged.
        assert_eq!(world.node_of("P1"), "P1", "the port resolves to nothing");
    }

    /// A port whose contact node is off cannot be used: there is nowhere to stand.
    #[test]
    fn a_port_whose_contact_node_is_closed_is_unusable() {
        let mut stand = node("N1", 0.0, 0.0);
        stand.enabled = false;
        let graph = RouteGraph::from_nodes_and_links(vec![stand], &[]);
        let port = probe_world::Port {
            enabled: true,
            id: "P1".to_string(),
            label: None,
            node_id: "N1".to_string(),
            level: None,
            direction: probe_world::PortDirection::default(),
            equip_id: None,
            direct_comm: None,
            comm_id: None,
            workspace: None,
            contact_offset: None,
        };
        let world = WorldContext::with_ports(graph, vec![], &[port]);
        assert_eq!(world.node_of("P1"), "P1", "nowhere to stand, so no port");
    }

    /// A line A(0)—M(10)—B(20) with one zone per node, so a hop A→M→B crosses
    /// ZA → ZM → ZB.
    fn line_world() -> (RouteGraph, Vec<Zone>) {
        let nodes = vec![
            node("A", 0.0, 0.0),
            node("M", 10.0, 0.0),
            node("B", 20.0, 0.0),
        ];
        let graph = RouteGraph::from_nodes_and_links(
            nodes,
            &[two_way("AM", "A", "M"), two_way("MB", "M", "B")].concat(),
        );
        let zones = vec![
            square_zone("ZA", -5.0, 5.0),
            square_zone("ZM", 5.0, 15.0),
            square_zone("ZB", 15.0, 25.0),
        ];
        (graph, zones)
    }

    fn nav_caps() -> Capabilities {
        let mut c = Capabilities::new();
        c.add(capability::NAVIGATION);
        c
    }

    fn core_with_world() -> FleetCore {
        let (graph, zones) = line_world();
        FleetCore::new(
            Box::new(GreedyScheduler::new()),
            Box::new(AstarRouter::new(graph.clone())),
            Box::new(BasicTrafficManager::new()),
        )
        .with_world(graph, zones)
    }

    fn nav_mission_to(target: &str) -> (Mission, Uuid) {
        let task = Task::new("navigate")
            .with_capability(capability::NAVIGATION)
            .with_target(target);
        let task_uuid = task.id().as_uuid();
        let dag = TaskDag::new(vec![task]).unwrap();
        (Mission::new(MissionSpec::new("m"), dag), task_uuid)
    }

    fn input(robot_id: Uuid, x: f64, y: f64, available: bool) -> RobotInput {
        RobotInput {
            robot_id,
            serial_number: None,
            capabilities: nav_caps(),
            available,
            silent: false,
            tripped: false,
            battery: 1.0,
            position: (x, y),
            localized: true,
            paused: false,
            task_events: Vec::new(),
            reported_task: None,
            reported_executing: None,
            route_next: None,
            theta: 0.0,
            run_state: RobotRunState::Idle,
            reported_mission: None,
            reported_completed: Vec::new(),
            reported_alarms: Vec::new(),
            reported_fault: RobotFaultState::None,
            reported_load: None,
            longer_side_m: None,
            handover: HandoverInput::default(),
        }
    }

    fn event_names(core: &FleetCore) -> Vec<&'static str> {
        core.event_log()
            .events()
            .iter()
            .map(ProbeEvent::type_name)
            .collect()
    }

    /// A robot's alarm keeps the class the robot gave it on its way to the panel,
    /// and one the robot leaves unsaid is filed under `other`.
    #[test]
    fn a_reported_alarm_keeps_its_category() {
        use probe_fleet_interface::ReportedAlarm;
        let reported = |category| ReportedAlarm {
            code: "BMS_OVER_TEMPERATURE".into(),
            grade: WireAlarmGrade::Emergency,
            message: "pack too hot".into(),
            recovery: WireAlarmRecovery::Manual,
            blocks_work: None,
            category,
        };
        let sensor = to_domain_alarm("r1", &reported(Some(WireAlarmCategory::SafetySensor)), 0);
        assert_eq!(sensor.category.as_deref(), Some("safety_sensor"));
        assert_eq!(
            crate::wire::AlarmLive::from_alarm(&sensor)
                .category
                .as_deref(),
            Some("safety_sensor")
        );
        let unsaid = to_domain_alarm("r1", &reported(None), 0);
        assert_eq!(unsaid.category.as_deref(), Some("other"));
    }

    #[test]
    fn state_mismatch_raises_and_clears_a_control_alarm() {
        use probe_fleet_interface::ReportedAlarm;
        let estop = || ReportedAlarm {
            code: "estop_activated".into(),
            grade: WireAlarmGrade::Emergency,
            message: "E-stop".into(),
            recovery: WireAlarmRecovery::Manual,
            blocks_work: None,
            category: None,
        };
        let mut core = core_with_world();
        let robot = Uuid::new_v4();

        // A report that breaks the invariant (ADR-055): an active alarm, but the
        // robot reads healthy (fault = None) — healthy, yet an e-stop alarm.
        let mut inconsistent = input(robot, 0.0, 0.0, true);
        inconsistent.reported_alarms = vec![estop()];
        inconsistent.reported_fault = RobotFaultState::None;
        core.begin_tick(&[inconsistent]);

        assert!(
            core.active_alarms()
                .any(|a| a.code.as_str() == MISMATCH_CODE
                    && a.origin == AlarmOrigin::Control
                    && a.source == robot.to_string()),
            "a Control-origin mismatch alarm stands for the robot"
        );
        assert!(
            core.event_log().events().iter().any(|e| matches!(e,
                ProbeEvent::AlarmRaised { alarm_code, origin, .. }
                    if alarm_code == MISMATCH_CODE && origin == "Control")),
            "the AlarmRaised event carries origin = Control"
        );

        // A self-consistent later report (alarm AND fault together) retires it.
        let mut consistent = input(robot, 0.0, 0.0, true);
        consistent.reported_alarms = vec![estop()];
        consistent.reported_fault = RobotFaultState::EmergencyStop;
        core.begin_tick(&[consistent]);
        assert!(
            !core
                .active_alarms()
                .any(|a| a.code.as_str() == MISMATCH_CODE),
            "the mismatch clears once the report agrees with itself"
        );

        // An alarm below a stop leaves the robot running, so no fault agrees with it.
        let mut paused = input(robot, 0.0, 0.0, true);
        paused.reported_alarms = vec![ReportedAlarm {
            code: "LOCALIZATION_LOST".into(),
            grade: WireAlarmGrade::Danger,
            ..estop()
        }];
        paused.reported_fault = RobotFaultState::None;
        core.begin_tick(&[paused]);
        assert!(
            !core
                .active_alarms()
                .any(|a| a.code.as_str() == MISMATCH_CODE),
            "a pausing alarm with no fault is consistent"
        );
    }

    fn task_mismatch(core: &FleetCore, robot: Uuid) -> Option<String> {
        core.active_alarms()
            .find(|a| a.code.as_str() == "robot_task_mismatch" && a.source == robot.to_string())
            .map(|a| a.params.get("variant").cloned().unwrap_or_default())
    }

    fn stop_sent(decision: &TickDecision, robot: Uuid, task: Uuid) -> bool {
        decision
            .interrupts
            .iter()
            .any(|i| i.robot_id == robot && i.interrupt == Interrupt::CancelTask { task_id: task })
    }

    /// A robot reporting work the fleet does not hold is for a person: it is not
    /// taken over and not ignored in silence (ADR-051). The alarm clears once the
    /// robot no longer reports it.
    #[test]
    fn a_robot_on_work_the_fleet_does_not_hold_raises_an_alarm() {
        let mut core = core_with_world();
        let robot = Uuid::new_v4();
        let mut on_it = input(robot, 0.0, 0.0, false);
        on_it.reported_task = Some(Uuid::new_v4());
        core.begin_tick(&[on_it]);
        assert_eq!(task_mismatch(&core, robot).as_deref(), Some("unknown"));

        core.begin_tick(&[input(robot, 0.0, 0.0, true)]);
        assert_eq!(task_mismatch(&core, robot), None);
    }

    /// A robot still on work that ended is told to stop, once; one that keeps
    /// reporting it past the grace is for a person (ADR-051).
    #[test]
    fn a_robot_still_on_ended_work_is_told_to_stop_then_a_person() {
        let mut core = core_with_world();
        let robot = Uuid::new_v4();
        let ended = Uuid::new_v4();
        core.note_ended_tasks([ended]);
        let mut on_it = input(robot, 0.0, 0.0, false);
        on_it.reported_task = Some(ended);

        let first = core.begin_tick(std::slice::from_ref(&on_it));
        assert!(stop_sent(&first, robot, ended), "the robot is told to stop");
        assert_eq!(task_mismatch(&core, robot), None);
        let again = core.begin_tick(std::slice::from_ref(&on_it));
        assert!(
            !stop_sent(&again, robot, ended),
            "told once, not every tick"
        );

        let ticks = ENDED_TASK_GRACE_MS / DEFAULT_TICK_DT_MS + 1;
        for _ in 0..ticks {
            core.begin_tick(std::slice::from_ref(&on_it));
        }
        assert_eq!(task_mismatch(&core, robot).as_deref(), Some("ended_kept"));
    }

    /// Work that ended is still known once it leaves memory: a robot reporting
    /// it later is told to stop, not taken for a stranger.
    fn refused_alarm(core: &FleetCore, robot: Uuid) -> Option<String> {
        core.active_alarms()
            .find(|a| a.code.as_str() == DISPATCH_REFUSED_CODE && a.source == robot.to_string())
            .map(|a| a.params.get("reason").cloned().unwrap_or_default())
    }

    /// Work a robot refuses is offered to it again only once a wait is over, the
    /// wait doubling with each refusal up to its cap; a robot that keeps refusing
    /// is for a person, and the alarm goes once it takes the work. The work never
    /// fails on its own: its order stays open.
    #[test]
    fn work_a_robot_refuses_is_offered_again_after_a_growing_wait() {
        let mut core = core_with_world();
        let (mission, task) = nav_mission_to("B");
        core.submit_mission(mission).unwrap();
        let robot = Uuid::new_v4();
        let idle = input(robot, 0.0, 0.0, true);

        let mut sends = Vec::new();
        for tick in 0..(40_000 / DEFAULT_TICK_DT_MS) {
            let decision = core.begin_tick(std::slice::from_ref(&idle));
            if decision.dispatches.iter().any(|d| d.task_uuid == task) {
                sends.push(tick * DEFAULT_TICK_DT_MS);
                core.refuse_dispatch(task, robot, "no_handover");
            }
            core.finish_tick();
        }
        let gaps: Vec<u64> = sends.windows(2).map(|w| w[1] - w[0]).collect();
        assert!(
            gaps.windows(2).all(|w| w[1] >= w[0]),
            "the wait never shrinks: {gaps:?}"
        );
        assert!(gaps[0] >= REFUSAL_RETRY_FIRST_MS, "{gaps:?}");
        assert!(
            gaps.iter()
                .all(|g| *g <= REFUSAL_RETRY_MAX_MS + DEFAULT_TICK_DT_MS)
        );
        assert!(sends.len() <= 8, "sent {} times in 40 s", sends.len());
        assert_eq!(refused_alarm(&core, robot).as_deref(), Some("no_handover"));
        assert_eq!(core.missions()[0].state(), MissionState::Running);

        // Taken at last: the alarm goes.
        for _ in 0..=(REFUSAL_RETRY_MAX_MS / DEFAULT_TICK_DT_MS) {
            let decision = core.begin_tick(std::slice::from_ref(&idle));
            if decision.dispatches.iter().any(|d| d.task_uuid == task) {
                core.confirm_dispatch(task, robot);
            }
            core.finish_tick();
        }
        core.begin_tick(std::slice::from_ref(&idle));
        core.finish_tick();
        assert_eq!(refused_alarm(&core, robot), None);
    }

    /// A robot that refuses for a moment, as while it takes its handover, takes
    /// the work without an alarm.
    #[test]
    fn a_short_refusal_raises_no_alarm() {
        let mut core = core_with_world();
        let (mission, task) = nav_mission_to("B");
        core.submit_mission(mission).unwrap();
        let robot = Uuid::new_v4();
        let idle = input(robot, 0.0, 0.0, true);
        let mut refused = 0;
        for _ in 0..(REFUSAL_ALARM_AFTER_MS / DEFAULT_TICK_DT_MS) {
            let decision = core.begin_tick(std::slice::from_ref(&idle));
            if decision.dispatches.iter().any(|d| d.task_uuid == task) {
                if refused < 2 {
                    core.refuse_dispatch(task, robot, "layout_mismatch");
                    refused += 1;
                } else {
                    core.confirm_dispatch(task, robot);
                }
            }
            core.finish_tick();
            assert_eq!(refused_alarm(&core, robot), None);
        }
        assert_eq!(refused, 2);
    }

    #[test]
    fn ended_work_is_remembered_after_it_leaves_memory() {
        let mut core = core_with_world();
        let (mission, task) = nav_mission_to("B");
        let mission_uuid = mission.id().as_uuid();
        core.submit_mission(mission).unwrap();
        core.cancel_mission(mission_uuid).unwrap();
        core.retire_finished(&[]);
        assert_eq!(core.robot_of_task(task), None);

        let robot = Uuid::new_v4();
        let mut on_it = input(robot, 0.0, 0.0, false);
        on_it.reported_task = Some(task);
        let decision = core.begin_tick(&[on_it]);
        assert!(stop_sent(&decision, robot, task));
        assert_eq!(task_mismatch(&core, robot), None);
    }

    /// A task pinned to one robot is not taken over by another that reports it,
    /// nor completed by it: two robots on one task is for a person.
    #[test]
    fn a_task_another_robot_holds_is_neither_taken_nor_completed() {
        let mut core = core_with_world();
        let (mission, task) = nav_mission_to("B");
        core.submit_mission(mission).unwrap();
        let (holder, other) = (Uuid::new_v4(), Uuid::new_v4());
        assert!(core.reconcile_binding(task, holder));

        let mut claims = input(other, 0.0, 0.0, false);
        claims.reported_task = Some(task);
        core.begin_tick(&[claims]);
        assert_eq!(core.robot_of_task(task), Some(holder));
        assert_ne!(
            core.find_task_mut(task).map(|t| t.state()),
            Some(TaskState::InProgress),
            "another robot's report does not start the holder's task"
        );
        assert_eq!(task_mismatch(&core, other).as_deref(), Some("taken"));

        let mut finishes = input(other, 0.0, 0.0, true);
        finishes.reported_completed = vec![task];
        core.begin_tick(&[finishes]);
        assert_eq!(
            core.robot_of_task(task),
            Some(holder),
            "a completion reported by another robot does not finish the holder's task"
        );
    }

    // ── Robot axis (ADR-068) ────────────────────────────────────────────────
    //
    // Robots are the only kind with no design layer. They reach a solution by
    // **assignment**, not placement, so a robot's `enabled` is the override or
    // nothing, and nothing means available.

    fn off_graph_alarm(core: &FleetCore, robot: Uuid) -> Option<&Alarm> {
        core.active_alarms()
            .find(|a| a.code.as_str() == OFF_GRAPH_CODE && a.source == robot.to_string())
    }

    /// A robot standing off the route network gets a standing control alarm and
    /// no work; once its reported position is back, the alarm clears on its own
    /// and the work that waited goes out.
    #[test]
    fn a_robot_off_the_graph_is_alarmed_and_held_until_it_returns() {
        let mut core = core_with_world();
        let (mission, _) = nav_mission_to("B");
        core.submit_mission(mission).unwrap();
        let robot = Uuid::new_v4();

        // The line world runs along y = 0; 3 m off is past the 1 m default.
        let decision = core.begin_tick(&[input(robot, 5.0, 3.0, true)]);
        assert!(decision.dispatches.is_empty(), "no work from off the graph");
        let alarm = off_graph_alarm(&core, robot).expect("an off-graph alarm stands");
        assert_eq!(alarm.origin, AlarmOrigin::Control);
        assert_eq!(alarm.grade, AlarmGrade::Warning);

        // Back on the link itself: half a metre beside it is on the graph, but a
        // robot there would cross open ground to join the link.
        let decision = core.begin_tick(&[input(robot, 5.0, 0.05, true)]);
        assert!(off_graph_alarm(&core, robot).is_none(), "back on the graph");
        assert_eq!(decision.dispatches.len(), 1, "the waiting work goes out");
    }

    fn comms_lost_alarm(core: &FleetCore, robot: Uuid) -> Option<&Alarm> {
        core.active_alarms()
            .find(|a| a.code.as_str() == COMMS_LOST_CODE && a.source == robot.to_string())
    }

    fn silent(robot: Uuid) -> RobotInput {
        let mut quiet = input(robot, 5.0, 0.0, false);
        quiet.silent = true;
        quiet
    }

    /// A silent robot gets a standing control alarm and no work; heard from
    /// again, the alarm clears on its own and the waiting work goes out.
    #[test]
    fn a_silent_robot_is_alarmed_and_held_until_it_reports_again() {
        let mut core = core_with_world();
        let (mission, _) = nav_mission_to("B");
        core.submit_mission(mission).unwrap();
        let robot = Uuid::new_v4();

        let decision = core.begin_tick(&[silent(robot)]);
        assert!(decision.dispatches.is_empty(), "no work for a silent robot");
        let alarm = comms_lost_alarm(&core, robot).expect("a comms-lost alarm stands");
        assert_eq!(alarm.origin, AlarmOrigin::Control);
        assert_eq!(alarm.grade, AlarmGrade::Warning);

        let decision = core.begin_tick(&[input(robot, 5.0, 0.0, true)]);
        assert!(comms_lost_alarm(&core, robot).is_none(), "heard from again");
        assert_eq!(decision.dispatches.len(), 1, "the waiting work goes out");
    }

    /// The robot may be carrying the load, so its mission is not handed to a
    /// robot that is still heard from.
    #[test]
    fn a_robot_that_goes_silent_keeps_the_work_it_holds() {
        let mut core = core_with_world();
        let (mission, task) = nav_mission_to("B");
        core.submit_mission(mission).unwrap();
        let holder = Uuid::new_v4();
        let spare = Uuid::new_v4();
        let decision = core.begin_tick(&[input(holder, 5.0, 0.0, true)]);
        assert_eq!(decision.dispatches.len(), 1);

        for _ in 0..3 {
            let mut quiet = silent(holder);
            quiet.reported_task = Some(task);
            let decision = core.begin_tick(&[quiet, input(spare, 5.0, 0.0, true)]);
            assert!(
                decision.dispatches.is_empty(),
                "the spare robot gets nothing"
            );
        }
        assert_eq!(core.robot_of_task(task), Some(holder));
        assert!(comms_lost_alarm(&core, holder).is_some());
    }

    /// The tolerance is 1.5 times the model's longer side; a model with no size
    /// gets the default.
    #[test]
    fn the_off_graph_tolerance_follows_the_robot_size() {
        let mut core = core_with_world();
        let sized = Uuid::new_v4();
        let unsized_robot = Uuid::new_v4();
        let mut big = input(sized, 5.0, 2.5, false);
        big.longer_side_m = Some(2.0);

        core.begin_tick(&[big, input(unsized_robot, 5.0, 2.5, false)]);
        assert!(
            off_graph_alarm(&core, sized).is_none(),
            "2.5 m is within 3 m"
        );
        assert!(
            off_graph_alarm(&core, unsized_robot).is_some(),
            "2.5 m is past 1 m"
        );
    }

    /// A robot that has not localized is nowhere yet, not off the graph.
    #[test]
    fn a_robot_that_has_not_localized_is_not_judged_off_the_graph() {
        let mut core = core_with_world();
        let robot = Uuid::new_v4();
        let mut lost = input(robot, 5.0, 30.0, false);
        lost.localized = false;
        core.begin_tick(&[lost]);
        assert!(off_graph_alarm(&core, robot).is_none());
    }

    /// An off-graph robot low on charge is not sent to a charger: that route
    /// would cut across the site as well.
    #[test]
    fn an_off_graph_robot_starts_no_charge_cycle() {
        let mut core = core_with_world()
            .with_charger(Box::new(probe_charger::StubCharger::new(
                "dock",
                (20.0, 0.0),
                7_000.0,
            )))
            .with_energy_policy(0.3, 0.9);
        let robot = Uuid::new_v4();
        let mut low = input(robot, 5.0, 3.0, true);
        low.battery = 0.1;
        let decision = core.begin_tick(&[low]);
        assert!(decision.dispatches.is_empty());
        assert!(core.charging_robots().is_empty());
    }

    /// A robot switched off by serial drops out of the dispatch candidates. The
    /// name is the **serial**: a session id changes on every reconnect and could
    /// not hold what a person set.
    #[test]
    fn a_robot_the_site_switched_off_is_not_given_new_work() {
        let mut core = core_with_world();
        let (mission, _) = nav_mission_to("B");
        core.submit_mission(mission).unwrap();
        let robot = Uuid::new_v4();
        let mut reported = input(robot, 0.0, 0.0, true);
        reported.serial_number = Some("AMR-07".to_string());

        core.set_overrides(Overrides::from_wire([("robot", "AMR-07", false)]));
        let decision = core.begin_tick(std::slice::from_ref(&reported));
        assert!(
            decision.dispatches.is_empty(),
            "the site took this robot out of service"
        );

        // Switched back on, the same work goes out — it waited, it was not dropped.
        core.set_overrides(Overrides::from_wire([("robot", "AMR-07", true)]));
        let decision = core.begin_tick(std::slice::from_ref(&reported));
        assert_eq!(
            decision.dispatches.len(),
            1,
            "it waited, it was not dropped"
        );
    }

    /// The same id in another kind does not switch a robot off. If switching off
    /// node `AMR-07` stopped robot `AMR-07`, the two namespaces would collapse
    /// into one.
    #[test]
    fn switching_off_a_node_does_not_switch_off_a_robot_of_the_same_name() {
        let mut core = core_with_world();
        let (mission, _) = nav_mission_to("B");
        core.submit_mission(mission).unwrap();
        let robot = Uuid::new_v4();
        let mut reported = input(robot, 0.0, 0.0, true);
        reported.serial_number = Some("AMR-07".to_string());

        core.set_overrides(Overrides::from_wire([("node", "AMR-07", false)]));
        let decision = core.begin_tick(std::slice::from_ref(&reported));
        assert_eq!(decision.dispatches.len(), 1, "a node is not a robot");
    }

    /// A robot that connected without a serial **has no name to switch off**, so
    /// it is always available. An empty string must not match by accident either.
    #[test]
    fn a_robot_with_no_serial_cannot_be_switched_off() {
        let mut core = core_with_world();
        let (mission, _) = nav_mission_to("B");
        core.submit_mission(mission).unwrap();
        let robot = Uuid::new_v4();

        core.set_overrides(Overrides::from_wire([
            ("robot", "", false),
            ("robot", "AMR-07", false),
        ]));
        let decision = core.begin_tick(&[input(robot, 0.0, 0.0, true)]);
        assert_eq!(decision.dispatches.len(), 1, "no name, nothing to switch");
    }

    /// Reloading the world keeps what the site switched off — the repair is not
    /// over. Had the overrides lived inside the world, they would vanish here.
    #[test]
    fn reloading_the_world_keeps_what_the_site_switched_off() {
        let mut core = core_with_world();
        core.set_overrides(Overrides::from_wire([("robot", "AMR-07", false)]));

        let (graph, zones) = line_world();
        core.set_world(graph, zones);

        let (mission, _) = nav_mission_to("B");
        core.submit_mission(mission).unwrap();
        let robot = Uuid::new_v4();
        let mut reported = input(robot, 0.0, 0.0, true);
        reported.serial_number = Some("AMR-07".to_string());
        let decision = core.begin_tick(std::slice::from_ref(&reported));
        assert!(
            decision.dispatches.is_empty(),
            "the repair did not end because the topology was reloaded"
        );
    }

    #[test]
    fn dispatch_plans_and_attaches_a_route() {
        let mut core = core_with_world();
        let (mission, _) = nav_mission_to("B");
        core.submit_mission(mission).unwrap();
        let robot = Uuid::new_v4();

        let decision = core.begin_tick(&[input(robot, 0.0, 0.0, true)]);
        assert_eq!(decision.dispatches.len(), 1);
        let route = decision.dispatches[0].spec.parameters.get("route").unwrap();
        assert_eq!(route, &serde_json::json!(["A", "M", "B"]));
        // Gating ran before allocation, so the first tick issues no interrupts.
        assert!(decision.interrupts.is_empty());
    }

    /// A(0)—M(10)—B(20) the short way and A—D(10, 15)—B the long way, with the
    /// planner built on the graph as drawn, as a world install builds it.
    fn core_with_detour(edit: impl Fn(&mut Vec<RouteNode>)) -> FleetCore {
        core_with_detour_and_zones(edit, vec![])
    }

    fn core_with_detour_and_zones(
        edit: impl Fn(&mut Vec<RouteNode>),
        zones: Vec<Zone>,
    ) -> FleetCore {
        let mut nodes = vec![
            node("A", 0.0, 0.0),
            node("M", 10.0, 0.0),
            node("B", 20.0, 0.0),
            node("D", 10.0, 15.0),
        ];
        edit(&mut nodes);
        let links = [
            two_way("AM", "A", "M"),
            two_way("MB", "M", "B"),
            two_way("AD", "A", "D"),
            two_way("DB", "D", "B"),
        ]
        .concat();
        let graph = RouteGraph::from_nodes_and_links(nodes, &links);
        FleetCore::new(
            Box::new(GreedyScheduler::new()),
            Box::new(AstarRouter::new(graph.clone())),
            Box::new(BasicTrafficManager::new()),
        )
        .with_world(graph, zones)
    }

    fn dispatched_route(core: &mut FleetCore, target: &str) -> serde_json::Value {
        dispatched_route_from(core, (0.0, 0.0), target)
    }

    fn dispatched_route_from(
        core: &mut FleetCore,
        (x, y): (f64, f64),
        target: &str,
    ) -> serde_json::Value {
        dispatched_route_of(core, input(Uuid::new_v4(), x, y, true), target)
    }

    fn dispatched_route_of(
        core: &mut FleetCore,
        robot: RobotInput,
        target: &str,
    ) -> serde_json::Value {
        let (mission, _) = nav_mission_to(target);
        core.submit_mission(mission).unwrap();
        let decision = core.begin_tick(&[robot]);
        assert_eq!(decision.dispatches.len(), 1, "{decision:?}");
        decision.dispatches[0].spec.parameters["route"].clone()
    }

    /// `robot` handed over, saying how it drives and whether it follows curves.
    fn announcing_drive(robot: RobotInput, follows_curves: bool) -> RobotInput {
        use probe_fleet_interface::{AnnouncedDrive, CONTRACT_VERSION, Kinematics};
        let mut robot = handed_over(robot, CONTRACT_VERSION, &[]);
        robot.handover.announce.as_mut().expect("announced").drive = Some(AnnouncedDrive {
            kinematics: Kinematics::Differential,
            transfer_sides_mrad: Vec::new(),
            depart_mrad: 87,
            follows_curves,
            joins_links: false,
        });
        robot
    }

    /// A zone tagged `tag` around M of [`core_with_detour`], the short way.
    fn zone_around_m(tag: ZoneTaxonomy) -> Zone {
        Zone {
            polygon: Polygon::new(vec![[8.0, -2.0], [12.0, -2.0], [12.0, 2.0], [8.0, 2.0]]),
            tags: vec![tag],
            ..square_zone("Z", 0.0, 0.0)
        }
    }

    #[test]
    fn a_route_keeps_out_of_a_restricted_zone_unless_its_work_is_inside() {
        let core =
            || core_with_detour_and_zones(|_| {}, vec![zone_around_m(ZoneTaxonomy::Restricted)]);
        assert_eq!(
            dispatched_route(&mut core(), "B"),
            serde_json::json!(["A", "D", "B"]),
            "passing through is not its work"
        );
        assert_eq!(
            dispatched_route(&mut core(), "M"),
            serde_json::json!(["A", "M"]),
            "work inside goes in"
        );
        assert_eq!(
            dispatched_route_from(&mut core(), (10.0, 0.0), "B"),
            serde_json::json!(["M", "B"]),
            "and comes out"
        );
        let mut off = core();
        off.set_overrides(Overrides::from_wire([("zone", "Z", false)]));
        assert_eq!(
            dispatched_route(&mut off, "B"),
            serde_json::json!(["A", "M", "B"]),
            "a zone switched off loses its rules"
        );
    }

    /// A (0, 0) → B (20, 0) along a curve that bows down to about y = −6 between
    /// them, beside a straight way round through D (10, 15): the curve's chord
    /// runs along y = 0, its curve does not. See ADR-096 D6.
    fn core_with_a_bowed_link(zones: Vec<Zone>) -> FleetCore {
        let bow = probe_world::nurbs::Nurbs {
            degree: 3,
            knot_vector: vec![0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0],
            control_points: [[0.0, 0.0], [6.0, -8.0], [14.0, -8.0], [20.0, 0.0]]
                .iter()
                .map(|&[x, y]| probe_world::nurbs::ControlPoint::new(x, y))
                .collect(),
        };
        let nodes = vec![
            node("A", 0.0, 0.0),
            node("B", 20.0, 0.0),
            node("D", 10.0, 15.0),
        ];
        let links = [
            RouteLink {
                trajectory: Some(bow),
                ..link("AB", "A", "B")
            },
            link("AD", "A", "D"),
            link("DB", "D", "B"),
        ];
        let graph = RouteGraph::from_nodes_and_links(nodes, &links);
        FleetCore::new(
            Box::new(GreedyScheduler::new()),
            Box::new(AstarRouter::new(graph.clone())),
            Box::new(BasicTrafficManager::new()),
        )
        .with_world(graph, zones)
    }

    /// A square of `tag` from (8, y0) to (12, y1).
    fn zone_band(id: &str, tag: ZoneTaxonomy, y0: f64, y1: f64) -> Zone {
        Zone {
            polygon: Polygon::new(vec![[8.0, y0], [12.0, y0], [12.0, y1], [8.0, y1]]),
            tags: vec![tag],
            ..square_zone(id, 0.0, 0.0)
        }
    }

    /// A zone a curved link bows into is kept out of though the chord misses it,
    /// and one the chord crosses but the curve passes by is not; the stub is
    /// handed the route along the curve. See ADR-096 D6.
    #[test]
    fn a_curved_link_is_judged_and_driven_along_its_curve() {
        let curving = || announcing_drive(input(Uuid::new_v4(), 0.0, 0.0, true), true);
        let below = zone_band("Z", ZoneTaxonomy::Restricted, -7.0, -4.0);
        assert_eq!(
            dispatched_route_of(&mut core_with_a_bowed_link(vec![below]), curving(), "B"),
            serde_json::json!(["A", "D", "B"]),
            "the curve runs through the zone"
        );
        let on_chord = zone_band("Z", ZoneTaxonomy::Restricted, -1.0, 1.0);
        let mut core = core_with_a_bowed_link(vec![on_chord]);
        let (mission, _) = nav_mission_to("B");
        core.submit_mission(mission).unwrap();
        let decision = core.begin_tick(&[curving()]);
        let spec = &decision.dispatches[0].spec;
        assert_eq!(
            spec.parameters["route"],
            serde_json::json!(["A", "B"]),
            "only the chord crosses it"
        );
        let points: Vec<[f64; 2]> =
            serde_json::from_value(spec.parameters["route_points"].clone()).unwrap();
        assert!(points.len() > 2, "{points:?}");
        assert_eq!(points.first(), Some(&[0.0, 0.0]));
        assert_eq!(points.last(), Some(&[20.0, 0.0]));
        assert!(
            points.iter().any(|p| p[1] < -5.0),
            "the points follow the bow"
        );
    }

    /// A robot that does not say it follows curves, or says it does not, is
    /// planned the way round a curved link; one that says it does takes the
    /// curve. Choosing where to send it goes by the way it can take. See ADR-096.
    #[test]
    fn a_robot_that_follows_no_curve_is_planned_around_one() {
        let robot = || input(Uuid::new_v4(), 0.0, 0.0, true);
        let around = serde_json::json!(["A", "D", "B"]);
        assert_eq!(
            dispatched_route_of(&mut core_with_a_bowed_link(vec![]), robot(), "B"),
            around,
            "it says nothing"
        );
        assert_eq!(
            dispatched_route_of(
                &mut core_with_a_bowed_link(vec![]),
                announcing_drive(robot(), false),
                "B"
            ),
            around,
            "it says it does not"
        );
        assert_eq!(
            dispatched_route_of(
                &mut core_with_a_bowed_link(vec![]),
                announcing_drive(robot(), true),
                "B"
            ),
            serde_json::json!(["A", "B"]),
            "it follows curves"
        );
        let core = core_with_a_bowed_link(vec![]);
        let world = core.world.as_ref().expect("a world");
        let cost = |follows_curves| {
            world
                .route_for("A", "B", follows_curves)
                .unwrap()
                .total_cost
        };
        assert!(cost(false) > cost(true), "{} {}", cost(false), cost(true));
    }

    /// A robot on a curved link meets the zone its curve runs into, not one its
    /// chord would cross.
    #[test]
    fn the_zone_ahead_is_found_along_a_curved_link() {
        let below = zone_band("BELOW", ZoneTaxonomy::Restricted, -7.0, -4.0);
        let on_chord = zone_band("CHORD", ZoneTaxonomy::Restricted, -1.0, 1.0);
        let core = core_with_a_bowed_link(vec![below, on_chord]);
        let world = core.world.as_ref().expect("a world");
        let route = ["A".to_owned(), "B".to_owned()];
        assert_eq!(
            world.next_hop_zones(
                &route,
                2.0,
                -3.0,
                &[],
                RouteProgress::Unsaid { approaching: false }
            ),
            ["BELOW"]
        );
    }

    /// A curve that bends back behind the heading it leaves its node with keeps
    /// its robot nearer that node and behind it while far along the link: the
    /// zone ahead is still the one ahead on the curve, not one already passed.
    #[test]
    fn the_zone_ahead_holds_where_a_curve_bends_back_behind_its_start() {
        // x = 9u − 48u² + 39u³, y = 9u² + u³: y rises throughout.
        let curve = probe_world::nurbs::Nurbs {
            degree: 3,
            knot_vector: vec![0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0],
            control_points: [[0.0, 0.0], [3.0, 0.0], [-10.0, 3.0], [0.0, 10.0]]
                .iter()
                .map(|&[x, y]| probe_world::nurbs::ControlPoint::new(x, y))
                .collect(),
        };
        assert_eq!(curve.validate(), Ok(()));
        let graph = RouteGraph::from_nodes_and_links(
            vec![node("A", 0.0, 0.0), node("B", 0.0, 10.0)],
            &[RouteLink {
                trajectory: Some(curve.clone()),
                ..link("AB", "A", "B")
            }],
        );
        let rectangle = |id: &str, x0: f64, x1: f64, y0: f64, y1: f64| Zone {
            polygon: Polygon::new(vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1]]),
            ..square_zone(id, x0, x1)
        };
        let core = FleetCore::new(
            Box::new(GreedyScheduler::new()),
            Box::new(AstarRouter::new(graph.clone())),
            Box::new(BasicTrafficManager::new()),
        )
        .with_world(
            graph,
            vec![
                rectangle("BEHIND", 0.2, 0.6, 0.02, 0.3),
                rectangle("AHEAD", -4.1, -3.4, 4.3, 4.9),
            ],
        );
        let world = core.world.as_ref().expect("a world");
        let route = ["A".to_owned(), "B".to_owned()];
        // From the middle of the link to just short of the zone ahead, the robot
        // stands nearer A than B and behind the link's first piece.
        for step in 0..=15 {
            let at = curve.point(0.01_f64.mul_add(f64::from(step), 0.5));
            assert_eq!(
                world.next_hop_zones(
                    &route,
                    at[0],
                    at[1],
                    &[],
                    RouteProgress::Unsaid { approaching: false }
                ),
                ["AHEAD"],
                "at {at:?}"
            );
        }
    }

    #[test]
    fn a_route_keeps_out_of_a_safety_zone_and_no_move_ends_in_it() {
        let core = || core_with_detour_and_zones(|_| {}, vec![zone_around_m(ZoneTaxonomy::Safety)]);
        assert_eq!(
            dispatched_route(&mut core(), "B"),
            serde_json::json!(["A", "D", "B"])
        );
        let world = core().world.take().unwrap();
        assert_eq!(world.place_node("M"), None, "no move ends inside");
        assert!(world.route("A", "M").is_err());
        assert_eq!(
            dispatched_route_from(&mut core(), (10.0, 0.0), "B"),
            serde_json::json!(["M", "B"]),
            "a robot found inside may leave"
        );
    }

    /// A route out of a safety zone does not come back in: once out, the zone
    /// is kept out of as for any route.
    #[test]
    fn a_route_out_of_a_safety_zone_does_not_come_back_in() {
        let nodes = vec![
            node("A", 1.0, 1.0),
            node("B", 1.0, 2.0),
            node("X", 3.0, 1.0),
            node("G", 3.0, 2.0),
        ];
        let links = [
            link("AX", "A", "X"),
            link("XB", "X", "B"),
            link("BG", "B", "G"),
        ];
        let graph = RouteGraph::from_nodes_and_links(nodes, &links);
        let zone = Zone {
            polygon: Polygon::new(vec![[0.0, 0.0], [2.0, 0.0], [2.0, 3.0], [0.0, 3.0]]),
            tags: vec![ZoneTaxonomy::Safety],
            ..square_zone("S", 0.0, 0.0)
        };
        let mut core = FleetCore::new(
            Box::new(GreedyScheduler::new()),
            Box::new(AstarRouter::new(graph.clone())),
            Box::new(BasicTrafficManager::new()),
        )
        .with_world(graph, vec![zone]);
        let world = core.world.as_ref().unwrap();
        assert!(world.route("A", "X").is_ok(), "the way out");
        assert!(
            world.route("A", "G").is_err(),
            "the only way on comes back in"
        );

        let (mission, _) = nav_mission_to("G");
        core.submit_mission(mission).unwrap();
        let decision = core.begin_tick(&[input(Uuid::new_v4(), 1.0, 1.0, true)]);
        assert!(decision.dispatches.is_empty(), "{decision:?}");
    }

    #[test]
    fn a_software_update_sits_out_of_a_zone_routes_keep_out_of() {
        for tag in [ZoneTaxonomy::Restricted, ZoneTaxonomy::Safety] {
            let core = core_with_detour_and_zones(
                |nodes| {
                    nodes
                        .iter_mut()
                        .filter(|n| n.id == "M" || n.id == "D")
                        .for_each(|n| n.service_point = true);
                },
                vec![zone_around_m(tag)],
            );
            let world = core.world.as_ref().unwrap();
            assert_eq!(world.nearest_service_point("A", true), Some("D"), "{tag:?}");
        }
        let open = core_with_detour(|nodes| {
            nodes
                .iter_mut()
                .filter(|n| n.id == "M" || n.id == "D")
                .for_each(|n| n.service_point = true);
        });
        assert_eq!(
            open.world
                .as_ref()
                .unwrap()
                .nearest_service_point("A", true),
            Some("M")
        );
    }

    #[test]
    fn no_robot_waits_inside_a_zone_routes_keep_out_of() {
        for tag in [ZoneTaxonomy::Restricted, ZoneTaxonomy::Safety] {
            let core = core_with_detour_and_zones(
                |nodes| nodes.iter_mut().for_each(|n| n.service_point = true),
                vec![zone_around_m(tag)],
            );
            let world = core.world.as_ref().unwrap();
            let waits: Vec<&str> = world.wait_nodes().iter().map(|n| n.id.as_str()).collect();
            assert_eq!(waits, ["A", "B", "D"], "{tag:?}");
        }
    }

    #[test]
    fn a_dispatch_is_routed_around_what_is_switched_off() {
        let mut open = core_with_detour(|_| {});
        assert_eq!(
            dispatched_route(&mut open, "B"),
            serde_json::json!(["A", "M", "B"])
        );

        let mut node_off = core_with_detour(|_| {});
        node_off.set_overrides(Overrides::from_wire([("node", "M", false)]));
        assert_eq!(
            dispatched_route(&mut node_off, "B"),
            serde_json::json!(["A", "D", "B"])
        );

        let mut link_off = core_with_detour(|_| {});
        link_off.set_overrides(Overrides::from_wire([("link", "MB", false)]));
        assert_eq!(
            dispatched_route(&mut link_off, "B"),
            serde_json::json!(["A", "D", "B"])
        );

        let mut drawn_off = core_with_detour(|nodes| nodes[1].enabled = false);
        assert_eq!(
            dispatched_route(&mut drawn_off, "B"),
            serde_json::json!(["A", "D", "B"]),
            "a node drawn switched off is off for the planner too"
        );

        let mut back_on = core_with_detour(|nodes| nodes[1].enabled = false);
        back_on.set_overrides(Overrides::from_wire([("node", "M", true)]));
        assert_eq!(
            dispatched_route(&mut back_on, "B"),
            serde_json::json!(["A", "M", "B"]),
            "the live layer switches a drawn-off node back on"
        );
    }

    #[test]
    fn a_dispatch_goes_around_a_charging_only_node() {
        let mut core = core_with_detour(|nodes| {
            nodes[1].constraints = vec![node_constraint::CHARGING_ONLY.into()];
        });
        assert_eq!(
            dispatched_route(&mut core, "B"),
            serde_json::json!(["A", "D", "B"])
        );
    }

    #[test]
    fn no_move_ends_and_no_robot_waits_on_a_no_stop_or_charging_only_node() {
        let mut nodes = vec![
            node("S1", 0.0, 0.0),
            node("S2", 10.0, 0.0),
            node("S3", 20.0, 0.0),
        ];
        nodes[0].constraints = vec![node_constraint::NO_STOP.into()];
        nodes[1].constraints = vec![node_constraint::CHARGING_ONLY.into()];
        for n in &mut nodes {
            n.service_point = true;
        }
        let world = WorldContext::new(RouteGraph::from_nodes_and_links(nodes, &[]), vec![]);
        assert_eq!(world.place_node("S1"), None);
        assert_eq!(world.place_node("S2"), None);
        assert_eq!(world.place_node("S3"), Some("S3"));
        let waits: Vec<&str> = world.wait_nodes().iter().map(|n| n.id.as_str()).collect();
        assert_eq!(waits, ["S3"]);
    }

    #[test]
    fn two_robots_contend_a_zone_one_waits() {
        let mut core = core_with_world();
        let (m1, _) = nav_mission_to("B"); // robot 1 at A heads A→M→B
        let (m2, _) = nav_mission_to("A"); // robot 2 at B heads B→M→A
        core.submit_mission(m1).unwrap();
        core.submit_mission(m2).unwrap();
        let r1 = Uuid::new_v4();
        let r2 = Uuid::new_v4();

        // Tick 1: both idle at opposite ends → allocate + dispatch (routes planned).
        let d1 = core.begin_tick(&[input(r1, 0.0, 0.0, true), input(r2, 20.0, 0.0, true)]);
        assert_eq!(d1.dispatches.len(), 2);
        for intent in &d1.dispatches {
            core.confirm_dispatch(intent.task_uuid, intent.robot_id);
        }
        assert!(d1.interrupts.is_empty());

        // Tick 2: both still at their ends, now routed, both want the middle zone
        // ZM. The basic manager grants the first (r1) and makes r2 wait → Pause r2.
        let d2 = core.begin_tick(&[input(r1, 0.0, 0.0, false), input(r2, 20.0, 0.0, false)]);
        assert_eq!(d2.interrupts.len(), 1);
        assert_eq!(d2.interrupts[0].robot_id, r2);
        assert!(matches!(d2.interrupts[0].interrupt, Interrupt::Pause));
        assert!(event_names(&core).contains(&"ZoneEntryGranted"));
    }

    /// The line world with a branch up from `M`: wait nodes `W1` (10, 10) inside
    /// zone `ZW`, and `W2` (10, 20) and `W3` (20, 10) past it.
    fn push_core() -> FleetCore {
        let (graph, mut zones) = line_world();
        let mut nodes: Vec<RouteNode> = graph.nodes().cloned().collect();
        for (id, x, y) in [("W1", 10.0, 10.0), ("W2", 10.0, 20.0), ("W3", 20.0, 10.0)] {
            nodes.push(RouteNode {
                service_point: true,
                ..node(id, x, y)
            });
        }
        let mut links = graph.links().to_vec();
        links.extend(
            [
                two_way("MW1", "M", "W1"),
                two_way("W1W2", "W1", "W2"),
                two_way("W1W3", "W1", "W3"),
            ]
            .concat(),
        );
        zones.push(Zone {
            polygon: Polygon::new(vec![[8.0, 8.0], [12.0, 8.0], [12.0, 12.0], [8.0, 12.0]]),
            ..square_zone("ZW", 0.0, 0.0)
        });
        let graph = RouteGraph::from_nodes_and_links(nodes, &links);
        FleetCore::new(
            Box::new(GreedyScheduler::new()),
            Box::new(AstarRouter::new(graph.clone())),
            Box::new(BasicTrafficManager::new()),
        )
        .with_world(graph, zones)
    }

    /// A robot on its way from `A` to `to`, dispatched before any other robot
    /// was there. Returns the core and the robot.
    fn on_its_way(mut core: FleetCore, to: &str) -> (FleetCore, Uuid) {
        let (mission, _) = nav_mission_to(to);
        core.submit_mission(mission).unwrap();
        let going = Uuid::new_v4();
        let d = core.begin_tick(&[input(going, 0.0, 0.0, true)]);
        assert_eq!(d.dispatches.len(), 1, "{:?}", d.dispatches);
        core.confirm_dispatch(d.dispatches[0].task_uuid, going);
        (core, going)
    }

    /// Where `decision` sends `robot`, if anywhere.
    fn moves_sent(decision: &TickDecision, robot: Uuid) -> Vec<String> {
        decision
            .dispatches
            .iter()
            .filter(|d| d.robot_id == robot)
            .filter_map(|d| d.spec.target.as_ref().map(|t| t.place().to_owned()))
            .collect()
    }

    /// An idle robot standing in the zone a robot on its way waits for is moved
    /// to the nearest free wait node clear of that zone; the robot on its way
    /// waits meanwhile. See ADR-097.
    #[test]
    fn an_idle_robot_in_the_way_is_moved_to_a_wait_node() {
        let (mut core, going) = on_its_way(push_core(), "B");
        let idle = Uuid::new_v4();
        let d = core.begin_tick(&[input(going, 0.0, 0.0, false), input(idle, 10.0, 0.0, true)]);
        assert!(
            d.interrupts
                .iter()
                .any(|i| i.robot_id == going && matches!(i.interrupt, Interrupt::Pause)),
            "{:?}",
            d.interrupts
        );
        assert_eq!(moves_sent(&d, idle), ["W1"]);
        assert_eq!(moves_sent(&d, going), Vec::<String>::new());
    }

    /// An idle robot in the way of the one moved aside is moved in turn, to a
    /// wait node off that one's way, and the one already moving is not moved
    /// again: a row of idle robots clears one after another.
    #[test]
    fn idle_robots_in_a_row_are_moved_one_after_another() {
        let (mut core, going) = on_its_way(push_core(), "B");
        let (first, second) = (Uuid::new_v4(), Uuid::new_v4());
        let d = core.begin_tick(&[
            input(going, 0.0, 0.0, false),
            input(first, 10.0, 0.0, true),
            input(second, 10.0, 10.0, true),
        ]);
        assert_eq!(moves_sent(&d, first), ["W2"], "W1 is taken by the second");
        let move_aside = d.dispatches.iter().find(|d| d.robot_id == first).unwrap();
        core.confirm_dispatch(move_aside.task_uuid, first);

        let d = core.begin_tick(&[
            input(going, 0.0, 0.0, false),
            input(first, 10.0, 0.0, false),
            input(second, 10.0, 10.0, true),
        ]);
        assert_eq!(moves_sent(&d, second), ["W3"], "off the first's way to W2");
        assert_eq!(moves_sent(&d, first), Vec::<String>::new());
    }

    /// A wait node on the way the waiting robot has still to go is passed over:
    /// the idle robot parked there would block it further on.
    #[test]
    fn an_idle_robot_is_not_moved_onto_the_waiting_robots_way() {
        let (mut core, going) = on_its_way(push_core(), "W2");
        let idle = Uuid::new_v4();
        let d = core.begin_tick(&[input(going, 0.0, 0.0, false), input(idle, 10.0, 0.0, true)]);
        assert_eq!(moves_sent(&d, idle), ["W3"], "W1 lies on the way to W2");
    }

    /// With no wait node to go to, the idle robot stays and the robot on its way
    /// waits.
    #[test]
    fn an_idle_robot_with_no_wait_node_to_go_to_stays() {
        let (mut core, going) = on_its_way(core_with_world(), "B");
        let idle = Uuid::new_v4();
        let d = core.begin_tick(&[input(going, 0.0, 0.0, false), input(idle, 10.0, 0.0, true)]);
        assert!(d.dispatches.is_empty(), "{:?}", d.dispatches);
        assert!(
            d.interrupts
                .iter()
                .any(|i| i.robot_id == going && matches!(i.interrupt, Interrupt::Pause))
        );
    }

    /// Two robots routed into ZM from opposite ends, after the tick that held the
    /// second back. Returns the core, the robot let through and the robot held.
    fn contended() -> (FleetCore, Uuid, Uuid) {
        let mut core = core_with_world();
        let (m1, _) = nav_mission_to("B");
        let (m2, _) = nav_mission_to("A");
        core.submit_mission(m1).unwrap();
        core.submit_mission(m2).unwrap();
        let r1 = Uuid::new_v4();
        let r2 = Uuid::new_v4();
        let d1 = core.begin_tick(&[input(r1, 0.0, 0.0, true), input(r2, 20.0, 0.0, true)]);
        for intent in &d1.dispatches {
            core.confirm_dispatch(intent.task_uuid, intent.robot_id);
        }
        let d2 = core.begin_tick(&[input(r1, 0.0, 0.0, false), input(r2, 20.0, 0.0, false)]);
        assert_eq!(d2.interrupts.len(), 1);
        (core, r1, r2)
    }

    fn sole_interrupt(decision: &TickDecision) -> (Uuid, Interrupt) {
        assert_eq!(decision.interrupts.len(), 1, "{:?}", decision.interrupts);
        let intent = &decision.interrupts[0];
        (intent.robot_id, intent.interrupt.clone())
    }

    /// Pause goes out once, on the edge. One the robot did not take is sent again
    /// on the next tick, or the robot drives on into the zone it was held out of.
    #[test]
    fn an_undelivered_pause_is_sent_again() {
        let (mut core, r1, r2) = contended();
        let still = [input(r1, 0.0, 0.0, false), input(r2, 20.0, 0.0, false)];
        assert!(core.begin_tick(&still).interrupts.is_empty());

        core.interrupt_undelivered(r2, &Interrupt::Pause);
        assert_eq!(
            sole_interrupt(&core.begin_tick(&still)),
            (r2, Interrupt::Pause)
        );
    }

    /// The same for the Resume that releases a robot once its zone is free: lost,
    /// it would leave the robot held with no edge left to release it.
    #[test]
    fn an_undelivered_resume_is_sent_again() {
        let (mut core, r1, r2) = contended();
        // r1 has crossed to B and asks for nothing more; ZM is free for r2.
        let crossed = [input(r1, 20.0, 0.0, false), input(r2, 20.0, 0.0, false)];
        assert_eq!(
            sole_interrupt(&core.begin_tick(&crossed)),
            (r2, Interrupt::Resume)
        );
        assert!(core.begin_tick(&crossed).interrupts.is_empty());

        core.interrupt_undelivered(r2, &Interrupt::Resume);
        assert_eq!(
            sole_interrupt(&core.begin_tick(&crossed)),
            (r2, Interrupt::Resume)
        );
    }

    /// A robot whose task ends while traffic holds it is let go: its next route
    /// may be granted at once, which sends no Resume, and nothing else would
    /// release the old Pause.
    #[test]
    fn a_robot_held_by_traffic_is_released_when_its_task_ends() {
        let mut core = core_with_world();
        let (m1, _) = nav_mission_to("B");
        let (m2, _) = nav_mission_to("A");
        let m2_id = m2.id().as_uuid();
        core.submit_mission(m1).unwrap();
        core.submit_mission(m2).unwrap();
        let r1 = Uuid::new_v4();
        let r2 = Uuid::new_v4();
        let d1 = core.begin_tick(&[input(r1, 0.0, 0.0, true), input(r2, 20.0, 0.0, true)]);
        for intent in &d1.dispatches {
            core.confirm_dispatch(intent.task_uuid, intent.robot_id);
        }
        let still = [input(r1, 0.0, 0.0, false), input(r2, 20.0, 0.0, false)];
        let d2 = core.begin_tick(&still);
        assert_eq!(sole_interrupt(&d2).1, Interrupt::Pause);
        let held = sole_interrupt(&d2).0;
        let held_mission = if held == r2 {
            m2_id
        } else {
            unreachable!("r2 is the one held")
        };

        core.cancel_mission(held_mission).unwrap();
        let resumed = core
            .begin_tick(&still)
            .interrupts
            .iter()
            .any(|i| i.robot_id == held && i.interrupt == Interrupt::Resume);
        assert!(resumed, "the held robot was never released");

        // A release the robot did not take goes out again.
        core.interrupt_undelivered(held, &Interrupt::Resume);
        let again = core
            .begin_tick(&still)
            .interrupts
            .iter()
            .any(|i| i.robot_id == held && i.interrupt == Interrupt::Resume);
        assert!(again, "the lost release was not sent again");
    }

    /// A Resume lost after the robot's task resolved re-arms nothing: a held edge
    /// left behind would swallow the Pause of the robot's next route.
    #[test]
    fn an_undelivered_resume_after_the_route_ended_arms_nothing() {
        let mut core = core_with_world();
        let robot = Uuid::new_v4();
        core.interrupt_undelivered(robot, &Interrupt::Resume);
        assert!(!core.paused.contains(&robot));
    }

    #[test]
    fn tripped_robot_in_flight_task_is_failed_and_unpinned() {
        let mut core = core_with_world();
        let (mission, task_uuid) = nav_mission_to("B");
        core.submit_mission(mission).unwrap();
        let robot = Uuid::new_v4();

        let d1 = core.begin_tick(&[input(robot, 0.0, 0.0, true)]);
        assert_eq!(d1.dispatches.len(), 1);
        core.confirm_dispatch(task_uuid, robot);

        // Breaker trips with the task still in flight and no terminal event —
        // the sweep must fail the task instead of pinning it forever.
        let mut tripped = input(robot, 0.0, 0.0, false);
        tripped.tripped = true;
        core.begin_tick(&[tripped]);
        assert!(event_names(&core).contains(&"TaskFailed"));

        // The pin is gone — the task resolved (as failed) instead of staying
        // in flight forever behind a robot that will never report it.
        assert!(core.task_robot.is_empty());
    }

    // ── World swap by reservation (ADR-039 Amendment 4) ─────────────────────

    fn parts_of(graph: RouteGraph, zones: Vec<Zone>) -> WorldParts {
        WorldParts {
            planner: Box::new(AstarRouter::new(graph.clone())),
            graph,
            zones,
            ports: Vec::new(),
            equipments: Vec::new(),
            protocols: Vec::new(),
            map: "m1".to_owned(),
            chargers: Vec::new(),
        }
    }

    /// A new world that drops A and runs on from B to C (20, 10), with `from` as
    /// its first node: `M` keeps M (10 m from A), `B` starts at B (20 m from A).
    fn world_without_a(from: &str) -> (RouteGraph, Vec<Zone>) {
        let mut nodes = vec![node("B", 20.0, 0.0), node("C", 20.0, 10.0)];
        let mut links = two_way("BC", "B", "C").to_vec();
        if from == "M" {
            nodes.push(node("M", 10.0, 0.0));
            links.extend(two_way("MB", "M", "B"));
        }
        (
            RouteGraph::from_nodes_and_links(nodes, &links),
            vec![square_zone("ZB", 15.0, 25.0)],
        )
    }

    /// An idle robot the new world would leave off the graph is moved, before the
    /// swap, to the nearest node on the new network; the swap waits until it
    /// arrives and then goes ahead.
    #[test]
    fn an_idle_robot_is_moved_onto_the_new_network_before_the_swap() {
        let mut core = core_with_world();
        let robot = Uuid::new_v4();
        let (graph, zones) = world_without_a("M");
        core.reserve_world(parts_of(graph, zones));

        let decision = core.begin_tick(&[input(robot, 0.0, 0.0, true)]);
        assert_eq!(decision.dispatches.len(), 1);
        let park = &decision.dispatches[0];
        assert_eq!(park.spec.target.as_ref().map(TaskBinding::place), Some("M"));
        assert_eq!(core.swap_blockers().parking, vec![robot]);
        core.confirm_dispatch(park.task_uuid, robot);

        let mut arrived = input(robot, 10.0, 0.0, false);
        arrived.task_events.push(RobotTaskEvent::TaskCompleted {
            robot_id: robot,
            task_id: park.task_uuid,
        });
        core.begin_tick(&[arrived]);
        assert!(core.world_reserved(), "the swap waited for the move");
        assert!(core.swap_blockers().is_empty());

        core.begin_tick(&[input(robot, 10.0, 0.0, true)]);
        assert!(!core.world_reserved(), "then it goes ahead");
        assert!(off_graph_alarm(&core, robot).is_none());
    }

    /// A robot that reports on its state stream drives the park move as the task
    /// it is on and lists it as finished there; the move is the fleet's own and
    /// ends the same way.
    #[test]
    fn a_park_move_ends_on_the_robots_state_report() {
        let mut core = core_with_world();
        let robot = Uuid::new_v4();
        let (graph, zones) = world_without_a("M");
        core.reserve_world(parts_of(graph, zones));
        let decision = core.begin_tick(&[input(robot, 0.0, 0.0, true)]);
        let park = decision.dispatches[0].task_uuid;
        core.confirm_dispatch(park, robot);

        let mut driving = input(robot, 5.0, 0.0, false);
        driving.reported_task = Some(park);
        driving.reported_executing = Some(park);
        core.begin_tick(&[driving]);
        assert_eq!(task_mismatch(&core, robot), None);

        let mut arrived = input(robot, 10.0, 0.0, true);
        arrived.reported_completed = vec![park];
        core.begin_tick(&[arrived.clone()]);
        assert!(core.swap_blockers().is_empty());
        core.begin_tick(&[arrived]);
        assert!(!core.world_reserved(), "the swap went ahead");
    }

    /// A robot whose nearest node on the new network is past the park limit is
    /// not moved and does not hold the swap back; after the swap it stands off
    /// the graph for a person to deal with.
    #[test]
    fn a_robot_too_far_from_the_new_network_is_left_for_the_off_graph_check() {
        let mut core = core_with_world();
        let robot = Uuid::new_v4();
        let (graph, zones) = world_without_a("B");
        core.reserve_world(parts_of(graph, zones));

        let decision = core.begin_tick(&[input(robot, 0.0, 0.0, true)]);
        assert!(
            decision.dispatches.is_empty(),
            "20 m is past the 10 m limit"
        );
        assert!(!core.world_reserved(), "nothing held the swap back");
        assert!(off_graph_alarm(&core, robot).is_some());
    }

    /// A robot on its way to the new network is not given other work.
    #[test]
    fn a_robot_being_moved_before_the_swap_takes_no_other_work() {
        let mut core = core_with_world();
        let robot = Uuid::new_v4();
        let (graph, zones) = world_without_a("M");
        core.reserve_world(parts_of(graph, zones));
        let park = core.begin_tick(&[input(robot, 0.0, 0.0, true)]).dispatches[0].task_uuid;

        core.withdraw_world();
        let (mission, _) = nav_mission_to("B");
        core.submit_mission(mission).unwrap();
        let decision = core.begin_tick(&[input(robot, 0.0, 0.0, true)]);
        assert!(
            decision.dispatches.iter().all(|d| d.task_uuid == park),
            "only the move goes out while it is not yet accepted"
        );
    }

    /// The line world without B.
    fn short_world() -> (RouteGraph, Vec<Zone>) {
        let graph = RouteGraph::from_nodes_and_links(
            vec![node("A", 0.0, 0.0), node("M", 10.0, 0.0)],
            &two_way("AM", "A", "M"),
        );
        (graph, vec![square_zone("ZA", -5.0, 5.0)])
    }

    /// A core with one mission under way on robot `r1`.
    fn core_with_work_under_way() -> (FleetCore, Uuid, Uuid, Uuid) {
        let mut core = core_with_world();
        let (mission, leg) = nav_mission_to("M");
        let mission_id = mission.id().as_uuid();
        core.submit_mission(mission).unwrap();
        let r1 = Uuid::new_v4();
        let d1 = core.begin_tick(&[input(r1, 0.0, 0.0, true)]);
        assert_eq!(d1.dispatches.len(), 1);
        core.confirm_dispatch(leg, r1);
        core.finish_tick();
        (core, r1, leg, mission_id)
    }

    #[test]
    fn a_reserved_world_waits_for_the_mission_under_way_and_holds_back_new_ones() {
        let (mut core, r1, leg, under_way) = core_with_work_under_way();
        let (graph, zones) = line_world();
        core.reserve_world(parts_of(graph, zones));
        let (waiting, _) = nav_mission_to("A");
        core.submit_mission(waiting).unwrap();

        // A free robot gets nothing: the waiting mission starts on the new world.
        let r2 = Uuid::new_v4();
        let d2 = core.begin_tick(&[input(r1, 5.0, 0.0, false), input(r2, 0.0, 0.0, true)]);
        assert!(d2.dispatches.iter().all(|d| d.robot_id != r2), "{d2:?}");
        core.finish_tick();
        assert!(core.world_reserved());
        assert_eq!(core.swap_blockers().missions, vec![under_way]);

        // The mission under way finishes on the old world, then the swap comes.
        let mut done = input(r1, 10.0, 0.0, true);
        done.task_events.push(RobotTaskEvent::TaskStarted {
            robot_id: r1,
            task_id: leg,
        });
        done.task_events.push(RobotTaskEvent::TaskCompleted {
            robot_id: r1,
            task_id: leg,
        });
        core.begin_tick(&[done, input(r2, 0.0, 0.0, true)]);
        core.finish_tick();
        let d4 = core.begin_tick(&[input(r1, 10.0, 0.0, true), input(r2, 0.0, 0.0, true)]);
        assert!(
            !core.world_reserved(),
            "swapped once nothing ran on the old world"
        );
        assert_eq!(d4.dispatches.len(), 1, "the waiting mission starts: {d4:?}");
    }

    #[test]
    fn a_reserved_world_brings_its_layout_to_the_swap_and_a_live_override_leaves_it_alone() {
        let (mut core, r1, leg, _) = core_with_work_under_way();
        assert_eq!(core.layout(), None, "a world given no map has no layout");
        let (graph, zones) = line_world();
        core.reserve_world(parts_of(graph, zones));
        let next = core
            .reserved_layout()
            .cloned()
            .expect("a reserved world drawn on a map has a layout");
        assert_eq!(next.map, "m1");

        // The bytes are made again from the world, and they are what the hash names.
        let bundle = core
            .layout_bundle(&next.hash)
            .expect("the reserved bundle is served ahead of the swap");
        assert_eq!(bundle.identity(), next);
        assert!(core.layout_bundle("not-a-hash").is_none());

        core.set_overrides(Overrides::from_wire([("node", "A", false)]));
        assert_eq!(
            core.reserved_layout(),
            Some(&next),
            "a live override stays out of the bundle"
        );

        let mut done = input(r1, 10.0, 0.0, true);
        done.task_events.push(RobotTaskEvent::TaskStarted {
            robot_id: r1,
            task_id: leg,
        });
        done.task_events.push(RobotTaskEvent::TaskCompleted {
            robot_id: r1,
            task_id: leg,
        });
        core.begin_tick(&[done]);
        core.finish_tick();
        core.begin_tick(&[input(r1, 10.0, 0.0, true)]);
        assert!(!core.world_reserved());
        assert_eq!(
            core.layout(),
            Some(&next),
            "the layout swapped in with its world"
        );
        assert_eq!(core.reserved_layout(), None);
        assert_eq!(
            core.layout_bundle(&next.hash).map(|b| b.identity()),
            Some(next)
        );
    }

    #[test]
    fn a_waiting_mission_whose_target_the_new_world_lacks_is_cancelled_at_the_swap() {
        let mut core = core_with_world();
        let (mission, _) = nav_mission_to("B");
        let id = mission.id();
        core.submit_mission(mission).unwrap();

        let (graph, zones) = short_world();
        core.reserve_world(parts_of(graph, zones));
        core.begin_tick(&[]);
        assert!(
            !core.world_reserved(),
            "nothing ran, so the swap came at once"
        );
        let state = core
            .missions()
            .iter()
            .find(|m| m.id() == id)
            .unwrap()
            .state();
        assert_eq!(state, MissionState::Cancelled);
    }

    #[test]
    fn a_waiting_mission_whose_target_the_new_world_marks_no_stop_is_cancelled_at_the_swap() {
        for mark in [node_constraint::NO_STOP, node_constraint::CHARGING_ONLY] {
            let mut core = core_with_world();
            let (mission, _) = nav_mission_to("B");
            let id = mission.id();
            core.submit_mission(mission).unwrap();
            let (waiting, _) = nav_mission_to("M");
            let kept = waiting.id();
            core.submit_mission(waiting).unwrap();

            let (graph, zones) = line_world();
            let mut nodes: Vec<RouteNode> = graph.nodes().cloned().collect();
            nodes
                .iter_mut()
                .filter(|n| n.id == "B")
                .for_each(|n| n.constraints = vec![mark.into()]);
            let marked = RouteGraph::from_nodes_and_links(nodes, graph.links());
            core.reserve_world(parts_of(marked, zones));
            core.begin_tick(&[]);
            assert!(!core.world_reserved(), "{mark}");
            let state = |id| {
                core.missions()
                    .iter()
                    .find(|m| m.id() == id)
                    .unwrap()
                    .state()
            };
            assert_eq!(state(id), MissionState::Cancelled, "{mark}");
            assert_ne!(state(kept), MissionState::Cancelled, "{mark}");
        }
    }

    #[test]
    fn a_withdrawn_reservation_reopens_the_gate() {
        let (mut core, r1, _, _) = core_with_work_under_way();
        let (graph, zones) = short_world();
        core.reserve_world(parts_of(graph, zones));
        let (waiting, _) = nav_mission_to("A");
        core.submit_mission(waiting).unwrap();
        assert!(core.withdraw_world());

        let r2 = Uuid::new_v4();
        let d = core.begin_tick(&[input(r1, 5.0, 0.0, false), input(r2, 0.0, 0.0, true)]);
        assert!(d.dispatches.iter().any(|d| d.robot_id == r2), "{d:?}");
        assert!(!core.world_reserved());
    }

    /// No charge cycle begins while a swap is reserved: it would dock at a
    /// charger the new world may not have and hold the swap back.
    #[test]
    fn no_charge_cycle_begins_while_a_swap_is_reserved() {
        let mut core = charge_core();
        let (mission, leg) = nav_mission_to("M");
        core.submit_mission(mission).unwrap();
        let r1 = Uuid::new_v4();
        let d1 = core.begin_tick(&[input(r1, 0.0, 0.0, true)]);
        assert_eq!(d1.dispatches.len(), 1);
        core.confirm_dispatch(leg, r1);
        core.finish_tick();

        let (graph, zones) = line_world();
        core.reserve_world(parts_of(graph, zones));
        let low = Uuid::new_v4();
        let d2 = core.begin_tick(&[
            input(r1, 5.0, 0.0, false),
            charge_input(low, 0.0, 0.0, true, 0.1, vec![]),
        ]);
        assert!(d2.dispatches.iter().all(|d| d.robot_id != low), "{d2:?}");
        assert!(core.charging_robots().is_empty());
    }

    /// An order that arrives while a swap is reserved is judged on the world it
    /// will run on.
    #[test]
    fn an_order_during_a_reservation_is_judged_on_the_reserved_world() {
        let (mut core, r1, _, _) = core_with_work_under_way();
        let (graph, zones) = short_world();
        core.reserve_world(parts_of(graph, zones));
        let inputs = [input(r1, 5.0, 0.0, false)];
        let move_to = |id: &str, place: &str| {
            HostOrder::from_intent(
                id.to_owned(),
                OrderIntent::Move {
                    destination: place.to_owned(),
                    robot: None,
                },
            )
        };

        let gone = core.submit_console_order(move_to("o-1", "B"), &inputs);
        assert!(
            matches!(
                gone,
                ProcessOutcome::Rejected {
                    reason: RejectionReason::DestinationUnavailable,
                    ..
                }
            ),
            "{gone:?}"
        );
        let kept = core.submit_console_order(move_to("o-2", "A"), &inputs);
        assert!(matches!(kept, ProcessOutcome::Accepted { .. }), "{kept:?}");
        assert!(core.world_reserved(), "judging lent the world back");
    }

    // ── Energy policy ───────────────────────────────────────────────────────

    use probe_charger::{ChargerStatus, StubCharger};
    use probe_fleet_interface::RobotTaskEvent;

    /// Core with the line world + one charger at node B (20, 0), low/target
    /// `SoC` = 0.3 / 0.9.
    fn charge_core() -> FleetCore {
        let (graph, zones) = line_world();
        FleetCore::new(
            Box::new(GreedyScheduler::new()),
            Box::new(AstarRouter::new(graph.clone())),
            Box::new(BasicTrafficManager::new()),
        )
        .with_world(graph, zones)
        .with_charger(Box::new(StubCharger::new("dock", (20.0, 0.0), 7_000.0)))
        .with_energy_policy(0.3, 0.9)
    }

    fn charge_input(
        robot_id: Uuid,
        x: f64,
        y: f64,
        available: bool,
        battery: f64,
        events: Vec<RobotTaskEvent>,
    ) -> RobotInput {
        RobotInput {
            robot_id,
            serial_number: None,
            capabilities: nav_caps(),
            available,
            silent: false,
            tripped: false,
            battery,
            position: (x, y),
            localized: true,
            paused: false,
            task_events: events,
            reported_task: None,
            reported_executing: None,
            route_next: None,
            theta: 0.0,
            run_state: RobotRunState::Idle,
            reported_mission: None,
            reported_completed: Vec::new(),
            reported_alarms: Vec::new(),
            reported_fault: RobotFaultState::None,
            reported_load: None,
            longer_side_m: None,
            handover: HandoverInput::default(),
        }
    }

    fn dock_status(core: &FleetCore) -> ChargerStatus {
        core.charger_readouts()[0].1.status
    }

    #[test]
    fn low_soc_idle_robot_is_dispatched_to_a_reserved_charger() {
        let mut core = charge_core();
        let robot = Uuid::new_v4();

        // Idle robot at A with 20% battery (< 0.3 low threshold).
        let decision = core.begin_tick(&[charge_input(robot, 0.0, 0.0, true, 0.2, vec![])]);

        assert_eq!(decision.dispatches.len(), 1, "should dispatch a charge nav");
        let intent = &decision.dispatches[0];
        assert_eq!(intent.robot_id, robot);
        assert_eq!(intent.spec.task_type, "navigate");
        assert_eq!(
            intent.spec.target.as_ref().map(TaskBinding::place),
            Some("B")
        );
        // Route to the dock was planned + attached.
        let route = intent.spec.parameters.get("route").unwrap();
        assert_eq!(route, &serde_json::json!(["A", "M", "B"]));
        // Charger was reserved for the robot.
        assert_eq!(dock_status(&core), ChargerStatus::Reserved);
    }

    /// [`charge_core`] with `edit` applied to its nodes and `zones` drawn.
    fn charge_core_with(edit: impl Fn(&mut Vec<RouteNode>), zones: Vec<Zone>) -> FleetCore {
        let mut nodes = vec![
            node("A", 0.0, 0.0),
            node("M", 10.0, 0.0),
            node("B", 20.0, 0.0),
        ];
        edit(&mut nodes);
        let graph = RouteGraph::from_nodes_and_links(
            nodes,
            &[two_way("AM", "A", "M"), two_way("MB", "M", "B")].concat(),
        );
        FleetCore::new(
            Box::new(GreedyScheduler::new()),
            Box::new(AstarRouter::new(graph.clone())),
            Box::new(BasicTrafficManager::new()),
        )
        .with_world(graph, zones)
        .with_charger(Box::new(StubCharger::new("dock", (20.0, 0.0), 7_000.0)))
        .with_energy_policy(0.3, 0.9)
    }

    /// A charger stands on the node nearest it. Where no robot may be sent
    /// there — the node drawn no-stop, switched off or inside a safety zone — the
    /// charger is passed over rather than another node taken for its contact,
    /// and an alarm says why the robot that needs charging waits.
    #[test]
    fn a_charger_whose_node_no_robot_may_stand_on_is_passed_over() {
        let safety = Zone {
            polygon: Polygon::new(vec![[18.0, -2.0], [22.0, -2.0], [22.0, 2.0], [18.0, 2.0]]),
            tags: vec![ZoneTaxonomy::Safety],
            ..square_zone("S", 0.0, 0.0)
        };
        let mut switched_off = charge_core();
        switched_off.set_overrides(Overrides::from_wire([("node", "B", false)]));
        let no_stop = charge_core_with(
            |nodes| {
                nodes[2]
                    .constraints
                    .push(node_constraint::NO_STOP.to_owned());
            },
            vec![],
        );
        let cases = [
            ("no-stop", no_stop),
            ("switched off", switched_off),
            ("safety", charge_core_with(|_| {}, vec![safety])),
        ];
        for (why, mut core) in cases {
            let robot = Uuid::new_v4();
            for _ in 0..2 {
                let d = core.begin_tick(&[charge_input(robot, 10.0, 0.0, true, 0.2, vec![])]);
                assert!(d.dispatches.is_empty(), "{why}: {:?}", d.dispatches);
                assert!(core.charging_robots().is_empty(), "{why}");
                assert_eq!(dock_status(&core), ChargerStatus::Available, "{why}");
            }
            let alarm = standing(&core, CHARGE_HELD_UNFIT_CODE, robot).expect(why);
            assert_eq!(alarm.params["variant"], "closed", "{why}");
        }
    }

    /// A charge drive no route reaches is not sent: the charger is let go and
    /// the cycle counts as failed, so the robot waits and tries another charger
    /// first, rather than a drive without a route going out.
    #[test]
    fn a_charge_drive_no_route_reaches_is_not_sent() {
        let mut core = charge_core();
        core.set_overrides(Overrides::from_wire([("link", "MB", false)]));
        let robot = Uuid::new_v4();
        for _ in 0..2 {
            let d = core.begin_tick(&[charge_input(robot, 0.0, 0.0, true, 0.2, vec![])]);
            assert!(d.dispatches.is_empty(), "{:?}", d.dispatches);
            assert!(core.charging_robots().is_empty());
            assert_eq!(dock_status(&core), ChargerStatus::Available);
        }
        let alarm = standing(&core, CHARGE_FAILED_CODE, robot).expect("raised");
        assert_eq!(alarm.params["charger"], "dock");

        // A drive sent while a route reached is not sent again without one.
        let mut core = charge_core();
        let robot = Uuid::new_v4();
        let low = || charge_input(robot, 0.0, 0.0, true, 0.2, vec![]);
        assert_eq!(core.begin_tick(&[low()]).dispatches.len(), 1);
        core.set_overrides(Overrides::from_wire([("link", "MB", false)]));
        let d = core.begin_tick(&[low()]);
        assert!(d.dispatches.is_empty(), "{:?}", d.dispatches);
        assert!(core.charging_robots().is_empty());
        assert_eq!(dock_status(&core), ChargerStatus::Available);
        assert!(standing(&core, CHARGE_FAILED_CODE, robot).is_some());
    }

    #[test]
    fn healthy_robot_is_not_sent_to_charge() {
        let mut core = charge_core();
        let robot = Uuid::new_v4();
        // 80% battery — well above the low threshold.
        let decision = core.begin_tick(&[charge_input(robot, 0.0, 0.0, true, 0.8, vec![])]);
        assert!(decision.dispatches.is_empty());
        assert_eq!(dock_status(&core), ChargerStatus::Available);
    }

    #[test]
    fn full_charge_cycle_reserve_dock_charge_release() {
        let mut core = charge_core();
        let robot = Uuid::new_v4();

        // Tick 1: low `SoC` idle → reserve + nav-to-dock dispatch.
        let d1 = core.begin_tick(&[charge_input(robot, 0.0, 0.0, true, 0.2, vec![])]);
        assert_eq!(d1.dispatches.len(), 1);
        let nav_task = d1.dispatches[0].task_uuid;
        core.confirm_dispatch(nav_task, robot);
        assert_eq!(dock_status(&core), ChargerStatus::Reserved);

        // Tick 2: robot arrived at the dock (nav completed) → command Charge +
        // emit the parked-charge dispatch.
        let d2 = core.begin_tick(&[charge_input(
            robot,
            20.0,
            0.0,
            true,
            0.2,
            vec![RobotTaskEvent::TaskCompleted {
                robot_id: robot,
                task_id: nav_task,
            }],
        )]);
        assert_eq!(dock_status(&core), ChargerStatus::Charging);
        assert_eq!(d2.dispatches.len(), 1, "should dispatch the charge task");
        let charge_task = d2.dispatches[0].task_uuid;
        assert_eq!(d2.dispatches[0].spec.task_type, "charge");
        core.confirm_dispatch(charge_task, robot);

        // Tick 3: still charging, `SoC` below target → no stop yet.
        let d3 = core.begin_tick(&[charge_input(robot, 20.0, 0.0, false, 0.5, vec![])]);
        assert!(d3.interrupts.is_empty());
        assert_eq!(dock_status(&core), ChargerStatus::Charging);

        // Tick 4: `SoC` reached target → release charger + stop the robot.
        let d4 = core.begin_tick(&[charge_input(robot, 20.0, 0.0, false, 0.95, vec![])]);
        assert_eq!(dock_status(&core), ChargerStatus::Available);
        assert_eq!(d4.interrupts.len(), 1);
        assert!(matches!(
            d4.interrupts[0].interrupt,
            Interrupt::CancelTask { task_id } if task_id == charge_task
        ));

        // Tick 5: the robot freed itself (CancelTask ack) → assignment cleared,
        // robot is eligible for work again.
        let _d5 = core.begin_tick(&[charge_input(
            robot,
            20.0,
            0.0,
            true,
            0.95,
            vec![RobotTaskEvent::TaskFailed {
                door: None,
                robot_id: robot,
                task_id: charge_task,
                error: "cancelled".into(),
                handshake: None,
                attempt: 0,
            }],
        )]);

        // The event log tells the charge story (and no synthetic task events
        // leaked into the mission stream).
        let names = event_names(&core);
        assert!(names.contains(&"ChargingStarted"));
        assert!(names.contains(&"ChargingCompleted"));
        assert!(!names.contains(&"TaskFailed"));
        assert!(!names.contains(&"TaskCompleted"));

        // A subsequent low-`SoC` robot can reserve the charger once the charged
        // robot has left it, proving it was released.
        let other = Uuid::new_v4();
        let d6 = core.begin_tick(&[
            charge_input(robot, 10.0, 0.0, true, 0.95, vec![]),
            charge_input(other, 0.0, 0.0, true, 0.1, vec![]),
        ]);
        assert_eq!(d6.dispatches.len(), 1);
        assert_eq!(d6.dispatches[0].robot_id, other);
        assert_eq!(dock_status(&core), ChargerStatus::Reserved);
    }

    /// A charger a robot stands on is not free for another, though no cycle of
    /// the fleet's holds it: the robot that charged there, or one restarted on
    /// it, is in the dock the other would drive into. See ADR-095.
    #[test]
    fn a_charger_a_robot_stands_on_is_not_given_to_another() {
        let mut core = charge_core();
        let (standing, other) = (Uuid::new_v4(), Uuid::new_v4());
        let d = core.begin_tick(&[
            charge_input(standing, 20.0, 0.0, true, 0.95, vec![]),
            charge_input(other, 0.0, 0.0, true, 0.1, vec![]),
        ]);
        assert!(d.dispatches.is_empty(), "{:?}", d.dispatches);
        assert_eq!(dock_status(&core), ChargerStatus::Available);
    }

    /// A robot that needs charge while it stands on a charger it fits charges
    /// there: the charge goes out with no drive, and the cycle starts as on an
    /// arrival. See ADR-095.
    #[test]
    fn a_robot_low_on_its_charger_charges_where_it_stands() {
        let mut core = charge_core();
        let robot = Uuid::new_v4();
        let d = core.begin_tick(&[charge_input(robot, 20.0, 0.0, true, 0.2, vec![])]);
        assert_eq!(d.dispatches.len(), 1, "{:?}", d.dispatches);
        assert_eq!(d.dispatches[0].spec.task_type, "charge");
        assert_eq!(dock_status(&core), ChargerStatus::Charging);
        assert!(event_names(&core).contains(&"ChargingStarted"));

        let charge_task = d.dispatches[0].task_uuid;
        core.confirm_dispatch(charge_task, robot);
        let d = core.begin_tick(&[charge_input(robot, 20.0, 0.0, false, 0.95, vec![])]);
        assert!(matches!(
            d.interrupts[..],
            [InterruptIntent { interrupt: Interrupt::CancelTask { task_id }, .. }] if task_id == charge_task
        ));
    }

    /// Of two free chargers, a robot standing on one charges on that one, though
    /// the other comes first.
    #[test]
    fn a_robot_on_a_charger_takes_that_one_before_another() {
        let (graph, zones) = line_world();
        let mut core = FleetCore::new(
            Box::new(GreedyScheduler::new()),
            Box::new(AstarRouter::new(graph.clone())),
            Box::new(BasicTrafficManager::new()),
        )
        .with_world(graph, zones)
        .with_charger(Box::new(StubCharger::new("first", (0.0, 0.0), 7_000.0)))
        .with_charger(Box::new(StubCharger::new("dock", (20.0, 0.0), 7_000.0)))
        .with_energy_policy(0.3, 0.9);
        let robot = Uuid::new_v4();
        let d = core.begin_tick(&[charge_input(robot, 20.0, 0.0, true, 0.2, vec![])]);
        assert_eq!(d.dispatches.len(), 1);
        assert_eq!(d.dispatches[0].spec.task_type, "charge");
        assert_eq!(core.charger_occupants().get("dock"), Some(&robot));
    }

    /// The line world with the charger at `B`, `A` a service point and `M` inside
    /// a wait zone: both are wait nodes, `M` the nearer to the charger.
    fn wait_core() -> FleetCore {
        let (graph, mut zones) = line_world();
        let mut nodes: Vec<RouteNode> = graph.nodes().cloned().collect();
        for n in &mut nodes {
            n.service_point = n.id == "A";
        }
        let graph = RouteGraph::from_nodes_and_links(nodes, graph.links());
        for zone in &mut zones {
            if zone.id == "ZM" {
                zone.tags = vec![probe_world::ZoneTaxonomy::Wait];
            }
        }
        FleetCore::new(
            Box::new(GreedyScheduler::new()),
            Box::new(AstarRouter::new(graph.clone())),
            Box::new(BasicTrafficManager::new()),
        )
        .with_world(graph, zones)
        .with_charger(Box::new(StubCharger::new("dock", (20.0, 0.0), 7_000.0)))
        .with_energy_policy(0.3, 0.9)
    }

    /// A charged robot with no work leaves the charger for the nearest wait node,
    /// and the charger is free for the next robot once it has. See ADR-095.
    #[test]
    fn a_charged_robot_leaves_the_charger_for_the_nearest_wait_node() {
        let mut core = wait_core();
        let robot = Uuid::new_v4();
        let d = core.begin_tick(&[charge_input(robot, 20.0, 0.0, true, 0.95, vec![])]);
        assert_eq!(d.dispatches.len(), 1, "{:?}", d.dispatches);
        let drive = &d.dispatches[0];
        assert_eq!(drive.spec.task_type, "navigate");
        assert_eq!(
            drive.spec.target.as_ref().map(TaskBinding::place),
            Some("M")
        );
        core.confirm_dispatch(drive.task_uuid, robot);

        let arrived = RobotTaskEvent::TaskCompleted {
            robot_id: robot,
            task_id: drive.task_uuid,
        };
        let other = Uuid::new_v4();
        let d = core.begin_tick(&[
            charge_input(robot, 10.0, 0.0, true, 0.95, vec![arrived]),
            charge_input(other, 0.0, 0.0, true, 0.1, vec![]),
        ]);
        assert!(
            d.dispatches.iter().all(|d| d.robot_id != robot),
            "it stays at the wait node"
        );
        assert!(
            d.dispatches.iter().any(|d| d.robot_id == other),
            "the charger is free"
        );
    }

    /// A robot checks itself after a charge before it reports the charge's end.
    /// Until that end arrives the fleet gives it no work and sends it to no wait
    /// node, with nothing of its own to judge: the charge task is still the
    /// robot's. Once the end arrives the robot takes the work. See ADR-090.
    #[test]
    fn a_robot_checking_itself_after_a_charge_takes_nothing_until_the_charge_ends() {
        let mut core = wait_core();
        let robot = Uuid::new_v4();
        let d = core.begin_tick(&[charge_input(robot, 20.0, 0.0, true, 0.2, vec![])]);
        assert_eq!(d.dispatches[0].spec.task_type, "charge");
        let charge = d.dispatches[0].task_uuid;
        core.confirm_dispatch(charge, robot);

        // Charged: the fleet stops the charge, and the robot, still on the
        // charge task while it checks, holds back the end.
        let checking = RobotInput {
            reported_executing: Some(charge),
            ..charge_input(robot, 20.0, 0.0, false, 0.95, vec![])
        };
        let d = core.begin_tick(std::slice::from_ref(&checking));
        assert!(sent_to(
            &d,
            robot,
            &Interrupt::CancelTask { task_id: charge }
        ));

        let (mission, _) = nav_mission_to("A");
        core.submit_mission(mission).unwrap();
        for _ in 0..3 {
            let d = core.begin_tick(std::slice::from_ref(&checking));
            assert!(d.dispatches.is_empty(), "{:?}", d.dispatches);
        }

        let ended = RobotTaskEvent::TaskFailed {
            door: None,
            robot_id: robot,
            task_id: charge,
            error: probe_fleet_interface::CANCELLED.to_owned(),
            handshake: None,
            attempt: 0,
        };
        let d = core.begin_tick(&[charge_input(robot, 20.0, 0.0, true, 0.95, vec![ended])]);
        assert_eq!(d.dispatches.len(), 1, "{:?}", d.dispatches);
        assert_eq!(d.dispatches[0].robot_id, robot);
        assert_eq!(
            d.dispatches[0].spec.target.as_ref().map(TaskBinding::place),
            Some("A")
        );
    }

    /// A robot on its way to a wait node is called back when work comes that no
    /// free robot takes: the move is cancelled, and once the robot has let it go
    /// the work goes to it. With no work the move runs on. See ADR-095.
    #[test]
    fn a_robot_on_its_way_to_a_wait_node_is_called_back_for_work() {
        let mut core = wait_core();
        let robot = Uuid::new_v4();
        let d = core.begin_tick(&[charge_input(robot, 20.0, 0.0, true, 0.95, vec![])]);
        let wait = d.dispatches[0].task_uuid;
        core.confirm_dispatch(wait, robot);
        let driving = charge_input(robot, 15.0, 0.0, false, 0.95, vec![]);
        let d = core.begin_tick(std::slice::from_ref(&driving));
        assert!(d.interrupts.is_empty(), "no work, no call back");

        // Work the robot cannot do does not call it back.
        let lift = Task::new(NAVIGATE)
            .with_capability(capability::NAVIGATION)
            .with_capability(capability::LOAD_HANDLING)
            .with_target("M");
        core.submit_mission(Mission::new(
            MissionSpec::new("lift"),
            TaskDag::new(vec![lift]).unwrap(),
        ))
        .unwrap();
        let d = core.begin_tick(std::slice::from_ref(&driving));
        assert!(d.interrupts.is_empty(), "{:?}", d.interrupts);

        let (mission, _) = nav_mission_to("A");
        core.submit_mission(mission).unwrap();
        let d = core.begin_tick(std::slice::from_ref(&driving));
        assert!(
            sent_to(&d, robot, &Interrupt::CancelTask { task_id: wait }),
            "{:?}",
            d.interrupts
        );
        assert!(
            d.dispatches.is_empty(),
            "the work waits for the robot to stop"
        );

        let let_go = RobotTaskEvent::TaskFailed {
            door: None,
            robot_id: robot,
            task_id: wait,
            error: probe_fleet_interface::CANCELLED.to_owned(),
            handshake: None,
            attempt: 0,
        };
        let d = core.begin_tick(&[charge_input(robot, 15.0, 0.0, true, 0.95, vec![let_go])]);
        assert_eq!(d.dispatches.len(), 1, "{:?}", d.dispatches);
        assert_eq!(
            d.dispatches[0].spec.target.as_ref().map(TaskBinding::place),
            Some("A")
        );
    }

    /// A site that keeps charged robots on their chargers sends none away.
    #[test]
    fn a_site_that_keeps_robots_on_their_chargers_sends_none_away() {
        let mut core = wait_core();
        core.set_site_policy(SitePolicy {
            charge_done: ChargeDone::Stay,
            ..SitePolicy::default()
        });
        let robot = Uuid::new_v4();
        let d = core.begin_tick(&[charge_input(robot, 20.0, 0.0, true, 0.95, vec![])]);
        assert!(d.dispatches.is_empty(), "{:?}", d.dispatches);
    }

    /// A wait node another robot stands on is passed over for the next nearest;
    /// with none free the robot stays on its charger, and no alarm stands.
    #[test]
    fn a_wait_node_another_robot_stands_on_is_passed_over() {
        let mut core = wait_core();
        let (robot, at_m, at_a) = (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());
        let d = core.begin_tick(&[
            charge_input(robot, 20.0, 0.0, true, 0.95, vec![]),
            charge_input(at_m, 10.0, 0.0, true, 0.95, vec![]),
        ]);
        assert_eq!(d.dispatches.len(), 1, "{:?}", d.dispatches);
        assert_eq!(
            d.dispatches[0].spec.target.as_ref().map(TaskBinding::place),
            Some("A")
        );

        let mut core = wait_core();
        let d = core.begin_tick(&[
            charge_input(robot, 20.0, 0.0, true, 0.95, vec![]),
            charge_input(at_m, 10.0, 0.0, true, 0.95, vec![]),
            charge_input(at_a, 0.0, 0.0, true, 0.95, vec![]),
        ]);
        assert!(d.dispatches.is_empty(), "{:?}", d.dispatches);
        assert_eq!(core.active_alarms().count(), 0);
    }

    /// A robot whose nearest node is the charger's but that has not reached it
    /// drives there before it charges; one on it charges where it stands.
    #[test]
    fn a_robot_short_of_its_charger_drives_there_before_it_charges() {
        let mut core = charge_core();
        let robot = Uuid::new_v4();
        let d = core.begin_tick(&[charge_input(robot, 16.0, 0.0, true, 0.2, vec![])]);
        assert_eq!(d.dispatches.len(), 1, "{:?}", d.dispatches);
        assert_eq!(d.dispatches[0].spec.task_type, "navigate");
        assert_eq!(dock_status(&core), ChargerStatus::Reserved);
        assert!(!event_names(&core).contains(&"ChargingStarted"));

        let mut core = charge_core();
        let d = core.begin_tick(&[charge_input(robot, 20.0, 0.0, true, 0.2, vec![])]);
        assert_eq!(d.dispatches[0].spec.task_type, "charge");
    }

    /// A wait node another robot's route ends at, whatever its work, is not
    /// free: with the other wait node stood on, the charged robot has none.
    #[test]
    fn a_wait_node_other_work_is_headed_to_is_passed_over() {
        let mut core = wait_core();
        let (other, charged) = (Uuid::new_v4(), Uuid::new_v4());
        core.routes.insert(other, vec!["A".into(), "M".into()]);
        let going = charge_input(other, 0.0, 0.0, false, 0.95, vec![]);
        let idle = charge_input(charged, 20.0, 0.0, true, 0.95, vec![]);
        assert_eq!(
            core.free_wait_node(&idle, &[going.clone(), idle.clone()]),
            None
        );

        core.routes.remove(&other);
        assert_eq!(
            core.free_wait_node(&idle, &[going, idle.clone()])
                .as_deref(),
            Some("M"),
            "once the route is done, M is free again"
        );
    }

    /// A charger's own place is never the wait node a charged robot leaves for,
    /// though it is marked as one: the move is there to clear the charger.
    #[test]
    fn a_charged_robot_does_not_wait_on_its_own_charger() {
        let (graph, mut zones) = line_world();
        let mut nodes: Vec<RouteNode> = graph.nodes().cloned().collect();
        for n in &mut nodes {
            n.service_point = n.id == "A" || n.id == "B";
        }
        let graph = RouteGraph::from_nodes_and_links(nodes, graph.links());
        for zone in &mut zones {
            if zone.id == "ZM" {
                zone.tags = vec![probe_world::ZoneTaxonomy::Wait];
            }
        }
        let mut core = FleetCore::new(
            Box::new(GreedyScheduler::new()),
            Box::new(AstarRouter::new(graph.clone())),
            Box::new(BasicTrafficManager::new()),
        )
        .with_world(graph, zones)
        .with_charger(Box::new(StubCharger::new("dock", (20.0, 0.0), 7_000.0)))
        .with_energy_policy(0.3, 0.9);
        let robot = Uuid::new_v4();
        let d = core.begin_tick(&[charge_input(robot, 20.0, 0.0, true, 0.95, vec![])]);
        assert_eq!(d.dispatches.len(), 1, "{:?}", d.dispatches);
        assert_eq!(
            d.dispatches[0].spec.target.as_ref().map(TaskBinding::place),
            Some("M")
        );
    }

    /// A robot that reports on its state stream (conduit) names the charge cycle's
    /// tasks as the one it is on and lists them as finished there, with no task
    /// event. The cycle moves on just the same, and the tasks are the fleet's own.
    #[test]
    fn a_charge_cycle_moves_on_the_robots_state_report() {
        let mut core = charge_core();
        let robot = Uuid::new_v4();
        let d1 = core.begin_tick(&[charge_input(robot, 0.0, 0.0, true, 0.2, vec![])]);
        let nav_task = d1.dispatches[0].task_uuid;
        core.confirm_dispatch(nav_task, robot);

        let mut driving = charge_input(robot, 10.0, 0.0, false, 0.2, vec![]);
        driving.reported_task = Some(nav_task);
        driving.reported_executing = Some(nav_task);
        core.begin_tick(&[driving]);
        assert_eq!(task_mismatch(&core, robot), None);

        let mut arrived = charge_input(robot, 20.0, 0.0, true, 0.2, vec![]);
        arrived.reported_completed = vec![nav_task];
        let d3 = core.begin_tick(&[arrived]);
        assert_eq!(dock_status(&core), ChargerStatus::Charging);
        assert_eq!(d3.dispatches.len(), 1, "{:?}", d3.dispatches);
        assert_eq!(d3.dispatches[0].spec.task_type, "charge");
        let charge_task = d3.dispatches[0].task_uuid;
        core.confirm_dispatch(charge_task, robot);

        let mut charging = charge_input(robot, 20.0, 0.0, false, 0.5, vec![]);
        charging.reported_task = Some(charge_task);
        charging.reported_executing = Some(charge_task);
        charging.reported_completed = vec![nav_task];
        let d4 = core.begin_tick(&[charging]);
        assert_eq!(task_mismatch(&core, robot), None);
        assert!(d4.interrupts.is_empty(), "{:?}", d4.interrupts);
        assert!(d4.dispatches.is_empty(), "{:?}", d4.dispatches);
        assert!(core.charge_assignments.contains_key(&robot));
        let started = event_names(&core)
            .into_iter()
            .filter(|name| *name == "ChargingStarted")
            .count();
        assert_eq!(started, 1, "the repeated arrival started the charge again");
    }

    #[test]
    fn charging_robot_is_excluded_from_operator_work() {
        let mut core = charge_core();
        let robot = Uuid::new_v4();
        let (mission, _) = nav_mission_to("A");
        core.submit_mission(mission).unwrap();

        // Low `SoC`: the robot is sent to charge, NOT allocated the operator
        // mission, even though it is idle and capable.
        let d1 = core.begin_tick(&[charge_input(robot, 0.0, 0.0, true, 0.2, vec![])]);
        assert_eq!(d1.allocations, 0, "charging robot must not take a mission");
        assert_eq!(d1.dispatches.len(), 1);
        assert_eq!(d1.dispatches[0].spec.task_type, "navigate");
        assert_eq!(
            d1.dispatches[0]
                .spec
                .target
                .as_ref()
                .map(TaskBinding::place),
            Some("B")
        ); // the dock, not "A"
    }

    #[test]
    fn tripped_robot_mid_cycle_releases_its_charger() {
        let mut core = charge_core();
        let robot = Uuid::new_v4();

        // Reserve + dispatch toward the dock.
        let d1 = core.begin_tick(&[charge_input(robot, 0.0, 0.0, true, 0.2, vec![])]);
        core.confirm_dispatch(d1.dispatches[0].task_uuid, robot);
        assert_eq!(dock_status(&core), ChargerStatus::Reserved);

        // Robot's breaker trips en route → the charger is released, no further
        // charge dispatch is emitted.
        let mut tripped = charge_input(robot, 5.0, 0.0, false, 0.2, vec![]);
        tripped.tripped = true;
        let d2 = core.begin_tick(&[tripped]);
        assert_eq!(dock_status(&core), ChargerStatus::Available);
        assert!(d2.dispatches.is_empty());
    }

    /// The line world with charger `EQ-1`, whose port `P-RACK` (contact node B)
    /// runs protocol `p-1`, by `executor`, with `protocols` carried.
    fn direct_charge_core(executor: ProtocolExecutor, protocols: Vec<PinnedProtocol>) -> FleetCore {
        core_at_port(equipment_port(executor), protocols)
            .with_charger(Box::new(StubCharger::new("EQ-1", (21.0, 0.0), 7_000.0)))
            .with_energy_policy(0.3, 0.9)
    }

    /// [`charge_input`] for a robot fitted to charge at a charger it works over
    /// its own PIO module: a charge contactor and the RF module `p-1` speaks.
    fn fitted_input(
        robot_id: Uuid,
        x: f64,
        y: f64,
        available: bool,
        battery: f64,
        events: Vec<RobotTaskEvent>,
    ) -> RobotInput {
        let mut input = charge_input(robot_id, x, y, available, battery, events);
        input.capabilities.add(capability::CHARGE_CONTACTOR);
        input.capabilities.add(capability::PIO_RF);
        input
    }

    /// Drives a low robot's cycle at the direct charger up to the accepted
    /// charge task. Returns the charge task.
    fn charging_at_direct_charger(core: &mut FleetCore, robot: Uuid) -> TaskSpec {
        let d1 = core.begin_tick(&[fitted_input(robot, 0.0, 0.0, true, 0.2, vec![])]);
        let nav = &d1.dispatches[0];
        let nav_step = nav.spec.equipment.clone();
        assert_eq!(nav.spec.target.as_ref().map(TaskBinding::place), Some("B"));
        assert_eq!(nav.spec.parameters["target_x"], serde_json::json!(20.0));
        core.confirm_dispatch(nav.task_uuid, robot);
        let arrived = RobotTaskEvent::TaskCompleted {
            robot_id: robot,
            task_id: nav.task_uuid,
        };
        let d2 = core.begin_tick(&[fitted_input(robot, 20.0, 0.0, true, 0.2, vec![arrived])]);
        let charge = d2.dispatches[0].spec.clone();
        // The drive carried the charger's step, so the robot knew to stop at the
        // entry node for the handshake (ADR-094).
        assert_eq!(nav_step, charge.equipment);
        core.confirm_dispatch(charge.task_id, robot);
        charge
    }

    /// The robot at a charger it works over its own PIO stays on the contact
    /// when the charge ends, whether the site keeps charged robots on their
    /// chargers or sends them to a wait node: from the contact the wait move
    /// takes it, and with no free wait node it waits there and not on the entry
    /// node the next robot comes in by. See ADR-095.
    #[test]
    fn a_direct_charge_ends_on_the_contact_whatever_the_site_does_next() {
        for charge_done in [ChargeDone::WaitNode, ChargeDone::Stay] {
            let mut core = direct_charge_core(ProtocolExecutor::Robot, vec![pinned("p-1")]);
            core.set_site_policy(SitePolicy {
                charge_done,
                ..SitePolicy::default()
            });
            let charge = charging_at_direct_charger(&mut core, Uuid::new_v4());
            assert!(charge.stay_docked, "{charge_done:?}");
        }
    }

    /// At a charger the robot works over its own PIO, the robot drives to the
    /// port's contact node and takes the charge with the port's step, no payload
    /// direction, bound to the port; the protocol asks for power, so the fleet
    /// never commands the charger to charge. The charger ending the charge ends
    /// the cycle.
    #[test]
    fn a_charger_worked_over_the_robots_pio_is_asked_for_power_by_the_protocol() {
        let mut core = direct_charge_core(ProtocolExecutor::Robot, vec![pinned("p-1")]);
        let robot = Uuid::new_v4();
        let charge = charging_at_direct_charger(&mut core, robot);

        assert_eq!(charge.task_type, "charge");
        assert_eq!(
            charge.target,
            Some(TaskBinding::Port {
                equipment_id: Some("EQ-1".to_owned()),
                port: "P-RACK".to_owned(),
            })
        );
        let step = charge.equipment.expect("the charge works the port");
        assert_eq!(step.direction, None, "charging moves no payload");
        assert_eq!(step.contact_node, "B");
        assert_eq!(step.comm_id.as_deref(), Some("RF-7"));
        assert_eq!(
            step.protocol.expect("the robot runs it").body.stages[1].timeout_s,
            240
        );
        assert_eq!(
            dock_status(&core),
            ChargerStatus::Reserved,
            "never told to charge"
        );
        assert!(event_names(&core).contains(&"ChargingStarted"));

        let done = RobotTaskEvent::TaskCompleted {
            robot_id: robot,
            task_id: charge.task_id,
        };
        core.begin_tick(&[fitted_input(robot, 20.0, 0.0, true, 0.6, vec![done])]);
        assert!(!core.charge_assignments.contains_key(&robot));
        assert_eq!(dock_status(&core), ChargerStatus::Available);
        assert!(event_names(&core).contains(&"ChargingCompleted"));
    }

    /// A charger whose port the fleet works, or a charger with no port the robot
    /// works, is charged the way it always was: the fleet commands it.
    #[test]
    fn a_charger_the_fleet_works_is_commanded_as_before() {
        let mut core = direct_charge_core(ProtocolExecutor::Fleet, vec![pinned("p-1")]);
        let robot = Uuid::new_v4();
        let d1 = core.begin_tick(&[charge_input(robot, 0.0, 0.0, true, 0.2, vec![])]);
        core.confirm_dispatch(d1.dispatches[0].task_uuid, robot);
        let arrived = RobotTaskEvent::TaskCompleted {
            robot_id: robot,
            task_id: d1.dispatches[0].task_uuid,
        };
        let d2 = core.begin_tick(&[charge_input(robot, 21.0, 0.0, true, 0.2, vec![arrived])]);
        assert_eq!(dock_status(&core), ChargerStatus::Charging);
        assert_eq!(d2.dispatches[0].spec.equipment, None);
        assert_eq!(d2.dispatches[0].spec.target, None);
    }

    /// A charger whose port has the robot run a protocol the world carries no
    /// body for starts no cycle, under the alarm held tasks raise for it; it
    /// clears once the world carries the body.
    #[test]
    fn a_charger_without_its_protocols_body_starts_no_cycle() {
        let mut core = direct_charge_core(ProtocolExecutor::Robot, Vec::new());
        let robot = Uuid::new_v4();
        let d1 = core.begin_tick(&[fitted_input(robot, 0.0, 0.0, true, 0.2, vec![])]);
        assert!(d1.dispatches.is_empty(), "{:?}", d1.dispatches);
        assert_eq!(dock_status(&core), ChargerStatus::Available);
        let raised = |core: &FleetCore| {
            core.active_alarms()
                .any(|a| a.code.as_str() == PORT_PROTOCOL_MISSING_CODE)
        };
        assert!(raised(&core));

        let (graph, zones) = line_world();
        core.install_world(
            WorldContext::with_ports(graph, zones, &[equipment_port(ProtocolExecutor::Robot)])
                .with_protocols(vec![pinned("p-1")]),
        );
        let d2 = core.begin_tick(&[fitted_input(robot, 0.0, 0.0, true, 0.2, vec![])]);
        assert_eq!(d2.dispatches.len(), 1);
        assert!(!raised(&core));
    }

    /// A robot told to stop charging over its own PIO runs the charger's
    /// protocol to its end first, so the fleet waits that long for the charge
    /// task to end, and no longer: past it the charger is let go and a robot
    /// still on the task is told to stop again, then left for a person.
    #[test]
    fn a_robot_that_never_ends_its_stopped_charge_lets_the_charger_go() {
        let mut core = direct_charge_core(ProtocolExecutor::Robot, vec![pinned("p-1")]);
        let robot = Uuid::new_v4();
        let charge = charging_at_direct_charger(&mut core, robot);

        let mut full = fitted_input(robot, 20.0, 0.0, false, 0.95, vec![]);
        full.reported_task = Some(charge.task_id);
        let stop = core.begin_tick(std::slice::from_ref(&full));
        assert!(stop_sent(&stop, robot, charge.task_id));

        // Two stages of 30 s and 240 s, and the margin.
        let bound_ms = (30 + 240) * 1000 + HANDSHAKE_STOP_MARGIN_MS;
        for _ in 0..(bound_ms / DEFAULT_TICK_DT_MS) {
            core.begin_tick(std::slice::from_ref(&full));
        }
        assert!(
            core.charge_assignments.contains_key(&robot),
            "within the bound"
        );
        assert_eq!(task_mismatch(&core, robot), None);

        core.begin_tick(std::slice::from_ref(&full));
        assert!(!core.charge_assignments.contains_key(&robot));
        assert_eq!(dock_status(&core), ChargerStatus::Available);
        // The report is judged before the cycle is let go, so the next tick.
        let again = core.begin_tick(std::slice::from_ref(&full));
        assert!(
            stop_sent(&again, robot, charge.task_id),
            "told to stop again"
        );
        for _ in 0..=(ENDED_TASK_GRACE_MS / DEFAULT_TICK_DT_MS) {
            core.begin_tick(std::slice::from_ref(&full));
        }
        assert_eq!(task_mismatch(&core, robot).as_deref(), Some("ended_kept"));
    }

    /// A robot that lacks a charge contactor, or the PIO module the charger's
    /// protocol speaks, is not sent to a charger it would work itself, and an
    /// alarm says why; one fitted with both is sent, and the alarm clears.
    #[test]
    fn a_robot_unfit_for_the_charger_is_not_sent_to_it() {
        let mut core = direct_charge_core(ProtocolExecutor::Robot, vec![pinned("p-1")]);
        let robot = Uuid::new_v4();

        let bare = charge_input(robot, 0.0, 0.0, true, 0.2, vec![]);
        let mut no_contactor = bare.clone();
        no_contactor.capabilities.add(capability::PIO_RF);
        let mut no_pio = bare.clone();
        no_pio.capabilities.add(capability::CHARGE_CONTACTOR);
        for input in [bare, no_contactor, no_pio] {
            let d = core.begin_tick(std::slice::from_ref(&input));
            assert!(d.dispatches.is_empty(), "{:?}", d.dispatches);
            assert_eq!(dock_status(&core), ChargerStatus::Available);
            let alarm = standing(&core, CHARGE_HELD_UNFIT_CODE, robot).expect("raised");
            assert_eq!(alarm.grade, AlarmGrade::Warning);
            assert_eq!(alarm.params["battery"], "20");
        }

        let d = core.begin_tick(&[fitted_input(robot, 0.0, 0.0, true, 0.2, vec![])]);
        assert_eq!(d.dispatches.len(), 1);
        assert_eq!(dock_status(&core), ChargerStatus::Reserved);
        assert!(standing(&core, CHARGE_HELD_UNFIT_CODE, robot).is_none());
    }

    /// The fit is judged on what the robot announced it has fitted, not on the
    /// roster alone: a roster that gives both, from a robot whose boot left one
    /// out, keeps it from the charger as it keeps it from work.
    #[test]
    fn a_direct_charger_takes_only_what_the_robot_announced_fitted() {
        use probe_fleet_interface::CONTRACT_VERSION;
        for announced in [vec![capability::PIO_RF], vec![capability::CHARGE_CONTACTOR]] {
            let mut core = direct_charge_core(ProtocolExecutor::Robot, vec![pinned("p-1")]);
            let robot = Uuid::new_v4();
            let input = handed_over(
                fitted_input(robot, 0.0, 0.0, true, 0.2, vec![]),
                CONTRACT_VERSION,
                &announced,
            );
            let d = core.begin_tick(&[input]);
            assert!(standing(&core, CAPABILITY_MISSING_CODE, robot).is_some());
            assert!(d.dispatches.is_empty(), "{announced:?}: {:?}", d.dispatches);
            assert_eq!(dock_status(&core), ChargerStatus::Available);
            assert!(standing(&core, CHARGE_HELD_UNFIT_CODE, robot).is_some());
        }

        let mut core = direct_charge_core(ProtocolExecutor::Robot, vec![pinned("p-1")]);
        let robot = Uuid::new_v4();
        let input = handed_over(
            fitted_input(robot, 0.0, 0.0, true, 0.2, vec![]),
            CONTRACT_VERSION,
            &[capability::PIO_RF, capability::CHARGE_CONTACTOR],
        );
        let d = core.begin_tick(&[input]);
        assert_eq!(d.dispatches.len(), 1);
        assert_eq!(dock_status(&core), ChargerStatus::Reserved);
        assert!(standing(&core, CHARGE_HELD_UNFIT_CODE, robot).is_none());
    }

    /// Any robot fits a charger the fleet commands, so none is held back from
    /// it for want of a charge contactor.
    #[test]
    fn any_robot_fits_a_charger_the_fleet_commands() {
        let mut core = direct_charge_core(ProtocolExecutor::Fleet, vec![pinned("p-1")]);
        let robot = Uuid::new_v4();
        let d = core.begin_tick(&[charge_input(robot, 0.0, 0.0, true, 0.2, vec![])]);
        assert_eq!(d.dispatches.len(), 1);
        assert!(standing(&core, CHARGE_HELD_UNFIT_CODE, robot).is_none());
    }

    /// Runs `robot`'s cycle from low to its accepted charge task at whichever
    /// charger the fleet picks, standing at `xy`. Returns the charger and the
    /// charge task.
    fn charging_at_any(core: &mut FleetCore, robot: Uuid) -> (String, Uuid) {
        let d1 = core.begin_tick(&[charge_input(robot, 0.0, 0.0, true, 0.2, vec![])]);
        assert_eq!(d1.dispatches.len(), 1, "sent to charge");
        let nav = d1.dispatches[0].task_uuid;
        core.confirm_dispatch(nav, robot);
        let arrived = RobotTaskEvent::TaskCompleted {
            robot_id: robot,
            task_id: nav,
        };
        let d2 = core.begin_tick(&[charge_input(robot, 0.0, 0.0, true, 0.2, vec![arrived])]);
        let charge = d2.dispatches[0].task_uuid;
        core.confirm_dispatch(charge, robot);
        let charger = core
            .charger_occupants()
            .into_iter()
            .find_map(|(charger, occupant)| (occupant == robot).then_some(charger))
            .expect("a charger is the robot's");
        (charger, charge)
    }

    /// A robot whose safety policy stopped its charge is not sent to charge
    /// again until the wait is over, the wait doubling with each stop; then it
    /// goes to another free charger first. An alarm stands until it charges to
    /// the end.
    #[test]
    fn a_robot_that_stops_its_charge_waits_and_tries_another_charger() {
        let mut core =
            charge_core().with_charger(Box::new(StubCharger::new("dock-2", (10.0, 0.0), 7_000.0)));
        let robot = Uuid::new_v4();
        let stopped = |task: Uuid| RobotTaskEvent::TaskFailed {
            door: None,
            robot_id: robot,
            task_id: task,
            error: probe_fleet_interface::CHARGE_STOPPED.to_owned(),
            handshake: None,
            attempt: 0,
        };

        let (first, charge) = charging_at_any(&mut core, robot);
        let d = core.begin_tick(&[charge_input(
            robot,
            0.0,
            0.0,
            true,
            0.2,
            vec![stopped(charge)],
        )]);
        assert!(d.dispatches.is_empty(), "not sent again at once");
        assert!(!core.charge_assignments.contains_key(&robot));
        let alarm = standing(&core, CHARGE_STOPPED_CODE, robot).expect("raised");
        assert_eq!(alarm.params["charger"], first);
        assert_eq!(alarm.params["wait_s"], "300");

        let idle = charge_input(robot, 0.0, 0.0, true, 0.2, vec![]);
        for _ in 1..(CHARGE_RETRY_FIRST_MS / DEFAULT_TICK_DT_MS) {
            let d = core.begin_tick(std::slice::from_ref(&idle));
            assert!(d.dispatches.is_empty(), "within the wait");
        }
        let (second, charge) = charging_at_any(&mut core, robot);
        assert_ne!(second, first, "another free charger first");

        core.begin_tick(&[charge_input(
            robot,
            0.0,
            0.0,
            true,
            0.2,
            vec![stopped(charge)],
        )]);
        let alarm = standing(&core, CHARGE_STOPPED_CODE, robot).expect("still raised");
        assert_eq!(alarm.params["wait_s"], "600", "the wait doubles");

        for _ in 1..(2 * CHARGE_RETRY_FIRST_MS / DEFAULT_TICK_DT_MS) {
            core.begin_tick(std::slice::from_ref(&idle));
        }
        let (third, charge) = charging_at_any(&mut core, robot);
        assert_eq!(
            third, first,
            "back to the first once it stopped at the second"
        );
        let done = RobotTaskEvent::TaskCompleted {
            robot_id: robot,
            task_id: charge,
        };
        core.begin_tick(&[charge_input(robot, 0.0, 0.0, true, 0.2, vec![])]);
        core.begin_tick(&[charge_input(robot, 0.0, 0.0, true, 0.6, vec![done])]);
        assert!(event_names(&core).contains(&"ChargingCompleted"));
        assert!(standing(&core, CHARGE_STOPPED_CODE, robot).is_none());
    }

    /// A robot whose charge cycle fails for a reason other than its safety
    /// policy, on the drive or at the charger, is not sent to charge again until
    /// the wait is over, the wait doubling with each failure; then it goes to
    /// another free charger first. An alarm stands until it charges to the end.
    #[test]
    fn a_robot_whose_charge_fails_waits_and_tries_another_charger() {
        let mut core =
            charge_core().with_charger(Box::new(StubCharger::new("dock-2", (10.0, 0.0), 7_000.0)));
        let robot = Uuid::new_v4();
        let failed = |task: Uuid, error: &str| RobotTaskEvent::TaskFailed {
            door: None,
            robot_id: robot,
            task_id: task,
            error: error.to_owned(),
            handshake: None,
            attempt: 0,
        };
        let idle = charge_input(robot, 0.0, 0.0, true, 0.2, vec![]);

        let d = core.begin_tick(std::slice::from_ref(&idle));
        let nav = d.dispatches[0].task_uuid;
        core.confirm_dispatch(nav, robot);
        let first = core
            .charger_occupants()
            .into_iter()
            .find_map(|(charger, occupant)| (occupant == robot).then_some(charger))
            .expect("a charger is the robot's");
        let d = core.begin_tick(&[charge_input(
            robot,
            0.0,
            0.0,
            true,
            0.2,
            vec![failed(nav, "blocked")],
        )]);
        assert!(d.dispatches.is_empty(), "not sent again at once");
        assert!(!core.charge_assignments.contains_key(&robot));
        let alarm = standing(&core, CHARGE_FAILED_CODE, robot).expect("raised");
        assert_eq!(alarm.params["charger"], first);
        assert_eq!(alarm.params["reason"], "blocked");
        assert_eq!(alarm.params["wait_s"], "30");

        for _ in 1..(CHARGE_FAILED_RETRY_FIRST_MS / DEFAULT_TICK_DT_MS) {
            let d = core.begin_tick(std::slice::from_ref(&idle));
            assert!(d.dispatches.is_empty(), "within the wait");
        }
        let (second, charge) = charging_at_any(&mut core, robot);
        assert_ne!(second, first, "another free charger first");

        let d = core.begin_tick(&[charge_input(
            robot,
            0.0,
            0.0,
            true,
            0.2,
            vec![failed(charge, probe_fleet_interface::HANDSHAKE)],
        )]);
        assert!(d.dispatches.is_empty(), "not sent again at once");
        let alarm = standing(&core, CHARGE_FAILED_CODE, robot).expect("still raised");
        assert_eq!(alarm.params["wait_s"], "60", "the wait doubles");
        assert!(standing(&core, CHARGE_STOPPED_CODE, robot).is_none());

        for _ in 1..(2 * CHARGE_FAILED_RETRY_FIRST_MS / DEFAULT_TICK_DT_MS) {
            core.begin_tick(std::slice::from_ref(&idle));
        }
        let (_, charge) = charging_at_any(&mut core, robot);
        let done = RobotTaskEvent::TaskCompleted {
            robot_id: robot,
            task_id: charge,
        };
        core.begin_tick(&[charge_input(robot, 0.0, 0.0, true, 0.6, vec![done])]);
        assert!(event_names(&core).contains(&"ChargingCompleted"));
        assert!(standing(&core, CHARGE_FAILED_CODE, robot).is_none());
    }

    /// A robot whose charge failed and that stands on an alarm refusing work, such
    /// as a stage of the charger's handshake timing out on the charger, is not sent
    /// again after the wait: the fleet's alarm says it waits for the robot's alarm,
    /// and says the wait again once that alarm is gone.
    #[test]
    fn a_failed_charge_on_a_robot_held_by_its_own_alarm_promises_no_wait() {
        let mut core = charge_core();
        let robot = Uuid::new_v4();
        let (_, charge) = charging_at_any(&mut core, robot);
        let failed = RobotTaskEvent::TaskFailed {
            door: None,
            robot_id: robot,
            task_id: charge,
            error: probe_fleet_interface::HANDSHAKE.to_owned(),
            handshake: None,
            attempt: 0,
        };
        let mut held = charge_input(robot, 0.0, 0.0, false, 0.2, vec![failed]);
        held.reported_alarms = vec![ReportedAlarm {
            code: "PIO_TIMEOUT_CHARGE_05".to_owned(),
            grade: WireAlarmGrade::Emergency,
            message: "timed out".to_owned(),
            recovery: WireAlarmRecovery::Manual,
            blocks_work: None,
            category: None,
        }];
        core.begin_tick(std::slice::from_ref(&held));
        let alarm = standing(&core, CHARGE_FAILED_CODE, robot).expect("raised");
        assert_eq!(
            alarm.params.get("variant").map(String::as_str),
            Some("held")
        );
        assert!(
            alarm
                .message
                .contains("once the robot's own alarm is cleared")
        );

        held.task_events.clear();
        for _ in 0..(2 * CHARGE_FAILED_RETRY_FIRST_MS / DEFAULT_TICK_DT_MS) {
            let d = core.begin_tick(std::slice::from_ref(&held));
            assert!(d.dispatches.is_empty(), "not sent while its alarm stands");
        }

        core.begin_tick(&[charge_input(robot, 0.0, 0.0, false, 0.2, vec![])]);
        let alarm = standing(&core, CHARGE_FAILED_CODE, robot).expect("still raised");
        assert!(!alarm.params.contains_key("variant"));
        assert!(alarm.message.contains("after a wait"));
    }

    /// The robot ending its charge task as the fleet told it to stop is the end
    /// the fleet asked for, not a failed charge.
    #[test]
    fn a_charge_ended_on_the_fleets_stop_is_no_failure() {
        let mut core = charge_core();
        let robot = Uuid::new_v4();
        let (_, charge) = charging_at_any(&mut core, robot);
        core.begin_tick(&[charge_input(robot, 20.0, 0.0, false, 0.95, vec![])]);
        let stopped = RobotTaskEvent::TaskFailed {
            door: None,
            robot_id: robot,
            task_id: charge,
            error: "cancelled".to_owned(),
            handshake: None,
            attempt: 0,
        };
        core.begin_tick(&[charge_input(robot, 20.0, 0.0, true, 0.95, vec![stopped])]);
        assert!(!core.charge_assignments.contains_key(&robot));
        assert!(standing(&core, CHARGE_FAILED_CODE, robot).is_none());
    }

    /// A robot people moved off the charger mid-charge ends the cycle and is
    /// noted for the operator, from the moved-off cause or from the docking
    /// tolerance mid-charge a robot from before it reports. Nothing later would
    /// clear it, so no alarm stands.
    #[test]
    fn a_robot_pulled_off_the_charger_is_noted_and_stands_as_no_alarm() {
        use probe_fleet_interface::equipment::PayloadHolder;
        for cause in [HandshakeCause::MovedOff, HandshakeCause::PoseTolerance] {
            let mut core = direct_charge_core(ProtocolExecutor::Robot, vec![pinned("p-1")]);
            let robot = Uuid::new_v4();
            let charge = charging_at_direct_charger(&mut core, robot);
            let pulled = RobotTaskEvent::TaskFailed {
                door: None,
                robot_id: robot,
                task_id: charge.task_id,
                error: probe_fleet_interface::HANDSHAKE.to_owned(),
                handshake: Some(HandshakeFailure {
                    phase: TransferPhase::During,
                    stage: 3,
                    branch: None,
                    cause: Some(cause),
                    retries_used: 0,
                    payload: PayloadHolder::Unknown,
                }),
                attempt: 0,
            };
            core.begin_tick(&[fitted_input(robot, 20.5, 0.0, false, 0.5, vec![pulled])]);
            assert!(!core.charge_assignments.contains_key(&robot));
            assert_eq!(dock_status(&core), ChargerStatus::Available);
            assert!(standing(&core, PULLED_OFF_CHARGER_CODE, robot).is_none());
            assert!(standing(&core, CHARGE_STOPPED_CODE, robot).is_none());
            let noted: Vec<&BTreeMap<String, String>> = core
                .event_log()
                .events()
                .iter()
                .filter_map(|e| match e {
                    ProbeEvent::AlarmRaised {
                        alarm_code,
                        source,
                        params,
                        standing: false,
                        ..
                    } if alarm_code == PULLED_OFF_CHARGER_CODE && *source == robot.to_string() => {
                        Some(params)
                    }
                    _ => None,
                })
                .collect();
            assert_eq!(noted.len(), 1, "noted once");
            assert_eq!(noted[0]["charger"], "EQ-1");
        }
    }

    /// A docking tolerance missed before the contacts touch is no robot pulled
    /// off the charger.
    #[test]
    fn a_dock_missed_before_charging_is_not_a_pull_off() {
        use probe_fleet_interface::equipment::PayloadHolder;
        let mut core = direct_charge_core(ProtocolExecutor::Robot, vec![pinned("p-1")]);
        let robot = Uuid::new_v4();
        let charge = charging_at_direct_charger(&mut core, robot);
        let missed = RobotTaskEvent::TaskFailed {
            door: None,
            robot_id: robot,
            task_id: charge.task_id,
            error: probe_fleet_interface::HANDSHAKE.to_owned(),
            handshake: Some(HandshakeFailure {
                phase: TransferPhase::Before,
                stage: 0,
                branch: None,
                cause: Some(HandshakeCause::PoseTolerance),
                retries_used: 0,
                payload: PayloadHolder::Unknown,
            }),
            attempt: 0,
        };
        core.begin_tick(&[fitted_input(robot, 20.0, 0.0, true, 0.2, vec![missed])]);
        assert!(standing(&core, PULLED_OFF_CHARGER_CODE, robot).is_none());
    }

    #[test]
    fn released_charger_is_not_double_booked_while_robot_still_docked() {
        let mut core = charge_core();
        let a = Uuid::new_v4();
        let b = Uuid::new_v4();

        // Drive robot A through reserve → dock → charging.
        let d1 = core.begin_tick(&[charge_input(a, 0.0, 0.0, true, 0.2, vec![])]);
        let nav = d1.dispatches[0].task_uuid;
        core.confirm_dispatch(nav, a);
        let d2 = core.begin_tick(&[charge_input(
            a,
            20.0,
            0.0,
            true,
            0.2,
            vec![RobotTaskEvent::TaskCompleted {
                robot_id: a,
                task_id: nav,
            }],
        )]);
        let charge = d2.dispatches[0].task_uuid;
        core.confirm_dispatch(charge, a);
        assert_eq!(dock_status(&core), ChargerStatus::Charging);

        // A reaches target (→ Releasing, charger commanded Idle) and a second
        // low-SoC robot B appears the SAME tick. B must NOT grab the charger
        // while A is still physically docked (assignment still references it).
        let d3 = core.begin_tick(&[
            charge_input(a, 20.0, 0.0, false, 0.95, vec![]),
            charge_input(b, 0.0, 0.0, true, 0.1, vec![]),
        ]);
        assert!(
            d3.dispatches.iter().all(|d| d.robot_id != b),
            "B must not be dispatched to the charger A is still releasing"
        );

        // A frees itself (CancelTask ack) → its assignment clears, but A still
        // stands on the charger, so B waits (ADR-095).
        let d4 = core.begin_tick(&[
            charge_input(
                a,
                20.0,
                0.0,
                true,
                0.95,
                vec![RobotTaskEvent::TaskFailed {
                    door: None,
                    robot_id: a,
                    task_id: charge,
                    error: "cancelled".into(),
                    handshake: None,
                    attempt: 0,
                }],
            ),
            charge_input(b, 0.0, 0.0, true, 0.1, vec![]),
        ]);
        assert!(
            d4.dispatches.iter().all(|d| d.robot_id != b),
            "B must not be dispatched to the charger A still stands on"
        );

        // A has left the charger → only now can B reserve it.
        let d5 = core.begin_tick(&[
            charge_input(a, 10.0, 0.0, true, 0.95, vec![]),
            charge_input(b, 0.0, 0.0, true, 0.1, vec![]),
        ]);
        assert!(
            d5.dispatches.iter().any(|d| d.robot_id == b),
            "B should reserve the charger once A has left it"
        );
        assert_eq!(dock_status(&core), ChargerStatus::Reserved);
    }

    /// Dispatch a one-leg mission to `robot` and return its mission id and task.
    fn dispatched_leg(core: &mut FleetCore, robot: Uuid) -> (MissionId, Uuid) {
        let (mission, _) = nav_mission_to("A");
        let mission_id = mission.id();
        core.submit_mission(mission).unwrap();
        let d = core.begin_tick(&[charge_input(robot, 0.0, 0.0, true, 0.9, vec![])]);
        let task = d.dispatches[0].task_uuid;
        core.confirm_dispatch(task, robot);
        (mission_id, task)
    }

    fn mission_state(core: &FleetCore, mission_id: MissionId) -> Option<MissionState> {
        core.missions()
            .iter()
            .find(|m| m.id() == mission_id)
            .map(Mission::state)
    }

    /// A robot can refuse or fail a task before it ever reports starting it;
    /// the failure still ends the mission instead of leaving it running forever.
    #[test]
    fn a_failure_reported_before_the_task_started_ends_the_mission() {
        let mut core = charge_core();
        let robot = Uuid::new_v4();
        let (mission_id, task) = dispatched_leg(&mut core, robot);
        core.begin_tick(&[charge_input(
            robot,
            0.0,
            0.0,
            true,
            0.9,
            vec![RobotTaskEvent::TaskFailed {
                door: None,
                robot_id: robot,
                task_id: task,
                error: "refused".into(),
                handshake: None,
                attempt: 0,
            }],
        )]);
        core.finish_tick();
        assert_eq!(mission_state(&core, mission_id), Some(MissionState::Failed));
    }

    /// A completion whose start report was lost still completes the task.
    #[test]
    fn a_completion_reported_without_a_start_completes_the_mission() {
        let mut core = charge_core();
        let robot = Uuid::new_v4();
        let (mission_id, task) = dispatched_leg(&mut core, robot);
        core.begin_tick(&[charge_input(
            robot,
            0.0,
            0.0,
            true,
            0.9,
            vec![RobotTaskEvent::TaskCompleted {
                robot_id: robot,
                task_id: task,
            }],
        )]);
        core.finish_tick();
        assert_eq!(
            mission_state(&core, mission_id),
            Some(MissionState::Completed)
        );
    }

    #[test]
    fn nonfinite_battery_does_not_trigger_a_charge_cycle() {
        let mut core = charge_core();
        let robot = Uuid::new_v4();
        // A NaN SoC reading must not be treated as "low".
        let decision = core.begin_tick(&[charge_input(robot, 0.0, 0.0, true, f64::NAN, vec![])]);
        assert!(decision.dispatches.is_empty());
        assert_eq!(dock_status(&core), ChargerStatus::Available);
    }

    #[test]
    fn no_charger_means_no_energy_policy() {
        // Same world but no charger registered: a low-`SoC` robot is left alone.
        let (graph, zones) = line_world();
        let mut core = FleetCore::new(
            Box::new(GreedyScheduler::new()),
            Box::new(AstarRouter::new(graph.clone())),
            Box::new(BasicTrafficManager::new()),
        )
        .with_world(graph, zones);
        let robot = Uuid::new_v4();
        let decision = core.begin_tick(&[charge_input(robot, 0.0, 0.0, true, 0.05, vec![])]);
        assert!(decision.dispatches.is_empty());
    }

    #[test]
    fn no_world_means_no_gating_or_routing() {
        // Same plugins but no world configured: pure allocator/dispatcher.
        let mut core = FleetCore::new(
            Box::new(GreedyScheduler::new()),
            Box::new(AstarRouter::new(RouteGraph::default())),
            Box::new(BasicTrafficManager::new()),
        );
        let (mission, _) = nav_mission_to("B");
        core.submit_mission(mission).unwrap();
        let robot = Uuid::new_v4();

        let decision = core.begin_tick(&[input(robot, 0.0, 0.0, true)]);
        assert_eq!(decision.dispatches.len(), 1);
        assert!(!decision.dispatches[0].spec.parameters.contains_key("route"));
        assert!(decision.interrupts.is_empty());
        assert!(!event_names(&core).contains(&"ZoneEntryGranted"));
    }

    // ── Order axis ──────────────────────────────────────────────────────────

    fn transport_order() -> Order {
        Order::new(
            OrderSource::OrderSimulator,
            OrderSpec::new("M", "B", "pallet"),
        )
    }

    /// The binding, isolated. Two available robots, and the bound one is
    /// **second** in the input list — exactly the case where greedy first-fit
    /// would pick the other. Without the binding this test fails; with it, the
    /// leg follows the payload.
    #[test]
    fn a_bound_mission_ignores_first_fit_and_keeps_its_robot() {
        let mut core = core_with_world();
        core.submit_order(transport_order(), "MES-1").unwrap();

        let first = Uuid::new_v4();
        let second = Uuid::new_v4();
        let inputs = vec![input(first, 0.0, 0.0, true), input(second, 0.0, 0.0, true)];

        // Tick 1 — nothing is bound yet, so leg 1 dispatches.
        let d1 = core.begin_tick(&inputs);
        assert_eq!(d1.dispatches.len(), 1);
        let leg1 = d1.dispatches[0].task_uuid;
        // Bind it to `second`: that is the robot carrying the payload, and the
        // one first-fit would *not* choose again (it does not head the list).
        core.confirm_dispatch(leg1, second);
        core.finish_tick();

        // Started then completed, the way a robot reports a leg it drove.
        let mut done = input(second, 10.0, 0.0, true);
        done.task_events.push(RobotTaskEvent::TaskStarted {
            robot_id: second,
            task_id: leg1,
        });
        done.task_events.push(RobotTaskEvent::TaskCompleted {
            robot_id: second,
            task_id: leg1,
        });
        let inputs = vec![input(first, 0.0, 0.0, true), done];

        // Tick 2 — leg 2 is ready and both robots are free. First-fit would take
        // `first`; the binding must win.
        let d2 = core.begin_tick(&inputs);
        assert_eq!(d2.dispatches.len(), 1, "leg 2 should dispatch");
        assert_eq!(
            d2.dispatches[0].robot_id, second,
            "the second leg must follow the robot carrying the payload"
        );
    }

    /// A bound robot that is busy simply waits — the leg is not handed to
    /// someone else, it is offered again next tick.
    #[test]
    fn a_bound_mission_waits_rather_than_switching_robots() {
        let mut core = core_with_world();
        core.submit_order(transport_order(), "MES-1").unwrap();

        let carrier = Uuid::new_v4();
        let idle = Uuid::new_v4();
        let inputs = vec![input(carrier, 0.0, 0.0, true), input(idle, 0.0, 0.0, true)];
        let d1 = core.begin_tick(&inputs);
        let leg1 = d1.dispatches[0].task_uuid;
        core.confirm_dispatch(leg1, carrier);
        core.finish_tick();

        // Leg 1 done, but the carrier cannot take work this tick.
        let mut done = input(carrier, 10.0, 0.0, false);
        done.task_events.push(RobotTaskEvent::TaskStarted {
            robot_id: carrier,
            task_id: leg1,
        });
        done.task_events.push(RobotTaskEvent::TaskCompleted {
            robot_id: carrier,
            task_id: leg1,
        });
        let inputs = vec![done, input(idle, 0.0, 0.0, true)];
        let d2 = core.begin_tick(&inputs);
        assert!(
            d2.dispatches.is_empty(),
            "an idle bystander must not take over the second leg"
        );
    }

    // ── Held missions ────────────────────────────────────────────

    /// A transport whose carrier finished the pickup leg and was sent the
    /// delivery leg: `(core, host, carrier, delivery leg)`.
    fn transport_past_the_pickup() -> (FleetCore, crate::host_queue::QueuedHost, Uuid, Uuid) {
        let mut core = core_with_world();
        let host = crate::host_queue::QueuedHost::new("order-sim", HostSystem::Simulator);
        core.set_host(Box::new(host.clone()));
        core.submit_order(transport_order(), "MES-H").unwrap();
        let carrier = Uuid::new_v4();
        let d1 = core.begin_tick(&[input(carrier, 0.0, 0.0, true)]);
        let pickup = d1.dispatches[0].task_uuid;
        core.confirm_dispatch(pickup, carrier);
        core.finish_tick();
        let mut done = input(carrier, 10.0, 0.0, true);
        done.task_events.push(RobotTaskEvent::TaskStarted {
            robot_id: carrier,
            task_id: pickup,
        });
        done.task_events.push(RobotTaskEvent::TaskCompleted {
            robot_id: carrier,
            task_id: pickup,
        });
        let d2 = core.begin_tick(&[done]);
        let delivery = d2.dispatches[0].task_uuid;
        core.confirm_dispatch(delivery, carrier);
        core.finish_tick();
        (core, host, carrier, delivery)
    }

    /// `carrier` reports `events`, the tick runs and ends.
    fn report(core: &mut FleetCore, carrier: Uuid, events: Vec<RobotTaskEvent>) -> TickDecision {
        let mut reported = input(carrier, 20.0, 0.0, true);
        reported.task_events = events;
        let decision = core.begin_tick(&[reported]);
        core.finish_tick();
        decision
    }

    /// Whether any work is dispatched to `robot` while it stands idle beside
    /// another mission.
    fn takes_new_work(core: &mut FleetCore, robot: Uuid) -> bool {
        let (other, _) = nav_mission_to("A");
        core.submit_mission(other).unwrap();
        core.begin_tick(&[input(robot, 20.0, 0.0, true)])
            .dispatches
            .iter()
            .any(|d| d.robot_id == robot)
    }

    /// Done-when, negative 1 — driving to the destination, the robot fails: the payload
    /// is aboard, so the order stays open, nothing is reported upstream, and the
    /// robot takes no new work.
    #[test]
    fn a_failure_while_carrying_holds_the_order_and_locks_the_robot() {
        let (mut core, host, carrier, delivery) = transport_past_the_pickup();
        report(
            &mut core,
            carrier,
            vec![
                RobotTaskEvent::TaskStarted {
                    robot_id: carrier,
                    task_id: delivery,
                },
                RobotTaskEvent::TaskFailed {
                    door: None,
                    robot_id: carrier,
                    task_id: delivery,
                    error: "blocked".into(),
                    handshake: None,
                    attempt: 0,
                },
            ],
        );
        let hold = core.held().values().next().expect("held");
        assert_eq!(hold.robot, carrier);
        assert_eq!(hold.cause, EndReason::TaskFailed);
        assert_eq!(hold.judgement, PayloadJudgement::Present);
        assert_eq!(order_state(&core, "MES-H"), OrderState::Processing);
        assert_ne!(
            host.status_of("MES-H").map(|r| r.state),
            Some(HostOrderState::Failed),
            "the upstream hears no failure"
        );
        assert!(!takes_new_work(&mut core, carrier));
    }

    /// Done-when, negative 2 — at the pickup, before the delivery leg moved: the payload
    /// may be either side, and the robot is locked all the same.
    #[test]
    fn a_failure_at_the_pickup_holds_with_the_payload_unknown() {
        let (mut core, _host, carrier, delivery) = transport_past_the_pickup();
        report(
            &mut core,
            carrier,
            vec![RobotTaskEvent::TaskFailed {
                door: None,
                robot_id: carrier,
                task_id: delivery,
                error: "refused".into(),
                handshake: None,
                attempt: 0,
            }],
        );
        let hold = core.held().values().next().expect("held");
        assert_eq!(hold.judgement, PayloadJudgement::Unknown);
        assert!(!takes_new_work(&mut core, carrier));
    }

    /// A quarantined order is held apart for a person even with no robot bound
    /// and nothing aboard: nothing of it is assigned until it is resumed.
    #[test]
    fn a_quarantined_order_waits_for_a_person_then_runs() {
        let mut core = core_with_world();
        let order = transport_order();
        let order_id = order.id().as_uuid();
        core.submit_order(order, "MES-Q").unwrap();

        assert_eq!(core.quarantine_order(order_id), 1);
        let hold = core.held().values().next().expect("held");
        assert_eq!(hold.cause, EndReason::RestartSuspect);
        assert!(hold.robot.is_nil(), "no robot was bound");
        let robot = Uuid::new_v4();
        assert!(
            core.begin_tick(&[input(robot, 0.0, 0.0, true)])
                .dispatches
                .is_empty(),
            "nothing is assigned while it is held"
        );
        core.finish_tick();
        assert_eq!(core.quarantine_order(order_id), 0, "held once");

        let mission = core.held().keys().next().expect("held").as_uuid();
        core.resume_held(mission).expect("resume");
        assert!(core.held().is_empty());
        assert!(
            !core
                .begin_tick(&[input(robot, 0.0, 0.0, true)])
                .dispatches
                .is_empty(),
            "a person resumed it"
        );
    }

    /// Before the pickup nothing was handed over: the order fails as before and
    /// the robot is free for other work.
    #[test]
    fn a_failure_before_the_pickup_ends_the_order_as_before() {
        let mut core = core_with_world();
        core.submit_order(transport_order(), "MES-H").unwrap();
        let carrier = Uuid::new_v4();
        let d1 = core.begin_tick(&[input(carrier, 0.0, 0.0, true)]);
        let pickup = d1.dispatches[0].task_uuid;
        core.confirm_dispatch(pickup, carrier);
        core.finish_tick();
        report(
            &mut core,
            carrier,
            vec![RobotTaskEvent::TaskFailed {
                door: None,
                robot_id: carrier,
                task_id: pickup,
                error: "blocked".into(),
                handshake: None,
                attempt: 0,
            }],
        );
        assert!(core.held().is_empty());
        assert_eq!(order_state(&core, "MES-H"), OrderState::Failed);
        assert!(takes_new_work(&mut core, carrier));
    }

    /// A failure while emergency-stopped says so.
    #[test]
    fn an_emergency_stop_is_the_cause_of_its_hold() {
        let (mut core, _host, carrier, delivery) = transport_past_the_pickup();
        let mut stopped = input(carrier, 20.0, 0.0, false);
        stopped.reported_fault = RobotFaultState::EmergencyStop;
        stopped.task_events = vec![
            RobotTaskEvent::TaskStarted {
                robot_id: carrier,
                task_id: delivery,
            },
            RobotTaskEvent::TaskFailed {
                door: None,
                robot_id: carrier,
                task_id: delivery,
                error: "emergency stop".into(),
                handshake: None,
                attempt: 0,
            },
        ];
        core.begin_tick(&[stopped]);
        core.finish_tick();
        assert_eq!(
            core.held().values().next().map(|h| h.cause),
            Some(EndReason::EmergencyStop)
        );
    }

    /// The upstream withdrawing an order its robot is carrying: the robot stops
    /// and the order is held open. Withdrawn again while held, it ends as
    /// withdrawn and the robot is free.
    #[test]
    fn an_upstream_withdrawal_while_carrying_holds_the_order_open() {
        let (mut core, host, carrier, delivery) = transport_past_the_pickup();
        report(
            &mut core,
            carrier,
            vec![RobotTaskEvent::TaskStarted {
                robot_id: carrier,
                task_id: delivery,
            }],
        );
        host.cancel("MES-H");
        let decision = report(&mut core, carrier, Vec::new());
        assert!(decision.interrupts.iter().any(|i| i.robot_id == carrier
            && matches!(i.interrupt, Interrupt::CancelTask { task_id } if task_id == delivery)));
        let hold = core.held().values().next().expect("held");
        assert_eq!(hold.cause, EndReason::UpstreamCancel);
        assert_eq!(
            hold.outcome,
            HeldOutcome::Cancelled {
                stage: CancelKind::InFlight
            }
        );
        assert_eq!(order_state(&core, "MES-H"), OrderState::Processing);

        host.cancel("MES-H");
        report(&mut core, carrier, Vec::new());
        assert!(core.held().is_empty());
        assert_eq!(order_state(&core, "MES-H"), OrderState::Cancelled);
        assert_eq!(
            host.status_of("MES-H").map(|r| r.state),
            Some(HostOrderState::Cancelled)
        );
    }

    /// The same withdrawal from two sources in one tick — restored from the
    /// ledger and sent again by the upstream — is one withdrawal: it holds the
    /// carried order, it does not hold and settle it at once.
    #[test]
    fn a_withdrawal_restored_and_sent_again_holds_the_order_once() {
        let (mut core, host, carrier, delivery) = transport_past_the_pickup();
        report(
            &mut core,
            carrier,
            vec![RobotTaskEvent::TaskStarted {
                robot_id: carrier,
                task_id: delivery,
            }],
        );
        core.restore(FleetPersistSnapshot {
            withdrawals: vec!["MES-H".to_owned()],
            ..FleetPersistSnapshot::default()
        });
        host.cancel("MES-H");
        report(&mut core, carrier, Vec::new());
        assert_eq!(core.held().len(), 1);
        assert_eq!(order_state(&core, "MES-H"), OrderState::Processing);
    }

    /// A held mission does not hold a world swap or a solution stop back.
    #[test]
    fn a_held_mission_blocks_neither_a_swap_nor_a_stop() {
        let (mut core, _host, carrier, delivery) = transport_past_the_pickup();
        assert_eq!(core.swap_blockers().missions.len(), 1, "under way");
        report(
            &mut core,
            carrier,
            vec![RobotTaskEvent::TaskFailed {
                door: None,
                robot_id: carrier,
                task_id: delivery,
                error: "blocked".into(),
                handshake: None,
                attempt: 0,
            }],
        );
        assert!(core.swap_blockers().missions.is_empty());
        core.begin_stop(true);
        assert_eq!(core.held().len(), 1, "an immediate stop leaves it held");
    }

    /// A transport held while its carrier drove the delivery leg:
    /// `(core, host, carrier, held mission id)`.
    pub(crate) fn held_transport() -> (FleetCore, crate::host_queue::QueuedHost, Uuid, Uuid) {
        let (mut core, host, carrier, delivery) = transport_past_the_pickup();
        report(
            &mut core,
            carrier,
            vec![
                RobotTaskEvent::TaskStarted {
                    robot_id: carrier,
                    task_id: delivery,
                },
                RobotTaskEvent::TaskFailed {
                    door: None,
                    robot_id: carrier,
                    task_id: delivery,
                    error: "blocked".into(),
                    handshake: None,
                    attempt: 0,
                },
            ],
        );
        let mission = core.held().keys().next().expect("held").as_uuid();
        (core, host, carrier, mission)
    }

    /// Resumed, the same robot carries on from the leg that stopped.
    #[test]
    fn a_resumed_order_carries_on_with_the_same_robot() {
        let (mut core, _host, carrier, order) = held_transport();
        assert_eq!(core.resume_held(order), Ok(carrier));
        assert!(core.held().is_empty());
        let other = Uuid::new_v4();
        let decision = core.begin_tick(&[
            input(other, 20.0, 0.0, true),
            input(carrier, 20.0, 0.0, true),
        ]);
        assert_eq!(decision.dispatches.len(), 1);
        assert_eq!(decision.dispatches[0].robot_id, carrier);
        assert_eq!(core.resume_held(order), Err(HoldError::NotHeld));
    }

    /// A withdrawn order is not wanted any more: it is settled, not resumed.
    #[test]
    fn a_withdrawn_held_order_cannot_be_resumed() {
        let (mut core, host, carrier, delivery) = transport_past_the_pickup();
        report(
            &mut core,
            carrier,
            vec![RobotTaskEvent::TaskStarted {
                robot_id: carrier,
                task_id: delivery,
            }],
        );
        host.cancel("MES-H");
        report(&mut core, carrier, Vec::new());
        let order = core.held().keys().next().expect("held").as_uuid();
        assert_eq!(core.resume_held(order), Err(HoldError::NotResumable));

        assert_eq!(
            core.settle_held(order, &Settlement::Unknown),
            Ok(PayloadPlace::Unknown)
        );
        assert_eq!(order_state(&core, "MES-H"), OrderState::Cancelled);
        assert_eq!(
            ending_of(&host),
            (
                HostOrderState::Cancelled,
                Some(HostEndReason::UpstreamCancel),
                Some(HostPayloadLocation::Unknown)
            )
        );
    }

    /// The redirected robot is dispatched to `node`, arrives, and the tick ends.
    fn drive_redirect(core: &mut FleetCore, carrier: Uuid, node: &str) {
        let decision = core.begin_tick(&[input(carrier, 10.0, 0.0, true)]);
        assert_eq!(decision.dispatches.len(), 1, "the robot is sent on");
        let leg = &decision.dispatches[0];
        assert_eq!(leg.robot_id, carrier);
        assert_eq!(leg.spec.target.as_ref().map(TaskBinding::place), Some(node));
        let task_id = leg.task_uuid;
        core.confirm_dispatch(task_id, carrier);
        core.finish_tick();
        report(
            core,
            carrier,
            vec![
                RobotTaskEvent::TaskStarted {
                    robot_id: carrier,
                    task_id,
                },
                RobotTaskEvent::TaskCompleted {
                    robot_id: carrier,
                    task_id,
                },
            ],
        );
    }

    /// Sent on elsewhere, the same robot drives there; on arrival the order ends
    /// as it would have when it was held, with the payload at that place, and the
    /// robot is free.
    #[test]
    fn a_held_mission_sent_elsewhere_ends_its_order_there() {
        let (mut core, host, carrier, mission) = held_transport();
        assert!(core.held_missions()[0].can_redirect);
        assert_eq!(core.redirect_held(mission, "A"), Ok(carrier));
        assert!(core.held().is_empty(), "under way again");
        assert!(
            host.status_of("MES-H")
                .is_none_or(|r| r.state == HostOrderState::Processing)
        );

        drive_redirect(&mut core, carrier, "A");
        assert_eq!(order_state(&core, "MES-H"), OrderState::Failed);
        assert_eq!(
            ending_of(&host),
            (
                HostOrderState::Failed,
                Some(HostEndReason::TaskFailed),
                Some(HostPayloadLocation::Named { place: "A".into() })
            )
        );
        assert!(core.redirects.is_empty());
        assert!(takes_new_work(&mut core, carrier), "the robot is free");
    }

    /// Sent on to the order's own destination, the order completes there.
    #[test]
    fn a_held_mission_sent_to_its_own_destination_completes_the_order() {
        let (mut core, host, carrier, mission) = held_transport();
        assert_eq!(core.redirect_held(mission, "B"), Ok(carrier));
        drive_redirect(&mut core, carrier, "B");
        assert_eq!(order_state(&core, "MES-H"), OrderState::Completed);
        let (state, _, place) = ending_of(&host);
        assert_eq!(state, HostOrderState::Completed);
        assert_eq!(
            place,
            Some(HostPayloadLocation::Destination {
                target: Some("B".into())
            })
        );
    }

    /// A withdrawn order can be sent back too: winding the payload up is what
    /// is left of it, and it ends withdrawn with the payload where it went.
    #[test]
    fn a_withdrawn_held_order_can_be_sent_back() {
        let (mut core, host, carrier, delivery) = transport_past_the_pickup();
        report(
            &mut core,
            carrier,
            vec![RobotTaskEvent::TaskStarted {
                robot_id: carrier,
                task_id: delivery,
            }],
        );
        host.cancel("MES-H");
        report(&mut core, carrier, Vec::new());
        let mission = core.held().keys().next().expect("held").as_uuid();

        assert_eq!(core.redirect_held(mission, "M"), Ok(carrier));
        drive_redirect(&mut core, carrier, "M");
        assert_eq!(order_state(&core, "MES-H"), OrderState::Cancelled);
        assert_eq!(
            ending_of(&host),
            (
                HostOrderState::Cancelled,
                Some(HostEndReason::UpstreamCancel),
                Some(HostPayloadLocation::Named { place: "M".into() })
            )
        );
    }

    /// With a drop still to come there is no single leg to send elsewhere: the
    /// row says so and a redirect is refused.
    #[test]
    fn a_held_mission_with_a_drop_left_cannot_be_sent_elsewhere() {
        let mut core = core_with_world();
        let host = crate::host_queue::QueuedHost::new("order-sim", HostSystem::Simulator);
        core.set_host(Box::new(host.clone()));
        let mut order = probe_host_interface::HostOrder::new("MES-H", "M", "B", "pallet");
        order.steps = vec![
            probe_host_interface::HostOrderStep::new(probe_host_interface::HostStepKind::Pick, "M"),
            probe_host_interface::HostOrderStep::new(probe_host_interface::HostStepKind::Drop, "B"),
        ];
        host.submit(order);
        let carrier = Uuid::new_v4();
        let mut robot = input(carrier, 10.0, 0.0, true);
        robot.capabilities.add(capability::LOAD_HANDLING);
        // Drive to the pickup and pick; then the drive to the drop fails.
        let mut events = Vec::new();
        for step in 0..3 {
            let mut reported = robot.clone();
            reported.task_events = std::mem::take(&mut events);
            let decision = core.begin_tick(&[reported]);
            let task_id = decision.dispatches[0].task_uuid;
            core.confirm_dispatch(task_id, carrier);
            core.finish_tick();
            events.push(RobotTaskEvent::TaskStarted {
                robot_id: carrier,
                task_id,
            });
            events.push(if step < 2 {
                RobotTaskEvent::TaskCompleted {
                    robot_id: carrier,
                    task_id,
                }
            } else {
                RobotTaskEvent::TaskFailed {
                    door: None,
                    robot_id: carrier,
                    task_id,
                    error: "blocked".into(),
                    handshake: None,
                    attempt: 0,
                }
            });
        }
        let mut reported = robot.clone();
        reported.task_events = events;
        core.begin_tick(&[reported]);
        core.finish_tick();

        let row = core.held_missions().pop().expect("held");
        assert!(!row.can_redirect);
        let mission = Uuid::parse_str(&row.mission_id).unwrap();
        assert_eq!(
            core.redirect_held(mission, "A"),
            Err(HoldError::NotRedirectable)
        );
        assert_eq!(core.held().len(), 1, "still held");
    }

    /// A place the running world does not have, or a mission not held, is
    /// refused and changes nothing.
    #[test]
    fn a_redirect_is_refused_for_an_unknown_place_or_a_mission_not_held() {
        let (mut core, _host, _carrier, mission) = held_transport();
        assert_eq!(
            core.redirect_held(mission, "NOWHERE"),
            Err(HoldError::UnknownPlace)
        );
        assert_eq!(core.held().len(), 1, "still held");
        assert_eq!(
            core.redirect_held(Uuid::new_v4(), "A"),
            Err(HoldError::NotHeld)
        );
    }

    /// Sent on and stopped again, it is held again for what it was held for,
    /// and a restart in between keeps where it was going.
    #[test]
    fn a_redirect_survives_a_restart_and_a_second_stop() {
        let (mut core1, _host, carrier, mission) = held_transport();
        core1.redirect_held(mission, "A").unwrap();
        let mut core2 = core_with_world();
        core2.restore(through_the_ledger(&core1, &[]));
        assert_eq!(core2.redirects, core1.redirects);

        let (mut core, _host, carrier2, mission) = held_transport();
        let _ = carrier;
        core.redirect_held(mission, "A").unwrap();
        let decision = core.begin_tick(&[input(carrier2, 10.0, 0.0, true)]);
        let task_id = decision.dispatches[0].task_uuid;
        core.confirm_dispatch(task_id, carrier2);
        core.finish_tick();
        report(
            &mut core,
            carrier2,
            vec![RobotTaskEvent::TaskFailed {
                door: None,
                robot_id: carrier2,
                task_id,
                error: "blocked".into(),
                handshake: None,
                attempt: 0,
            }],
        );
        let hold = core.held().values().next().expect("held again");
        assert_eq!(hold.outcome, HeldOutcome::MissionFailed);
        assert!(core.redirects.is_empty());
    }

    /// Where the site asks, the upstream hears of a hold and of the work
    /// running again; by default it keeps seeing `Processing`.
    #[test]
    fn the_upstream_hears_of_a_hold_only_where_the_site_asks() {
        let (_core, host, _carrier, _mission) = held_transport();
        assert_ne!(
            host.status_of("MES-H").map(|r| r.state),
            Some(HostOrderState::Exception),
            "silent by default"
        );

        let (mut core, host, carrier, delivery) = transport_past_the_pickup();
        core.set_site_policy(SitePolicy {
            exception_report: ExceptionReport::Notify,
            ..SitePolicy::default()
        });
        report(
            &mut core,
            carrier,
            vec![
                RobotTaskEvent::TaskStarted {
                    robot_id: carrier,
                    task_id: delivery,
                },
                RobotTaskEvent::TaskFailed {
                    door: None,
                    robot_id: carrier,
                    task_id: delivery,
                    error: "blocked".into(),
                    handshake: None,
                    attempt: 0,
                },
            ],
        );
        let (state, reason, place) = ending_of(&host);
        assert_eq!(state, HostOrderState::Exception);
        assert_eq!(reason, Some(HostEndReason::TaskFailed));
        assert!(matches!(place, Some(HostPayloadLocation::OnRobot { .. })));

        let mission = core.held().keys().next().expect("held").as_uuid();
        core.resume_held(mission).unwrap();
        assert_eq!(
            host.status_of("MES-H").map(|r| r.state),
            Some(HostOrderState::Processing)
        );
    }

    /// By default a graceful stop does not wait for held missions; where the
    /// site asks, it waits until they are settled. An immediate stop never does.
    #[test]
    fn a_graceful_stop_waits_for_held_missions_only_where_the_site_asks() {
        let (mut core, _host, _carrier, _mission) = held_transport();
        core.begin_stop(false);
        assert!(core.stop_drained(), "inherited by the next solution");

        let wait = SitePolicy {
            on_stop: HeldOnStop::Wait,
            ..SitePolicy::default()
        };
        let (mut core, _host, _carrier, mission) = held_transport();
        core.set_site_policy(wait);
        core.begin_stop(false);
        assert!(!core.stop_drained(), "the stop waits for the held mission");
        core.settle_held(mission, &Settlement::Unknown).unwrap();
        assert!(core.stop_drained());

        let (mut core, _host, _carrier, _mission) = held_transport();
        core.set_site_policy(wait);
        core.begin_stop(true);
        assert!(core.stop_drained(), "an immediate stop is always inherited");
    }

    /// Someone took the payload to its destination: the order completes and the
    /// robot is free.
    #[test]
    fn a_held_order_settled_as_delivered_completes() {
        let (mut core, host, carrier, order) = held_transport();
        assert_eq!(
            core.settle_held(order, &Settlement::Delivered),
            Ok(PayloadPlace::Destination {
                target: Some("B".into())
            })
        );
        assert_eq!(order_state(&core, "MES-H"), OrderState::Completed);
        assert_eq!(
            ending_of(&host),
            (
                HostOrderState::Completed,
                Some(HostEndReason::SettledByPerson),
                Some(HostPayloadLocation::Destination {
                    target: Some("B".into())
                })
            )
        );
        assert!(takes_new_work(&mut core, carrier));
    }

    /// Taken back to the pickup: the order ends as it would have (failed).
    #[test]
    fn a_held_order_settled_as_returned_ends_as_it_would_have() {
        let (mut core, host, _carrier, order) = held_transport();
        assert_eq!(
            core.settle_held(order, &Settlement::ReturnedToOrigin),
            Ok(PayloadPlace::Origin {
                target: Some("M".into())
            })
        );
        assert_eq!(order_state(&core, "MES-H"), OrderState::Failed);
        assert_eq!(
            ending_of(&host),
            (
                HostOrderState::Failed,
                Some(HostEndReason::TaskFailed),
                Some(HostPayloadLocation::Origin {
                    target: Some("M".into())
                })
            )
        );
    }

    /// The last report `host` holds for `MES-H`: its state, why it ended and
    /// where its payload is.
    fn ending_of(
        host: &crate::host_queue::QueuedHost,
    ) -> (
        HostOrderState,
        Option<HostEndReason>,
        Option<HostPayloadLocation>,
    ) {
        let report = host.status_of("MES-H").expect("a report");
        (report.state, report.end_reason, report.payload_location)
    }

    /// Delivered by the robot: the payload is at the destination, and a plain
    /// completion names no reason.
    #[test]
    fn a_completed_order_reports_its_payload_at_the_destination() {
        let (mut core, host, carrier, delivery) = transport_past_the_pickup();
        report(
            &mut core,
            carrier,
            vec![
                RobotTaskEvent::TaskStarted {
                    robot_id: carrier,
                    task_id: delivery,
                },
                RobotTaskEvent::TaskCompleted {
                    robot_id: carrier,
                    task_id: delivery,
                },
            ],
        );
        assert_eq!(
            ending_of(&host),
            (
                HostOrderState::Completed,
                None,
                Some(HostPayloadLocation::Destination {
                    target: Some("B".into())
                })
            )
        );
    }

    /// Failing on the way to the pickup: nothing was handed over, the order
    /// fails at once and the payload never left.
    #[test]
    fn a_failure_before_the_pickup_reports_the_payload_at_the_origin() {
        let mut core = core_with_world();
        let host = crate::host_queue::QueuedHost::new("order-sim", HostSystem::Simulator);
        core.set_host(Box::new(host.clone()));
        core.submit_order(transport_order(), "MES-H").unwrap();
        let carrier = Uuid::new_v4();
        let d1 = core.begin_tick(&[input(carrier, 0.0, 0.0, true)]);
        let pickup = d1.dispatches[0].task_uuid;
        core.confirm_dispatch(pickup, carrier);
        core.finish_tick();
        report(
            &mut core,
            carrier,
            vec![
                RobotTaskEvent::TaskStarted {
                    robot_id: carrier,
                    task_id: pickup,
                },
                RobotTaskEvent::TaskFailed {
                    door: None,
                    robot_id: carrier,
                    task_id: pickup,
                    error: "blocked".into(),
                    handshake: None,
                    attempt: 0,
                },
            ],
        );
        assert!(core.held().is_empty());
        assert_eq!(
            ending_of(&host),
            (
                HostOrderState::Failed,
                Some(HostEndReason::TaskFailed),
                Some(HostPayloadLocation::Origin {
                    target: Some("M".into())
                })
            )
        );
    }

    /// Withdrawn before any robot took it: cancelled by the upstream, the
    /// payload never left.
    #[test]
    fn an_upstream_cancel_before_start_reports_the_payload_at_the_origin() {
        let mut core = core_with_world();
        let host = crate::host_queue::QueuedHost::new("order-sim", HostSystem::Simulator);
        core.set_host(Box::new(host.clone()));
        core.submit_order(transport_order(), "MES-H").unwrap();
        host.cancel("MES-H");
        core.begin_tick(&[]);
        core.finish_tick();
        assert_eq!(
            ending_of(&host),
            (
                HostOrderState::Cancelled,
                Some(HostEndReason::UpstreamCancel),
                Some(HostPayloadLocation::Origin {
                    target: Some("M".into())
                })
            )
        );
    }

    /// A cleared cause marks the hold resumable; with the default minimum grade
    /// (L2) the inference is not enough and a person confirms. At L3 it resumes
    /// by itself and the robot's breaker is cleared.
    #[test]
    fn a_cleared_cause_resumes_by_itself_only_when_inference_is_accepted() {
        let (mut core, _host, carrier, _order) = held_transport();
        let decision = core.begin_tick(&[input(carrier, 20.0, 0.0, true)]);
        assert!(decision.resumed.is_empty());
        assert!(core.held().values().all(|h| h.resumable));

        core.set_site_policy(SitePolicy {
            min_grade: EvidenceGrade::L3,
            ..SitePolicy::default()
        });
        let decision = core.begin_tick(&[input(carrier, 20.0, 0.0, true)]);
        assert_eq!(decision.resumed, vec![carrier]);
        assert!(core.held().is_empty());
    }

    /// A robot still faulted leaves its hold waiting.
    #[test]
    fn a_hold_waits_while_its_robot_is_faulted() {
        let (mut core, _host, carrier, _order) = held_transport();
        let mut faulted = input(carrier, 20.0, 0.0, false);
        faulted.reported_fault = RobotFaultState::Fault;
        core.begin_tick(&[faulted]);
        assert!(core.held().values().all(|h| !h.resumable));
    }

    /// A hold whose robot is back but given no new work, here on a contract
    /// the fleet does not take, waits as well: resuming it is new work.
    #[test]
    fn a_hold_waits_while_the_fleet_gives_its_robot_no_work() {
        let (mut core, _host, carrier, _order) = held_transport();
        let unsupported = handed_over(
            input(carrier, 20.0, 0.0, true),
            probe_fleet_interface::ACCEPTED_CONTRACTS.end() + 1,
            &[],
        );
        core.begin_tick(&[unsupported]);
        assert!(core.held().values().all(|h| !h.resumable));
    }

    /// A robot between the legs of a transport does not leave for the charger
    /// with the payload (F5).
    #[test]
    fn a_robot_between_legs_does_not_leave_for_the_charger() {
        let mut core = charge_core();
        core.submit_order(transport_order(), "MES-C").unwrap();
        let carrier = Uuid::new_v4();
        let d1 = core.begin_tick(&[charge_input(carrier, 0.0, 0.0, true, 0.9, vec![])]);
        let pickup = d1.dispatches[0].task_uuid;
        core.confirm_dispatch(pickup, carrier);
        core.finish_tick();
        // The pickup leg ends with the battery low, and the robot not free yet.
        core.begin_tick(&[charge_input(
            carrier,
            10.0,
            0.0,
            false,
            0.1,
            vec![
                RobotTaskEvent::TaskStarted {
                    robot_id: carrier,
                    task_id: pickup,
                },
                RobotTaskEvent::TaskCompleted {
                    robot_id: carrier,
                    task_id: pickup,
                },
            ],
        )]);
        core.finish_tick();
        core.begin_tick(&[charge_input(carrier, 10.0, 0.0, true, 0.1, vec![])]);
        assert!(!core.charge_assignments.contains_key(&carrier));
    }

    /// The intake seam: an order handed to the port is taken in on the tick, in
    /// the fleet's own time, and the upstream is told where it stands.
    #[test]
    fn an_order_from_the_upstream_port_is_taken_in_on_the_tick() {
        let mut core = core_with_world();
        let host = crate::host_queue::QueuedHost::new("order-sim", HostSystem::Simulator);
        core.set_host(Box::new(host.clone()));
        host.submit(probe_host_interface::HostOrder::new(
            "MES-9", "M", "B", "pallet",
        ));

        assert!(core.orders().is_empty(), "nothing before the tick");
        core.begin_tick(&[input(Uuid::new_v4(), 0.0, 0.0, true)]);

        assert_eq!(core.orders().len(), 1);
        assert_eq!(core.orders()[0].external_id(), "MES-9");
        assert!(event_names(&core).contains(&"OrderReceived"));
        assert_eq!(
            host.status_of("MES-9").expect("status").state,
            probe_host_interface::HostOrderState::Processing
        );
    }

    /// Provenance comes from what the adapter declared, not from a constant.
    ///
    /// A hard-coded source would make **every order in the ledger claim the same
    /// issuer** — true with one host of that kind attached, a lie on the first
    /// other adapter.
    ///
    /// Both directions are checked. Only asserting the MES case would still pass
    /// if the mapping were "always Mes", which is the same class of bug in the
    /// opposite direction.
    #[test]
    fn the_ledger_records_the_source_the_adapter_declared() {
        for (system, expected) in [
            (HostSystem::Mes, OrderSource::Mes),
            (HostSystem::Wms, OrderSource::Wms),
            (HostSystem::Simulator, OrderSource::OrderSimulator),
        ] {
            let mut core = core_with_world();
            let host = crate::host_queue::QueuedHost::new("upstream", system);
            core.set_host(Box::new(host.clone()));
            host.submit(probe_host_interface::HostOrder::new(
                "X-1", "M", "B", "pallet",
            ));

            core.begin_tick(&[input(Uuid::new_v4(), 0.0, 0.0, true)]);

            assert_eq!(
                core.orders()[0].order().source(),
                expected,
                "an order from an adapter declaring {system:?} must be recorded as {expected:?}"
            );
        }
    }

    /// The wire spelling is uppercase and matches `proto/order.proto`
    /// (`MES` / `WMS` / `ORDER_SIM`), not the Rust identifier `{:?}` would print.
    #[test]
    fn the_wire_vocabulary_is_uppercase() {
        assert_eq!(OrderSource::Mes.as_wire(), "MES");
        assert_eq!(OrderSource::Wms.as_wire(), "WMS");
        assert_eq!(OrderSource::OrderSimulator.as_wire(), "ORDER_SIM");
    }

    /// The whole chain: port intake to robot dispatch (ADR-036).
    #[test]
    fn upstream_extra_data_reaches_the_robot_dispatch() {
        let mut core = core_with_world();
        let host = crate::host_queue::QueuedHost::new("order-sim", HostSystem::Simulator);
        core.set_host(Box::new(host.clone()));
        let extra = serde_json::json!({"lift": {"height_mm": 350}, "lot": "L-1"});
        host.submit(
            probe_host_interface::HostOrder::new("MES-EX", "M", "B", "pallet")
                .with_extra_json(extra.clone()),
        );

        let decision = core.begin_tick(&[input(Uuid::new_v4(), 0.0, 0.0, true)]);

        let dispatched = decision
            .dispatches
            .first()
            .expect("the order produced a dispatch");
        assert_eq!(
            dispatched
                .spec
                .parameters
                .get(probe_fleet_interface::HOST_EXTRA_KEY),
            Some(&extra),
            "the upstream's data did not survive to the robot",
        );
    }

    // ── Admission and cancellation (ADR-034) ────────────────────────────────

    /// Wire an intake buffer to a core and hand it one order.
    fn with_upstream(core: &mut FleetCore, external_id: &str) -> crate::host_queue::QueuedHost {
        let host = crate::host_queue::QueuedHost::new("order-sim", HostSystem::Simulator);
        core.set_host(Box::new(host.clone()));
        host.submit(probe_host_interface::HostOrder::new(
            external_id,
            "M",
            "B",
            "pallet",
        ));
        host
    }

    /// The reason the upstream is told, after one tick.
    fn refusal(host: &crate::host_queue::QueuedHost, external_id: &str) -> HostRejectionReason {
        let report = host.status_of(external_id).expect("a verdict was reported");
        assert_eq!(report.state, HostOrderState::Rejected);
        report.reason.expect("a refusal names its reason")
    }

    /// Two orders from the upstream and one robot: `MES-A` goes to the robot
    /// (under way), `MES-B` waits. Returns the host, the robot and the task under
    /// way.
    fn one_order_under_way_one_waiting(
        core: &mut FleetCore,
    ) -> (crate::host_queue::QueuedHost, Uuid, Uuid) {
        let host = with_upstream(core, "MES-A");
        host.submit(probe_host_interface::HostOrder::new(
            "MES-B", "M", "B", "pallet",
        ));
        let robot = Uuid::new_v4();
        let decision = core.begin_tick(&[input(robot, 0.0, 0.0, true)]);
        assert_eq!(
            decision.dispatches.len(),
            1,
            "one robot, one order under way"
        );
        let task = decision.dispatches[0].task_uuid;
        core.confirm_dispatch(task, robot);
        (host, robot, task)
    }

    /// A robot at `x` on the line reporting that it started and finished `task`.
    fn finished(robot: Uuid, x: f64, task: Uuid) -> RobotInput {
        let mut report = input(robot, x, 0.0, true);
        report.task_events.push(RobotTaskEvent::TaskStarted {
            robot_id: robot,
            task_id: task,
        });
        report.task_events.push(RobotTaskEvent::TaskCompleted {
            robot_id: robot,
            task_id: task,
        });
        report
    }

    fn order_state(core: &FleetCore, external_id: &str) -> OrderState {
        core.orders()
            .iter()
            .find(|r| r.external_id() == external_id)
            .map(|r| r.order().state())
            .expect("the order is held")
    }

    /// A graceful stop takes no more orders, cancels the work that has not
    /// started and tells the upstream, and lets the work under way finish; it has
    /// drained once that work is done.
    #[test]
    fn a_graceful_stop_cancels_waiting_work_and_finishes_what_runs() {
        let mut core = core_with_world();
        let (host, robot, task) = one_order_under_way_one_waiting(&mut core);

        let interrupts = core.begin_stop(false);
        assert!(interrupts.is_empty(), "nothing under way is interrupted");
        assert_eq!(order_state(&core, "MES-B"), OrderState::Cancelled);
        assert_eq!(
            host.status_of("MES-B").map(|r| r.state),
            Some(HostOrderState::Cancelled)
        );
        assert_ne!(order_state(&core, "MES-A"), OrderState::Cancelled);
        assert!(!core.stop_drained(), "the work under way holds the stop");

        host.submit(probe_host_interface::HostOrder::new(
            "MES-C", "M", "B", "pallet",
        ));
        let done = finished(robot, 10.0, task);
        let decision = core.begin_tick(&[done]);
        assert_eq!(refusal(&host, "MES-C"), HostRejectionReason::FleetNotReady);
        assert_eq!(
            decision.dispatches.len(),
            1,
            "the second leg of the order under way"
        );
        let leg = decision.dispatches[0].task_uuid;
        core.confirm_dispatch(leg, robot);
        let done = finished(robot, 20.0, leg);
        core.begin_tick(&[done]);
        core.finish_tick();
        assert_eq!(order_state(&core, "MES-A"), OrderState::Completed);
        assert!(core.stop_drained());
    }

    /// Under the hold option the waiting work is neither cancelled nor run; it
    /// runs once the next solution starts.
    #[test]
    fn a_graceful_stop_can_hold_waiting_work_for_the_next_solution() {
        let mut core = core_with_world();
        core.set_unstarted_on_stop(UnstartedOnStop::Hold);
        let (_host, robot, task) = one_order_under_way_one_waiting(&mut core);

        core.begin_stop(false);
        let done = finished(robot, 10.0, task);
        let leg = core.begin_tick(&[done]).dispatches[0].task_uuid;
        core.confirm_dispatch(leg, robot);
        let done = finished(robot, 20.0, leg);
        core.begin_tick(&[done]);
        core.finish_tick();

        let decision = core.begin_tick(&[input(robot, 20.0, 0.0, true)]);
        assert!(decision.dispatches.is_empty(), "held, not run");
        assert_ne!(order_state(&core, "MES-B"), OrderState::Cancelled);
        assert!(core.stop_drained(), "held work does not hold the stop");

        core.resume_service();
        let decision = core.begin_tick(&[input(robot, 20.0, 0.0, true)]);
        assert_eq!(decision.dispatches.len(), 1, "the held order runs now");
    }

    /// An immediate stop cancels everything, the work under way included.
    #[test]
    fn an_immediate_stop_cancels_everything() {
        let mut core = core_with_world();
        let (_host, robot, task) = one_order_under_way_one_waiting(&mut core);

        let interrupts = core.begin_stop(true);
        assert_eq!(interrupts, vec![(robot, task)]);
        assert_eq!(order_state(&core, "MES-A"), OrderState::Cancelled);
        assert_eq!(order_state(&core, "MES-B"), OrderState::Cancelled);
        assert!(core.stop_drained());
    }

    /// The point of admission: an order the fleet cannot carry is
    /// **refused with a reason**, not dropped into a log line where the upstream
    /// never learns of it.
    #[test]
    fn an_unroutable_order_is_refused_with_its_reason() {
        let mut core = core_with_world();
        let host = with_upstream(&mut core, "MES-NR");
        // A world where M and B exist but nothing links them.
        let nodes = vec![node("M", 10.0, 0.0), node("B", 20.0, 0.0)];
        core.set_world(RouteGraph::from_nodes_and_links(nodes, &[]), Vec::new());

        core.begin_tick(&[input(Uuid::new_v4(), 0.0, 0.0, true)]);

        assert_eq!(refusal(&host, "MES-NR"), HostRejectionReason::NoRoute);
        assert_eq!(core.orders()[0].order().state(), OrderState::Rejected);
        assert_eq!(
            core.orders()[0].order().rejection(),
            Some(RejectionReason::NoRoute)
        );
        let names = event_names(&core);
        assert!(names.contains(&"OrderRejected"), "got {names:?}");
        // Never received: the fleet did not take ownership, so saying it did
        // would put a phantom arrival on the operator's timeline.
        assert!(!names.contains(&"OrderReceived"));
        assert!(core.missions().is_empty());
    }

    // ── Step places (ADR-034 ③ over ADR-037 steps) ─────────────────────────

    /// A port on node B, labelled for people.
    fn labelled_port(id: &str, label: &str) -> probe_world::Port {
        probe_world::Port {
            enabled: true,
            id: id.to_string(),
            label: Some(label.to_string()),
            node_id: "B".to_string(),
            level: None,
            direction: probe_world::PortDirection::default(),
            equip_id: None,
            direct_comm: None,
            comm_id: None,
            workspace: None,
            contact_offset: None,
        }
    }

    /// The line world with `ports` on it.
    fn core_with_ports(ports: &[probe_world::Port]) -> FleetCore {
        let mut core = core_with_world();
        let (graph, zones) = line_world();
        core.set_world_with_ports(graph, zones, ports);
        core
    }

    /// Hand the core's upstream one order carrying `steps`, its intent a
    /// transport whose own ends are fine.
    fn steps_order(
        core: &mut FleetCore,
        external_id: &str,
        steps: Vec<(probe_host_interface::HostStepKind, &str)>,
    ) -> crate::host_queue::QueuedHost {
        let host = crate::host_queue::QueuedHost::new("order-sim", HostSystem::Simulator);
        core.set_host(Box::new(host.clone()));
        let mut order = probe_host_interface::HostOrder::new(external_id, "M", "B", "pallet");
        order.steps = steps
            .into_iter()
            .map(|(kind, target)| probe_host_interface::HostOrderStep::new(kind, target))
            .collect();
        host.submit(order);
        host
    }

    fn loader(robot_id: Uuid, x: f64) -> RobotInput {
        let mut robot = input(robot_id, x, 0.0, true);
        robot.capabilities.add(capability::LOAD_HANDLING);
        robot
    }

    /// Steps are what runs, so a typo in them is refused before anything is
    /// taken, even when the intent's own ends exist.
    #[test]
    fn a_step_naming_a_place_the_world_lacks_is_refused() {
        use probe_host_interface::HostStepKind::Move;
        let mut core = core_with_world();
        let host = steps_order(&mut core, "MES-ST", vec![(Move, "A"), (Move, "PLATFORM-9")]);

        core.begin_tick(&[input(Uuid::new_v4(), 0.0, 0.0, true)]);

        assert_eq!(
            refusal(&host, "MES-ST"),
            HostRejectionReason::DestinationUnavailable
        );
        assert!(!event_names(&core).contains(&"OrderReceived"));
        assert!(core.missions().is_empty());
    }

    /// Steps run in sequence: two places with nothing between them is no route.
    #[test]
    fn steps_with_no_route_between_them_are_refused() {
        use probe_host_interface::HostStepKind::Move;
        let mut core = core_with_world();
        let nodes = vec![node("M", 10.0, 0.0), node("B", 20.0, 0.0)];
        core.set_world(RouteGraph::from_nodes_and_links(nodes, &[]), Vec::new());
        let host = steps_order(&mut core, "MES-SN", vec![(Move, "M"), (Move, "B")]);

        core.begin_tick(&[input(Uuid::new_v4(), 10.0, 0.0, true)]);

        assert_eq!(refusal(&host, "MES-SN"), HostRejectionReason::NoRoute);
    }

    /// A zone is an area, not somewhere to stand: a step names a node or a port.
    #[test]
    fn a_zone_is_not_a_step_target() {
        use probe_host_interface::HostStepKind::Move;
        let mut core = core_with_world();
        let host = steps_order(&mut core, "MES-SZ", vec![(Move, "ZB")]);

        core.begin_tick(&[input(Uuid::new_v4(), 0.0, 0.0, true)]);

        assert_eq!(
            refusal(&host, "MES-SZ"),
            HostRejectionReason::DestinationUnavailable
        );
    }

    /// A template's literal and an order's binding are judged like any step,
    /// once expanded.
    #[test]
    fn a_job_template_naming_nowhere_is_refused_by_literal_or_binding() {
        use probe_host_interface::{HostOrder, HostOrderStep, HostStepKind, OrderIntent};
        let mut core = core_with_world();
        let host = crate::host_queue::QueuedHost::new("order-sim", HostSystem::Simulator);
        core.set_host(Box::new(host.clone()));
        core.set_templates(crate::template::TemplateRegistry::from_templates([
            (
                "JT-TYPO".to_owned(),
                crate::template::JobTemplate::new(vec![HostOrderStep::new(
                    HostStepKind::Move,
                    "PLATFORM-9",
                )]),
            ),
            (
                "JT-SLOT".to_owned(),
                crate::template::JobTemplate::new(vec![HostOrderStep::new(
                    HostStepKind::Move,
                    "{waypoint}",
                )]),
            ),
        ]));
        host.submit(HostOrder::from_intent(
            "MES-JL",
            OrderIntent::JobTemplate {
                template_id: "JT-TYPO".to_owned(),
                bindings: std::collections::BTreeMap::new(),
            },
        ));
        let mut bindings = std::collections::BTreeMap::new();
        bindings.insert("waypoint".to_owned(), "PLATFORM-9".to_owned());
        host.submit(HostOrder::from_intent(
            "MES-JB",
            OrderIntent::JobTemplate {
                template_id: "JT-SLOT".to_owned(),
                bindings,
            },
        ));

        core.begin_tick(&[input(Uuid::new_v4(), 0.0, 0.0, true)]);

        for id in ["MES-JL", "MES-JB"] {
            assert_eq!(
                refusal(&host, id),
                HostRejectionReason::DestinationUnavailable,
                "{id}"
            );
        }
        assert!(core.missions().is_empty());
    }

    /// Under `auto` naming the label of one port is that port: the drive goes to
    /// its contact node and the act carries the port's id.
    #[test]
    fn a_port_label_names_its_port_under_auto_naming() {
        use probe_host_interface::HostStepKind::Pick;
        let mut core = core_with_ports(&[labelled_port("P-RACK", "Rack A")]);
        let host = steps_order(&mut core, "MES-PL", vec![(Pick, "Rack A")]);

        core.begin_tick(&[loader(Uuid::new_v4(), 0.0)]);

        assert!(
            host.status_of("MES-PL")
                .is_some_and(|r| r.state != HostOrderState::Rejected)
        );
        let plan: Vec<(&str, Option<&str>)> = core.missions()[0]
            .dag()
            .tasks()
            .iter()
            .map(|t| (t.task_type(), t.target()))
            .collect();
        assert_eq!(
            plan,
            vec![("navigate", Some("B")), ("pick", Some("P-RACK"))]
        );
    }

    /// A dispatch types its target against the world in force: the drive is
    /// bound to the contact node, the act to the port and the equipment it
    /// belongs to.
    #[test]
    fn a_dispatch_binds_the_drive_to_a_node_and_the_act_to_a_port() {
        use probe_host_interface::HostStepKind::Pick;
        let mut port = labelled_port("P-RACK", "Rack A");
        port.equip_id = Some("EQ-1".to_owned());
        let mut core = core_with_ports(&[port]);
        steps_order(&mut core, "MES-PB", vec![(Pick, "P-RACK")]);

        core.begin_tick(&[loader(Uuid::new_v4(), 0.0)]);

        let bound: Vec<Option<TaskBinding>> = core.missions()[0]
            .dag()
            .tasks()
            .iter()
            .map(|t| {
                core.pending_task_spec(t.id().as_uuid())
                    .and_then(Result::ok)
                    .and_then(|spec| spec.target)
            })
            .collect();
        assert_eq!(
            bound,
            vec![
                Some(TaskBinding::node("B")),
                Some(TaskBinding::Port {
                    equipment_id: Some("EQ-1".to_owned()),
                    port: "P-RACK".to_owned(),
                }),
            ]
        );
    }

    /// A protocol version as the solution pinned it: two stages of 30 s.
    fn pinned(id: &str) -> PinnedProtocol {
        let stage = probe_world::protocol::Stage {
            name: "s".to_owned(),
            expect: Vec::new(),
            expect_off: Vec::new(),
            output: Vec::new(),
            timeout_s: 30,
            action: None,
        };
        let body = probe_world::ProtocolBody {
            stages: vec![stage; 2],
            ..probe_world::ProtocolBody::default()
        };
        PinnedProtocol::new(id.to_owned(), 3, "RF".to_owned(), false, body)
    }

    /// Port `P-RACK` on contact node B, level 2 of
    /// placement `EQ-1`, running protocol `p-1` with its second stage set to
    /// 240 s, run by `executor`.
    fn equipment_port(executor: ProtocolExecutor) -> probe_world::Port {
        let mut port = labelled_port("P-RACK", "Rack A");
        port.equip_id = Some("EQ-1".to_owned());
        port.level = Some(2);
        port.comm_id = Some("RF-7".to_owned());
        port.direct_comm = Some(probe_world::DirectComm {
            protocol_id: "p-1".to_owned(),
            timeout_overrides: std::collections::BTreeMap::from([(1, 240)]),
            executor,
            retries: 2,
        });
        port
    }

    /// The line world with `port` on it, carrying `protocols`.
    fn core_at_port(port: probe_world::Port, protocols: Vec<PinnedProtocol>) -> FleetCore {
        let mut core = core_with_world();
        let (graph, zones) = line_world();
        core.install_world(
            WorldContext::with_ports(graph, zones, &[port]).with_protocols(protocols),
        );
        core
    }

    /// The dispatch of the `index`-th task of the first mission.
    fn task_spec(core: &FleetCore, index: usize) -> TaskSpec {
        let task = core.missions()[0].dag().tasks()[index].id().as_uuid();
        core.pending_task_spec(task).unwrap().unwrap()
    }

    /// A pick at an equipment port carries the work there, resolved from the
    /// world: the contact node, the protocol with the port's timeouts written in
    /// under the pinned digest, the radio address. The
    /// drive to the port carries the same block, so the robot knows to stop at
    /// the entry node for the handshake (ADR-094).
    #[test]
    fn a_pick_at_an_equipment_port_carries_the_work_there() {
        use probe_host_interface::HostStepKind::Pick;
        let mut core = core_at_port(equipment_port(ProtocolExecutor::Robot), vec![pinned("p-1")]);
        steps_order(&mut core, "MES-EQ", vec![(Pick, "P-RACK")]);
        core.begin_tick(&[rf_loader(Uuid::new_v4(), 0.0)]);

        let step = task_spec(&core, 1)
            .equipment
            .expect("the pick works the port");
        assert_eq!(
            task_spec(&core, 0).equipment.as_ref(),
            Some(&step),
            "the drive carries the work ahead"
        );
        assert_eq!(step.equipment_id, "EQ-1");
        assert_eq!(step.port, "P-RACK");
        assert_eq!(step.contact_node, "B");
        assert_eq!(step.level, Some(2));
        assert_eq!(step.direction, Some(TransferDirection::Receive));
        assert_eq!(step.comm_id.as_deref(), Some("RF-7"));
        assert_eq!(step.retries, 2, "the port's own retry count");
        let protocol = step.protocol.expect("the robot runs the port's protocol");
        assert_eq!(protocol.body.stages[0].timeout_s, 30);
        assert_eq!(protocol.body.stages[1].timeout_s, 240);
        assert_eq!(protocol.digest, pinned("p-1").digest);
    }

    /// Other work at the same stand before the pick does not part the drive from
    /// it: the drive still carries the pick's work, so the robot stops at the entry
    /// node for the handshake instead of driving into the dock.
    #[test]
    fn work_before_the_pick_at_the_same_port_keeps_the_drive_carrying_it() {
        use probe_host_interface::HostStepKind::{Pick, WorkInstruction};
        let mut core = core_at_port(equipment_port(ProtocolExecutor::Robot), vec![pinned("p-1")]);
        steps_order(
            &mut core,
            "MES-WI",
            vec![(WorkInstruction, "P-RACK"), (Pick, "P-RACK")],
        );
        let mut robot = rf_loader(Uuid::new_v4(), 0.0);
        robot
            .capabilities
            .add(capability::WORK_INSTRUCTION_EXECUTION);
        core.begin_tick(&[robot]);

        let step = task_spec(&core, 2)
            .equipment
            .expect("the pick works the port");
        assert_eq!(
            task_spec(&core, 0).equipment.as_ref(),
            Some(&step),
            "the drive carries the work ahead"
        );
    }

    /// A drop hands the payload over.
    #[test]
    fn a_drop_hands_the_payload_over() {
        use probe_host_interface::HostStepKind::Drop;
        let mut core = core_at_port(equipment_port(ProtocolExecutor::Robot), vec![pinned("p-1")]);
        // A drop first names the robot holding the payload (ADR-035 A2-4).
        pinned_steps_order(&mut core, "MES-DR", "R-1", vec![(Drop, "P-RACK")]);
        core.begin_tick(&[with_serial(rf_loader(Uuid::new_v4(), 0.0), "R-1")]);

        let step = task_spec(&core, 1).equipment.unwrap();
        assert_eq!(step.direction, Some(TransferDirection::Deliver));
    }

    /// Where the Fleet runs the handshake, the robot is given the port but no
    /// protocol to run.
    #[test]
    fn a_port_the_fleet_runs_gives_the_robot_no_protocol() {
        use probe_host_interface::HostStepKind::Pick;
        let mut core = core_at_port(equipment_port(ProtocolExecutor::Fleet), vec![pinned("p-1")]);
        steps_order(&mut core, "MES-FL", vec![(Pick, "P-RACK")]);
        core.begin_tick(&[loader(Uuid::new_v4(), 0.0)]);

        let step = task_spec(&core, 1).equipment.unwrap();
        assert_eq!(step.port, "P-RACK");
        assert_eq!(step.protocol, None);
    }

    /// A port's offset from its contact node reaches the robot as it was
    /// measured: it is taken against the dock, so no placement angle turns it.
    /// See ADR-094.
    #[test]
    fn a_ports_contact_offset_reaches_the_robot_unturned() {
        use probe_host_interface::HostStepKind::Pick;
        let mut port = equipment_port(ProtocolExecutor::Robot);
        port.contact_offset = Some(probe_world::ContactOffset {
            x: 0,
            y: -40,
            z: 1250,
        });
        let placement: probe_world::Equipment = serde_json::from_value(serde_json::json!({
            "id": "EQ-1",
            "equipment_type": "stocker",
            "pose": { "x": 20.0, "y": 0.0, "theta": std::f64::consts::FRAC_PI_2 },
        }))
        .unwrap();
        let mut core = core_with_world();
        let (graph, zones) = line_world();
        core.install_world(
            WorldContext::with_ports_and_equipment(graph, zones, &[port], &[placement])
                .with_protocols(vec![pinned("p-1")]),
        );
        steps_order(&mut core, "MES-CO", vec![(Pick, "P-RACK")]);
        core.begin_tick(&[rf_loader(Uuid::new_v4(), 0.0)]);

        let step = task_spec(&core, 1)
            .equipment
            .expect("the pick works the port");
        assert_eq!(
            step.contact_offset,
            Some(ContactOffset {
                x_mm: 0,
                y_mm: -40,
                z_mm: 1250
            })
        );
    }

    /// A pick at an equipment port goes out once the drive to it is done, with
    /// the port's protocol and nothing waiting: the dock is the layout's entry
    /// link, which the promotion gate checks. See ADR-094.
    #[test]
    fn a_pick_at_a_port_goes_out_once_the_drive_is_done() {
        use probe_host_interface::HostStepKind::Pick;
        let mut core = core_at_port(equipment_port(ProtocolExecutor::Robot), vec![pinned("p-1")]);
        steps_order(&mut core, "MES-NP", vec![(Pick, "P-RACK")]);
        let robot = Uuid::new_v4();

        let d1 = core.begin_tick(&[rf_loader(robot, 0.0)]);
        let drive = d1.dispatches[0].task_uuid;
        core.confirm_dispatch(drive, robot);
        core.finish_tick();
        let mut arrived = rf_loader(robot, 20.0);
        arrived.task_events.push(RobotTaskEvent::TaskStarted {
            robot_id: robot,
            task_id: drive,
        });
        arrived.task_events.push(RobotTaskEvent::TaskCompleted {
            robot_id: robot,
            task_id: drive,
        });
        let d2 = core.begin_tick(&[arrived]);
        let pick = d2
            .dispatches
            .iter()
            .find(|d| d.spec.task_type == "pick")
            .expect("the pick goes out");
        let step = pick.spec.equipment.as_ref().expect("with the port's work");
        assert!(step.protocol.is_some());
        assert_eq!(core.active_alarms().count(), 0, "nothing waits");
    }

    /// A pick whose port runs a protocol the world has no body for is not sent,
    /// nor is the drive to it: a drive carrying no step would read as work
    /// without a handshake and go into the dock. Both wait with an alarm and go
    /// once a world carrying the body is in.
    #[test]
    fn a_pick_whose_protocol_body_is_missing_waits_with_an_alarm() {
        use probe_host_interface::HostStepKind::Pick;
        let mut core = core_at_port(equipment_port(ProtocolExecutor::Robot), Vec::new());
        steps_order(&mut core, "MES-MS", vec![(Pick, "P-RACK")]);
        let robot = Uuid::new_v4();
        let alarm_up = |core: &FleetCore| {
            core.active_alarms()
                .any(|a| a.code.as_str() == PORT_PROTOCOL_MISSING_CODE)
        };

        let d1 = core.begin_tick(&[rf_loader(robot, 0.0)]);
        assert!(d1.dispatches.is_empty(), "the drive to the port is held");
        assert!(alarm_up(&core));
        core.finish_tick();

        let d3 = core.begin_tick(&[rf_loader(robot, 0.0)]);
        assert!(
            d3.dispatches.is_empty(),
            "still held while the body is missing"
        );
        assert!(alarm_up(&core));
        core.finish_tick();

        // The world promoted again carries the body. It is reserved, as a world
        // that arrives while work runs is, and the waiting mission does not hold
        // it off.
        let (graph, zones) = line_world();
        let mut parts = parts_of(graph, zones);
        parts.ports = vec![equipment_port(ProtocolExecutor::Robot)];
        parts.protocols = vec![pinned("p-1")];
        core.reserve_world(parts);
        let d4 = core.begin_tick(&[rf_loader(robot, 0.0)]);
        assert!(
            !core.world_reserved(),
            "the world with the body is in place"
        );
        assert_eq!(d4.dispatches.len(), 1);
        assert_eq!(d4.dispatches[0].spec.task_type, "navigate");
        assert!(
            d4.dispatches[0]
                .spec
                .equipment
                .as_ref()
                .is_some_and(|s| s.protocol.is_some())
        );
        assert!(!alarm_up(&core));
    }

    /// A mission waiting for a body still holds off a reserved world that drops
    /// its port: that swap would cancel it, and the payload may be aboard.
    #[test]
    fn a_mission_waiting_for_a_body_holds_off_a_world_without_its_port() {
        let (mut core, robot) = held_for_a_body("MES-MS-LOST", rf_loader);

        let (graph, zones) = line_world();
        core.reserve_world(parts_of(graph, zones));
        core.begin_tick(&[rf_loader(robot, 20.0)]);
        core.finish_tick();

        assert!(core.world_reserved(), "the swap waits on the mission");
        assert_eq!(core.missions().len(), 1);
        assert!(!core.missions()[0].state().is_terminal());
    }

    /// A pick at P-RACK held for the body of the port's protocol after the robot
    /// `as_robot` builds has driven to the port: the drive went out under a world
    /// that carried the body, which a world without it replaced on the way.
    fn held_for_a_body(order: &str, as_robot: fn(Uuid, f64) -> RobotInput) -> (FleetCore, Uuid) {
        use probe_host_interface::HostStepKind::Pick;
        let mut core = core_at_port(equipment_port(ProtocolExecutor::Robot), vec![pinned("p-1")]);
        steps_order(&mut core, order, vec![(Pick, "P-RACK")]);
        let robot = Uuid::new_v4();
        let d1 = core.begin_tick(&[as_robot(robot, 0.0)]);
        let drive = d1.dispatches[0].task_uuid;
        core.confirm_dispatch(drive, robot);
        core.finish_tick();
        let (graph, zones) = line_world();
        core.install_world(WorldContext::with_ports(
            graph,
            zones,
            &[equipment_port(ProtocolExecutor::Robot)],
        ));
        let mut arrived = as_robot(robot, 20.0);
        arrived.task_events = vec![
            RobotTaskEvent::TaskStarted {
                robot_id: robot,
                task_id: drive,
            },
            RobotTaskEvent::TaskCompleted {
                robot_id: robot,
                task_id: drive,
            },
        ];
        let d2 = core.begin_tick(&[arrived]);
        assert!(d2.dispatches.is_empty(), "the pick is held for the body");
        core.finish_tick();
        (core, robot)
    }

    /// The line world with P-RACK on `node`, carrying the body of its protocol.
    fn world_with_the_body(node: &str) -> WorldParts {
        let (graph, zones) = line_world();
        let mut parts = parts_of(graph, zones);
        let mut port = equipment_port(ProtocolExecutor::Robot);
        port.node_id = node.to_owned();
        parts.ports = vec![port];
        parts.protocols = vec![pinned("p-1")];
        parts
    }

    /// A mission waiting for a body holds off a reserved world that moves its
    /// port to another contact node: the robot stands at the old one, and the
    /// drive that brought it there is done.
    #[test]
    fn a_mission_waiting_for_a_body_holds_off_a_world_that_moves_its_port() {
        let (mut core, robot) = held_for_a_body("MES-MS-MOVED", rf_loader);
        let contact = equipment_port(ProtocolExecutor::Robot).node_id;
        assert_ne!(contact, "A");

        core.reserve_world(world_with_the_body("A"));
        let next = core.begin_tick(&[rf_loader(robot, 20.0)]);
        core.finish_tick();

        assert!(core.world_reserved(), "the swap waits on the mission");
        assert!(next.dispatches.is_empty(), "{next:?}");
        assert!(!core.missions()[0].state().is_terminal());

        // The same body on the same contact node goes in.
        core.reserve_world(world_with_the_body(&contact));
        let next = core.begin_tick(&[rf_loader(robot, 20.0)]);
        assert!(!core.world_reserved());
        assert_eq!(next.dispatches.len(), 1);
    }

    /// A mission waiting for a body also holds off a world that keeps its contact
    /// node's id but moves the node: the robot stands where the old one was.
    #[test]
    fn a_mission_waiting_for_a_body_holds_off_a_world_that_moves_its_contact_node() {
        let (mut core, robot) = held_for_a_body("MES-MS-COORD", rf_loader);
        let mut parts = world_with_the_body("B");
        let graph = RouteGraph::from_nodes_and_links(
            vec![
                node("A", 0.0, 0.0),
                node("M", 10.0, 0.0),
                node("B", 40.0, 0.0),
            ],
            &[two_way("AM", "A", "M"), two_way("MB", "M", "B")].concat(),
        );
        parts.graph = graph.clone();
        parts.planner = Box::new(AstarRouter::new(graph));
        core.reserve_world(parts);
        let next = core.begin_tick(&[rf_loader(robot, 20.0)]);
        core.finish_tick();
        assert!(
            core.world_reserved(),
            "the drive did not reach the moved node"
        );
        assert!(next.dispatches.is_empty(), "{next:?}");
    }

    /// A world that brings the body can ask the bound robot for a PIO module it
    /// no longer carries: the pick waits with an alarm rather than going to it or
    /// to another robot, and goes once the robot carries the module again.
    #[test]
    fn a_bound_robot_without_the_ports_pio_module_is_not_sent_the_pick() {
        let (mut core, robot) = held_for_a_body("MES-NO-RF", rf_loader);
        let alarm_up = |core: &FleetCore| {
            core.active_alarms()
                .any(|a| a.code.as_str() == ROBOT_PIO_MISSING_CODE)
        };
        let other = Uuid::new_v4();

        let contact = equipment_port(ProtocolExecutor::Robot).node_id;
        core.reserve_world(world_with_the_body(&contact));
        let next = core.begin_tick(&[loader(robot, 20.0), rf_loader(other, 20.0)]);
        core.finish_tick();
        assert!(
            !core.world_reserved(),
            "the world with the body is in place"
        );
        assert!(next.dispatches.is_empty(), "{next:?}");
        assert!(alarm_up(&core));
        assert!(!core.missions()[0].state().is_terminal());

        let still = core.begin_tick(&[loader(robot, 20.0), rf_loader(other, 20.0)]);
        core.finish_tick();
        assert!(still.dispatches.is_empty());
        assert!(alarm_up(&core));

        let fitted = core.begin_tick(&[rf_loader(robot, 20.0), rf_loader(other, 20.0)]);
        assert_eq!(fitted.dispatches.len(), 1);
        assert_eq!(fitted.dispatches[0].robot_id, robot);
        core.finish_tick();
        assert!(!alarm_up(&core));
    }

    /// A loader that also carries the RF PIO module the port's protocol asks for.
    fn rf_loader(robot_id: Uuid, x: f64) -> RobotInput {
        let mut robot = loader(robot_id, x);
        robot.capabilities.add(capability::PIO_RF);
        robot
    }

    /// An order is refused when no robot carries the PIO module its port's
    /// protocol medium asks for, and taken when one does.
    #[test]
    fn a_pick_at_an_rf_port_needs_a_robot_with_an_rf_module() {
        use probe_host_interface::HostStepKind::Pick;
        let mut core = core_at_port(equipment_port(ProtocolExecutor::Robot), vec![pinned("p-1")]);
        let host = steps_order(&mut core, "MES-NOPIO", vec![(Pick, "P-RACK")]);
        core.begin_tick(&[loader(Uuid::new_v4(), 0.0)]);
        assert_eq!(
            refusal(&host, "MES-NOPIO"),
            HostRejectionReason::NoCapableRobot
        );

        let mut core = core_at_port(equipment_port(ProtocolExecutor::Robot), vec![pinned("p-1")]);
        let host = steps_order(&mut core, "MES-PIO", vec![(Pick, "P-RACK")]);
        core.begin_tick(&[rf_loader(Uuid::new_v4(), 0.0)]);
        assert!(
            host.status_of("MES-PIO")
                .is_some_and(|r| r.state != HostOrderState::Rejected)
        );
    }

    /// Equipment that trades no signals asks no PIO module of the robot: a loader
    /// without one is sent an order that picks there, and one that drops there
    /// too, the protocol saying no way and the port no address. See ADR-085.
    #[test]
    fn a_port_over_no_medium_needs_no_robot_pio_module() {
        use probe_host_interface::HostStepKind::{Drop, Pick};
        let mut signal_less = pinned("p-1");
        signal_less.medium = "NONE".to_owned();
        let mut port = equipment_port(ProtocolExecutor::Robot);
        port.comm_id = None;
        let orders = [
            ("MES-NONE-PICK", vec![(Pick, "P-RACK")]),
            ("MES-NONE-DROP", vec![(Pick, "P-RACK"), (Drop, "P-RACK")]),
        ];
        for (order, steps) in orders {
            let mut core = core_at_port(port.clone(), vec![signal_less.clone()]);
            assert_eq!(
                core.world.as_ref().unwrap().pio_capability_of("P-RACK"),
                None
            );
            let host = steps_order(&mut core, order, steps);
            let next = core.begin_tick(&[loader(Uuid::new_v4(), 0.0)]);
            assert!(
                host.status_of(order)
                    .is_some_and(|r| r.state != HostOrderState::Rejected),
                "{order}: {:?}",
                host.status_of(order)
            );
            assert_eq!(next.dispatches.len(), 1, "{order}");
        }
    }

    /// A protocol that hands payloads out of the equipment: its material signal
    /// is expected on before the transfer.
    fn handing_out(id: &str) -> PinnedProtocol {
        let mut protocol = pinned(id);
        protocol.body.signals.equipment_to_robot = vec![probe_world::protocol::Signal {
            bit: 0,
            name: "MAT".to_owned(),
            behavior: "STATE_MIRROR".to_owned(),
            role: Some(probe_world::protocol::SignalRole::Material),
        }];
        protocol.body.stages[0].expect = vec!["MAT".to_owned()];
        protocol
    }

    /// A drop at a port whose protocol only hands payloads out is refused at
    /// the door, rather than sent to wait out the handshake; a pick there is
    /// taken.
    #[test]
    fn a_drop_at_a_port_that_only_hands_payloads_out_is_refused() {
        use probe_host_interface::HostStepKind::{Drop, Pick};
        let mut core = core_at_port(
            equipment_port(ProtocolExecutor::Robot),
            vec![handing_out("p-1")],
        );
        let host = steps_order(&mut core, "MES-WAY", vec![(Drop, "P-RACK")]);
        core.begin_tick(&[rf_loader(Uuid::new_v4(), 0.0)]);
        assert_eq!(
            refusal(&host, "MES-WAY"),
            HostRejectionReason::PortDirectionMismatch
        );

        let mut core = core_at_port(
            equipment_port(ProtocolExecutor::Robot),
            vec![handing_out("p-1")],
        );
        let host = steps_order(&mut core, "MES-PICK", vec![(Pick, "P-RACK")]);
        core.begin_tick(&[rf_loader(Uuid::new_v4(), 0.0)]);
        assert!(
            host.status_of("MES-PICK")
                .is_some_and(|r| r.state != HostOrderState::Rejected)
        );
    }

    /// A work instruction at a port runs no handshake, so it asks nothing of the
    /// robot's PIO modules; only the port's picks and drops do.
    #[test]
    fn an_instruction_at_an_rf_port_does_not_need_a_robot_pio_module() {
        use probe_host_interface::HostStepKind::WorkInstruction;
        let mut core = core_at_port(equipment_port(ProtocolExecutor::Robot), vec![pinned("p-1")]);
        let host = steps_order(&mut core, "MES-WI-P", vec![(WorkInstruction, "P-RACK")]);
        let mut able = input(Uuid::new_v4(), 0.0, 0.0, true);
        able.capabilities
            .add(capability::WORK_INSTRUCTION_EXECUTION);

        core.begin_tick(&[able]);

        assert_eq!(
            host.status_of("MES-WI-P").expect("a verdict").state,
            HostOrderState::Processing
        );
        assert_eq!(core.missions().len(), 1);
        assert!(task_spec(&core, 1).equipment.is_none());
    }

    /// The robot that takes a mission's first drive is held to its pick, so the
    /// drive already goes to a robot with the module, not to a nearer one
    /// without it.
    #[test]
    fn the_first_drive_of_a_mission_goes_to_a_robot_that_can_talk_to_its_port() {
        use probe_host_interface::HostStepKind::Pick;
        let mut core = core_at_port(equipment_port(ProtocolExecutor::Robot), vec![pinned("p-1")]);
        steps_order(&mut core, "MES-FIRST", vec![(Pick, "P-RACK")]);
        let near = Uuid::new_v4();
        let able = Uuid::new_v4();

        let d1 = core.begin_tick(&[loader(near, 18.0), rf_loader(able, 0.0)]);

        assert_eq!(d1.dispatches.len(), 1);
        assert_eq!(d1.dispatches[0].robot_id, able);
    }

    /// A port whose handshake the Fleet runs asks nothing of the robot's modules.
    #[test]
    fn a_port_the_fleet_runs_needs_no_robot_module() {
        use probe_host_interface::HostStepKind::Pick;
        let mut core = core_at_port(equipment_port(ProtocolExecutor::Fleet), vec![pinned("p-1")]);
        let host = steps_order(&mut core, "MES-FLPIO", vec![(Pick, "P-RACK")]);
        let d1 = core.begin_tick(&[loader(Uuid::new_v4(), 0.0)]);
        assert!(
            host.status_of("MES-FLPIO")
                .is_some_and(|r| r.state != HostOrderState::Rejected)
        );
        assert_eq!(d1.dispatches.len(), 1);
    }

    /// What kind of place an id names is a fact of the design: a port switched
    /// off is still a port, a floor spot is a port with no equipment, and
    /// anything else is taken as a node.
    #[test]
    fn a_place_is_bound_by_what_the_design_says_it_is() {
        let graph = RouteGraph::from_nodes_and_links(vec![node("B", 20.0, 0.0)], &[]);
        let mut off = labelled_port("P-OFF", "Off");
        off.enabled = false;
        off.equip_id = Some("EQ-1".to_owned());
        let floor = labelled_port("P-FLOOR", "Floor");
        let world = WorldContext::with_ports(graph, vec![], &[off, floor]);

        assert_eq!(world.node_of("P-OFF"), "P-OFF", "not usable now");
        assert_eq!(
            world.binding_of("P-OFF"),
            TaskBinding::Port {
                equipment_id: Some("EQ-1".to_owned()),
                port: "P-OFF".to_owned(),
            }
        );
        assert_eq!(
            world.binding_of("P-FLOOR"),
            TaskBinding::Port {
                equipment_id: None,
                port: "P-FLOOR".to_owned(),
            }
        );
        assert_eq!(world.binding_of("B"), TaskBinding::node("B"));
    }

    /// A site that contracts on ids does not read labels.
    #[test]
    fn a_port_label_is_refused_under_id_naming() {
        use probe_host_interface::HostStepKind::Pick;
        let mut core = core_with_ports(&[labelled_port("P-RACK", "Rack A")]);
        core.set_site_policy(SitePolicy {
            order_targets: TargetNaming::Id,
            ..SitePolicy::default()
        });
        let host = steps_order(&mut core, "MES-PI", vec![(Pick, "Rack A")]);

        core.begin_tick(&[loader(Uuid::new_v4(), 0.0)]);

        assert_eq!(
            refusal(&host, "MES-PI"),
            HostRejectionReason::DestinationUnavailable
        );
    }

    /// A label two ports carry says nothing about which one.
    #[test]
    fn a_label_two_ports_carry_is_refused() {
        use probe_host_interface::HostStepKind::Pick;
        let mut core = core_with_ports(&[
            labelled_port("P-RACK-1", "Rack A"),
            labelled_port("P-RACK-2", "Rack A"),
        ]);
        let host = steps_order(&mut core, "MES-PA", vec![(Pick, "Rack A")]);

        core.begin_tick(&[loader(Uuid::new_v4(), 0.0)]);

        assert_eq!(
            refusal(&host, "MES-PA"),
            HostRejectionReason::DestinationUnavailable
        );
    }

    /// A drive no route reaches from where its robot stands is not sent; it
    /// waits with an alarm and goes once a route exists.
    #[test]
    fn a_drive_with_no_route_waits_and_goes_once_one_exists() {
        use probe_host_interface::{HostOrder, OrderIntent};
        let mut core = core_with_world();
        let (graph, zones) = line_world();
        // An island a robot can stand on, linked to nothing.
        let mut nodes: Vec<_> = graph.nodes().cloned().collect();
        nodes.push(node("I", 100.0, 0.0));
        let links = graph.links().to_vec();
        core.set_world(RouteGraph::from_nodes_and_links(nodes, &links), zones);
        let host = crate::host_queue::QueuedHost::new("order-sim", HostSystem::Simulator);
        core.set_host(Box::new(host.clone()));
        host.submit(HostOrder::from_intent(
            "MES-RU",
            OrderIntent::Move {
                destination: "B".to_owned(),
                robot: None,
            },
        ));
        let robot = Uuid::new_v4();
        let alarm_up = |core: &FleetCore| {
            core.active_alarms()
                .any(|a| a.code.as_str() == ROUTE_UNAVAILABLE_CODE)
        };

        let held = core.begin_tick(&[input(robot, 100.0, 0.0, true)]);
        assert!(held.dispatches.is_empty(), "sent with no route");
        assert!(alarm_up(&core));
        assert_eq!(core.missions().len(), 1, "the order was taken");

        // A tick that does not plan the drive (its robot is out of the pool) has
        // found no route either: the alarm stands.
        let skipped = core.begin_tick(&[input(robot, 100.0, 0.0, false)]);
        assert!(skipped.dispatches.is_empty());
        assert!(alarm_up(&core), "the waiting drive still has no route");

        let sent = core.begin_tick(&[input(robot, 0.0, 0.0, true)]);
        assert_eq!(sent.dispatches.len(), 1);
        assert!(sent.dispatches[0].spec.parameters.contains_key("route"));
        assert!(!alarm_up(&core));
    }

    /// A held drive whose order is cancelled is no longer waiting, so the alarm
    /// it raised goes with it even though no tick planned it again.
    #[test]
    fn a_cancelled_drive_held_for_a_route_clears_its_alarm() {
        use probe_host_interface::{HostOrder, OrderIntent};
        let mut core = core_with_world();
        let (graph, zones) = line_world();
        let mut nodes: Vec<_> = graph.nodes().cloned().collect();
        nodes.push(node("I", 100.0, 0.0));
        let links = graph.links().to_vec();
        core.set_world(RouteGraph::from_nodes_and_links(nodes, &links), zones);
        let host = crate::host_queue::QueuedHost::new("order-sim", HostSystem::Simulator);
        core.set_host(Box::new(host.clone()));
        host.submit(HostOrder::from_intent(
            "MES-RC",
            OrderIntent::Move {
                destination: "B".to_owned(),
                robot: None,
            },
        ));
        let robot = Uuid::new_v4();
        let alarm_up = |core: &FleetCore| {
            core.active_alarms()
                .any(|a| a.code.as_str() == ROUTE_UNAVAILABLE_CODE)
        };

        core.begin_tick(&[input(robot, 100.0, 0.0, true)]);
        assert!(alarm_up(&core));
        host.cancel("MES-RC");
        core.begin_tick(&[input(robot, 100.0, 0.0, false)]);
        core.begin_tick(&[input(robot, 100.0, 0.0, false)]);
        assert!(!alarm_up(&core), "nothing waits for a route any more");
    }

    // ── Job template expansion ──────────────────────────────────────────────

    /// End to end through the core: a delivered template, then a
    /// `JobTemplate` order expands into a mission whose steps are the template's
    /// — with the order's binding substituted into the first leg's `{waypoint}`.
    #[test]
    fn a_job_template_order_expands_into_a_mission() {
        use probe_host_interface::{HostOrder, HostOrderStep, HostStepKind, OrderIntent};

        let mut core = core_with_world();
        let host = crate::host_queue::QueuedHost::new("order-sim", HostSystem::Simulator);
        core.set_host(Box::new(host.clone()));
        // "Run this course": the first leg is a `{waypoint}` slot, the second the literal B.
        core.set_templates(crate::template::TemplateRegistry::from_templates([(
            "JT-01".to_owned(),
            crate::template::JobTemplate::new(vec![
                HostOrderStep::new(HostStepKind::Move, "{waypoint}"),
                HostOrderStep::new(HostStepKind::Move, "B"),
            ]),
        )]));

        let mut bindings = std::collections::BTreeMap::new();
        bindings.insert("waypoint".to_owned(), "A".to_owned());
        host.submit(HostOrder::from_intent(
            "MES-JT",
            OrderIntent::JobTemplate {
                template_id: "JT-01".to_owned(),
                bindings,
            },
        ));

        core.begin_tick(&[input(Uuid::new_v4(), 0.0, 0.0, true)]);

        assert_eq!(core.orders().len(), 1);
        assert_eq!(core.orders()[0].order().state(), OrderState::Processing);
        assert_eq!(core.missions().len(), 1, "the order became one mission");
        let plan: Vec<(&str, Option<&str>)> = core.missions()[0]
            .dag()
            .tasks()
            .iter()
            .map(|t| (t.task_type(), t.target()))
            .collect();
        assert_eq!(
            plan,
            vec![("navigate", Some("A")), ("navigate", Some("B"))],
            "the {{waypoint}} leg resolved to A, then the literal B"
        );
    }

    /// An order the fleet took in but could not stand up still ends in a report
    /// under the id the intake minted — never silence (ADR-077). A registry
    /// holding a template with no steps stands in for such a fault; the wire
    /// does not install one.
    #[test]
    fn an_order_that_cannot_be_stood_up_is_reported_failed() {
        use probe_host_interface::{HostOrder, OrderIntent};

        let mut core = core_with_world();
        let host = crate::host_queue::QueuedHost::new("order-sim", HostSystem::Simulator);
        core.set_host(Box::new(host.clone()));
        core.set_templates(crate::template::TemplateRegistry::from_templates([(
            "JT-EMPTY".to_owned(),
            crate::template::JobTemplate::new(Vec::new()),
        )]));
        let minted = Uuid::new_v4();
        host.submit(
            HostOrder::from_intent(
                "MES-JT-E",
                OrderIntent::JobTemplate {
                    template_id: "JT-EMPTY".to_owned(),
                    bindings: std::collections::BTreeMap::new(),
                },
            )
            .with_order_id(minted),
        );

        core.begin_tick(&[input(Uuid::new_v4(), 0.0, 0.0, true)]);

        let report = host
            .status_of("MES-JT-E")
            .expect("the upstream hears what became of it");
        assert_eq!(report.state, HostOrderState::Failed);
        assert_eq!(report.order_id, minted);
        assert!(report.detail.is_some(), "a failure names its cause");
        assert!(core.missions().is_empty());
        assert_eq!(core.orders().len(), 1);
        assert_eq!(core.orders()[0].order().id().as_uuid(), minted);
        assert_eq!(core.orders()[0].order().state(), OrderState::Failed);
        let names = event_names(&core);
        assert!(names.contains(&"OrderFailed"), "got {names:?}");
    }

    /// A `JobTemplate` order for a template the fleet was never handed is
    /// refused as `UnknownJobTemplate` — not planned as an empty mission.
    #[test]
    fn a_job_template_order_for_an_unheld_template_is_refused() {
        use probe_host_interface::{HostOrder, OrderIntent};

        let mut core = core_with_world();
        let host = crate::host_queue::QueuedHost::new("order-sim", HostSystem::Simulator);
        core.set_host(Box::new(host.clone()));
        host.submit(HostOrder::from_intent(
            "MES-JT-U",
            OrderIntent::JobTemplate {
                template_id: "NOPE".to_owned(),
                bindings: std::collections::BTreeMap::new(),
            },
        ));

        core.begin_tick(&[input(Uuid::new_v4(), 0.0, 0.0, true)]);

        assert_eq!(
            refusal(&host, "MES-JT-U"),
            HostRejectionReason::UnknownJobTemplate
        );
        assert!(core.missions().is_empty());
        let names = event_names(&core);
        assert!(names.contains(&"OrderRejected"), "got {names:?}");
        assert!(!names.contains(&"OrderReceived"));
    }

    /// A template placeholder the order did not fill is refused as
    /// `UnboundTemplateBinding` — the fleet must not route to a literal `{name}`.
    #[test]
    fn a_job_template_order_missing_a_binding_is_refused() {
        use probe_host_interface::{HostOrder, HostOrderStep, HostStepKind, OrderIntent};

        let mut core = core_with_world();
        let host = crate::host_queue::QueuedHost::new("order-sim", HostSystem::Simulator);
        core.set_host(Box::new(host.clone()));
        core.set_templates(crate::template::TemplateRegistry::from_templates([(
            "JT-02".to_owned(),
            crate::template::JobTemplate::new(vec![HostOrderStep::new(
                HostStepKind::Move,
                "{station}",
            )]),
        )]));
        host.submit(HostOrder::from_intent(
            "MES-JT-B",
            OrderIntent::JobTemplate {
                template_id: "JT-02".to_owned(),
                bindings: std::collections::BTreeMap::new(),
            },
        ));

        core.begin_tick(&[input(Uuid::new_v4(), 0.0, 0.0, true)]);

        assert_eq!(
            refusal(&host, "MES-JT-B"),
            HostRejectionReason::UnboundTemplateBinding
        );
        assert!(core.missions().is_empty());
    }

    /// Build an input carrying a master-data serial, so an order can pin to it.
    fn with_serial(mut input: RobotInput, serial: &str) -> RobotInput {
        input.serial_number = Some(serial.to_owned());
        input
    }

    /// An order that names a robot binds its mission to that robot **at intake**
    /// — before any dispatch — and only that robot is offered the work, even with
    /// another free, capable robot standing by.
    #[test]
    fn a_move_order_naming_a_robot_pins_it_before_dispatch() {
        use probe_host_interface::{HostOrder, OrderIntent};

        let mut core = core_with_world();
        let host = crate::host_queue::QueuedHost::new("order-sim", HostSystem::Simulator);
        core.set_host(Box::new(host.clone()));
        host.submit(HostOrder::from_intent(
            "MES-MV",
            OrderIntent::Move {
                destination: "B".to_owned(),
                robot: Some("AMR-7".to_owned()),
            },
        ));

        let named = Uuid::new_v4();
        let other = Uuid::new_v4();
        let decision = core.begin_tick(&[
            with_serial(input(named, 0.0, 0.0, true), "AMR-7"),
            with_serial(input(other, 0.0, 0.0, true), "AMR-9"),
        ]);

        assert_eq!(core.missions().len(), 1, "the order became one mission");
        let mission_id = core.missions()[0].id();
        assert_eq!(
            core.mission_robot.get(&mission_id),
            Some(&named),
            "the mission was pinned to the named robot at intake"
        );
        assert_eq!(
            decision.dispatches.len(),
            1,
            "only the named robot is dispatched, not the other free one"
        );
        assert_eq!(decision.dispatches[0].robot_id, named);
    }

    /// The pin is set at intake, not at dispatch: if the named robot is busy, the
    /// task **waits** rather than diverting to another free robot — and the
    /// binding stands even though no dispatch has confirmed it.
    #[test]
    fn a_move_order_naming_a_busy_robot_waits_rather_than_diverting() {
        use probe_host_interface::{HostOrder, OrderIntent};

        let mut core = core_with_world();
        let host = crate::host_queue::QueuedHost::new("order-sim", HostSystem::Simulator);
        core.set_host(Box::new(host.clone()));
        host.submit(HostOrder::from_intent(
            "MES-MV-BUSY",
            OrderIntent::Move {
                destination: "B".to_owned(),
                robot: Some("AMR-7".to_owned()),
            },
        ));

        let named = Uuid::new_v4();
        let other = Uuid::new_v4();
        // The named robot is present (admission passes) but not available; a
        // second robot is free and capable and must not be handed the work.
        let decision = core.begin_tick(&[
            with_serial(input(named, 0.0, 0.0, false), "AMR-7"),
            with_serial(input(other, 0.0, 0.0, true), "AMR-9"),
        ]);

        let mission_id = core.missions()[0].id();
        assert_eq!(
            core.mission_robot.get(&mission_id),
            Some(&named),
            "bound at intake, without any dispatch having confirmed it"
        );
        assert!(
            decision.dispatches.is_empty(),
            "the work waits for its robot; it is never diverted to another"
        );
    }

    /// An order pinning a robot the fleet does not have is refused, not diverted:
    /// naming a phantom robot must not silently send a different one — the ledger
    /// would then lie about which robot ran.
    #[test]
    fn a_move_order_naming_an_unknown_robot_is_refused() {
        use probe_host_interface::{HostOrder, OrderIntent};

        let mut core = core_with_world();
        let host = crate::host_queue::QueuedHost::new("order-sim", HostSystem::Simulator);
        core.set_host(Box::new(host.clone()));
        host.submit(HostOrder::from_intent(
            "MES-MV-GHOST",
            OrderIntent::Move {
                destination: "B".to_owned(),
                robot: Some("GHOST".to_owned()),
            },
        ));

        core.begin_tick(&[with_serial(input(Uuid::new_v4(), 0.0, 0.0, true), "AMR-7")]);

        assert_eq!(
            refusal(&host, "MES-MV-GHOST"),
            HostRejectionReason::UnknownRobot
        );
        assert!(core.missions().is_empty());
    }

    /// An order whose first pick or drop is a drop names the robot holding its
    /// payload, or it is refused: with no robot named the fleet would have to
    /// guess whose payload to unload. A move before the drop does not change
    /// that, and an order that picks before it drops needs no robot.
    #[test]
    fn an_order_starting_with_a_drop_must_name_its_robot() {
        use probe_host_interface::HostStepKind::{Drop, Move, Pick};
        let mut core = core_with_world();
        let robot = with_serial(loader(Uuid::new_v4(), 0.0), "R-1");

        let host = steps_order(&mut core, "MES-DROP", vec![(Drop, "B")]);
        core.begin_tick(std::slice::from_ref(&robot));
        assert_eq!(
            refusal(&host, "MES-DROP"),
            HostRejectionReason::DropWithoutRobot
        );

        let host = steps_order(&mut core, "MES-MOVE-DROP", vec![(Move, "M"), (Drop, "B")]);
        core.begin_tick(std::slice::from_ref(&robot));
        assert_eq!(
            refusal(&host, "MES-MOVE-DROP"),
            HostRejectionReason::DropWithoutRobot
        );
        assert!(core.missions().is_empty());

        let host = steps_order(&mut core, "MES-PICK-DROP", vec![(Pick, "M"), (Drop, "B")]);
        core.begin_tick(std::slice::from_ref(&robot));
        assert_ne!(
            host.status_of("MES-PICK-DROP").map(|r| r.state),
            Some(HostOrderState::Rejected)
        );
        assert_eq!(core.missions().len(), 1, "a pick first needs no robot");
    }

    /// A transport pinned on the order, not in its intent, binds the robot the
    /// same way a pinned move does: the laden robot unloads, and another free
    /// robot is not offered the work.
    #[test]
    fn a_transport_pinned_to_a_robot_drops_from_that_robot() {
        use probe_host_interface::{HostOrder, HostOrderStep, HostStepKind::Drop};
        let robot = Uuid::new_v4();
        let (mut core, _) = laden_core(robot);
        let host = crate::host_queue::QueuedHost::new("order-sim", HostSystem::Simulator);
        core.set_host(Box::new(host.clone()));
        let mut order =
            HostOrder::new("MES-T-DROP", "M", "B", "pallet").pinned_to(Some("R-1".to_owned()));
        order.steps = vec![HostOrderStep::new(Drop, "B")];
        host.submit(order);

        let other = Uuid::new_v4();
        let sent = run_dispatches(
            &mut core,
            &[with_serial(loader(robot, 10.0), "R-1"), loader(other, 0.0)],
        );
        assert!(sent.iter().all(|d| d.robot_id == robot), "{sent:?}");
        assert!(sent.iter().any(|d| d.spec.task_type == "drop"), "{sent:?}");
        let report = host.status_of("MES-T-DROP").expect("a report");
        assert_eq!(report.state, HostOrderState::Completed);
        assert!(!core.carrying_robots().contains(&robot));
    }

    /// A pin on any kind of order names a robot the fleet must have; a serial no
    /// connected robot carries is refused rather than handed to another.
    #[test]
    fn a_transport_pinned_to_an_unknown_robot_is_refused() {
        use probe_host_interface::HostOrder;
        let mut core = core_with_world();
        let host = crate::host_queue::QueuedHost::new("order-sim", HostSystem::Simulator);
        core.set_host(Box::new(host.clone()));
        host.submit(
            HostOrder::new("MES-T-GHOST", "M", "B", "pallet").pinned_to(Some("GHOST".to_owned())),
        );

        core.begin_tick(&[with_serial(loader(Uuid::new_v4(), 0.0), "R-1")]);

        assert_eq!(
            refusal(&host, "MES-T-GHOST"),
            HostRejectionReason::UnknownRobot
        );
        assert!(core.missions().is_empty());
    }

    /// `robot`, named `R-1`, at `x` with its load sensor reading `load`.
    fn sensing(robot: Uuid, x: f64, load: Option<bool>) -> RobotInput {
        let mut input = with_serial(loader(robot, x), "R-1");
        input.reported_load = load;
        input
    }

    /// A robot the fleet remembers laden whose sensor reads it empty takes no
    /// work, not even a drop pinned to it: a person finds the payload first.
    /// Once the sensor reads it aboard again, the drop goes out.
    #[test]
    fn a_laden_robot_whose_sensor_reads_empty_takes_no_pinned_drop() {
        use probe_host_interface::HostStepKind::Drop;
        let robot = Uuid::new_v4();
        let (mut core, _) = laden_core(robot);
        pinned_steps_order(&mut core, "MES-DROP", "R-1", vec![(Drop, "B")]);

        for _ in 0..2 {
            let decision = core.begin_tick(&[sensing(robot, 10.0, Some(false))]);
            core.finish_tick();
            assert!(decision.dispatches.is_empty(), "{:?}", decision.dispatches);
        }
        let alarm = standing(&core, PAYLOAD_MISMATCH_CODE, robot).expect("raised");
        assert_eq!(alarm.grade, AlarmGrade::Warning);
        assert_eq!(alarm.params["variant"], "missing");

        let decision = core.begin_tick(&[sensing(robot, 10.0, Some(true))]);
        assert_eq!(decision.dispatches.len(), 1);
        assert!(standing(&core, PAYLOAD_MISMATCH_CODE, robot).is_none());
    }

    /// A payload the fleet does not know of holds the robot back from work no
    /// one pinned to it, and its handover says why. A drop pinned to it says the
    /// upstream knows the payload is aboard; the sensor agreeing, it goes out.
    #[test]
    fn a_payload_the_fleet_does_not_know_holds_the_robot_back() {
        use probe_host_interface::HostStepKind::{Drop, Pick};
        let mut core = core_with_world();
        let robot = Uuid::new_v4();
        let at = || handed_over(sensing(robot, 0.0, Some(true)), 2, &[]);
        steps_order(&mut core, "MES-PICK", vec![(Pick, "M")]);
        let decision = core.begin_tick(&[at()]);
        core.finish_tick();
        assert!(decision.dispatches.is_empty(), "{:?}", decision.dispatches);
        let init = decision
            .inits
            .iter()
            .find(|i| i.robot_id == robot)
            .expect("an init");
        assert_eq!(init.not_ready, [crate::readiness::PAYLOAD_MISMATCH]);
        let alarm = standing(&core, PAYLOAD_MISMATCH_CODE, robot).expect("raised");
        assert_eq!(alarm.params["variant"], "unexpected");

        pinned_steps_order(&mut core, "MES-DROP", "R-1", vec![(Drop, "B")]);
        let mut sent = Vec::new();
        for _ in 0..2 {
            sent.extend(core.begin_tick(&[at()]).dispatches);
            core.finish_tick();
        }
        assert_eq!(sent.len(), 1, "{sent:?}");
        assert_eq!(sent[0].spec.external_id.as_deref(), Some("MES-DROP"));
        assert!(standing(&core, PAYLOAD_MISMATCH_CODE, robot).is_none());
    }

    /// Runs a pick-then-drop order on a robot whose sensor reads `after_pick`
    /// once the pick is done, and checks after every tick that no payload
    /// mismatch stands. Returns the kinds of work sent and the order's host.
    fn run_sensed_order(after_pick: bool) -> (Vec<String>, crate::host_queue::QueuedHost) {
        use probe_host_interface::HostStepKind::{Drop, Pick};
        let mut core = core_with_world();
        let robot = Uuid::new_v4();
        let host = steps_order(&mut core, "MES-PD", vec![(Pick, "M"), (Drop, "B")]);
        let mut load = Some(false);
        let mut done: Vec<RobotTaskEvent> = Vec::new();
        let mut kinds = Vec::new();
        for _ in 0..20 {
            let mut at = sensing(robot, 10.0, load);
            at.task_events = std::mem::take(&mut done);
            let decision = core.begin_tick(&[at]);
            core.finish_tick();
            assert!(
                standing(&core, PAYLOAD_MISMATCH_CODE, robot).is_none(),
                "after {kinds:?}"
            );
            for d in &decision.dispatches {
                core.confirm_dispatch(d.task_uuid, d.robot_id);
                done.push(RobotTaskEvent::TaskCompleted {
                    robot_id: d.robot_id,
                    task_id: d.task_uuid,
                });
                match d.spec.task_type.as_str() {
                    "pick" => load = Some(after_pick),
                    "drop" => load = Some(false),
                    _ => {}
                }
                kinds.push(d.spec.task_type.clone());
            }
            if decision.dispatches.is_empty() && done.is_empty() {
                break;
            }
        }
        (kinds, host)
    }

    /// Between the steps of its own order a robot's sensor reads what the order
    /// just did, ahead of what the fleet remembers: it is not judged, and the
    /// order runs through.
    #[test]
    fn a_robot_between_the_steps_of_its_order_is_not_judged() {
        let (kinds, host) = run_sensed_order(true);
        assert!(kinds.contains(&"drop".to_owned()), "{kinds:?}");
        let report = host.status_of("MES-PD").expect("a report");
        assert_eq!(report.state, HostOrderState::Completed);
    }

    /// A sensor that reads the payload gone in the middle of an order is the
    /// order's to answer at its drop, not a mismatch between orders.
    #[test]
    fn a_sensor_reading_mid_order_is_left_to_the_order() {
        let (kinds, _) = run_sensed_order(false);
        assert!(kinds.contains(&"drop".to_owned()), "{kinds:?}");
    }

    /// A robot that reports a step under way, even one the fleet holds no
    /// mission for, may be mid-transfer: its sensor is not read against the
    /// fleet's memory until it reports none.
    #[test]
    fn a_robot_reporting_a_step_under_way_is_not_judged() {
        let mut core = core_with_world();
        let robot = Uuid::new_v4();
        let mut busy = sensing(robot, 0.0, Some(true));
        busy.reported_task = Some(Uuid::new_v4());
        core.begin_tick(&[busy]);
        core.finish_tick();
        assert!(standing(&core, PAYLOAD_MISMATCH_CODE, robot).is_none());

        core.begin_tick(&[sensing(robot, 0.0, Some(true))]);
        assert!(standing(&core, PAYLOAD_MISMATCH_CODE, robot).is_some());
    }

    /// An order's ending marks what it left aboard for the ledger, once per
    /// change and with the order: a pick-only order marks the payload aboard, a
    /// move pinned to the robot marks nothing, a drop pinned to it marks it off.
    #[test]
    fn an_ending_order_marks_the_payload_it_left() {
        use probe_host_interface::HostStepKind::{Drop, Move};
        let robot = Uuid::new_v4();
        let (mut core, host) = laden_core(robot);
        let order = host.status_of("MES-PICK").expect("a report").order_id;
        assert_eq!(
            core.take_payload_marks(),
            [PayloadMark {
                robot,
                aboard: true,
                order
            }]
        );

        pinned_steps_order(&mut core, "MES-MOVE", "R-1", vec![(Move, "B")]);
        run_dispatches(&mut core, &[with_serial(loader(robot, 10.0), "R-1")]);
        assert!(
            core.take_payload_marks().is_empty(),
            "a move takes nothing off"
        );

        pinned_steps_order(&mut core, "MES-DROP", "R-1", vec![(Drop, "M")]);
        run_dispatches(&mut core, &[with_serial(loader(robot, 20.0), "R-1")]);
        let marks = core.take_payload_marks();
        assert_eq!(marks.iter().map(|m| m.aboard).collect::<Vec<_>>(), [false]);
    }

    /// Each dispatch's task type and the load it starts with, in the order sent.
    fn loads_sent(sent: &[DispatchIntent]) -> Vec<(String, LoadAboard)> {
        sent.iter()
            .map(|d| (d.spec.task_type.clone(), d.spec.load.clone()))
            .collect()
    }

    /// A robot starts each task told what it carries: not known before the pick,
    /// the order's payload once it is picked, and empty after a drop the
    /// equipment's handshake took, into the next order too.
    #[test]
    fn a_task_starts_with_the_load_the_robot_was_left_with() {
        use probe_host_interface::HostStepKind::{Drop, Move, Pick};
        let mut core = core_at_port(equipment_port(ProtocolExecutor::Robot), vec![pinned("p-1")]);
        let robot = Uuid::new_v4();
        steps_order(&mut core, "MES-PD", vec![(Pick, "M"), (Drop, "P-RACK")]);
        let loads = loads_sent(&run_dispatches(&mut core, &[rf_loader(robot, 0.0)]));
        let picked = loads
            .iter()
            .position(|(kind, _)| kind == "pick")
            .expect("a pick");
        assert!(
            loads[..=picked]
                .iter()
                .all(|(_, load)| *load == LoadAboard::Unknown),
            "{loads:?}"
        );
        let laden = LoadAboard::Laden(vec!["pallet".to_owned()]);
        assert!(
            loads[picked + 1..].iter().all(|(_, load)| *load == laden),
            "{loads:?}"
        );
        assert!(loads.iter().any(|(kind, _)| kind == "drop"), "{loads:?}");

        steps_order(&mut core, "MES-MV", vec![(Move, "A")]);
        let next = loads_sent(&run_dispatches(&mut core, &[rf_loader(robot, 20.0)]));
        assert_eq!(next[0].1, LoadAboard::Empty, "{next:?}");
    }

    /// A drop no handshake confirmed leaves the robot's load unknown: the
    /// fleet's memory alone is no evidence it is empty. A person saying so is,
    /// and survives a restart through the ledger.
    #[test]
    fn only_evidence_tells_a_robot_it_is_empty() {
        use probe_host_interface::HostStepKind::{Drop, Move, Pick};
        let mut core = core_with_world();
        let robot = Uuid::new_v4();
        steps_order(&mut core, "MES-PD", vec![(Pick, "M"), (Drop, "B")]);
        run_dispatches(&mut core, &[loader(robot, 0.0)]);
        assert!(!core.remembers_payload(robot));
        steps_order(&mut core, "MES-MV", vec![(Move, "A")]);
        let next = loads_sent(&run_dispatches(&mut core, &[loader(robot, 20.0)]));
        assert_eq!(next[0].1, LoadAboard::Unknown, "{next:?}");

        core.settle_payload(robot, false).expect("settled");
        steps_order(&mut core, "MES-MV2", vec![(Move, "B")]);
        let next = loads_sent(&run_dispatches(&mut core, &[loader(robot, 0.0)]));
        assert_eq!(next[0].1, LoadAboard::Empty, "{next:?}");

        let mut restarted = core_with_world();
        restarted.restore(FleetPersistSnapshot {
            confirmed_empty: vec![robot],
            ..FleetPersistSnapshot::default()
        });
        steps_order(&mut restarted, "MES-MV3", vec![(Move, "A")]);
        let next = loads_sent(&run_dispatches(&mut restarted, &[loader(robot, 20.0)]));
        assert_eq!(next[0].1, LoadAboard::Empty, "{next:?}");

        // Work since the person's word overtakes it, though the robot ends empty
        // as it began: the ledger is marked, or a restart reads the word back.
        core.take_payload_marks();
        steps_order(&mut core, "MES-PD2", vec![(Pick, "M"), (Drop, "B")]);
        run_dispatches(&mut core, &[loader(robot, 0.0)]);
        let marks = core.take_payload_marks();
        assert!(
            marks.iter().any(|m| m.robot == robot && !m.aboard),
            "{marks:?}"
        );
        steps_order(&mut core, "MES-MV4", vec![(Move, "A")]);
        let next = loads_sent(&run_dispatches(&mut core, &[loader(robot, 20.0)]));
        assert_eq!(next[0].1, LoadAboard::Unknown, "{next:?}");
    }

    /// A drop that went out, failed and goes out again may have moved the
    /// payload: its robot's load is not known, though the pick before it was
    /// done.
    #[test]
    fn a_handover_that_goes_out_again_starts_with_the_load_unknown() {
        use probe_fleet_interface::equipment::{PayloadHolder, TransferPhase};
        let report = handshake_report(TransferPhase::During, PayloadHolder::Unknown);
        let (mut core, _host) = fail_handover("drop", Some(&report));
        let mission = *core.held().keys().next().expect("held");
        let robot = core.held()[&mission].robot;
        let drop = core
            .missions()
            .iter()
            .find(|m| m.id() == mission)
            .and_then(|m| m.dag().tasks().iter().find(|t| t.task_type() == "drop"))
            .expect("the drop")
            .id()
            .as_uuid();

        core.resume_held(mission.as_uuid()).expect("resumable");
        let next = core.begin_tick(&[loader(robot, 0.0)]);
        let again = next
            .dispatches
            .iter()
            .find(|d| d.task_uuid == drop)
            .expect("the drop goes out again");
        assert_eq!(again.spec.attempt, 2);
        assert_eq!(again.spec.load, LoadAboard::Unknown);
    }

    /// A person settles what a robot carries while it has no work under way;
    /// the caller records the act with its author, so the core marks nothing.
    /// A robot with work under way is refused.
    #[test]
    fn a_person_settles_a_robots_payload_between_orders() {
        use probe_host_interface::HostStepKind::{Drop, Pick};
        let robot = Uuid::new_v4();
        let (mut core, _) = laden_core(robot);
        assert!(core.remembers_payload(robot));
        core.take_payload_marks();
        core.settle_payload(robot, false).expect("settled");
        assert!(!core.remembers_payload(robot));
        assert!(!core.carrying_robots().contains(&robot));
        assert!(core.take_payload_marks().is_empty());

        steps_order(&mut core, "MES-PD", vec![(Pick, "M"), (Drop, "B")]);
        let decision = core.begin_tick(&[with_serial(loader(robot, 10.0), "R-1")]);
        for d in &decision.dispatches {
            core.confirm_dispatch(d.task_uuid, d.robot_id);
        }
        core.finish_tick();
        assert!(!decision.dispatches.is_empty());
        assert_eq!(core.settle_payload(robot, true), Err(PayloadBusy::UnderWay));
    }

    /// A restart brings back the robots the ledger last left carrying a payload:
    /// they take only work pinned to them, as before it.
    #[test]
    fn a_restart_brings_back_the_robots_left_laden() {
        use probe_host_interface::HostStepKind::Pick;
        let mut core = core_with_world();
        let robot = Uuid::new_v4();
        core.restore(FleetPersistSnapshot {
            laden: vec![robot],
            ..FleetPersistSnapshot::default()
        });
        assert!(core.carrying_robots().contains(&robot));
        steps_order(&mut core, "MES-PICK", vec![(Pick, "M")]);
        let decision = core.begin_tick(&[with_serial(loader(robot, 10.0), "R-1")]);
        assert!(decision.dispatches.is_empty(), "{:?}", decision.dispatches);
    }

    /// The robot that takes a mission's first leg is held to all of it, so a
    /// robot that can drive but not lift is not given the drive to a pick, even
    /// standing nearer; a robot that can do the whole mission is.
    #[test]
    fn a_mission_goes_to_a_robot_that_can_do_all_of_it() {
        use probe_host_interface::HostStepKind::Pick;
        let mut core = core_with_world();
        let driver = Uuid::new_v4();
        let lifter = Uuid::new_v4();
        steps_order(&mut core, "MES-P", vec![(Pick, "B")]);
        let decision = core.begin_tick(&[input(driver, 10.0, 0.0, true), loader(lifter, 0.0)]);
        let robots: Vec<Uuid> = decision.dispatches.iter().map(|d| d.robot_id).collect();
        assert_eq!(robots, [lifter], "{:?}", decision.dispatches);
    }

    /// A software update goes to its robot even while the fleet gives that robot
    /// no new work for its software, as the update is how it is put right; a
    /// move pinned to another robot held back the same way waits.
    #[test]
    fn a_software_update_reaches_a_robot_held_back_for_its_contract() {
        use probe_host_interface::{HostOrder, OrderIntent};
        let mut core = core_with_service_points();
        let host = crate::host_queue::QueuedHost::new("order-sim", HostSystem::Simulator);
        core.set_host(Box::new(host.clone()));
        host.submit(HostOrder::from_intent(
            "SW-1",
            OrderIntent::SoftwareUpdate {
                release_id: "rel-42".to_owned(),
                robots: vec!["AMR-1".to_owned()],
            },
        ));
        host.submit(HostOrder::moving("MV-1", "B").pinned_to(Some("AMR-2".to_owned())));
        let r1 = Uuid::new_v4();
        let r2 = Uuid::new_v4();
        let behind = |robot, x, serial| {
            with_serial(
                handed_over(
                    input(robot, x, 0.0, true),
                    probe_fleet_interface::ACCEPTED_CONTRACTS.end() + 1,
                    &[],
                ),
                serial,
            )
        };
        let decision = core.begin_tick(&[behind(r1, 0.0, "AMR-1"), behind(r2, 20.0, "AMR-2")]);

        assert_eq!(core.missions().len(), 2);
        let robots: Vec<Uuid> = decision.dispatches.iter().map(|d| d.robot_id).collect();
        assert_eq!(robots, [r1], "{:?}", decision.dispatches);
    }

    // ── Software-update orders ──────────────────────────────────────────────

    fn sp_node(id: &str, x: f64, y: f64) -> RouteNode {
        RouteNode {
            service_point: true,
            ..node(id, x, y)
        }
    }

    /// A line SL(-10,sp)—A(0)—M(10)—B(20)—SR(30,sp): a robot at A parks at SL,
    /// one at B parks at SR (each its nearer service point). No zones, so the
    /// dispatch is not gated by traffic — the assertions are about pins, not hops.
    fn core_with_service_points() -> FleetCore {
        let nodes = vec![
            sp_node("SL", -10.0, 0.0),
            node("A", 0.0, 0.0),
            node("M", 10.0, 0.0),
            node("B", 20.0, 0.0),
            sp_node("SR", 30.0, 0.0),
        ];
        let graph = RouteGraph::from_nodes_and_links(
            nodes,
            &[
                two_way("SLA", "SL", "A"),
                two_way("AM", "A", "M"),
                two_way("MB", "M", "B"),
                two_way("BSR", "B", "SR"),
            ]
            .concat(),
        );
        FleetCore::new(
            Box::new(GreedyScheduler::new()),
            Box::new(AstarRouter::new(graph.clone())),
            Box::new(BasicTrafficManager::new()),
        )
        .with_world(graph, Vec::new())
    }

    /// A software-update order fans out to **one pinned mission per target
    /// robot** (Order:Mission 1:N), and each robot is sent to *its* nearest
    /// service point — the pin is set at intake, before any dispatch, so only the
    /// named robots move.
    #[test]
    fn a_software_update_pins_each_target_to_its_nearest_service_point() {
        use probe_host_interface::{HostOrder, OrderIntent};

        let mut core = core_with_service_points();
        let host = crate::host_queue::QueuedHost::new("order-sim", HostSystem::Simulator);
        core.set_host(Box::new(host.clone()));
        host.submit(HostOrder::from_intent(
            "SW-1",
            OrderIntent::SoftwareUpdate {
                release_id: "rel-42".to_owned(),
                robots: vec!["AMR-1".to_owned(), "AMR-2".to_owned()],
            },
        ));

        let r1 = Uuid::new_v4();
        let r2 = Uuid::new_v4();
        let decision = core.begin_tick(&[
            with_serial(input(r1, 0.0, 0.0, true), "AMR-1"), // at A → parks at SL
            with_serial(input(r2, 20.0, 0.0, true), "AMR-2"), // at B → parks at SR
        ]);

        assert_eq!(core.missions().len(), 2, "one mission per target robot");
        let pinned: std::collections::HashSet<Uuid> = core
            .missions()
            .iter()
            .filter_map(|m| core.mission_robot.get(&m.id()).copied())
            .collect();
        assert_eq!(
            pinned,
            std::collections::HashSet::from([r1, r2]),
            "each mission is bound to its target at intake"
        );

        // Each robot drives to its own nearest service point, and only the two
        // named robots are dispatched.
        assert_eq!(decision.dispatches.len(), 2);
        let d1 = decision
            .dispatches
            .iter()
            .find(|d| d.robot_id == r1)
            .expect("AMR-1 dispatched");
        let d2 = decision
            .dispatches
            .iter()
            .find(|d| d.robot_id == r2)
            .expect("AMR-2 dispatched");
        assert_eq!(d1.spec.task_type, "navigate");
        assert_eq!(d1.spec.target.as_ref().map(TaskBinding::place), Some("SL"));
        assert_eq!(d2.spec.target.as_ref().map(TaskBinding::place), Some("SR"));
    }

    /// A target parks and then **holds**: once it reaches the service point the
    /// mission does not complete — a `software-update` task is dispatched that
    /// keeps the robot occupied (out of the pool) until the install is done.
    /// This is the whole reason the mission is two tasks, not one.
    #[test]
    fn a_software_update_parks_then_holds_the_robot() {
        use probe_host_interface::{HostOrder, OrderIntent};

        let mut core = core_with_service_points();
        let host = crate::host_queue::QueuedHost::new("order-sim", HostSystem::Simulator);
        core.set_host(Box::new(host.clone()));
        host.submit(HostOrder::from_intent(
            "SW-HOLD",
            OrderIntent::SoftwareUpdate {
                release_id: "rel-9".to_owned(),
                robots: vec!["AMR-1".to_owned()],
            },
        ));

        let r1 = Uuid::new_v4();
        // Tick 1: the robot at A is sent to its service point SL.
        let d1 = core.begin_tick(&[with_serial(input(r1, 0.0, 0.0, true), "AMR-1")]);
        assert_eq!(d1.dispatches.len(), 1);
        assert_eq!(d1.dispatches[0].spec.task_type, "navigate");
        let nav_task = d1.dispatches[0].task_uuid;
        core.confirm_dispatch(nav_task, r1);

        // Tick 2: the robot ran and arrived at SL (nav started then completed).
        // The mission does not resolve — the hold task is dispatched to the same
        // robot instead.
        let d2 = core.begin_tick(&[with_serial(
            {
                let mut i = input(r1, -10.0, 0.0, true);
                i.task_events = vec![
                    RobotTaskEvent::TaskStarted {
                        robot_id: r1,
                        task_id: nav_task,
                    },
                    RobotTaskEvent::TaskCompleted {
                        robot_id: r1,
                        task_id: nav_task,
                    },
                ];
                i
            },
            "AMR-1",
        )]);
        assert_eq!(d2.dispatches.len(), 1, "the hold task is dispatched");
        assert_eq!(d2.dispatches[0].spec.task_type, "software-update");
        assert_eq!(d2.dispatches[0].robot_id, r1, "held by the same robot");
        assert_eq!(
            core.missions().len(),
            1,
            "the mission is still live — parking did not finish it"
        );
    }

    /// A software-update order carries no payload, so a failure after parking
    /// ends it as before instead of holding it with a payload that is not there.
    #[test]
    fn a_failed_software_update_is_not_held() {
        use probe_host_interface::{HostOrder, OrderIntent};

        let mut core = core_with_service_points();
        let host = crate::host_queue::QueuedHost::new("order-sim", HostSystem::Simulator);
        core.set_host(Box::new(host.clone()));
        host.submit(HostOrder::from_intent(
            "SW-FAIL",
            OrderIntent::SoftwareUpdate {
                release_id: "rel-9".to_owned(),
                robots: vec!["AMR-1".to_owned()],
            },
        ));
        let r1 = Uuid::new_v4();
        let d1 = core.begin_tick(&[with_serial(input(r1, 0.0, 0.0, true), "AMR-1")]);
        let nav_task = d1.dispatches[0].task_uuid;
        core.confirm_dispatch(nav_task, r1);
        let d2 = core.begin_tick(&[with_serial(
            {
                let mut i = input(r1, -10.0, 0.0, true);
                i.task_events = vec![
                    RobotTaskEvent::TaskStarted {
                        robot_id: r1,
                        task_id: nav_task,
                    },
                    RobotTaskEvent::TaskCompleted {
                        robot_id: r1,
                        task_id: nav_task,
                    },
                ];
                i
            },
            "AMR-1",
        )]);
        let update_task = d2.dispatches[0].task_uuid;
        core.confirm_dispatch(update_task, r1);
        core.begin_tick(&[with_serial(
            {
                let mut i = input(r1, -10.0, 0.0, true);
                i.task_events = vec![
                    RobotTaskEvent::TaskStarted {
                        robot_id: r1,
                        task_id: update_task,
                    },
                    RobotTaskEvent::TaskFailed {
                        door: None,
                        robot_id: r1,
                        task_id: update_task,
                        error: "install failed".into(),
                        handshake: None,
                        attempt: 0,
                    },
                ];
                i
            },
            "AMR-1",
        )]);
        core.finish_tick();

        assert!(core.held().is_empty(), "nothing to hold without a payload");
        assert_eq!(order_state(&core, "SW-FAIL"), OrderState::Failed);
    }

    /// A robot held at service point SL for release `rel-9`, its hold task
    /// dispatched and confirmed. Returns the core, the robot, the hold task and the
    /// ticks' readiness signals so far.
    fn held_for_update() -> (FleetCore, Uuid, Uuid, Vec<UpdateReadySignal>) {
        use probe_host_interface::{HostOrder, OrderIntent};

        let mut core = core_with_service_points();
        let host = crate::host_queue::QueuedHost::new("order-sim", HostSystem::Simulator);
        core.set_host(Box::new(host.clone()));
        host.submit(HostOrder::from_intent(
            "SW-HELD",
            OrderIntent::SoftwareUpdate {
                release_id: "rel-9".to_owned(),
                robots: vec!["AMR-1".to_owned()],
            },
        ));
        let robot = Uuid::new_v4();
        let d1 = core.begin_tick(&[with_serial(input(robot, 0.0, 0.0, true), "AMR-1")]);
        let nav_task = d1.dispatches[0].task_uuid;
        core.confirm_dispatch(nav_task, robot);
        let mut arrived = input(robot, -10.0, 0.0, true);
        arrived.task_events = vec![
            RobotTaskEvent::TaskStarted {
                robot_id: robot,
                task_id: nav_task,
            },
            RobotTaskEvent::TaskCompleted {
                robot_id: robot,
                task_id: nav_task,
            },
        ];
        let d2 = core.begin_tick(&[with_serial(arrived, "AMR-1")]);
        let hold = d2.dispatches[0].task_uuid;
        core.confirm_dispatch(hold, robot);
        (core, robot, hold, d2.signals)
    }

    fn at_service_point(robot: Uuid) -> RobotInput {
        with_serial(input(robot, -10.0, 0.0, false), "AMR-1")
    }

    fn alarm_on(core: &FleetCore, alarm: &str, robot: Uuid) -> bool {
        core.active_alarms()
            .any(|a| a.code.as_str() == alarm && a.source == robot.to_string())
    }

    /// Ticks `n` times with the robot standing at its service point, returning
    /// every readiness signal the ticks sent.
    fn hold_ticks(core: &mut FleetCore, robot: Uuid, n: usize) -> Vec<UpdateReadySignal> {
        let mut signals = Vec::new();
        for _ in 0..n {
            signals.extend(core.begin_tick(&[at_service_point(robot)]).signals);
            core.finish_tick();
        }
        signals
    }

    /// A failed install keeps the robot at its service point, out of new work,
    /// with an alarm naming the reason; the order stays open for a person.
    #[test]
    fn a_failed_install_keeps_the_robot_held_with_an_alarm() {
        let (mut core, robot, _, signals) = held_for_update();
        assert_eq!(signals.len(), 1, "readiness was signalled");

        let failed = UpdateOutcome::Failed("the host agent did not answer".to_owned());
        assert!(core.settle_software_update("AMR-1", "rel-9", None, failed.clone()));
        let alarm = core
            .active_alarms()
            .find(|a| a.code.as_str() == SW_UPDATE_FAILED_CODE)
            .expect("the failure stands as an alarm");
        assert_eq!(alarm.source, robot.to_string());
        assert_eq!(
            alarm.params.get("reason").map(String::as_str),
            Some("the host agent did not answer")
        );
        let events = core.event_log().events().len();
        assert!(core.settle_software_update("AMR-1", "rel-9", None, failed));
        assert_eq!(
            core.event_log().events().len(),
            events,
            "a repeat is the same news"
        );

        hold_ticks(&mut core, robot, 3);
        assert_eq!(order_state(&core, "SW-HELD"), OrderState::Processing);
        assert_eq!(
            core.missions()[0].state(),
            MissionState::Running,
            "still held"
        );
    }

    /// A person cancelling the update cancels its hold task, mission and order
    /// the way any cancel does: nothing fails. The alarm goes down and the robot
    /// returns to the pool.
    #[test]
    fn a_cancelled_update_cancels_its_order_and_returns_the_robot() {
        let (mut core, robot, hold, _) = held_for_update();
        core.settle_software_update(
            "AMR-1",
            "rel-9",
            None,
            UpdateOutcome::Failed("x".to_owned()),
        );
        let before = core.event_log().events().len();

        assert!(core.settle_software_update("AMR-1", "rel-9", None, UpdateOutcome::Cancelled));
        core.finish_tick();
        core.begin_tick(&[cancelled_by_robot(robot, hold)]);
        core.finish_tick();

        assert_eq!(order_state(&core, "SW-HELD"), OrderState::Cancelled);
        assert_eq!(core.missions()[0].state(), MissionState::Cancelled);
        assert_eq!(
            core.find_task_mut(hold).map(|t| t.state()),
            Some(TaskState::Cancelled)
        );
        let since: Vec<&str> = event_names(&core)[before..].to_vec();
        assert!(since.contains(&"OrderCancelled"), "{since:?}");
        for failure in ["TaskFailed", "MissionFailed", "OrderFailed"] {
            assert!(!since.contains(&failure), "{failure} in {since:?}");
        }
        assert!(
            !core
                .active_alarms()
                .any(|a| a.code.as_str() == order_alarm::FAILED_CODE),
            "a cancelled order raises no failure alarm"
        );
        assert!(!alarm_on(&core, SW_UPDATE_FAILED_CODE, robot));
        assert!(takes_new_work(&mut core, robot));
        assert!(
            !core.settle_software_update("AMR-1", "rel-9", None, UpdateOutcome::Cancelled),
            "nothing is held any more"
        );
    }

    /// A person cancelling an order's last mission from the console ends the
    /// order cancelled: no failure events, no failure alarm.
    #[test]
    fn an_operator_cancel_cancels_the_order_rather_than_failing_it() {
        let (mut core, robot, hold, _) = held_for_update();
        let mission = core.missions()[0].id().as_uuid();
        let before = core.event_log().events().len();

        core.cancel_mission(mission).unwrap();
        core.finish_tick();
        core.begin_tick(&[cancelled_by_robot(robot, hold)]);
        core.finish_tick();

        assert_eq!(order_state(&core, "SW-HELD"), OrderState::Cancelled);
        assert_eq!(
            cancellation_of(&core, "SW-HELD"),
            Some(CancelKind::InFlight),
            "a robot had the work"
        );
        let since: Vec<&str> = event_names(&core)[before..].to_vec();
        assert!(since.contains(&"OrderCancelled"), "{since:?}");
        for failure in ["TaskFailed", "MissionFailed", "OrderFailed"] {
            assert!(!since.contains(&failure), "{failure} in {since:?}");
        }
        assert!(
            !core
                .active_alarms()
                .any(|a| a.code.as_str() == order_alarm::FAILED_CODE),
            "a cancelled order raises no failure alarm"
        );
    }

    /// A robot that stops a running task as cancelled on its own, with no
    /// cancel from the fleet, failed it.
    #[test]
    fn a_robot_cancelling_running_work_on_its_own_fails_it() {
        let (mut core, robot, hold, _) = held_for_update();
        let before = core.event_log().events().len();

        core.begin_tick(&[cancelled_by_robot(robot, hold)]);
        core.finish_tick();

        assert!(event_names(&core)[before..].contains(&"TaskFailed"));
    }

    /// A person cancelling an order no robot took yet ends it before start.
    #[test]
    fn an_operator_cancel_before_any_robot_took_the_order_cancels_it_before_start() {
        let mut core = core_with_world();
        let host = with_upstream(&mut core, "MES-W");
        // A robot that is not free: the order is taken, no robot takes it.
        core.begin_tick(&[input(Uuid::new_v4(), 0.0, 0.0, false)]);
        core.finish_tick();
        let mission = core.missions()[0].id();
        assert!(
            !core.mission_robot.contains_key(&mission),
            "nothing dispatched"
        );

        core.cancel_mission(mission.as_uuid()).unwrap();
        core.finish_tick();

        assert_eq!(order_state(&core, "MES-W"), OrderState::Cancelled);
        assert_eq!(
            cancellation_of(&core, "MES-W"),
            Some(CancelKind::BeforeStart)
        );
        assert_eq!(
            host.status_of("MES-W").and_then(|r| r.cancel_kind),
            Some(HostCancelKind::BeforeStart)
        );
    }

    /// A waiting order whose place the new world lacks is cancelled at the
    /// swap, the swap named as its reason: the fleet took it away, nothing failed.
    #[test]
    fn an_order_the_new_world_cannot_serve_is_cancelled_for_the_swap() {
        let mut core = core_with_world();
        let host = with_upstream(&mut core, "MES-W");
        // A robot that is not free: the order is taken, no robot takes it.
        core.begin_tick(&[input(Uuid::new_v4(), 0.0, 0.0, false)]);
        core.finish_tick();
        let before = core.event_log().events().len();

        let (graph, zones) = short_world();
        core.reserve_world(parts_of(graph, zones));
        core.begin_tick(&[input(Uuid::new_v4(), 0.0, 0.0, false)]);
        core.finish_tick();

        assert_eq!(order_state(&core, "MES-W"), OrderState::Cancelled);
        let report = host.status_of("MES-W").expect("reported");
        assert_eq!(report.state, HostOrderState::Cancelled);
        assert_eq!(report.cancel_kind, Some(HostCancelKind::BeforeStart));
        assert_eq!(report.end_reason, Some(HostEndReason::WorldSwap));
        let since: Vec<&str> = event_names(&core)[before..].to_vec();
        assert!(since.contains(&"OrderCancelled"), "{since:?}");
        assert!(!since.contains(&"OrderFailed"), "{since:?}");
        assert!(
            !core
                .active_alarms()
                .any(|a| a.code.as_str() == order_alarm::FAILED_CODE),
            "a cancelled order raises no failure alarm"
        );
    }

    /// The robot's answer to the fleet's cancel of `task`.
    fn cancelled_by_robot(robot: Uuid, task: Uuid) -> RobotInput {
        let mut report = with_serial(input(robot, -10.0, 0.0, true), "AMR-1");
        report.task_events.push(RobotTaskEvent::TaskFailed {
            door: None,
            robot_id: robot,
            task_id: task,
            error: probe_fleet_interface::CANCELLED.into(),
            handshake: None,
            attempt: 0,
        });
        report
    }

    fn cancellation_of(core: &FleetCore, external_id: &str) -> Option<CancelKind> {
        core.orders()
            .iter()
            .find(|r| r.external_id() == external_id)
            .and_then(|r| r.order().cancellation())
    }

    /// Installing again after a failure releases the robot and lowers the alarm.
    #[test]
    fn an_install_after_a_failure_lowers_its_alarm() {
        let (mut core, robot, _, _) = held_for_update();
        core.settle_software_update(
            "AMR-1",
            "rel-9",
            None,
            UpdateOutcome::Failed("x".to_owned()),
        );

        assert_eq!(
            core.complete_software_update("AMR-1", "rel-9", None),
            Ok(true)
        );

        assert!(!alarm_on(&core, SW_UPDATE_FAILED_CODE, robot));
    }

    /// Readiness is signalled again while no outcome has come, and no more once
    /// the install failed: a person decides what happens next.
    #[test]
    fn readiness_is_signalled_again_until_an_outcome_comes() {
        let (mut core, robot, hold, _) = held_for_update();
        let every = usize::try_from(SW_UPDATE_RESIGNAL_MS / 200).unwrap();

        let again = hold_ticks(&mut core, robot, every + 1);
        assert_eq!(
            again,
            vec![UpdateReadySignal {
                robot_serial: "AMR-1".to_owned(),
                release_id: "rel-9".to_owned(),
                hold_ticket: hold,
            }],
            "a repeat carries the same ticket"
        );

        core.settle_software_update(
            "AMR-1",
            "rel-9",
            None,
            UpdateOutcome::Failed("x".to_owned()),
        );
        assert!(hold_ticks(&mut core, robot, every + 1).is_empty());
    }

    /// An update with no outcome past its time limit raises an alarm, keeping the
    /// robot held; the failure that comes later takes its place.
    #[test]
    fn an_update_past_its_time_limit_raises_an_alarm() {
        let (mut core, robot, _, _) = held_for_update();
        core.set_sw_update_timeout_ms(1_000);

        hold_ticks(&mut core, robot, 3);
        assert!(!alarm_on(&core, SW_UPDATE_OVERDUE_CODE, robot));
        hold_ticks(&mut core, robot, 3);
        assert!(alarm_on(&core, SW_UPDATE_OVERDUE_CODE, robot));
        assert_eq!(order_state(&core, "SW-HELD"), OrderState::Processing);

        core.settle_software_update(
            "AMR-1",
            "rel-9",
            None,
            UpdateOutcome::Failed("x".to_owned()),
        );
        assert!(!alarm_on(&core, SW_UPDATE_OVERDUE_CODE, robot));
        assert!(alarm_on(&core, SW_UPDATE_FAILED_CODE, robot));
    }

    /// A fleet restarted with an update held signals its readiness again at once,
    /// with the hold's ticket from before the restart, so Solution tells it the
    /// outcome it forgot rather than starting a new update.
    #[test]
    fn a_restarted_fleet_signals_a_held_update_again() {
        let (before, robot, hold, _) = held_for_update();
        let inputs = [at_service_point(robot)];

        let mut after = core_with_service_points();
        after.restore(through_the_ledger(&before, &inputs));
        let decision = after.begin_tick(&inputs);

        assert!(
            decision.signals.contains(&UpdateReadySignal {
                robot_serial: "AMR-1".to_owned(),
                release_id: "rel-9".to_owned(),
                hold_ticket: hold,
            }),
            "{:?}",
            decision.signals
        );
        assert!(
            !after.settle_software_update(
                "AMR-1",
                "rel-9",
                Some(Uuid::new_v4()),
                UpdateOutcome::Cancelled
            ),
            "another ticket ends nothing"
        );
        assert_eq!(
            after.complete_software_update("AMR-1", "rel-9", Some(hold)),
            Ok(true),
            "the ticket from before the restart still names the hold"
        );
    }

    /// Submits a `rel-9` update `order` for `robot`, drives the robot to its
    /// service point and confirms the hold. Returns the hold task.
    fn hold_for(
        core: &mut FleetCore,
        host: &crate::host_queue::QueuedHost,
        robot: Uuid,
        order: &str,
    ) -> Uuid {
        use probe_host_interface::{HostOrder, OrderIntent};

        host.submit(HostOrder::from_intent(
            order,
            OrderIntent::SoftwareUpdate {
                release_id: "rel-9".to_owned(),
                robots: vec!["AMR-1".to_owned()],
            },
        ));
        let d1 = core.begin_tick(&[with_serial(input(robot, 0.0, 0.0, true), "AMR-1")]);
        let nav_task = d1.dispatches[0].task_uuid;
        core.confirm_dispatch(nav_task, robot);
        let mut arrived = input(robot, -10.0, 0.0, true);
        arrived.task_events = vec![
            RobotTaskEvent::TaskStarted {
                robot_id: robot,
                task_id: nav_task,
            },
            RobotTaskEvent::TaskCompleted {
                robot_id: robot,
                task_id: nav_task,
            },
        ];
        let d2 = core.begin_tick(&[with_serial(arrived, "AMR-1")]);
        let hold = d2.dispatches[0].task_uuid;
        core.confirm_dispatch(hold, robot);
        assert_eq!(
            d2.signals.iter().map(|s| s.hold_ticket).collect::<Vec<_>>(),
            vec![hold],
            "the hold signals with its own ticket"
        );
        hold
    }

    /// An outcome names its hold by ticket: a late outcome for an earlier hold of
    /// the same robot and release ends nothing, the current hold's ticket ends it,
    /// and an outcome with no ticket (an older Solution) still finds the hold by
    /// robot and release.
    #[test]
    fn a_late_outcome_for_an_earlier_hold_does_not_end_the_next() {
        let mut core = core_with_service_points();
        let host = crate::host_queue::QueuedHost::new("order-sim", HostSystem::Simulator);
        core.set_host(Box::new(host.clone()));
        let robot = Uuid::new_v4();

        // T1 ends: a person cancelled it, and the upstream hears so.
        let t1 = hold_for(&mut core, &host, robot, "SW-T1");
        assert!(core.settle_software_update("AMR-1", "rel-9", Some(t1), UpdateOutcome::Cancelled));
        core.finish_tick();
        assert_eq!(order_state(&core, "SW-T1"), OrderState::Cancelled);
        assert_eq!(
            host.status_of("SW-T1").map(|r| r.state),
            Some(HostOrderState::Cancelled)
        );

        // T2: the same robot held again for the same release.
        let t2 = hold_for(&mut core, &host, robot, "SW-T2");
        assert_ne!(t1, t2);

        // T1's late outcomes land in T2's time and end nothing.
        assert!(!core.settle_software_update("AMR-1", "rel-9", Some(t1), UpdateOutcome::Cancelled));
        assert!(!core.settle_software_update(
            "AMR-1",
            "rel-9",
            Some(t1),
            UpdateOutcome::Failed("late".to_owned())
        ));
        assert_eq!(
            core.complete_software_update("AMR-1", "rel-9", Some(t1)),
            Ok(false)
        );
        assert!(!alarm_on(&core, SW_UPDATE_FAILED_CODE, robot));
        core.finish_tick();
        assert_eq!(order_state(&core, "SW-T2"), OrderState::Processing);

        // T2's ticket must still agree with the robot and release.
        assert!(!core.settle_software_update("AMR-2", "rel-9", Some(t2), UpdateOutcome::Cancelled));
        assert_eq!(
            core.complete_software_update("AMR-1", "rel-x", Some(t2)),
            Ok(false)
        );

        // No ticket: matched on robot and release, as before tickets.
        assert!(core.settle_software_update(
            "AMR-1",
            "rel-9",
            None,
            UpdateOutcome::Failed("x".to_owned())
        ));
        assert!(alarm_on(&core, SW_UPDATE_FAILED_CODE, robot));

        // T2's own ticket ends T2.
        assert_eq!(
            core.complete_software_update("AMR-1", "rel-9", Some(t2)),
            Ok(true)
        );
        core.finish_tick();
        assert_eq!(order_state(&core, "SW-T2"), OrderState::Completed);
    }

    /// An outcome for an update nothing holds settles nothing.
    #[test]
    fn an_outcome_for_no_held_update_settles_nothing() {
        let (mut core, _, _, _) = held_for_update();
        assert!(!core.settle_software_update("AMR-1", "rel-other", None, UpdateOutcome::Cancelled));
        assert!(!core.settle_software_update("AMR-2", "rel-9", None, UpdateOutcome::Cancelled));
        assert_eq!(order_state(&core, "SW-HELD"), OrderState::Processing);
    }

    /// A software-update order naming a robot the fleet does not have is refused,
    /// not quietly retargeted — the same rule as a Move.
    #[test]
    fn a_software_update_naming_an_unknown_robot_is_refused() {
        use probe_host_interface::{HostOrder, OrderIntent};

        let mut core = core_with_service_points();
        let host = crate::host_queue::QueuedHost::new("order-sim", HostSystem::Simulator);
        core.set_host(Box::new(host.clone()));
        host.submit(HostOrder::from_intent(
            "SW-GHOST",
            OrderIntent::SoftwareUpdate {
                release_id: "rel-1".to_owned(),
                robots: vec!["GHOST".to_owned()],
            },
        ));

        core.begin_tick(&[with_serial(input(Uuid::new_v4(), 0.0, 0.0, true), "AMR-1")]);

        assert_eq!(
            refusal(&host, "SW-GHOST"),
            HostRejectionReason::UnknownRobot
        );
        assert!(core.missions().is_empty());
    }

    /// A software-update order into a world with no service point is refused: the
    /// fleet will not start an update with nowhere safe to stand the robot.
    #[test]
    fn a_software_update_with_no_service_point_is_refused() {
        use probe_host_interface::{HostOrder, OrderIntent};

        let mut core = core_with_world(); // A—M—B, no service point declared
        let host = crate::host_queue::QueuedHost::new("order-sim", HostSystem::Simulator);
        core.set_host(Box::new(host.clone()));
        host.submit(HostOrder::from_intent(
            "SW-NOSP",
            OrderIntent::SoftwareUpdate {
                release_id: "rel-1".to_owned(),
                robots: vec!["AMR-1".to_owned()],
            },
        ));

        core.begin_tick(&[with_serial(input(Uuid::new_v4(), 0.0, 0.0, true), "AMR-1")]);

        assert_eq!(
            refusal(&host, "SW-NOSP"),
            HostRejectionReason::NoServicePoint
        );
        assert!(core.missions().is_empty());
    }

    // ── Console orders: the operator's own submit path ──────────────────────

    /// The console command path stands a software update up exactly as the
    /// host-drain path does — same missions, one pinned per target — but the
    /// ledger records the order as `Console`, not whatever upstream happens to
    /// be attached. Proves `process_order` is one body for two callers.
    #[test]
    fn a_console_software_update_is_accepted_and_recorded_as_console() {
        use probe_host_interface::{HostOrder, OrderIntent};

        let mut core = core_with_service_points();
        let r1 = Uuid::new_v4();
        let r2 = Uuid::new_v4();
        let outcome = core.submit_console_order(
            HostOrder::from_intent(
                "CON-SW-1",
                OrderIntent::SoftwareUpdate {
                    release_id: "rel-42".to_owned(),
                    robots: vec!["AMR-1".to_owned(), "AMR-2".to_owned()],
                },
            ),
            &[
                with_serial(input(r1, 0.0, 0.0, true), "AMR-1"), // at A → parks at SL
                with_serial(input(r2, 20.0, 0.0, true), "AMR-2"), // at B → parks at SR
            ],
        );

        let ProcessOutcome::Accepted { mission_ids, .. } = outcome else {
            panic!("expected the console order to be accepted, got {outcome:?}");
        };
        assert_eq!(mission_ids.len(), 2, "one mission per target robot");
        assert_eq!(core.missions().len(), 2);
        assert_eq!(
            core.orders()[0].order().source(),
            OrderSource::Console,
            "an order typed at the console is CONSOLE, not the attached upstream",
        );
    }

    /// A console software update naming a robot the fleet does not have comes
    /// back `Rejected(UnknownRobot)` **from the call itself** — that synchronous
    /// verdict is what lets the dialog show the refusal in place, not a tick
    /// later through the live feed.
    #[test]
    fn a_console_software_update_naming_an_unknown_robot_is_rejected() {
        use probe_host_interface::{HostOrder, OrderIntent};

        let mut core = core_with_service_points();
        let outcome = core.submit_console_order(
            HostOrder::from_intent(
                "CON-SW-GHOST",
                OrderIntent::SoftwareUpdate {
                    release_id: "rel-1".to_owned(),
                    robots: vec!["GHOST".to_owned()],
                },
            ),
            &[with_serial(input(Uuid::new_v4(), 0.0, 0.0, true), "AMR-1")],
        );

        assert!(
            matches!(
                outcome,
                ProcessOutcome::Rejected {
                    reason: RejectionReason::UnknownRobot,
                    ..
                }
            ),
            "expected UnknownRobot, got {outcome:?}",
        );
        assert!(core.missions().is_empty());
    }

    /// A console software update into a world with nowhere to park comes back
    /// `Rejected(NoServicePoint)` — the console runs the same `admit` as the
    /// host-drain path, so the two cannot disagree on what is admissible.
    #[test]
    fn a_console_software_update_with_no_service_point_is_rejected() {
        use probe_host_interface::{HostOrder, OrderIntent};

        let mut core = core_with_world(); // A—M—B, no service point declared
        let outcome = core.submit_console_order(
            HostOrder::from_intent(
                "CON-SW-NOSP",
                OrderIntent::SoftwareUpdate {
                    release_id: "rel-1".to_owned(),
                    robots: vec!["AMR-1".to_owned()],
                },
            ),
            &[with_serial(input(Uuid::new_v4(), 0.0, 0.0, true), "AMR-1")],
        );

        assert!(
            matches!(
                outcome,
                ProcessOutcome::Rejected {
                    reason: RejectionReason::NoServicePoint,
                    ..
                }
            ),
            "expected NoServicePoint, got {outcome:?}",
        );
        assert!(core.missions().is_empty());
    }

    /// When a robot reaches its service point and is held, the tick emits an
    /// update-ready signal for Solution — **once**. No signal while it is still
    /// driving there, and none repeated while its hold task waits to be confirmed.
    #[test]
    fn a_parked_robot_signals_solution_once() {
        use probe_host_interface::{HostOrder, OrderIntent};

        let mut core = core_with_service_points();
        let host = crate::host_queue::QueuedHost::new("order-sim", HostSystem::Simulator);
        core.set_host(Box::new(host.clone()));
        host.submit(HostOrder::from_intent(
            "SW-SIG",
            OrderIntent::SoftwareUpdate {
                release_id: "rel-9".to_owned(),
                robots: vec!["AMR-1".to_owned()],
            },
        ));

        let r1 = Uuid::new_v4();
        // Tick 1: driving to the service point — not parked yet, so no signal.
        let d1 = core.begin_tick(&[with_serial(input(r1, 0.0, 0.0, true), "AMR-1")]);
        assert!(
            d1.signals.is_empty(),
            "no signal until the robot has parked"
        );
        let nav_task = d1.dispatches[0].task_uuid;
        core.confirm_dispatch(nav_task, r1);

        // Tick 2: arrived (nav started then completed) → hold dispatched → signal.
        let d2 = core.begin_tick(&[with_serial(
            {
                let mut i = input(r1, -10.0, 0.0, true);
                i.task_events = vec![
                    RobotTaskEvent::TaskStarted {
                        robot_id: r1,
                        task_id: nav_task,
                    },
                    RobotTaskEvent::TaskCompleted {
                        robot_id: r1,
                        task_id: nav_task,
                    },
                ];
                i
            },
            "AMR-1",
        )]);
        assert_eq!(
            d2.signals,
            vec![UpdateReadySignal {
                robot_serial: "AMR-1".to_owned(),
                release_id: "rel-9".to_owned(),
                hold_ticket: d2.dispatches[0].task_uuid,
            }],
            "the ticket is the hold task's id"
        );

        // Tick 3: the hold task is still pending (never confirmed), so it is
        // offered again — but the readiness must not be announced twice.
        let d3 = core.begin_tick(&[with_serial(input(r1, -10.0, 0.0, true), "AMR-1")]);
        assert!(
            d3.signals.is_empty(),
            "the readiness is signalled once, not every tick the hold waits"
        );
    }

    /// The completion loopback: once Solution reports the update installed, the
    /// fleet releases the hold — the `software-update` task completes, the mission
    /// finishes, and the pin drops so the robot is back in the pool. The reverse
    /// of the readiness signal.
    #[test]
    fn an_installed_update_releases_the_hold_and_returns_the_robot() {
        use probe_host_interface::{HostOrder, OrderIntent};

        let mut core = core_with_service_points();
        let host = crate::host_queue::QueuedHost::new("order-sim", HostSystem::Simulator);
        core.set_host(Box::new(host.clone()));
        host.submit(HostOrder::from_intent(
            "SW-DONE",
            OrderIntent::SoftwareUpdate {
                release_id: "rel-9".to_owned(),
                robots: vec!["AMR-1".to_owned()],
            },
        ));

        let r1 = Uuid::new_v4();
        // Tick 1: drive to the service point.
        let d1 = core.begin_tick(&[with_serial(input(r1, 0.0, 0.0, true), "AMR-1")]);
        let nav_task = d1.dispatches[0].task_uuid;
        core.confirm_dispatch(nav_task, r1);
        let mission_id = core.missions()[0].id();

        // Tick 2: arrived → the hold task is dispatched. Confirm it so the robot
        // is holding (out of the pool).
        let d2 = core.begin_tick(&[with_serial(
            {
                let mut i = input(r1, -10.0, 0.0, true);
                i.task_events = vec![
                    RobotTaskEvent::TaskStarted {
                        robot_id: r1,
                        task_id: nav_task,
                    },
                    RobotTaskEvent::TaskCompleted {
                        robot_id: r1,
                        task_id: nav_task,
                    },
                ];
                i
            },
            "AMR-1",
        )]);
        let hold_task = d2.dispatches[0].task_uuid;
        core.confirm_dispatch(hold_task, r1);
        assert_eq!(
            core.mission_robot.get(&mission_id),
            Some(&r1),
            "the robot is pinned while it holds"
        );

        // A loopback for a robot/release the fleet is not holding closes nothing.
        assert_eq!(
            core.complete_software_update("AMR-1", "wrong-release", None),
            Ok(false),
            "a stale release matches no held update"
        );
        assert_eq!(
            core.complete_software_update("GHOST", "rel-9", None),
            Ok(false),
            "a robot the fleet is not holding matches nothing"
        );
        assert_eq!(
            core.missions()[0].state(),
            MissionState::Running,
            "a mismatched loopback left the hold alone"
        );

        // The real loopback releases the hold.
        assert_eq!(
            core.complete_software_update("AMR-1", "rel-9", None),
            Ok(true),
            "the held update is found and released"
        );
        // The next tick's finish half completes the mission and drops the pin.
        core.finish_tick();
        assert_eq!(
            core.missions()[0].state(),
            MissionState::Completed,
            "releasing the hold finished the mission"
        );
        assert!(
            !core.mission_robot.contains_key(&mission_id),
            "the pin is dropped — the robot is back in the dispatch pool"
        );
    }

    /// An order naming a place this world does not have.
    #[test]
    fn an_order_to_nowhere_is_refused() {
        let mut core = core_with_world();
        let host = crate::host_queue::QueuedHost::new("order-sim", HostSystem::Simulator);
        core.set_host(Box::new(host.clone()));
        host.submit(probe_host_interface::HostOrder::new(
            "MES-DU",
            "M",
            "PLATFORM-9",
            "pallet",
        ));

        core.begin_tick(&[input(Uuid::new_v4(), 0.0, 0.0, true)]);
        assert_eq!(
            refusal(&host, "MES-DU"),
            HostRejectionReason::DestinationUnavailable
        );
    }

    /// No robots at all is a different fault from an unroutable order, and the
    /// operator's next move differs: bring the fleet up, not fix the layout.
    #[test]
    fn an_order_arriving_at_an_empty_fleet_is_refused() {
        let mut core = core_with_world();
        let host = with_upstream(&mut core, "MES-FNR");

        core.begin_tick(&[]);
        assert_eq!(
            refusal(&host, "MES-FNR"),
            HostRejectionReason::FleetNotReady
        );
    }

    /// A dictated sequence is judged by what it will demand, not by navigation
    /// alone.
    ///
    /// Without this, a fleet with no `load_handling` would **take** every `pick`
    /// order and then never dispatch one — no refusal, no failure, nothing for
    /// the upstream to act on. That is the silence ADR-034 sets out to end,
    /// arriving by a different door.
    #[test]
    fn a_pick_order_is_refused_when_no_robot_can_handle_loads() {
        let mut core = core_with_world();
        let host = crate::host_queue::QueuedHost::new("order-sim", HostSystem::Simulator);
        core.set_host(Box::new(host.clone()));
        let mut order = probe_host_interface::HostOrder::new("MES-NCR", "M", "B", "pallet");
        order.steps = vec![
            probe_host_interface::HostOrderStep::new(probe_host_interface::HostStepKind::Pick, "M"),
            probe_host_interface::HostOrderStep::new(probe_host_interface::HostStepKind::Drop, "B"),
        ];
        host.submit(order);

        // `input` carries navigation only.
        core.begin_tick(&[input(Uuid::new_v4(), 0.0, 0.0, true)]);

        assert_eq!(
            refusal(&host, "MES-NCR"),
            HostRejectionReason::NoCapableRobot
        );
        assert!(core.missions().is_empty());
    }

    /// The legs of one mission cannot be split across robots, so a fleet that
    /// holds the two capabilities in two different robots holds neither.
    #[test]
    fn one_robot_must_field_the_whole_sequence() {
        let mut core = core_with_world();
        let host = crate::host_queue::QueuedHost::new("order-sim", HostSystem::Simulator);
        core.set_host(Box::new(host.clone()));
        let mut order = probe_host_interface::HostOrder::new("MES-SPLIT", "M", "B", "pallet");
        order.steps = vec![probe_host_interface::HostOrderStep::new(
            probe_host_interface::HostStepKind::Pick,
            "M",
        )];
        host.submit(order);

        let driver = input(Uuid::new_v4(), 0.0, 0.0, true);
        let mut lifter = input(Uuid::new_v4(), 0.0, 0.0, true);
        lifter.capabilities = Capabilities::new();
        lifter.capabilities.add(capability::LOAD_HANDLING);

        core.begin_tick(&[driver, lifter]);

        assert_eq!(
            refusal(&host, "MES-SPLIT"),
            HostRejectionReason::NoCapableRobot
        );
    }

    /// The same order is taken once a robot declares the capability — the
    /// negative test above is about the fleet, not about pick orders.
    #[test]
    fn a_pick_order_is_taken_when_a_robot_declares_load_handling() {
        let mut core = core_with_world();
        let host = crate::host_queue::QueuedHost::new("order-sim", HostSystem::Simulator);
        core.set_host(Box::new(host.clone()));
        let mut order = probe_host_interface::HostOrder::new("MES-OK", "M", "B", "pallet");
        order.steps = vec![
            probe_host_interface::HostOrderStep::new(probe_host_interface::HostStepKind::Pick, "M"),
            probe_host_interface::HostOrderStep::new(probe_host_interface::HostStepKind::Drop, "B"),
        ];
        host.submit(order);

        let mut able = input(Uuid::new_v4(), 0.0, 0.0, true);
        able.capabilities.add(capability::LOAD_HANDLING);

        core.begin_tick(&[able]);

        assert_eq!(
            host.status_of("MES-OK").expect("a verdict").state,
            HostOrderState::Processing
        );
        assert_eq!(core.missions().len(), 1);
    }

    /// A work instruction is judged by capability: even a fleet that can
    /// transport is not handed one without `work_instruction_execution`.
    #[test]
    fn a_work_instruction_order_is_refused_by_a_transport_only_fleet() {
        let mut core = core_with_world();
        let host = crate::host_queue::QueuedHost::new("order-sim", HostSystem::Simulator);
        core.set_host(Box::new(host.clone()));
        let mut order = probe_host_interface::HostOrder::new("MES-WI-NCR", "M", "B", "wafer");
        order.steps = vec![probe_host_interface::HostOrderStep::new(
            probe_host_interface::HostStepKind::WorkInstruction,
            "B",
        )];
        host.submit(order);

        // A fully working transport robot — navigation and load handling.
        let mut mover = input(Uuid::new_v4(), 0.0, 0.0, true);
        mover.capabilities.add(capability::LOAD_HANDLING);
        core.begin_tick(&[mover]);

        assert_eq!(
            refusal(&host, "MES-WI-NCR"),
            HostRejectionReason::NoCapableRobot
        );
        assert!(core.missions().is_empty());
    }

    /// The same order is taken once a robot declares the capability — the
    /// humanoid/manipulator the judgment exists to find.
    #[test]
    fn a_work_instruction_order_is_taken_when_a_robot_declares_it() {
        let mut core = core_with_world();
        let host = crate::host_queue::QueuedHost::new("order-sim", HostSystem::Simulator);
        core.set_host(Box::new(host.clone()));
        let mut order = probe_host_interface::HostOrder::new("MES-WI-OK", "M", "B", "wafer");
        order.steps = vec![probe_host_interface::HostOrderStep::new(
            probe_host_interface::HostStepKind::WorkInstruction,
            "B",
        )];
        host.submit(order);

        let mut able = input(Uuid::new_v4(), 0.0, 0.0, true);
        able.capabilities
            .add(capability::WORK_INSTRUCTION_EXECUTION);
        core.begin_tick(&[able]);

        assert_eq!(
            host.status_of("MES-WI-OK").expect("a verdict").state,
            HostOrderState::Processing
        );
        assert_eq!(core.missions().len(), 1);
    }

    /// An order with no dictated steps asks for navigation and nothing else —
    /// the step-based check must not narrow what already worked.
    #[test]
    fn a_mode_a_order_still_needs_only_navigation() {
        assert_eq!(
            FleetCore::required_capabilities(&[]),
            vec![capability::NAVIGATION]
        );
    }

    /// A robot that has never localized is not standing at the origin; it is
    /// nowhere we can route from.
    #[test]
    fn an_order_is_refused_while_no_robot_knows_where_it_is() {
        let mut core = core_with_world();
        let host = with_upstream(&mut core, "MES-PU");
        let mut unlocated = input(Uuid::new_v4(), 0.0, 0.0, true);
        unlocated.localized = false;

        core.begin_tick(&[unlocated]);
        assert_eq!(
            refusal(&host, "MES-PU"),
            HostRejectionReason::PositionUnknown
        );
    }

    /// Re-issuing an id we already took is a duplicate; re-issuing one we
    /// **refused** is not, because we never took it — that is exactly the
    /// upstream's valid next move after a refusal (ADR-034).
    #[test]
    fn duplicates_count_taken_orders_but_not_refused_ones() {
        let mut core = core_with_world();
        let host = with_upstream(&mut core, "MES-D");
        let robot = Uuid::new_v4();
        core.begin_tick(&[input(robot, 0.0, 0.0, true)]);
        assert_eq!(core.orders()[0].order().state(), OrderState::Processing);

        host.submit(probe_host_interface::HostOrder::new(
            "MES-D", "M", "B", "pallet",
        ));
        core.begin_tick(&[input(robot, 0.0, 0.0, true)]);
        assert_eq!(
            refusal(&host, "MES-D"),
            HostRejectionReason::ExternalIdConflict
        );

        // Now the same id after a refusal: the second row is refused, and a
        // third submission of it must be judged on its merits, not as a copy.
        host.submit(probe_host_interface::HostOrder::new(
            "MES-D", "M", "B", "pallet",
        ));
        core.begin_tick(&[input(robot, 0.0, 0.0, true)]);
        assert_eq!(
            refusal(&host, "MES-D"),
            HostRejectionReason::ExternalIdConflict,
            "the first one is still live, so this is still a duplicate"
        );

        // An id whose only row is a refusal is taken when it comes again.
        let mut other = core_with_world();
        let host = with_upstream(&mut other, "MES-R");
        let mut unlocated = input(robot, 0.0, 0.0, true);
        unlocated.localized = false;
        other.begin_tick(&[unlocated]);
        assert_eq!(
            refusal(&host, "MES-R"),
            HostRejectionReason::PositionUnknown
        );
        host.submit(probe_host_interface::HostOrder::new(
            "MES-R", "M", "B", "pallet",
        ));
        other.begin_tick(&[input(robot, 0.0, 0.0, true)]);
        assert_eq!(
            host.status_of("MES-R").expect("a verdict").state,
            HostOrderState::Processing,
            "a refused id is free to reuse"
        );
    }

    /// The intake guard is the runner's to size (ADR-043): a core told to hold
    /// one live order refuses the second as `QueueOverflow`, and an identical
    /// submission sails in once the guard is raised — a fixed guard smaller than
    /// the fleet would refuse ordinary load exactly this way.
    #[test]
    fn the_live_order_guard_is_sized_by_the_runner() {
        let mut core = core_with_world();
        core.set_max_live_orders(1);
        let host = crate::host_queue::QueuedHost::new("order-sim", HostSystem::Simulator);
        core.set_host(Box::new(host.clone()));
        let robot = Uuid::new_v4();

        host.submit(probe_host_interface::HostOrder::new(
            "MES-Q1", "M", "B", "pallet",
        ));
        core.begin_tick(&[input(robot, 0.0, 0.0, true)]);
        host.submit(probe_host_interface::HostOrder::new(
            "MES-Q2", "M", "B", "pallet",
        ));
        core.begin_tick(&[input(robot, 0.0, 0.0, true)]);
        assert_eq!(refusal(&host, "MES-Q2"), HostRejectionReason::QueueOverflow);

        // Negative control: raise the guard and the same next order is taken.
        core.set_max_live_orders(DEFAULT_MAX_LIVE_ORDERS);
        host.submit(probe_host_interface::HostOrder::new(
            "MES-Q3", "M", "B", "pallet",
        ));
        core.begin_tick(&[input(robot, 0.0, 0.0, true)]);
        assert_ne!(
            host.status_of("MES-Q3").expect("a verdict").state,
            HostOrderState::Rejected,
            "with the guard sized up, the same load is ordinary"
        );
    }

    /// Withdrawing an order before any robot took it: the planned mission is
    /// cancelled too, and nobody needs interrupting.
    #[test]
    fn cancelling_before_a_robot_takes_it_needs_no_interrupts() {
        let mut core = core_with_world();
        let host = with_upstream(&mut core, "MES-C1");
        // Cancel arrives in the very same tick the order does — the upstream
        // changed its mind faster than our tick period, which is normal.
        host.cancel("MES-C1");

        let decision = core.begin_tick(&[input(Uuid::new_v4(), 0.0, 0.0, true)]);

        assert_eq!(core.orders()[0].order().state(), OrderState::Cancelled);
        assert_eq!(
            core.orders()[0].order().cancellation(),
            Some(CancelKind::BeforeStart)
        );
        assert!(decision.interrupts.is_empty());
        assert!(
            core.missions().iter().all(|m| m.state().is_terminal()),
            "a withdrawn order must not leave its work queued"
        );
        let report = host.status_of("MES-C1").expect("status");
        assert_eq!(report.state, HostOrderState::Cancelled);
        assert_eq!(report.cancel_kind, Some(HostCancelKind::BeforeStart));
        assert!(event_names(&core).contains(&"OrderCancelled"));
    }

    /// A withdrawn order whose robot keeps driving is not withdrawn — the
    /// cancel must reach the robot as an interrupt.
    #[test]
    fn cancelling_a_running_order_interrupts_its_robot() {
        let mut core = core_with_world();
        let host = with_upstream(&mut core, "MES-C2");
        let robot = Uuid::new_v4();
        let decision = core.begin_tick(&[input(robot, 0.0, 0.0, true)]);
        let task = decision.dispatches[0].task_uuid;
        core.confirm_dispatch(task, robot);
        core.finish_tick();

        host.cancel("MES-C2");
        let decision = core.begin_tick(&[input(robot, 0.0, 0.0, false)]);

        assert_eq!(
            core.orders()[0].order().cancellation(),
            Some(CancelKind::InFlight)
        );
        assert_eq!(decision.interrupts.len(), 1);
        assert_eq!(decision.interrupts[0].robot_id, robot);
        assert!(matches!(
            decision.interrupts[0].interrupt,
            Interrupt::CancelTask { task_id } if task_id == task
        ));
        // In a transport the payload's location is what matters — the event must
        // say which robot the cancelled order's load is on, so the operator does not
        // have to go looking.
        assert!(
            core.event_log().events().iter().any(|e| matches!(
                e,
                ProbeEvent::OrderCancelled { robot_id: Some(id), .. } if *id == robot.to_string()
            )),
            "the cancel event must name the carrying robot"
        );
        // The mission's own resolution must not overwrite the cancelled order
        // with a failure — the operator asked for this, it did not go wrong.
        assert_eq!(core.orders()[0].order().state(), OrderState::Cancelled);
    }

    /// After a reconnect the fleet holds the task but has lost the `task_robot`
    /// binding (it lives only in memory, built at `confirm_dispatch`). A robot
    /// re-reporting the task it drives must let the fleet re-pin it, while never
    /// moving a binding the fleet already has. See ADR-051.
    #[test]
    fn a_robot_report_reconstructs_a_lost_binding() {
        let mut core = core_with_world();
        let _host = with_upstream(&mut core, "MES-RC");
        let robot = Uuid::new_v4();
        let decision = core.begin_tick(&[input(robot, 0.0, 0.0, true)]);
        let task = decision.dispatches[0].task_uuid;

        // The dispatch was decided but not confirmed — this is the post-reconnect
        // shape: the fleet has the task but no binding for who is driving it.
        assert_eq!(
            core.robot_of_task(task),
            None,
            "precondition: no binding yet"
        );

        // The robot reports it is executing this task → the fleet re-binds.
        assert!(
            core.reconcile_binding(task, robot),
            "a missing binding is reconstructed"
        );
        assert_eq!(core.robot_of_task(task), Some(robot));

        // Idempotent — a second report of the same fact changes nothing.
        assert!(
            !core.reconcile_binding(task, robot),
            "already bound is a no-op"
        );

        // Never moves a live binding — a stale report naming another robot cannot
        // steal a task the fleet already pinned (`confirm_dispatch`'s `or_insert`).
        let other = Uuid::new_v4();
        assert!(!core.reconcile_binding(task, other));
        assert_eq!(
            core.robot_of_task(task),
            Some(robot),
            "the binding never moves"
        );

        // A task the fleet does not hold is nobody's to bind.
        let unknown = Uuid::new_v4();
        assert!(!core.reconcile_binding(unknown, robot));
        assert_eq!(core.robot_of_task(unknown), None);
    }

    /// The wiring end to end: a robot reporting the task it drives (through its
    /// state snapshot, `RobotInput::reported_task`) makes `begin_tick` reconstruct
    /// the `task_robot` binding lost on a reconnect, with no dispatch the fleet no
    /// longer remembers sending. See ADR-051.
    #[test]
    fn begin_tick_reconstructs_a_binding_from_a_robot_report() {
        let mut core = core_with_world();
        let _host = with_upstream(&mut core, "MES-S1");
        let robot = Uuid::new_v4();
        let decision = core.begin_tick(&[input(robot, 0.0, 0.0, true)]);
        let task = decision.dispatches[0].task_uuid;
        // Decided but not confirmed — the post-reconnect shape: task held, unbound.
        assert_eq!(
            core.robot_of_task(task),
            None,
            "precondition: no binding yet"
        );

        // The robot now reports it is executing that task; the tick re-pins it.
        let mut reporting = input(robot, 0.0, 0.0, false);
        reporting.reported_task = Some(task);
        core.begin_tick(&[reporting]);

        assert_eq!(
            core.robot_of_task(task),
            Some(robot),
            "the robot's report reconstructed the binding"
        );
    }

    /// A robot's recovery report reconstructs mission **progress**, not just the
    /// binding. A fan-in mission (T3 waits on both T1 and T2) is the case an
    /// explicit completed-list handles and inference from the executing task alone
    /// cannot: "executing T3" does not say which of the two parallel legs
    /// finished. The robot names both, so the fleet advances the frontier, pins
    /// the leg in progress, and does not re-run the finished ones. See ADR-051.
    #[test]
    fn a_robot_report_reconstructs_fan_in_mission_progress() {
        let mut core = core_with_world();
        let robot = Uuid::new_v4();

        // Fan-in DAG: T1, T2 are roots; T3 depends on both.
        let t1 = Task::new("navigate")
            .with_capability(capability::NAVIGATION)
            .with_target("A");
        let t2 = Task::new("navigate")
            .with_capability(capability::NAVIGATION)
            .with_target("B");
        let (id1, id2) = (t1.id(), t2.id());
        let t3 = Task::new("navigate")
            .with_capability(capability::NAVIGATION)
            .with_target("C")
            .with_dependency(id1)
            .with_dependency(id2);
        let id3 = t3.id();
        let dag = TaskDag::new(vec![t1, t2, t3]).unwrap();
        let mission = Mission::new(MissionSpec::new("fan-in"), dag);
        let mission_uuid = mission.id().as_uuid();
        core.submit_mission(mission).unwrap();

        // The robot comes back reporting it finished both legs and is now on T3 —
        // the stale-frontier shape after a restart (the fleet holds the mission,
        // all tasks still Pending, but the robot has moved past the roots).
        let mut reporting = input(robot, 0.0, 0.0, false);
        reporting.reported_completed = vec![id1.as_uuid(), id2.as_uuid()];
        reporting.reported_task = Some(id3.as_uuid());
        reporting.reported_mission = Some(mission_uuid);
        core.begin_tick(&[reporting]);

        let m = &core.missions()[0];
        assert_eq!(
            m.dag().task(id1).unwrap().state(),
            TaskState::Completed,
            "leg 1 the robot reported done is marked done"
        );
        assert_eq!(m.dag().task(id2).unwrap().state(), TaskState::Completed);
        assert_eq!(
            m.dag().task(id3).unwrap().state(),
            TaskState::InProgress,
            "the leg the robot is on is pinned in progress, not left to re-dispatch"
        );
        assert_eq!(core.robot_of_task(id3.as_uuid()), Some(robot));

        // A following tick must not re-offer T3 — the robot is already driving it.
        let decision = core.begin_tick(&[input(robot, 0.0, 0.0, false)]);
        assert!(
            decision.dispatches.is_empty(),
            "an in-progress task reconstructed from a report is not re-dispatched"
        );
    }

    /// What a restart reads back: the unfinished rows `core` would write to the
    /// ledger, through JSON text as the database stores them, shaped the way the
    /// ledger restore shapes them.
    fn through_the_ledger(core: &FleetCore, inputs: &[RobotInput]) -> FleetPersistSnapshot {
        let rows = core
            .order_ledger_rows(inputs)
            .into_iter()
            .filter(|row| !row.state.is_terminal())
            .map(|row| {
                let mut stored = crate::persist::StoredOrder::from(row);
                for value in [
                    &mut stored.record,
                    &mut stored.missions,
                    &mut stored.bindings,
                ] {
                    *value = serde_json::from_str(&value.to_string()).unwrap();
                }
                stored
            });
        let (snapshot, unreadable) = FleetPersistSnapshot::from_stored(rows);
        assert!(unreadable.is_empty(), "every row reads back");
        snapshot
    }

    /// A held mission comes back held after a restart: its robot stays locked
    /// and it is not restored work waiting to be reclaimed.
    #[test]
    fn a_held_mission_stays_held_across_a_restart() {
        let (mut core1, _host, carrier, delivery) = transport_past_the_pickup();
        report(
            &mut core1,
            carrier,
            vec![RobotTaskEvent::TaskFailed {
                door: None,
                robot_id: carrier,
                task_id: delivery,
                error: "blocked".into(),
                handshake: None,
                attempt: 0,
            }],
        );
        let before = core1.held().clone();
        assert_eq!(before.len(), 1);

        let mut core2 = core_with_world();
        core2.restore(through_the_ledger(&core1, &[]));
        assert_eq!(core2.held(), &before);
        assert!(core2.unclaimed.is_none(), "not work to reclaim");
        assert!(!takes_new_work(&mut core2, carrier));
    }

    /// A fleet that restarted without a world takes the world it is handed at
    /// once, although restored work is under way: that work has no world to
    /// finish on, so waiting for it would refuse every new order meanwhile.
    #[test]
    fn a_restarted_fleet_without_a_world_takes_one_at_once() {
        let (core1, _host, carrier, _delivery) = transport_past_the_pickup();
        let mut core2 = FleetCore::new(
            Box::new(GreedyScheduler::new()),
            Box::new(AstarRouter::new(line_world().0)),
            Box::new(BasicTrafficManager::new()),
        );
        core2.restore(through_the_ledger(&core1, &[]));
        assert!(!core2.swap_blockers().missions.is_empty());
        let (graph, zones) = line_world();
        core2.reserve_world(parts_of(graph, zones));
        core2.begin_tick(&[input(carrier, 10.0, 0.0, true)]);
        assert!(!core2.world_reserved(), "installed at once");
    }

    /// The ledger's rows bring back the order, its missions and a lossy robot's
    /// binding in a fresh core. See ADR-051, ADR-077 ⑧.
    #[test]
    fn a_restart_restores_orders_missions_and_bindings_from_the_ledger() {
        let robot = Uuid::new_v4();

        let mut core1 = core_with_world();
        let _host = with_upstream(&mut core1, "MES-P1");
        let task = core1.begin_tick(&[input(robot, 0.0, 0.0, true)]).dispatches[0].task_uuid;
        core1.confirm_dispatch(task, robot);
        let inputs = [input(robot, 0.0, 0.0, false)];
        core1.begin_tick(&inputs);
        assert_eq!(core1.robot_of_task(task), Some(robot));

        let mut core2 = core_with_world();
        assert!(core2.orders().is_empty(), "a fresh core remembers nothing");
        core2.restore(through_the_ledger(&core1, &inputs));

        assert_eq!(core2.orders().len(), 1, "the order is restored");
        assert!(!core2.missions().is_empty(), "the missions are restored");
        assert_eq!(
            core2.robot_of_task(task),
            Some(robot),
            "the binding is restored, so the in-flight task is not orphaned"
        );
    }

    // ── Traffic after a restart (ADR-051, ADR-015) ──────────────────────────

    /// A robot on the line at `x` reporting that it drives `task`.
    fn driving(robot: Uuid, x: f64, task: Uuid) -> RobotInput {
        let mut report = input(robot, x, 0.0, false);
        report.reported_task = Some(task);
        report
    }

    /// The x of a node on [`line_world`].
    fn x_of(node: &str) -> f64 {
        match node {
            "A" => 0.0,
            "M" => 10.0,
            "B" => 20.0,
            other => panic!("not on the line: {other}"),
        }
    }

    /// A fleet restarted from the ledger of one that sent `robot` off from A on
    /// an upstream order's first drive. Returns the restarted core, the task and
    /// the route the robot was sent.
    fn restarted_while_driving(robot: Uuid) -> (FleetCore, Uuid, Vec<String>) {
        let mut before = core_with_world();
        let _host = with_upstream(&mut before, "MES-DRIVE");
        let sent = before.begin_tick(&[input(robot, 0.0, 0.0, true)]);
        let dispatch = &sent.dispatches[0];
        let task = dispatch.task_uuid;
        let route: Vec<String> =
            serde_json::from_value(dispatch.spec.parameters["route"].clone()).unwrap();
        before.confirm_dispatch(task, robot);
        let inputs = [driving(robot, 0.0, task)];
        before.begin_tick(&inputs);

        let mut after = core_with_world();
        after.restore(through_the_ledger(&before, &inputs));
        assert!(
            after.route_of(robot).is_none(),
            "a restart forgets the route"
        );
        (after, task, route)
    }

    fn sent_to(decision: &TickDecision, robot: Uuid, kind: &Interrupt) -> bool {
        decision
            .interrupts
            .iter()
            .any(|i| i.robot_id == robot && &i.interrupt == kind)
    }

    /// A robot still driving after a restart asks for the zones ahead again, so
    /// a robot sent the same way is not let into a zone it is driving into.
    #[test]
    fn a_robot_driving_through_a_restart_is_not_given_away_its_next_zone() {
        let driver = Uuid::new_v4();
        let (mut core, task, _) = restarted_while_driving(driver);
        let (mission, _) = nav_mission_to("B");
        core.submit_mission(mission).unwrap();
        let other = Uuid::new_v4();

        let sent = core.begin_tick(&[driving(driver, 0.0, task), input(other, 0.0, 0.0, true)]);
        let other_task = sent
            .dispatches
            .iter()
            .find(|d| d.robot_id == other)
            .expect("the other robot is sent")
            .task_uuid;
        core.confirm_dispatch(other_task, other);
        let both = core.begin_tick(&[driving(driver, 0.0, task), driving(other, 0.0, other_task)]);

        assert!(core.route_of(driver).is_some(), "the route is taken back");
        let held: Vec<Uuid> = [driver, other]
            .into_iter()
            .filter(|r| core.paused.contains(r))
            .collect();
        assert_eq!(held.len(), 1, "exactly one of the two is let into ZM");
        assert!(sent_to(&both, held[0], &Interrupt::Pause));
    }

    /// The route taken back is the one the robot was sent, not one planned
    /// again from where it stands now.
    #[test]
    fn the_route_taken_back_is_the_one_the_robot_was_sent() {
        let robot = Uuid::new_v4();
        let (mut core, task, route) = restarted_while_driving(robot);
        assert!(route.len() > 1);
        let last = x_of(route.last().unwrap());

        core.begin_tick(&[driving(robot, last, task)]);

        assert_eq!(core.route_of(robot), Some(route.as_slice()));
    }

    /// A robot the fleet held at a zone boundary before it restarted is held
    /// again — no second Pause — and resumed once the zone is free.
    #[test]
    fn a_robot_held_across_a_restart_is_resumed_once_its_zone_is_free() {
        let robot = Uuid::new_v4();
        let (mut core, task, _) = restarted_while_driving(robot);
        let mut held = driving(robot, 0.0, task);
        held.paused = true;
        let occupant = Uuid::new_v4();

        let waiting = core.begin_tick(&[held.clone(), input(occupant, 10.0, 0.0, false)]);
        assert!(!sent_to(&waiting, robot, &Interrupt::Pause), "already held");
        assert!(!sent_to(&waiting, robot, &Interrupt::Resume));

        let free = core.begin_tick(&[held, input(occupant, 20.0, 0.0, false)]);
        assert!(sent_to(&free, robot, &Interrupt::Resume));
    }

    /// A robot held before a restart that has no zone left to ask for is let go.
    #[test]
    fn a_robot_held_across_a_restart_in_its_last_zone_is_let_go() {
        let robot = Uuid::new_v4();
        let (mut core, task, route) = restarted_while_driving(robot);
        let mut held = driving(robot, x_of(route.last().unwrap()), task);
        held.paused = true;

        let decision = core.begin_tick(&[held]);

        assert!(sent_to(&decision, robot, &Interrupt::Resume));
    }

    /// A restored drive with no route recorded is routed from where its robot
    /// stands; one no route reaches is held with an alarm rather than left
    /// driving past the traffic gate, and goes once a route exists.
    #[test]
    fn a_restored_drive_no_route_reaches_is_held_until_one_does() {
        let robot = Uuid::new_v4();
        let (mut core, task, _) = restarted_while_driving(robot);
        let (graph, zones) = line_world();
        let mut nodes: Vec<_> = graph.nodes().cloned().collect();
        nodes.push(node("I", 100.0, 0.0));
        let links = graph.links().to_vec();
        core.set_world(RouteGraph::from_nodes_and_links(nodes, &links), zones);
        core.find_task_mut(task).unwrap().record_route(Vec::new());
        let alarm_up = |core: &FleetCore| {
            core.active_alarms()
                .any(|a| a.code.as_str() == ROUTE_UNAVAILABLE_CODE)
        };

        let stranded = core.begin_tick(&[driving(robot, 100.0, task)]);
        assert!(sent_to(&stranded, robot, &Interrupt::Pause));
        assert!(alarm_up(&core));

        let mut paused = driving(robot, 0.0, task);
        paused.paused = true;
        let routed = core.begin_tick(&[paused]);
        assert_eq!(
            core.route_of(robot)
                .and_then(<[String]>::first)
                .map(String::as_str),
            Some("A"),
            "routed from where it stands"
        );
        assert!(!alarm_up(&core));
        assert!(sent_to(&routed, robot, &Interrupt::Resume));
    }

    /// A restored drive with no route recorded, held for want of one while its
    /// robot is not localized.
    fn held_for_want_of_a_route(robot: Uuid) -> (FleetCore, Uuid, Vec<String>) {
        let (mut core, task, route) = restarted_while_driving(robot);
        core.find_task_mut(task).unwrap().record_route(Vec::new());
        let mut lost = driving(robot, 0.0, task);
        lost.localized = false;
        assert!(sent_to(&core.begin_tick(&[lost]), robot, &Interrupt::Pause));
        (core, task, route)
    }

    /// A robot held for want of a route that is routed again in its last zone
    /// has no zone left to wait for and is resumed.
    #[test]
    fn a_robot_held_for_want_of_a_route_is_let_go_in_its_last_zone() {
        let robot = Uuid::new_v4();
        let (mut core, task, route) = held_for_want_of_a_route(robot);
        let mut found = driving(robot, x_of(route.last().unwrap()), task);
        found.paused = true;

        let recovered = core.begin_tick(&[found]);

        assert!(core.route_of(robot).is_some(), "routed again");
        assert!(sent_to(&recovered, robot, &Interrupt::Resume));
        let resumes = recovered
            .interrupts
            .iter()
            .filter(|i| i.robot_id == robot && i.interrupt == Interrupt::Resume)
            .count();
        assert_eq!(resumes, 1, "one Resume, not one per way it was let go");
        assert!(!core.paused.contains(&robot));
    }

    /// The robot may report it is not paused while the Pause is still on its
    /// way; it is resumed all the same, so the Pause does not hold it for good.
    #[test]
    fn a_robot_routed_again_before_its_pause_lands_is_let_go() {
        let robot = Uuid::new_v4();
        let (mut core, task, route) = held_for_want_of_a_route(robot);
        let found = driving(robot, x_of(route.last().unwrap()), task);

        let recovered = core.begin_tick(&[found]);

        assert!(sent_to(&recovered, robot, &Interrupt::Resume));
        assert!(!core.paused.contains(&robot));
    }

    /// A Resume lost on its way to a robot with a route but no zone ahead is
    /// sent again next tick.
    #[test]
    fn a_lost_resume_with_no_zone_ahead_is_sent_again() {
        let robot = Uuid::new_v4();
        let (mut core, task, route) = held_for_want_of_a_route(robot);
        let mut found = driving(robot, x_of(route.last().unwrap()), task);
        found.paused = true;
        assert!(sent_to(
            &core.begin_tick(&[found.clone()]),
            robot,
            &Interrupt::Resume
        ));

        core.interrupt_undelivered(robot, &Interrupt::Resume);
        let again = core.begin_tick(&[found]);

        assert!(sent_to(&again, robot, &Interrupt::Resume));
        assert!(!core.paused.contains(&robot));
    }

    /// A core restored from the ledger of one whose one mission was dispatched
    /// to `robot`, with a one-second claim window (five 200 ms ticks).
    fn restored_with_a_bound_mission(robot: Uuid) -> (FleetCore, Uuid) {
        let mut before = core_with_world();
        let _host = with_upstream(&mut before, "MES-R");
        let task = before
            .begin_tick(&[input(robot, 0.0, 0.0, true)])
            .dispatches[0]
            .task_uuid;
        before.confirm_dispatch(task, robot);
        let inputs = [input(robot, 0.0, 0.0, false)];
        before.begin_tick(&inputs);

        let mut after = core_with_world();
        after.set_claim_window_ms(1_000);
        after.restore(through_the_ledger(&before, &inputs));
        assert_eq!(after.robot_of_task(task), Some(robot));
        (after, task)
    }

    fn tick_n(core: &mut FleetCore, n: usize, inputs: &[RobotInput]) {
        for _ in 0..n {
            core.begin_tick(inputs);
            core.finish_tick();
        }
    }

    /// A handover that comes late must not fail work whose robot is fine: the
    /// claim window of restored work starts at the handover, not at boot.
    #[test]
    fn the_claim_window_starts_at_the_handover() {
        let gone = Uuid::new_v4();
        let mut before = core_with_world();
        let _host = with_upstream(&mut before, "MES-HO");
        let task = before.begin_tick(&[input(gone, 0.0, 0.0, true)]).dispatches[0].task_uuid;
        before.confirm_dispatch(task, gone);
        let inputs = [input(gone, 0.0, 0.0, false)];
        before.begin_tick(&inputs);

        let mut core = core_with_world();
        core.set_claim_window_ms(1_000);
        core.await_handover();
        core.restore(through_the_ledger(&before, &inputs));
        let others = [input(Uuid::new_v4(), 0.0, 0.0, false)];

        tick_n(&mut core, 20, &others);
        assert_eq!(
            core.missions()[0].state(),
            MissionState::Running,
            "no window runs before the handover"
        );
        assert!(core.reclaiming());

        core.end_handover();
        tick_n(&mut core, 3, &others);
        assert_eq!(core.missions()[0].state(), MissionState::Running);
        tick_n(&mut core, 4, &others);
        assert_eq!(core.missions()[0].state(), MissionState::Failed);
        assert!(!core.reclaiming());
    }

    /// Before the handover nothing is assigned and an order stays queued rather
    /// than refused `FleetNotReady`; after it the order runs.
    #[test]
    fn nothing_is_taken_in_or_assigned_before_the_handover() {
        let mut core = core_with_world();
        let host = with_upstream(&mut core, "MES-WAIT");
        core.await_handover();
        let robot = [input(Uuid::new_v4(), 0.0, 0.0, true)];

        let decision = core.begin_tick(&robot);
        assert!(decision.dispatches.is_empty());
        assert!(core.orders().is_empty());
        assert!(host.status_of("MES-WAIT").is_none(), "not refused either");

        core.end_handover();
        let decision = core.begin_tick(&robot);
        assert_eq!(decision.dispatches.len(), 1);
    }

    /// A robot whose state is full fidelity: saying it runs nothing means it
    /// holds nothing.
    fn full_fidelity(robot_id: Uuid, x: f64) -> RobotInput {
        let mut robot = input(robot_id, x, 0.0, true);
        robot.capabilities.add(capability::FULL_FIDELITY_STATE);
        robot
    }

    /// `robot` back from a reboot: the fleet still remembers `task` as its
    /// current one, while the robot reports executing nothing.
    fn back_without(robot: Uuid, task: Uuid, x: f64) -> RobotInput {
        let mut back = full_fidelity(robot, x);
        back.reported_task = Some(task);
        back.reported_executing = None;
        back
    }

    /// Ticks up to `n` times with `inputs` and returns the tasks the fleet
    /// released, stopping on the tick that releases any: the runtime hands them
    /// to the sessions before the next tick, so later inputs would not carry
    /// them.
    fn released_over(core: &mut FleetCore, n: usize, inputs: &[RobotInput]) -> Vec<(Uuid, Uuid)> {
        for _ in 0..n {
            let released = core.begin_tick(inputs).released;
            core.finish_tick();
            if !released.is_empty() {
                return released;
            }
        }
        Vec::new()
    }

    /// A robot that rebooted while the fleet ran comes back without the work it
    /// was given. Once a claim window passes without it reporting the work, the
    /// mission fails, the order reports it, and the robot's session is told to
    /// forget the task so the robot can take work again.
    #[test]
    fn work_its_robot_came_back_without_fails_after_the_claim_window() {
        let mut core = core_with_world();
        core.set_claim_window_ms(1_000);
        let (mission, task) = nav_mission_to("M");
        core.submit_mission(mission).unwrap();
        let robot = Uuid::new_v4();
        let d1 = core.begin_tick(&[full_fidelity(robot, 0.0)]);
        assert_eq!(d1.dispatches[0].task_uuid, task);
        core.confirm_dispatch(task, robot);
        core.finish_tick();

        let back = [back_without(robot, task, 0.0)];
        assert!(released_over(&mut core, 2, &back).is_empty());
        assert_eq!(
            core.missions()[0].state(),
            MissionState::Running,
            "inside the window the work waits for its robot"
        );

        let released = released_over(&mut core, 8, &back);
        assert_eq!(core.missions()[0].state(), MissionState::Failed);
        assert_eq!(released, vec![(robot, task)]);

        // The session forgot the task, so the robot reads free and holds nothing.
        let free = [full_fidelity(robot, 0.0)];
        assert!(released_over(&mut core, 2, &free).is_empty());
        assert_eq!(core.robot_of_task(task), None);
        let (next, _) = nav_mission_to("A");
        core.submit_mission(next).unwrap();
        assert_eq!(
            core.begin_tick(&free).dispatches.len(),
            1,
            "it takes work again"
        );
    }

    /// A robot that reports the work again inside the window keeps it.
    #[test]
    fn work_its_robot_reports_again_inside_the_window_is_kept() {
        let mut core = core_with_world();
        core.set_claim_window_ms(1_000);
        let (mission, task) = nav_mission_to("M");
        core.submit_mission(mission).unwrap();
        let robot = Uuid::new_v4();
        core.begin_tick(&[full_fidelity(robot, 0.0)]);
        core.confirm_dispatch(task, robot);
        core.finish_tick();

        assert!(released_over(&mut core, 3, &[back_without(robot, task, 0.0)]).is_empty());
        let mut on_it = full_fidelity(robot, 0.0);
        on_it.reported_task = Some(task);
        on_it.reported_executing = Some(task);
        assert!(released_over(&mut core, 3, &[on_it.clone()]).is_empty());
        // The window starts over: a report of the work cleared the watch.
        assert!(released_over(&mut core, 3, &[back_without(robot, task, 0.0)]).is_empty());
        assert_eq!(core.missions()[0].state(), MissionState::Running);
        assert_eq!(core.robot_of_task(task), Some(robot));
    }

    /// A robot whose state is not full fidelity reports nothing about its work
    /// either way, so silence about the task is not taken as losing it.
    #[test]
    fn a_robot_that_does_not_report_its_work_is_not_judged_to_have_lost_it() {
        let mut core = core_with_world();
        core.set_claim_window_ms(1_000);
        let (mission, task) = nav_mission_to("M");
        core.submit_mission(mission).unwrap();
        let robot = Uuid::new_v4();
        core.begin_tick(&[input(robot, 0.0, 0.0, true)]);
        core.confirm_dispatch(task, robot);
        core.finish_tick();

        let mut quiet = input(robot, 0.0, 0.0, false);
        quiet.reported_task = Some(task);
        assert!(released_over(&mut core, 10, &[quiet]).is_empty());
        assert_eq!(core.missions()[0].state(), MissionState::Running);
    }

    /// A carrier that lost its delivery leg may still carry the payload it
    /// picked up: the work is held for a person, not failed.
    #[test]
    fn a_carrier_that_came_back_without_its_delivery_is_held() {
        let (mut core, _host, carrier, delivery) = transport_past_the_pickup();
        core.set_claim_window_ms(1_000);

        let released = released_over(&mut core, 10, &[back_without(carrier, delivery, 10.0)]);
        let mission = core.missions()[0].id();
        assert!(core.held().contains_key(&mission), "held for a person");
        assert_eq!(released, vec![(carrier, delivery)]);
    }

    /// A leg the robot finished earlier and still lists does not stand for the
    /// leg it lost: only the work out with it counts as known.
    #[test]
    fn a_finished_earlier_leg_does_not_cover_the_lost_one() {
        let (mut core, _host, carrier, delivery) = transport_past_the_pickup();
        core.set_claim_window_ms(1_000);
        let mission = core.missions()[0].id();
        let pickup = core.missions()[0]
            .dag()
            .tasks()
            .iter()
            .find(|t| t.state() == TaskState::Completed)
            .expect("the pickup is done")
            .id()
            .as_uuid();
        let mut back = back_without(carrier, delivery, 10.0);
        back.reported_completed = vec![pickup];

        let released = released_over(&mut core, 10, &[back]);
        assert!(core.held().contains_key(&mission), "held for a person");
        assert_eq!(released, vec![(carrier, delivery)]);
    }

    /// `robot` reporting `boot` in its frame, having taken the handover of
    /// `taken`.
    fn on_boot(mut robot: RobotInput, boot: &str, taken: Option<&str>) -> RobotInput {
        robot.handover.report.boot_id = Some(boot.into());
        robot.handover.report.handover_boot_id = taken.map(Into::into);
        robot.handover.heard_wall_ms = Some(0);
        robot
    }

    /// `robot` having announced `boot`.
    fn announcing(mut robot: RobotInput, boot: &str) -> RobotInput {
        robot.handover.announce = Some(probe_fleet_interface::RobotAnnounce {
            robot_id: robot.robot_id,
            boot_id: boot.into(),
            software_version: "1".into(),
            contract_version: 2,
            model: "m".into(),
            capabilities: Vec::new(),
            announced_at_ms: 0,
            drive: None,
        });
        robot.handover.announcement = crate::robot_handover::next_announcement();
        robot
    }

    /// A robot that booted again since its work went out cannot hold it: the
    /// work ends at once, without waiting out the claim window. One back on the
    /// same boot still has the window.
    #[test]
    fn work_its_robot_booted_since_ends_without_the_claim_window() {
        let mut core = core_with_world();
        core.set_claim_window_ms(600_000);
        let (mission, task) = nav_mission_to("M");
        core.submit_mission(mission).unwrap();
        let robot = Uuid::new_v4();
        let d1 = core.begin_tick(&[on_boot(full_fidelity(robot, 0.0), "b1", Some("b1"))]);
        assert_eq!(d1.dispatches[0].task_uuid, task);
        core.confirm_dispatch(task, robot);
        core.finish_tick();

        let same_boot = [on_boot(back_without(robot, task, 0.0), "b1", Some("b1"))];
        assert!(
            released_over(&mut core, 3, &same_boot).is_empty(),
            "the window holds"
        );
        assert_eq!(core.missions()[0].state(), MissionState::Running);

        let rebooted = [on_boot(back_without(robot, task, 0.0), "b2", None)];
        assert_eq!(released_over(&mut core, 1, &rebooted), vec![(robot, task)]);
        assert_eq!(core.missions()[0].state(), MissionState::Failed);
    }

    /// An announcement is answered once with the handover of its boot; a robot
    /// that reports it taken is not sent it again, and one that does not is,
    /// at the resend pace.
    #[test]
    fn an_announcement_is_answered_with_the_handover_of_its_boot() {
        let mut core = core_with_world();
        let robot = Uuid::new_v4();
        let announced = announcing(on_boot(input(robot, 0.0, 0.0, true), "b1", None), "b1");
        let first = core.begin_tick(std::slice::from_ref(&announced));
        core.finish_tick();
        assert_eq!(first.inits.len(), 1);
        assert_eq!(first.inits[0].robot_id, robot);
        assert_eq!(first.inits[0].boot_id, "b1");
        assert!(first.inits[0].reclaim.is_empty());

        let mut again = Vec::new();
        for _ in 0..60 {
            again.extend(core.begin_tick(std::slice::from_ref(&announced)).inits);
            core.finish_tick();
        }
        assert!(!again.is_empty(), "not taken: sent again");
        assert!(
            again.len() < 10,
            "at the resend pace, not every tick: {}",
            again.len()
        );

        let mut taken = announced.clone();
        taken.handover.report.handover_boot_id = Some("b1".into());
        for _ in 0..60 {
            assert!(
                core.begin_tick(std::slice::from_ref(&taken))
                    .inits
                    .is_empty()
            );
            core.finish_tick();
        }
    }

    /// The handover gives its word on the task the robot reports: its own live
    /// task carries on, one the fleet does not hold waits for a person. A frame
    /// of an earlier boot gives none.
    #[test]
    fn the_handover_judges_the_task_the_robot_reports() {
        let mut core = core_with_world();
        let (mission, task) = nav_mission_to("M");
        core.submit_mission(mission).unwrap();
        let robot = Uuid::new_v4();
        core.begin_tick(&[on_boot(full_fidelity(robot, 0.0), "b1", Some("b1"))]);
        core.confirm_dispatch(task, robot);
        core.finish_tick();

        let mut driving = on_boot(full_fidelity(robot, 0.0), "b1", Some("b1"));
        driving.reported_task = Some(task);
        driving.reported_executing = Some(task);
        let inits = core.begin_tick(&[announcing(driving.clone(), "b1")]).inits;
        core.finish_tick();
        assert_eq!(
            inits[0].reclaim,
            vec![ReclaimVerdict {
                task_id: task,
                action: ReclaimAction::Continue
            }]
        );

        let stranger = Uuid::new_v4();
        let mut odd = driving.clone();
        odd.reported_task = Some(stranger);
        odd.reported_executing = Some(stranger);
        let inits = core.begin_tick(&[announcing(odd, "b1")]).inits;
        core.finish_tick();
        assert_eq!(inits[0].reclaim[0].action, ReclaimAction::Hold);

        let inits = core.begin_tick(&[announcing(driving, "b2")]).inits;
        core.finish_tick();
        assert_eq!(inits[0].boot_id, "b2");
        assert!(inits[0].reclaim.is_empty(), "the frame is of the last boot");
    }

    /// A robot that does not come back after a restart leaves its restored
    /// mission bound forever: the order never ends and a world swap waits on it.
    /// Once the claim window closes the mission fails and the order reports it.
    #[test]
    fn restored_work_whose_robot_never_returns_fails_after_the_claim_window() {
        let gone = Uuid::new_v4();
        let (mut core, task) = restored_with_a_bound_mission(gone);
        let others = [input(Uuid::new_v4(), 0.0, 0.0, false)];

        tick_n(&mut core, 3, &others);
        assert_eq!(
            core.missions()[0].state(),
            MissionState::Running,
            "inside the window the work waits for its robot"
        );

        tick_n(&mut core, 4, &others);
        assert_eq!(core.missions()[0].state(), MissionState::Failed);
        assert_eq!(core.robot_of_task(task), None);
        assert_eq!(core.orders()[0].order().state(), OrderState::Failed);
        assert!(
            core.swap_blockers().is_empty(),
            "nothing is left to wait on"
        );
    }

    /// Restored work nobody reclaims ends by order: a payload a robot may be
    /// carrying is held for a person, the rest fails.
    #[test]
    fn the_reclaim_outcome_counts_held_and_failed_orders() {
        let (core1, _host, _carrier, _delivery) = transport_past_the_pickup();
        let mut core = core_with_world();
        core.set_claim_window_ms(1_000);
        core.restore(through_the_ledger(&core1, &[]));
        tick_n(&mut core, 7, &[]);
        assert_eq!(
            core.reclaim_outcome(),
            ReclaimOutcome { held: 1, failed: 0 }
        );

        let (mut core, _task) = restored_with_a_bound_mission(Uuid::new_v4());
        assert_eq!(core.reclaim_outcome(), ReclaimOutcome::default());
        tick_n(&mut core, 7, &[]);
        assert_eq!(
            core.reclaim_outcome(),
            ReclaimOutcome { held: 0, failed: 1 }
        );
    }

    /// A robot that comes back without the task (it restarted too) has not
    /// reclaimed it either.
    #[test]
    fn restored_work_a_returning_robot_does_not_report_fails_after_the_claim_window() {
        let robot = Uuid::new_v4();
        let (mut core, task) = restored_with_a_bound_mission(robot);

        tick_n(&mut core, 7, &[input(robot, 0.0, 0.0, true)]);
        assert_eq!(core.missions()[0].state(), MissionState::Failed);
        assert_eq!(core.robot_of_task(task), None);
    }

    /// A robot that reports the restored task as the one it is executing keeps
    /// it past the window.
    #[test]
    fn restored_work_its_robot_reclaims_survives_the_claim_window() {
        let robot = Uuid::new_v4();
        let (mut core, task) = restored_with_a_bound_mission(robot);
        let mut report = input(robot, 0.0, 0.0, false);
        report.reported_task = Some(task);

        tick_n(&mut core, 7, &[report]);
        assert_eq!(core.missions()[0].state(), MissionState::Running);
        assert_eq!(core.robot_of_task(task), Some(robot));
    }

    /// A full-fidelity robot's binding is not kept, because it re-reports its
    /// work. When it never comes back, the restored mission is under way with no
    /// binding at all, and it fails the same way.
    #[test]
    fn restored_work_with_no_binding_fails_when_no_robot_reclaims_it() {
        let ff_robot = Uuid::new_v4();
        let mut ff_input = input(ff_robot, 0.0, 0.0, true);
        ff_input.capabilities.add(capability::FULL_FIDELITY_STATE);
        let mut before = core_with_world();
        let _host = with_upstream(&mut before, "MES-FF-R");
        let task = before.begin_tick(&[ff_input.clone()]).dispatches[0].task_uuid;
        before.confirm_dispatch(task, ff_robot);
        ff_input.available = false;
        before.begin_tick(std::slice::from_ref(&ff_input));

        let mut core = core_with_world();
        core.set_claim_window_ms(1_000);
        core.restore(through_the_ledger(&before, &[ff_input]));
        assert_eq!(
            core.robot_of_task(task),
            None,
            "nothing bound it after restore"
        );
        assert!(!core.swap_blockers().missions.is_empty());

        tick_n(&mut core, 7, &[input(Uuid::new_v4(), 0.0, 0.0, false)]);
        assert_eq!(core.missions()[0].state(), MissionState::Failed);
        assert!(core.swap_blockers().is_empty());
    }

    /// An order that named its robot pins the mission at intake, before anything
    /// starts. After a restart it keeps waiting for that robot, however long.
    #[test]
    fn a_restored_pinned_mission_that_has_not_started_keeps_waiting() {
        use probe_host_interface::{HostOrder, OrderIntent};

        let mut before = core_with_world();
        let host = crate::host_queue::QueuedHost::new("order-sim", HostSystem::Simulator);
        before.set_host(Box::new(host.clone()));
        host.submit(HostOrder::from_intent(
            "MES-PIN",
            OrderIntent::Move {
                destination: "B".to_owned(),
                robot: Some("AMR-7".to_owned()),
            },
        ));
        let named = Uuid::new_v4();
        let inputs = [with_serial(input(named, 0.0, 0.0, false), "AMR-7")];
        before.begin_tick(&inputs);
        before.begin_tick(&inputs);

        let mut core = core_with_world();
        core.set_claim_window_ms(1_000);
        core.restore(through_the_ledger(&before, &inputs));
        let mission = core.missions()[0].id();
        assert_eq!(core.mission_robot.get(&mission), Some(&named));

        tick_n(&mut core, 7, &[]);
        assert_eq!(core.missions()[0].state(), MissionState::Running);
        assert_eq!(core.mission_robot.get(&mission), Some(&named));
    }

    /// A full-fidelity (conduit) robot's binding is **not** kept in the ledger:
    /// it re-reports its executing task after a restart. The order and its
    /// mission DAG are kept. A lossy VDA5050-tier robot's binding *is* kept, the
    /// contrast in `a_restart_restores_orders_missions_and_bindings_from_the_ledger`
    /// (its robot is nav-only). See ADR-052.
    #[test]
    fn a_full_fidelity_robots_binding_is_not_kept() {
        let ff_robot = Uuid::new_v4();

        let mut core = core_with_world();
        let _host = with_upstream(&mut core, "MES-FF");

        // A conduit robot: navigation + a full-fidelity channel.
        let mut caps = nav_caps();
        caps.add(capability::FULL_FIDELITY_STATE);
        let ff_input = |available| {
            let mut i = input(ff_robot, 0.0, 0.0, available);
            i.capabilities = caps.clone();
            i
        };
        let task = core.begin_tick(&[ff_input(true)]).dispatches[0].task_uuid;
        core.confirm_dispatch(task, ff_robot);
        core.begin_tick(&[ff_input(false)]);
        assert_eq!(core.robot_of_task(task), Some(ff_robot));

        let snap = through_the_ledger(&core, &[ff_input(false)]);
        assert!(
            !snap.task_robot.contains_key(&task),
            "the full-fidelity robot's binding must not be kept — it self-recovers"
        );
        assert_eq!(snap.orders.len(), 1, "the order is still kept");
        assert!(
            !snap.missions.is_empty(),
            "the mission DAG is still kept (it does not self-recover)"
        );
    }

    /// An order accepted into the ledger but not taken in before the restart is
    /// taken in by the first tick after it, under the id the ledger minted, and
    /// the upstream hears the verdict.
    #[test]
    fn a_restored_order_no_tick_took_in_is_taken_in_under_its_id() {
        use probe_host_interface::HostOrder;

        let mut core = core_with_world();
        let host = crate::host_queue::QueuedHost::new("order-sim", HostSystem::Simulator);
        core.set_host(Box::new(host.clone()));
        let minted = Uuid::new_v4();
        let snapshot = FleetPersistSnapshot {
            received: vec![(
                OrderSource::OrderSimulator,
                HostOrder::new("MES-RECV", "M", "B", "pallet").with_order_id(minted),
            )],
            ..FleetPersistSnapshot::default()
        };
        core.restore(snapshot.clone());
        core.restore(snapshot.clone());

        core.begin_tick(&[input(Uuid::new_v4(), 0.0, 0.0, true)]);
        // A restore repeated after the tick took it in adds nothing either.
        core.restore(snapshot);
        core.begin_tick(&[input(Uuid::new_v4(), 0.0, 0.0, true)]);
        assert_eq!(core.orders().len(), 1, "taken in once");
        assert_eq!(core.orders()[0].order().id().as_uuid(), minted);
        let report = host.status_of("MES-RECV").expect("the verdict is reported");
        assert_eq!(report.order_id, minted);
        assert_eq!(report.state, HostOrderState::Processing);
    }

    /// An order the ledger accepted before a restart is not refused for the
    /// restart's timing: it waits until the fleet can judge it (a world, a robot,
    /// not stopping). A fresh order meanwhile is refused `FleetNotReady` as ever.
    #[test]
    fn a_restored_order_waits_until_the_fleet_is_ready() {
        use probe_host_interface::HostOrder;

        let (graph, zones) = line_world();
        let mut core = FleetCore::new(
            Box::new(GreedyScheduler::new()),
            Box::new(AstarRouter::new(graph.clone())),
            Box::new(BasicTrafficManager::new()),
        );
        let host = with_upstream(&mut core, "MES-FRESH");
        let minted = Uuid::new_v4();
        core.restore(FleetPersistSnapshot {
            received: vec![(
                OrderSource::OrderSimulator,
                HostOrder::new("MES-HELD", "M", "B", "pallet").with_order_id(minted),
            )],
            ..FleetPersistSnapshot::default()
        });
        let robot = input(Uuid::new_v4(), 0.0, 0.0, true);

        // No world yet, then a world but no robot: nothing restored is judged.
        tick_n(&mut core, 3, std::slice::from_ref(&robot));
        core.set_world(graph, zones);
        tick_n(&mut core, 2, &[]);
        assert!(host.status_of("MES-HELD").is_none(), "held, not refused");
        assert!(core.orders().iter().all(|r| r.external_id() != "MES-HELD"));
        assert_eq!(
            refusal(&host, "MES-FRESH"),
            HostRejectionReason::FleetNotReady,
            "a fresh order is still refused while not ready"
        );

        core.begin_tick(std::slice::from_ref(&robot));
        let report = host.status_of("MES-HELD").expect("judged once ready");
        assert_eq!(report.order_id, minted);
        assert_eq!(report.state, HostOrderState::Processing);
    }

    /// A withdrawal acknowledged before the restart outlives the wait for the
    /// fleet to be ready: its order is taken in and withdrawn in one tick, and
    /// no robot is sent its work.
    #[test]
    fn a_restored_withdrawal_waits_for_its_order() {
        use probe_host_interface::{HostCancelKind, HostOrder};

        let (graph, zones) = line_world();
        let mut core = FleetCore::new(
            Box::new(GreedyScheduler::new()),
            Box::new(AstarRouter::new(graph.clone())),
            Box::new(BasicTrafficManager::new()),
        );
        let host = crate::host_queue::QueuedHost::new("order-sim", HostSystem::Simulator);
        core.set_host(Box::new(host.clone()));
        core.restore(FleetPersistSnapshot {
            received: vec![(
                OrderSource::OrderSimulator,
                HostOrder::new("MES-GONE", "M", "B", "pallet").with_order_id(Uuid::new_v4()),
            )],
            withdrawals: vec!["MES-GONE".to_owned()],
            ..FleetPersistSnapshot::default()
        });
        let robot = input(Uuid::new_v4(), 0.0, 0.0, true);

        // No world yet: the order is not in, and its withdrawal is not dropped.
        tick_n(&mut core, 3, std::slice::from_ref(&robot));
        assert!(host.status_of("MES-GONE").is_none());

        core.set_world(graph, zones);
        let decision = core.begin_tick(std::slice::from_ref(&robot));
        assert!(
            decision.dispatches.is_empty(),
            "no robot is sent withdrawn work"
        );
        let report = host.status_of("MES-GONE").expect("the end is reported");
        assert_eq!(report.state, HostOrderState::Cancelled);
        assert_eq!(report.cancel_kind, Some(HostCancelKind::BeforeStart));
    }

    /// A withdrawal that arrives before the handover waits as its order does:
    /// the first tick after the handover takes the order in and withdraws it.
    #[test]
    fn a_withdrawal_before_the_handover_waits_for_its_order() {
        let mut core = core_with_world();
        core.await_handover();
        let host = with_upstream(&mut core, "MES-EARLY");
        host.cancel("MES-EARLY");
        let robot = input(Uuid::new_v4(), 0.0, 0.0, true);

        tick_n(&mut core, 2, std::slice::from_ref(&robot));
        assert!(
            host.status_of("MES-EARLY").is_none(),
            "nothing is taken in before the handover"
        );

        core.end_handover();
        let decision = core.begin_tick(std::slice::from_ref(&robot));
        assert!(decision.dispatches.is_empty());
        assert_eq!(
            host.status_of("MES-EARLY").map(|r| r.state),
            Some(HostOrderState::Cancelled)
        );
    }

    /// The tasks of orders that ended before the restart come back with the
    /// restore: a robot still on one is told to stop, not taken for a stranger.
    #[test]
    fn a_restore_brings_back_the_ended_tasks() {
        let mut core = core_with_world();
        let (robot, ended) = (Uuid::new_v4(), Uuid::new_v4());
        core.restore(FleetPersistSnapshot {
            ended_tasks: vec![ended],
            ..FleetPersistSnapshot::default()
        });
        let mut on_it = input(robot, 0.0, 0.0, false);
        on_it.reported_task = Some(ended);

        let decision = core.begin_tick(&[on_it]);
        assert!(stop_sent(&decision, robot, ended));
        assert_eq!(task_mismatch(&core, robot), None);
    }

    /// Restoring into a running core adds to it: a mission already there keeps
    /// running and is not watched as restored work, and restoring twice adds
    /// nothing.
    #[test]
    fn a_late_restore_adds_to_a_running_core() {
        let robot = Uuid::new_v4();
        let mut before = core_with_world();
        let _host = with_upstream(&mut before, "MES-LATE");
        let task = before
            .begin_tick(&[input(robot, 0.0, 0.0, true)])
            .dispatches[0]
            .task_uuid;
        before.confirm_dispatch(task, robot);
        let inputs = [input(robot, 0.0, 0.0, false)];
        before.begin_tick(&inputs);
        let snapshot = through_the_ledger(&before, &inputs);

        let mut core = core_with_world();
        core.set_claim_window_ms(1_000);
        let live = Uuid::new_v4();
        let _live_host = with_upstream(&mut core, "MES-LIVE");
        let live_task = core.begin_tick(&[input(live, 0.0, 0.0, true)]).dispatches[0].task_uuid;
        core.confirm_dispatch(live_task, live);

        core.restore(snapshot.clone());
        core.restore(snapshot);
        assert_eq!(core.orders().len(), 2, "a second restore adds nothing");
        assert_eq!(core.missions().len(), 2);

        tick_n(&mut core, 7, &[input(live, 0.0, 0.0, false)]);
        let state_of = |t: Uuid| {
            core.missions()
                .iter()
                .find(|m| m.dag().tasks().iter().any(|x| x.id().as_uuid() == t))
                .map(Mission::state)
        };
        assert_eq!(state_of(task), Some(MissionState::Failed));
        assert_eq!(
            state_of(live_task),
            Some(MissionState::Running),
            "the fleet's own mission is not restored work"
        );
    }

    /// The upstream's view lags ours by design, so a late cancel is a normal
    /// fact, not an error to report.
    #[test]
    fn a_cancellation_for_an_unknown_order_is_ignored() {
        let mut core = core_with_world();
        let host = crate::host_queue::QueuedHost::new("order-sim", HostSystem::Simulator);
        core.set_host(Box::new(host.clone()));
        host.cancel("never-existed");

        core.begin_tick(&[input(Uuid::new_v4(), 0.0, 0.0, true)]);
        assert!(core.orders().is_empty());
        assert!(host.status_of("never-existed").is_none());
    }

    /// A transport order with no dictated steps becomes its two legs, in order.
    #[test]
    fn an_order_becomes_a_two_leg_transport_mission() {
        let mut core = core_with_world();
        core.submit_order(transport_order(), "MES-1").unwrap();

        assert_eq!(core.missions().len(), 1);
        let tasks = core.missions()[0].dag().tasks();
        assert_eq!(tasks.len(), 2);
        assert_eq!(tasks[0].target(), Some("M"));
        assert_eq!(tasks[1].target(), Some("B"));
    }

    // ── Exposure deadline ───────────────────────────────────────────────────

    /// The tick period is 200 ms, so a 1 s exposure limit is crossed on the
    /// sixth tick (intake stamps at 200 ms, deadline 1200 ms). Ticking without
    /// completing the mission keeps the order live until the clock ends it.
    #[test]
    fn an_order_past_its_exposure_deadline_ends_as_deadline_exceeded() {
        let mut core = core_with_world();
        core.set_payload_deadlines(PayloadDeadlines::from_pairs([("pallet".to_owned(), 1)]));
        let host = with_upstream(&mut core, "MES-DL");
        let robot = Uuid::new_v4();

        // Never confirm dispatch nor report task completion — the order stays
        // live, so only the deadline can end it.
        let mut ended = None;
        for _ in 0..6 {
            let decision = core.begin_tick(&[input(robot, 0.0, 0.0, true)]);
            if core.orders()[0].order().state().is_terminal() {
                ended = Some(decision);
                break;
            }
        }
        assert!(ended.is_some(), "the order must be ended by its deadline");

        assert_eq!(
            core.orders()[0].order().state(),
            OrderState::DeadlineExceeded
        );
        let report = host.status_of("MES-DL").expect("a status was reported");
        assert_eq!(report.state, HostOrderState::DeadlineExceeded);
        assert_eq!(
            report.detail.as_deref(),
            Some("deadline exceeded"),
            "the upstream is told why"
        );
        // The ProbeEvent lane files it under OrderFailed (no deadline variant),
        // the same way a partial order does — the precise state rides the report.
        assert!(event_names(&core).contains(&"OrderFailed"));
        // An overrun ended here is noted with a Danger grade alongside it, but
        // nothing would clear it, so no alarm stands.
        assert!(
            core.event_log().events().iter().any(|e| matches!(e,
                ProbeEvent::AlarmRaised { alarm_code, grade, standing: false, .. }
                    if alarm_code == "order_deadline_exceeded" && grade == "Danger")),
            "a deadline overrun is noted with a Danger grade"
        );
        assert!(
            !core
                .active_alarms()
                .any(|a| a.code.as_str() == order_alarm::DEADLINE_CODE),
            "an overrun that ended the order does not stand"
        );
        assert!(
            core.missions().iter().all(|m| m.state().is_terminal()),
            "an overdue order must not leave its work running"
        );
    }

    /// A failed order is noted with a Warning grade, less urgent than a deadline
    /// overrun, but stands as no alarm: nothing would clear it.
    #[test]
    fn a_failed_order_is_noted_with_a_warning_and_stands_as_no_alarm() {
        let mut core = core_with_world();
        let _host = with_upstream(&mut core, "MES-F1");
        let robot = Uuid::new_v4();

        // Tick 1: admit and dispatch the first leg, then bind it.
        let d1 = core.begin_tick(&[input(robot, 0.0, 0.0, true)]);
        let leg1 = d1.dispatches[0].task_uuid;
        core.confirm_dispatch(leg1, robot);
        core.finish_tick();

        // Fail that leg → the mission fails → the order fails.
        let mut failed = input(robot, 0.0, 0.0, true);
        failed.task_events.push(RobotTaskEvent::TaskStarted {
            robot_id: robot,
            task_id: leg1,
        });
        failed.task_events.push(RobotTaskEvent::TaskFailed {
            door: None,
            robot_id: robot,
            task_id: leg1,
            error: "boom".into(),
            handshake: None,
            attempt: 0,
        });
        core.begin_tick(&[failed]);
        core.finish_tick();

        assert_eq!(core.orders()[0].order().state(), OrderState::Failed);
        assert!(
            core.event_log().events().iter().any(|e| matches!(e,
                ProbeEvent::AlarmRaised { alarm_code, grade, standing: false, .. }
                    if alarm_code == "order_failed" && grade == "Warning")),
            "a failed order is noted with a Warning grade"
        );
        assert_eq!(core.active_alarms().count(), 0, "and stands as no alarm");
    }

    /// A completed order raises no alarm — an alarm on success would train the
    /// operator to ignore the alarm chip.
    #[test]
    fn a_completed_order_raises_no_alarm() {
        let mut core = core_with_world();
        let _host = with_upstream(&mut core, "MES-OK1");
        let robot = Uuid::new_v4();

        // Drive both legs to completion.
        let d1 = core.begin_tick(&[input(robot, 0.0, 0.0, true)]);
        let leg1 = d1.dispatches[0].task_uuid;
        core.confirm_dispatch(leg1, robot);
        core.finish_tick();
        let mut done1 = input(robot, 10.0, 0.0, true);
        done1.task_events.push(RobotTaskEvent::TaskStarted {
            robot_id: robot,
            task_id: leg1,
        });
        done1.task_events.push(RobotTaskEvent::TaskCompleted {
            robot_id: robot,
            task_id: leg1,
        });
        let d2 = core.begin_tick(&[done1]);
        let leg2 = d2.dispatches[0].task_uuid;
        core.confirm_dispatch(leg2, robot);
        core.finish_tick();
        let mut done2 = input(robot, 10.0, 0.0, true);
        done2.task_events.push(RobotTaskEvent::TaskStarted {
            robot_id: robot,
            task_id: leg2,
        });
        done2.task_events.push(RobotTaskEvent::TaskCompleted {
            robot_id: robot,
            task_id: leg2,
        });
        core.begin_tick(&[done2]);
        core.finish_tick();

        assert_eq!(core.orders()[0].order().state(), OrderState::Completed);
        assert!(
            !event_names(&core).contains(&"AlarmRaised"),
            "a completed order raises no alarm"
        );
    }

    /// An overdue order whose robot is carrying the payload must interrupt it —
    /// the same reason a withdrawal does (a robot that keeps driving is not
    /// stopped).
    #[test]
    fn an_overdue_order_interrupts_the_robot_carrying_it() {
        let mut core = core_with_world();
        core.set_payload_deadlines(PayloadDeadlines::from_pairs([("pallet".to_owned(), 1)]));
        let host = with_upstream(&mut core, "MES-DL2");
        let robot = Uuid::new_v4();

        // Tick 1: the order is admitted and its first leg dispatches; bind it to
        // the robot so a later cancel has someone to interrupt.
        let decision = core.begin_tick(&[input(robot, 0.0, 0.0, true)]);
        let task = decision.dispatches[0].task_uuid;
        core.confirm_dispatch(task, robot);
        core.finish_tick();

        // Tick to the deadline (1200 ms); the robot is busy, nothing completes.
        let mut expiry = None;
        for _ in 0..6 {
            let decision = core.begin_tick(&[input(robot, 10.0, 0.0, false)]);
            if core.orders()[0].order().state().is_terminal() {
                expiry = Some(decision);
                break;
            }
        }
        let decision = expiry.expect("the deadline must end the order");

        assert_eq!(
            core.orders()[0].order().state(),
            OrderState::DeadlineExceeded
        );
        assert!(
            decision.interrupts.iter().any(|i| i.robot_id == robot
                && matches!(i.interrupt, Interrupt::CancelTask { task_id } if task_id == task)),
            "the carrying robot must be interrupted"
        );
        let report = host.status_of("MES-DL2").expect("status");
        assert_eq!(report.state, HostOrderState::DeadlineExceeded);
    }

    /// Before the deadline the sweep must leave the order alone — an order ended
    /// early would be a false positive worse than a missed one.
    #[test]
    fn an_order_before_its_deadline_is_left_running() {
        let mut core = core_with_world();
        // 10 s limit — far beyond the few ticks below.
        core.set_payload_deadlines(PayloadDeadlines::from_pairs([("pallet".to_owned(), 10)]));
        let _host = with_upstream(&mut core, "MES-DL3");
        let robot = Uuid::new_v4();

        for _ in 0..5 {
            core.begin_tick(&[input(robot, 0.0, 0.0, true)]);
        }
        assert_eq!(
            core.orders()[0].order().state(),
            OrderState::Processing,
            "well within its limit, the order is untouched"
        );
        assert!(!event_names(&core).contains(&"OrderFailed"));
    }

    /// A payload type with no declared limit is never expired — the common case.
    #[test]
    fn an_order_whose_payload_has_no_limit_is_never_expired() {
        let mut core = core_with_world();
        // No deadlines delivered at all.
        let _host = with_upstream(&mut core, "MES-DL4");
        let robot = Uuid::new_v4();

        for _ in 0..20 {
            core.begin_tick(&[input(robot, 0.0, 0.0, true)]);
        }
        assert_ne!(
            core.orders()[0].order().state(),
            OrderState::DeadlineExceeded,
            "no limit means no deadline, however long it runs"
        );
    }

    thread_local! {
        static WALL_MS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    }

    fn fake_wall() -> u64 {
        WALL_MS.with(std::cell::Cell::get)
    }

    fn set_wall(ms: u64) {
        WALL_MS.with(|w| w.set(ms));
    }

    /// A restart does not give a payload extra time: the deadline keeps its wall
    /// instant, and the downtime counts as exposure. A 10 s limit taken in at
    /// wall 1 000 000 ms, one second of running, five seconds down: 4 s are
    /// left on the next process's clock, which starts over.
    #[test]
    fn a_restored_deadline_keeps_its_wall_instant() {
        const START: u64 = 1_000_000;
        let robot = Uuid::new_v4();
        let mut before = core_with_world();
        before.set_wall_clock(fake_wall);
        before.set_payload_deadlines(PayloadDeadlines::from_pairs([("pallet".to_owned(), 10)]));
        let _host = with_upstream(&mut before, "MES-DLR");
        set_wall(START);
        before.begin_tick(&[input(robot, 0.0, 0.0, false)]);
        let taken_in = before.sim_time_ms();
        assert_eq!(before.orders()[0].deadline_ms(), Some(taken_in + 10_000));
        for _ in 0..4 {
            before.begin_tick(&[input(robot, 0.0, 0.0, false)]);
        }
        let inputs = [input(robot, 0.0, 0.0, false)];
        let snapshot = through_the_ledger(&before, &inputs);

        // Down for five seconds after one second of running.
        set_wall(START + 1_000 + 5_000);
        let mut after = core_with_world();
        after.set_wall_clock(fake_wall);
        after.restore(snapshot.clone());
        assert_eq!(
            after.orders()[0].deadline_ms(),
            Some(after.sim_time_ms() + 4_000),
            "the deadline falls at the same wall instant"
        );

        // At twice real time the same wall instant is twice as far in sim time.
        let mut fast = core_with_world();
        fast.set_wall_clock(fake_wall);
        fast.set_rate(2.0).unwrap();
        fast.restore(snapshot);
        assert_eq!(fast.orders()[0].deadline_ms(), Some(8_000));
    }

    /// An order whose deadline passed while the fleet was down ends on the first
    /// tick after the restart.
    #[test]
    fn a_deadline_that_passed_during_the_downtime_ends_the_order_at_once() {
        let robot = Uuid::new_v4();
        let mut before = core_with_world();
        before.set_wall_clock(fake_wall);
        before.set_payload_deadlines(PayloadDeadlines::from_pairs([("pallet".to_owned(), 1)]));
        let _host = with_upstream(&mut before, "MES-DLD");
        set_wall(5_000);
        before.begin_tick(&[input(robot, 0.0, 0.0, false)]);
        let inputs = [input(robot, 0.0, 0.0, false)];
        let snapshot = through_the_ledger(&before, &inputs);

        set_wall(60_000);
        let mut after = core_with_world();
        after.set_wall_clock(fake_wall);
        let host = with_upstream(&mut after, "MES-OTHER");
        after.restore(snapshot);
        after.begin_tick(&[input(robot, 0.0, 0.0, false)]);
        let restored = after
            .orders()
            .iter()
            .find(|r| r.external_id() == "MES-DLD")
            .unwrap();
        assert_eq!(restored.order().state(), OrderState::DeadlineExceeded);
        assert_eq!(
            host.status_of("MES-DLD").unwrap().state,
            HostOrderState::DeadlineExceeded
        );
    }

    // ── Finished orders leave memory ────────────────────────────────────────

    /// Run one transport order to completion on `robot` and return its id.
    fn run_to_completion(core: &mut FleetCore, robot: Uuid, external_id: &str) -> Uuid {
        core.submit_order(transport_order(), external_id).unwrap();
        let order = core.orders().last().unwrap().order().id().as_uuid();
        let mut report = input(robot, 0.0, 0.0, true);
        for _ in 0..2 {
            let decision = core.begin_tick(&[report]);
            let leg = decision.dispatches[0].task_uuid;
            core.confirm_dispatch(leg, robot);
            core.finish_tick();
            report = finished(robot, 10.0, leg);
        }
        core.begin_tick(&[report]);
        core.finish_tick();
        order
    }

    /// Over a long run the core holds only live work: a finished order, its
    /// missions and pins stay until the ledger holds its final state, and then
    /// leave, apart from a short window the console reads.
    #[test]
    fn finished_orders_leave_memory_once_the_ledger_holds_them() {
        let mut core = core_with_world();
        core.retire_on_commit();
        let robot = Uuid::new_v4();
        let mut uncommitted = Vec::new();
        let mut peak = (0, 0);
        for n in 0..300 {
            let order = run_to_completion(&mut core, robot, &format!("MES-{n}"));
            assert_eq!(
                order_state(&core, &format!("MES-{n}")),
                OrderState::Completed
            );
            uncommitted.push(order);
            peak = (
                peak.0.max(core.orders().len()),
                peak.1.max(core.missions().len()),
            );
            // The writer commits every tenth order's batch; until then nothing
            // it has not written leaves.
            let committed = if n % 10 == 9 {
                std::mem::take(&mut uncommitted)
            } else {
                Vec::new()
            };
            core.retire_finished(&committed);
            for id in &uncommitted {
                assert!(
                    core.orders()
                        .iter()
                        .any(|r| r.order().id().as_uuid() == *id),
                    "an order the ledger does not hold yet stays"
                );
            }
        }
        assert_eq!(peak, (10, 10), "held work is bounded by the commit lag");
        assert!(core.orders().is_empty());
        assert!(core.missions().is_empty());
        assert!(core.task_robot.is_empty() && core.mission_robot.is_empty());
        let recent: Vec<&str> = core.recent_orders().map(OrderRecord::external_id).collect();
        assert_eq!(recent.len(), TERMINAL_ORDER_RETENTION);
        assert_eq!(recent.last(), Some(&"MES-299"), "newest last");
    }

    /// A finished order's id retires it only once it is finished: an id named
    /// early, while the order still runs, keeps it.
    #[test]
    fn a_live_order_named_as_committed_stays() {
        let mut core = core_with_world();
        core.retire_on_commit();
        core.submit_order(transport_order(), "MES-LIVE").unwrap();
        let order = core.orders()[0].order().id().as_uuid();
        core.retire_finished(&[order]);
        assert_eq!(core.orders().len(), 1);
        assert_eq!(core.missions().len(), 1);
    }

    /// Without a ledger nothing will ever commit: the newest finished orders
    /// stay for the console and the rest leave with their missions.
    #[test]
    fn without_a_ledger_finished_orders_leave_by_count() {
        let mut core = core_with_world();
        let robot = Uuid::new_v4();
        for n in 0..100 {
            run_to_completion(&mut core, robot, &format!("MES-{n}"));
            core.retire_finished(&[]);
        }
        assert_eq!(core.orders().len(), TERMINAL_ORDER_RETENTION);
        assert_eq!(core.missions().len(), TERMINAL_ORDER_RETENTION);
        assert_eq!(core.recent_orders().count(), 0);
    }

    /// A mission no order names (an operator's) leaves once it is over.
    #[test]
    fn a_finished_mission_of_no_order_leaves() {
        let mut core = core_with_world();
        let (mission, _) = nav_mission_to("B");
        let id = mission.id();
        core.submit_mission(mission).unwrap();
        core.retire_finished(&[]);
        assert_eq!(core.missions().len(), 1, "running, so it stays");
        core.cancel_mission(id.as_uuid()).unwrap();
        core.retire_finished(&[]);
        assert!(core.missions().is_empty());
    }

    // ── A failed handshake's report decides where the payload is ──────────

    /// A failed handshake as the robot reports it, its cause an equipment delay.
    fn handshake_report(
        phase: probe_fleet_interface::equipment::TransferPhase,
        payload: probe_fleet_interface::equipment::PayloadHolder,
    ) -> HandshakeFailure {
        HandshakeFailure {
            phase,
            stage: 3,
            branch: None,
            cause: Some(probe_fleet_interface::equipment::HandshakeCause::EquipmentDelay),
            retries_used: 0,
            payload,
        }
    }

    /// A pick at `P-SRC` then a drop at `P-DST`, run by one loader: every step
    /// completes until the `kind` step (`"pick"` or `"drop"`), which fails with
    /// `handshake`. `(core, host)`; the order is `MES-H`.
    fn fail_handover(
        kind: &str,
        handshake: Option<&HandshakeFailure>,
    ) -> (FleetCore, crate::host_queue::QueuedHost) {
        use probe_host_interface::HostStepKind::{Drop, Pick};
        let mut core = core_with_ports(&[
            labelled_port("P-SRC", "Source"),
            labelled_port("P-DST", "Destination"),
        ]);
        let host = steps_order(&mut core, "MES-H", vec![(Pick, "P-SRC"), (Drop, "P-DST")]);
        let robot = Uuid::new_v4();
        let mut pending: Vec<RobotTaskEvent> = Vec::new();
        let mut failed = false;
        for _ in 0..12 {
            let mut tick = loader(robot, 0.0);
            tick.task_events = std::mem::take(&mut pending);
            let decision = core.begin_tick(&[tick]);
            for dispatch in &decision.dispatches {
                core.confirm_dispatch(dispatch.task_uuid, robot);
            }
            core.finish_tick();
            if failed {
                break;
            }
            for dispatch in &decision.dispatches {
                let task_id = dispatch.task_uuid;
                let is_step = core
                    .missions()
                    .iter()
                    .flat_map(|m| m.dag().tasks())
                    .any(|t| t.id().as_uuid() == task_id && t.task_type() == kind);
                pending.push(RobotTaskEvent::TaskStarted {
                    robot_id: robot,
                    task_id,
                });
                if is_step {
                    pending.push(RobotTaskEvent::TaskFailed {
                        door: None,
                        robot_id: robot,
                        task_id,
                        error: "handshake failed".into(),
                        handshake: handshake.cloned(),
                        attempt: 0,
                    });
                    failed = true;
                } else {
                    pending.push(RobotTaskEvent::TaskCompleted {
                        robot_id: robot,
                        task_id,
                    });
                }
            }
        }
        assert!(failed, "the {kind} step was dispatched");
        (core, host)
    }

    /// The failed equipment handshake the last report for `MES-H` names.
    fn equipment_failure_of(
        host: &crate::host_queue::QueuedHost,
    ) -> Option<probe_host_interface::HostEquipmentFailure> {
        host.status_of("MES-H").expect("a report").equipment_failure
    }

    /// A pick that failed with the payload still on the equipment and the robot
    /// empty has nothing aboard: the order fails, the payload is at the pickup,
    /// and the upstream hears which port failed, where and why. See ADR-085.
    #[test]
    fn a_failed_pick_that_left_the_payload_on_the_equipment_ends_the_order() {
        use probe_fleet_interface::equipment::{PayloadHolder, TransferPhase};
        use probe_host_interface::{HostHandshakeCause, HostTransferPhase};
        let report = handshake_report(TransferPhase::Before, PayloadHolder::Equipment);
        let (core, host) = fail_handover("pick", Some(&report));

        assert!(core.held().is_empty(), "nothing aboard, nothing held");
        let (state, reason, place) = ending_of(&host);
        assert_eq!(state, HostOrderState::Failed);
        assert_eq!(reason, Some(HostEndReason::TaskFailed));
        assert_eq!(
            place,
            Some(HostPayloadLocation::Origin {
                target: Some("P-SRC".into())
            })
        );
        assert_eq!(
            equipment_failure_of(&host),
            Some(probe_host_interface::HostEquipmentFailure::new(
                Some("P-SRC".into()),
                HostTransferPhase::Before,
                Some(HostHandshakeCause::EquipmentDelay),
            ))
        );
    }

    /// A drop that failed after the transfer, the payload on the equipment and
    /// the robot empty, has delivered: the order still fails, since the exchange
    /// did not close and the robot may stand docked, and says the payload is at
    /// the destination.
    #[test]
    fn a_drop_that_failed_after_the_transfer_ends_with_the_payload_delivered() {
        use probe_fleet_interface::equipment::{PayloadHolder, TransferPhase};
        use probe_host_interface::HostTransferPhase;
        let report = handshake_report(TransferPhase::After, PayloadHolder::Equipment);
        let (core, host) = fail_handover("drop", Some(&report));

        assert!(core.held().is_empty());
        let (state, reason, place) = ending_of(&host);
        assert_eq!(state, HostOrderState::Failed);
        assert_eq!(reason, Some(HostEndReason::TaskFailed));
        assert_eq!(
            place,
            Some(HostPayloadLocation::Destination {
                target: Some("P-DST".into())
            })
        );
        assert_eq!(
            equipment_failure_of(&host).map(|f| (f.port, f.phase)),
            Some((Some("P-DST".into()), HostTransferPhase::After))
        );
    }

    /// Read loaded by the robot, the payload is aboard whichever step failed:
    /// the order is held with it on the robot, and nothing ends upstream.
    #[test]
    fn a_failed_handover_with_the_payload_aboard_holds_it_on_the_robot() {
        use probe_fleet_interface::equipment::{PayloadHolder, TransferPhase};
        for (kind, phase) in [
            ("pick", TransferPhase::After),
            ("drop", TransferPhase::Before),
        ] {
            let report = handshake_report(phase, PayloadHolder::Robot);
            let (core, host) = fail_handover(kind, Some(&report));
            let hold = core.held().values().next().expect("held");
            assert_eq!(hold.judgement, PayloadJudgement::Present, "{kind}");
            assert!(matches!(hold.place, PayloadPlace::OnRobot { .. }), "{kind}");
            assert_ne!(
                host.status_of("MES-H").map(|r| r.state),
                Some(HostOrderState::Failed),
                "{kind}"
            );
        }
    }

    /// A robot still naming a task that already ended, its mission held, does not
    /// get the task bound to it again: the task is over, whether it completed or
    /// failed, and a binding would leave the robot holding work the fleet ended.
    #[test]
    fn a_report_of_an_ended_task_does_not_bind_it_again() {
        let (mut core, _host) = fail_handover("drop", None);
        let mission = *core.held().keys().next().expect("held");
        let robot = core.held()[&mission].robot;
        let step = |core: &FleetCore, kind: &str| {
            core.missions()
                .iter()
                .find(|m| m.id() == mission)
                .and_then(|m| m.dag().tasks().iter().find(|t| t.task_type() == kind))
                .map(|t| (t.id().as_uuid(), t.state()))
                .expect("the step")
        };
        let (pick, picked) = step(&core, "pick");
        let (drop, dropped) = step(&core, "drop");
        assert_eq!((picked, dropped), (TaskState::Completed, TaskState::Failed));

        for task in [pick, drop] {
            assert_eq!(
                core.robot_of_task(task),
                None,
                "precondition: ended unbound"
            );
            let mut stale = loader(robot, 0.0);
            stale.reported_task = Some(task);
            core.begin_tick(&[stale]);
            core.finish_tick();
            assert_eq!(core.robot_of_task(task), None);
        }
        assert!(core.held().contains_key(&mission), "still held");
    }

    /// The pick a held mission stopped at, its robot and the mission.
    fn held_pick(core: &FleetCore) -> (MissionId, Uuid, Uuid) {
        let mission = *core.held().keys().next().expect("held");
        let robot = core.held()[&mission].robot;
        let task = core
            .missions()
            .iter()
            .find(|m| m.id() == mission)
            .and_then(|m| m.dag().tasks().iter().find(|t| t.task_type() == "pick"))
            .expect("the pick")
            .id()
            .as_uuid();
        (mission, robot, task)
    }

    /// A late copy of the failure that held a mission, landing after a person
    /// resumed it and the task went out again, does not end the new try: the copy
    /// gives back the earlier attempt. A failure of the new try still holds it.
    #[test]
    fn a_failure_of_an_earlier_try_does_not_end_the_resumed_one() {
        use probe_fleet_interface::equipment::{PayloadHolder, TransferPhase};
        let old = handshake_report(TransferPhase::After, PayloadHolder::Robot);
        let (mut core, _host) = fail_handover("pick", Some(&old));
        let (mission, robot, task) = held_pick(&core);

        core.resume_held(mission.as_uuid()).expect("resumable");
        let next = core.begin_tick(&[loader(robot, 0.0)]);
        let again = next
            .dispatches
            .iter()
            .find(|d| d.task_uuid == task)
            .expect("the pick goes out again");
        assert_eq!(again.spec.attempt, 2, "the second try");
        core.confirm_dispatch(task, robot);
        core.finish_tick();

        let failure = |attempt| RobotTaskEvent::TaskFailed {
            door: None,
            robot_id: robot,
            task_id: task,
            error: "handshake failed".into(),
            handshake: Some(old.clone()),
            attempt,
        };
        let mut replay = loader(robot, 0.0);
        replay.task_events.push(failure(1));
        core.begin_tick(&[replay]);
        core.finish_tick();
        assert!(
            !core.held().contains_key(&mission),
            "the earlier try cannot end this one"
        );

        let mut failed = loader(robot, 0.0);
        failed.task_events.push(failure(2));
        core.begin_tick(&[failed]);
        core.finish_tick();
        assert!(
            core.held().contains_key(&mission),
            "this try's failure holds it again"
        );
    }

    /// A robot that gives no attempt is taken at its word: it cannot be told
    /// which try it reports on.
    #[test]
    fn a_failure_without_an_attempt_is_taken() {
        let (mut core, _host) = fail_handover("pick", None);
        let (mission, robot, task) = held_pick(&core);
        core.resume_held(mission.as_uuid()).expect("resumable");
        core.begin_tick(&[loader(robot, 0.0)]);
        core.confirm_dispatch(task, robot);
        core.finish_tick();

        let mut failed = loader(robot, 0.0);
        failed.task_events.push(RobotTaskEvent::TaskFailed {
            door: None,
            robot_id: robot,
            task_id: task,
            error: "device failed".into(),
            handshake: None,
            attempt: 0,
        });
        core.begin_tick(&[failed]);
        core.finish_tick();
        assert!(core.held().contains_key(&mission));
    }

    /// A dispatch names the route as node ids and the layout it was planned on,
    /// a task that does not drive the layout alone. See ADR-087.
    #[test]
    fn a_dispatch_names_its_route_and_layout() {
        use probe_host_interface::HostStepKind::Pick;
        let mut bare = core_at_port(equipment_port(ProtocolExecutor::Robot), vec![pinned("p-1")]);
        steps_order(&mut bare, "MES-RN", vec![(Pick, "P-RACK")]);
        let decision = bare.begin_tick(&[rf_loader(Uuid::new_v4(), 0.0)]);
        assert_eq!(
            decision.dispatches[0].spec.layout, None,
            "a world with no map names none"
        );

        let mut core = core_with_world();
        let (graph, zones) = line_world();
        core.install_world(
            WorldContext::with_ports(graph, zones, &[equipment_port(ProtocolExecutor::Robot)])
                .with_protocols(vec![pinned("p-1")])
                .on_map("F1"),
        );
        steps_order(&mut core, "MES-RL", vec![(Pick, "P-RACK")]);
        let robot = Uuid::new_v4();
        let decision = core.begin_tick(&[rf_loader(robot, 0.0)]);
        let drive = &decision.dispatches[0].spec;
        assert_eq!(drive.route.first().map(String::as_str), Some("A"));
        assert_eq!(drive.route.last().map(String::as_str), Some("B"));
        assert_eq!(drive.attempt, 1);
        let layout = core.layout().expect("the world has a layout");
        assert_eq!(
            drive.layout,
            Some(probe_fleet_interface::LayoutRef {
                map: layout.map.clone(),
                hash: layout.hash.clone(),
            })
        );
        let pick = task_spec(&core, 1);
        assert!(pick.route.is_empty(), "not planned yet");
        assert_eq!(pick.layout, drive.layout);
    }

    /// The fleet's own drives, to a charger and to a park node, name the layout
    /// their route was planned on as a mission's do: a robot refuses a route with
    /// none. See ADR-087.
    #[test]
    fn the_fleets_own_drives_name_the_layout_of_their_route() {
        let mut core = core_with_world();
        let (graph, zones) = line_world();
        core.install_world(
            WorldContext::with_ports(graph, zones, &[equipment_port(ProtocolExecutor::Robot)])
                .with_protocols(vec![pinned("p-1")])
                .on_map("F1"),
        );
        let mut core = core
            .with_charger(Box::new(StubCharger::new("EQ-1", (21.0, 0.0), 7_000.0)))
            .with_energy_policy(0.3, 0.9);
        let layout = core.layout_ref();
        assert!(layout.is_some(), "the world has a layout");

        let robot = Uuid::new_v4();
        let d = core.begin_tick(&[fitted_input(robot, 0.0, 0.0, true, 0.2, vec![])]);
        let to_charger = &d.dispatches[0].spec;
        assert_eq!(to_charger.task_type, "navigate");
        assert!(!to_charger.route.is_empty(), "planned");
        assert_eq!(to_charger.layout, layout, "to the charger");
        let nav = d.dispatches[0].task_uuid;
        core.confirm_dispatch(nav, robot);
        let arrived = RobotTaskEvent::TaskCompleted {
            robot_id: robot,
            task_id: nav,
        };
        let d = core.begin_tick(&[fitted_input(robot, 20.0, 0.0, true, 0.2, vec![arrived])]);
        let charge = &d.dispatches[0].spec;
        assert_eq!(charge.task_type, "charge");
        assert_eq!(charge.layout, layout, "the charge, for its contact node");

        let mut core = core_with_world();
        let (graph, zones) = line_world();
        core.install_world(WorldContext::new(graph, zones).on_map("F1"));
        let layout = core.layout_ref();
        let (graph, zones) = world_without_a("M");
        core.reserve_world(parts_of(graph, zones));
        let d = core.begin_tick(&[input(robot, 0.0, 0.0, true)]);
        let park = &d.dispatches[0].spec;
        assert!(!park.route.is_empty(), "planned");
        assert_eq!(park.layout, layout, "to a park node");
    }

    /// A failure report that lands again while its mission is held says nothing
    /// of the run a person resumes: when that run fails without a report, the
    /// payload's place is unknown, not where the old report put it.
    #[test]
    fn a_replayed_failure_while_held_is_not_evidence_after_resume() {
        use probe_fleet_interface::equipment::{PayloadHolder, TransferPhase};
        let old = handshake_report(TransferPhase::After, PayloadHolder::Robot);
        let (mut core, _host) = fail_handover("pick", Some(&old));
        let mission = *core.held().keys().next().expect("held");
        let robot = core.held()[&mission].robot;
        let task = core
            .missions()
            .iter()
            .find(|m| m.id() == mission)
            .and_then(|m| m.dag().tasks().iter().find(|t| t.task_type() == "pick"))
            .expect("the pick")
            .id()
            .as_uuid();

        let mut replay = loader(robot, 0.0);
        replay.task_events.push(RobotTaskEvent::TaskFailed {
            door: None,
            robot_id: robot,
            task_id: task,
            error: "handshake failed".into(),
            handshake: Some(old),
            attempt: 0,
        });
        core.begin_tick(&[replay]);
        core.finish_tick();
        assert!(
            !core.handshake_failures.contains_key(&task),
            "a copy for a failed task is not kept"
        );
        core.resume_held(mission.as_uuid()).expect("resumable");
        let next = core.begin_tick(&[loader(robot, 0.0)]);
        assert!(next.dispatches.iter().any(|d| d.task_uuid == task));
        core.confirm_dispatch(task, robot);
        core.finish_tick();

        let mut failed = loader(robot, 0.0);
        failed.task_events = vec![
            RobotTaskEvent::TaskStarted {
                robot_id: robot,
                task_id: task,
            },
            RobotTaskEvent::TaskFailed {
                door: None,
                robot_id: robot,
                task_id: task,
                error: "device failed".into(),
                handshake: None,
                attempt: 0,
            },
        ];
        core.begin_tick(&[failed]);
        core.finish_tick();

        let hold = &core.held()[&mission];
        assert_eq!(hold.judgement, PayloadJudgement::Unknown);
        assert_eq!(hold.place, PayloadPlace::Unknown);
    }

    /// At equipment that trades no signals the robot's own finding places the
    /// payload, the sensors alone saying nothing: no payload to pick ends the
    /// order with it at the pickup, a drop place found taken holds it aboard, and
    /// a load that disagrees after the transfer holds it unknown. See ADR-085.
    #[test]
    fn a_robots_own_finding_places_the_payload_where_no_signal_says() {
        use probe_fleet_interface::equipment::{HandshakeCause, PayloadHolder, TransferPhase};
        use probe_host_interface::HostHandshakeCause;
        let report = |phase, cause| HandshakeFailure {
            cause: Some(cause),
            ..handshake_report(phase, PayloadHolder::Unknown)
        };

        let absent = report(TransferPhase::Before, HandshakeCause::PayloadAbsent);
        let (core, host) = fail_handover("pick", Some(&absent));
        assert!(core.held().is_empty(), "nothing aboard, nothing held");
        let (state, _, place) = ending_of(&host);
        assert_eq!(state, HostOrderState::Failed);
        assert_eq!(
            place,
            Some(HostPayloadLocation::Origin {
                target: Some("P-SRC".into())
            })
        );
        assert_eq!(
            equipment_failure_of(&host).and_then(|f| f.cause),
            Some(HostHandshakeCause::PayloadAbsent)
        );

        let taken = report(TransferPhase::Before, HandshakeCause::PlaceOccupied);
        let (core, _host) = fail_handover("drop", Some(&taken));
        let hold = core.held().values().next().expect("held");
        assert_eq!(hold.judgement, PayloadJudgement::Present);

        for kind in ["pick", "drop"] {
            let mismatch = HandshakeFailure {
                payload: PayloadHolder::Robot,
                ..report(TransferPhase::After, HandshakeCause::LoadMismatch)
            };
            let (core, _host) = fail_handover(kind, Some(&mismatch));
            let hold = core.held().values().next().expect("held");
            assert_eq!(hold.judgement, PayloadJudgement::Unknown, "{kind}");
            assert_eq!(hold.place, PayloadPlace::Unknown, "{kind}");
        }
    }

    /// A failure while the payload moved, sensors that do not say, or no report
    /// at all leave the payload's place unknown: the order is held for a person.
    #[test]
    fn a_failed_handover_the_sensors_cannot_place_is_held_unknown() {
        use probe_fleet_interface::equipment::{PayloadHolder, TransferPhase};
        let reports = [
            Some(handshake_report(
                TransferPhase::During,
                PayloadHolder::Equipment,
            )),
            Some(handshake_report(
                TransferPhase::During,
                PayloadHolder::Robot,
            )),
            Some(handshake_report(
                TransferPhase::Before,
                PayloadHolder::Unknown,
            )),
            None,
        ];
        for kind in ["pick", "drop"] {
            for report in &reports {
                let (core, _host) = fail_handover(kind, report.as_ref());
                let hold = core.held().values().next().expect("held");
                assert_eq!(
                    hold.judgement,
                    PayloadJudgement::Unknown,
                    "{kind} {report:?}"
                );
                assert_eq!(hold.place, PayloadPlace::Unknown, "{kind} {report:?}");
            }
        }
    }

    /// A payload the robot reads aboard does not resume its failed step by
    /// itself: the step would run again, a pick into the equipment with the load
    /// aboard, so the default site still waits for a person.
    #[test]
    fn a_reported_payload_aboard_still_waits_for_a_person_to_resume() {
        use probe_fleet_interface::equipment::{PayloadHolder, TransferPhase};
        let report = handshake_report(TransferPhase::After, PayloadHolder::Robot);
        let (mut core, _host) = fail_handover("pick", Some(&report));
        let robot = core.held().values().next().expect("held").robot;
        for _ in 0..3 {
            core.begin_tick(&[loader(robot, 0.0)]);
            core.finish_tick();
        }
        assert_eq!(core.held().len(), 1, "still held");
    }

    // ── A cancel the robot refuses until its handshake ends ──────────────

    /// Drive `MES-H` with `robot` (fitted by `fit`) until its `kind` step is
    /// under way, then withdraw it upstream: the mission is held, the step
    /// cancelled, and the robot, refusing the cancel, still reports the step.
    /// Returns the step.
    fn withdrawn_mid_step(
        core: &mut FleetCore,
        host: &crate::host_queue::QueuedHost,
        robot: Uuid,
        fit: fn(Uuid, f64) -> RobotInput,
        kind: &str,
    ) -> Uuid {
        let mut pending: Vec<RobotTaskEvent> = Vec::new();
        for _ in 0..12 {
            let mut tick = fit(robot, 0.0);
            tick.task_events = std::mem::take(&mut pending);
            let decision = core.begin_tick(&[tick]);
            for dispatch in &decision.dispatches {
                core.confirm_dispatch(dispatch.task_uuid, robot);
            }
            core.finish_tick();
            for dispatch in &decision.dispatches {
                let task_id = dispatch.task_uuid;
                let is_step = core
                    .missions()
                    .iter()
                    .flat_map(|m| m.dag().tasks())
                    .any(|t| t.id().as_uuid() == task_id && t.task_type() == kind);
                pending.push(RobotTaskEvent::TaskStarted {
                    robot_id: robot,
                    task_id,
                });
                if !is_step {
                    pending.push(RobotTaskEvent::TaskCompleted {
                        robot_id: robot,
                        task_id,
                    });
                    continue;
                }
                let mut started = fit(robot, 0.0);
                started.task_events = std::mem::take(&mut pending);
                started.reported_task = Some(task_id);
                core.begin_tick(&[started]);
                core.finish_tick();
                host.cancel("MES-H");
                let mut refusing = fit(robot, 0.0);
                refusing.reported_task = Some(task_id);
                core.begin_tick(&[refusing]);
                core.finish_tick();
                assert_eq!(core.held().len(), 1, "held for the {kind}");
                return task_id;
            }
        }
        panic!("the {kind} step was never dispatched");
    }

    /// A pick at `P-SRC` then a drop at `P-DST`, withdrawn while the `kind`
    /// step runs. `(core, host, robot, step)`.
    fn withdrawn_mid(kind: &str) -> (FleetCore, crate::host_queue::QueuedHost, Uuid, Uuid) {
        use probe_host_interface::HostStepKind::{Drop, Pick};
        let mut core = core_with_ports(&[
            labelled_port("P-SRC", "Source"),
            labelled_port("P-DST", "Destination"),
        ]);
        let host = steps_order(&mut core, "MES-H", vec![(Pick, "P-SRC"), (Drop, "P-DST")]);
        let robot = Uuid::new_v4();
        let step = withdrawn_mid_step(&mut core, &host, robot, loader, kind);
        (core, host, robot, step)
    }

    fn ends(core: &mut FleetCore, robot: Uuid, events: Vec<RobotTaskEvent>) {
        let mut tick = loader(robot, 0.0);
        tick.task_events = events;
        core.begin_tick(&[tick]);
        core.finish_tick();
    }

    fn step_state(core: &FleetCore, task: Uuid) -> TaskState {
        core.missions()
            .iter()
            .find_map(|m| m.dag().task(TaskId::from_uuid(task)))
            .map(Task::state)
            .expect("the step")
    }

    /// A drop withdrawn on its way to the destination: the robot takes the
    /// cancel, stops on no task and reports its payload aboard, so the hold
    /// learns where it is and tells the upstream.
    #[test]
    fn a_drop_withdrawn_on_its_way_learns_the_payload_is_aboard() {
        let (mut core, host, robot, drop) = withdrawn_mid("drop");
        let mut stopped = loader(robot, 0.0);
        stopped.task_events = vec![RobotTaskEvent::TaskFailed {
            door: None,
            robot_id: robot,
            task_id: drop,
            error: probe_fleet_interface::CANCELLED.into(),
            handshake: None,
            attempt: 0,
        }];
        stopped.reported_load = Some(true);
        core.begin_tick(&[stopped]);
        core.finish_tick();

        let hold = core.held().values().next().expect("still held");
        assert_eq!(hold.judgement, PayloadJudgement::Present);
        assert_eq!(hold.place, PayloadPlace::OnRobot { robot });
        assert_ne!(
            host.status_of("MES-H").map(|r| r.state),
            Some(HostOrderState::Cancelled),
            "the order stays open while the payload is aboard"
        );
    }

    /// A robot still on its step, or reading empty, changes nothing: the first
    /// may be mid transfer and its ending will say, the second is a person's
    /// to settle.
    #[test]
    fn a_held_robot_on_its_step_or_reading_empty_leaves_the_hold_unknown() {
        for (on_step, load) in [(true, Some(true)), (false, Some(false)), (false, None)] {
            let (mut core, _host, robot, drop) = withdrawn_mid("drop");
            let mut tick = loader(robot, 0.0);
            tick.reported_task = on_step.then_some(drop);
            tick.reported_load = load;
            core.begin_tick(&[tick]);
            core.finish_tick();
            let hold = core.held().values().next().expect("still held");
            assert_eq!(hold.place, PayloadPlace::Unknown, "{on_step} {load:?}");
        }
    }

    /// A pick withdrawn mid-step, sent out again as its next try and withdrawn
    /// again: the hold now stands for that later try. Returns the earlier try's
    /// number and the try now out.
    fn withdrawn_on_a_later_try() -> (FleetCore, Uuid, Uuid, u32, u32) {
        let (mut core, _host, robot, pick) = withdrawn_mid("pick");
        let step = core.find_task_mut(pick).expect("the pick");
        let earlier = step.attempt();
        step.go_again();
        step.assign().unwrap();
        step.dispatch().unwrap();
        step.start().unwrap();
        step.cancel().unwrap();
        let later = step.attempt();
        assert!(later > earlier);
        (core, robot, pick, earlier, later)
    }

    fn failed_before_transfer(robot: Uuid, task: Uuid, attempt: u32) -> RobotTaskEvent {
        use probe_fleet_interface::equipment::{PayloadHolder, TransferPhase};
        RobotTaskEvent::TaskFailed {
            door: None,
            robot_id: robot,
            task_id: task,
            error: probe_fleet_interface::HANDSHAKE.into(),
            handshake: Some(handshake_report(
                TransferPhase::Before,
                PayloadHolder::Equipment,
            )),
            attempt,
        }
    }

    /// A late copy of an earlier try's failure says nothing of the try a hold
    /// stands for now: it cannot close that hold, though it reads as the payload
    /// never having left the equipment.
    #[test]
    fn an_earlier_trys_late_failure_does_not_settle_the_later_hold() {
        let (mut core, robot, pick, earlier, _) = withdrawn_on_a_later_try();
        let before = core.held().clone();
        assert!(!before.is_empty());
        ends(
            &mut core,
            robot,
            vec![failed_before_transfer(robot, pick, earlier)],
        );
        assert_eq!(
            core.held(),
            &before,
            "an earlier try cannot settle the later hold"
        );
    }

    /// The same failure from the try the hold stands for is taken: the payload
    /// never left the equipment, so the hold closes.
    #[test]
    fn the_held_trys_late_failure_still_settles_the_hold() {
        let (mut core, robot, pick, _, later) = withdrawn_on_a_later_try();
        ends(
            &mut core,
            robot,
            vec![failed_before_transfer(robot, pick, later)],
        );
        assert!(core.held().is_empty(), "the payload is on the equipment");
    }

    /// A pick the robot finished after it was told to stop leaves the payload
    /// aboard: the hold stays, now knowing so, and the pick counts as done for
    /// a person who sends the work on.
    #[test]
    fn a_pick_finished_after_the_cancel_holds_the_payload_on_the_robot() {
        let (mut core, host, robot, pick) = withdrawn_mid("pick");
        assert_eq!(
            core.held().values().next().map(|h| h.place.clone()),
            Some(PayloadPlace::Unknown)
        );

        ends(
            &mut core,
            robot,
            vec![RobotTaskEvent::TaskCompleted {
                robot_id: robot,
                task_id: pick,
            }],
        );

        let hold = core.held().values().next().expect("still held");
        assert_eq!(hold.judgement, PayloadJudgement::Present);
        assert_eq!(hold.place, PayloadPlace::OnRobot { robot });
        assert_eq!(step_state(&core, pick), TaskState::Completed);
        assert_ne!(
            host.status_of("MES-H").map(|r| r.state),
            Some(HostOrderState::Cancelled),
            "the order stays open while the payload is aboard"
        );
    }

    /// A drop the robot finished after it was told to stop, as a conduit robot
    /// reports it on its state, put the payload at the destination: the hold
    /// closes and the order ends withdrawn, with the payload there.
    #[test]
    fn a_drop_finished_after_the_cancel_closes_the_hold_at_the_destination() {
        let (mut core, host, robot, drop) = withdrawn_mid("drop");

        let mut done = loader(robot, 0.0);
        done.reported_completed = vec![drop];
        core.begin_tick(&[done]);
        core.finish_tick();

        assert!(core.held().is_empty(), "nothing aboard, nothing held");
        let (state, reason, place) = ending_of(&host);
        assert_eq!(state, HostOrderState::Cancelled);
        assert_eq!(reason, Some(HostEndReason::UpstreamCancel));
        assert_eq!(
            place,
            Some(HostPayloadLocation::Destination {
                target: Some("P-DST".into())
            })
        );
    }

    /// A pick whose handshake failed after the cancel, the payload still on the
    /// equipment, left it at the pickup: the hold closes there.
    #[test]
    fn a_pick_failed_after_the_cancel_with_the_payload_on_the_equipment_closes_at_the_pickup() {
        use probe_fleet_interface::equipment::{PayloadHolder, TransferPhase};
        let (mut core, host, robot, pick) = withdrawn_mid("pick");

        ends(
            &mut core,
            robot,
            vec![RobotTaskEvent::TaskFailed {
                door: None,
                robot_id: robot,
                task_id: pick,
                error: probe_fleet_interface::HANDSHAKE.into(),
                handshake: Some(handshake_report(
                    TransferPhase::Before,
                    PayloadHolder::Equipment,
                )),
                attempt: 0,
            }],
        );

        assert!(core.held().is_empty());
        let (state, reason, place) = ending_of(&host);
        assert_eq!(state, HostOrderState::Cancelled);
        assert_eq!(reason, Some(HostEndReason::UpstreamCancel));
        assert_eq!(
            place,
            Some(HostPayloadLocation::Origin {
                target: Some("P-SRC".into())
            })
        );
    }

    /// A handshake that failed while the payload moved says nothing of where it
    /// is: the hold stays not knowing, for a person.
    #[test]
    fn a_failure_mid_transfer_after_the_cancel_keeps_the_hold_not_knowing() {
        use probe_fleet_interface::equipment::{PayloadHolder, TransferPhase};
        let (mut core, _host, robot, drop) = withdrawn_mid("drop");

        ends(
            &mut core,
            robot,
            vec![RobotTaskEvent::TaskFailed {
                door: None,
                robot_id: robot,
                task_id: drop,
                error: probe_fleet_interface::HANDSHAKE.into(),
                handshake: Some(handshake_report(
                    TransferPhase::During,
                    PayloadHolder::Unknown,
                )),
                attempt: 0,
            }],
        );

        let hold = core.held().values().next().expect("still held");
        assert_eq!(hold.place, PayloadPlace::Unknown);
        assert_eq!(step_state(&core, drop), TaskState::Cancelled);
    }

    /// A robot that took the cancel and stopped, as one that never refuses
    /// does, leaves the hold as it was.
    #[test]
    fn a_robot_that_took_the_cancel_leaves_the_hold_as_it_was() {
        let (mut core, _host, robot, pick) = withdrawn_mid("pick");

        ends(
            &mut core,
            robot,
            vec![RobotTaskEvent::TaskFailed {
                door: None,
                robot_id: robot,
                task_id: pick,
                error: probe_fleet_interface::CANCELLED.into(),
                handshake: None,
                attempt: 0,
            }],
        );

        let hold = core.held().values().next().expect("still held");
        assert_eq!(hold.place, PayloadPlace::Unknown);
        assert_eq!(step_state(&core, pick), TaskState::Cancelled);
    }

    /// A held robot's payload is settled on its hold, not on the robot. A
    /// person settling the hold says the payload is off the robot, and the
    /// ledger hears it with the order.
    #[test]
    fn a_settled_hold_marks_the_robot_empty() {
        let (mut core, _host, robot, _drop) = withdrawn_mid("drop");
        core.take_payload_marks();
        assert_eq!(core.settle_payload(robot, true), Err(PayloadBusy::Held));
        let mission = *core.held().keys().next().expect("held");
        let order = core.order_of_mission(mission.as_uuid()).expect("an order");
        core.settle_held(mission.as_uuid(), &Settlement::ReturnedToOrigin)
            .expect("settled");
        assert_eq!(
            core.take_payload_marks().last(),
            Some(&PayloadMark {
                robot,
                aboard: false,
                order
            })
        );
        assert!(!core.carrying_robots().contains(&robot));
    }

    /// Once a person settled the order, an ending that comes later changes
    /// nothing: the person's word stands.
    #[test]
    fn an_ending_after_a_person_settled_changes_nothing() {
        let (mut core, host, robot, drop) = withdrawn_mid("drop");
        let mission = *core.held().keys().next().expect("held");
        core.settle_held(mission.as_uuid(), &Settlement::ReturnedToOrigin)
            .expect("settled");
        let settled = ending_of(&host);

        ends(
            &mut core,
            robot,
            vec![RobotTaskEvent::TaskCompleted {
                robot_id: robot,
                task_id: drop,
            }],
        );

        assert_eq!(ending_of(&host), settled);
        assert_eq!(step_state(&core, drop), TaskState::Cancelled);
    }

    /// A robot running its handshake to the end is not for a person while the
    /// port's protocol may still be running: here two stages of 30 s and 240 s,
    /// three passes, and a minute of docking. Past that it is.
    #[test]
    fn a_robot_finishing_its_handshake_is_for_a_person_only_past_the_protocols_time() {
        use probe_host_interface::HostStepKind::Pick;
        let mut core = core_at_port(equipment_port(ProtocolExecutor::Robot), vec![pinned("p-1")]);
        let host = steps_order(&mut core, "MES-H", vec![(Pick, "P-RACK")]);
        let robot = Uuid::new_v4();
        let pick = withdrawn_mid_step(&mut core, &host, robot, rf_loader, "pick");

        let grace_ms = (30 + 240) * 3 * 1000 + HANDSHAKE_STOP_MARGIN_MS;
        assert_eq!(core.stop_grace_ms(robot, pick), grace_ms);
        let mut on_it = rf_loader(robot, 0.0);
        on_it.reported_task = Some(pick);
        for _ in 0..(ENDED_TASK_GRACE_MS / DEFAULT_TICK_DT_MS + 2) {
            core.begin_tick(std::slice::from_ref(&on_it));
            core.finish_tick();
        }
        assert_eq!(task_mismatch(&core, robot), None, "past the plain grace");
        for _ in 0..(grace_ms / DEFAULT_TICK_DT_MS) {
            core.begin_tick(std::slice::from_ref(&on_it));
            core.finish_tick();
        }
        assert_eq!(task_mismatch(&core, robot).as_deref(), Some("ended_kept"));
    }

    /// A port whose protocol the fleet cannot read gets the long default; a
    /// task that is not a held handover keeps the plain grace.
    #[test]
    fn a_stop_grace_without_a_protocol_is_the_long_default() {
        let (core, _host, robot, pick) = withdrawn_mid("pick");
        assert_eq!(core.stop_grace_ms(robot, pick), HANDSHAKE_STOP_FALLBACK_MS);
        assert_eq!(
            core.stop_grace_ms(Uuid::new_v4(), pick),
            ENDED_TASK_GRACE_MS,
            "another robot"
        );
        assert_eq!(
            core.stop_grace_ms(robot, Uuid::new_v4()),
            ENDED_TASK_GRACE_MS
        );
    }

    // ── A robot that does not hold still as traffic holds it (ADR-088 D5) ──

    /// A robot traffic holds that reports it is not holding still is paused
    /// again: once it has reported so for a second, then once a second, not
    /// every tick, and no more once it holds still.
    #[test]
    fn a_robot_traffic_holds_that_does_not_hold_still_is_paused_again() {
        let mut core = core_with_world();
        let robot = Uuid::new_v4();
        core.paused.insert(robot);
        let moving = input(robot, 0.0, 0.0, false);
        let per_second = HOLD_RESEND_EVERY_MS / DEFAULT_TICK_DT_MS;
        let mut pauses = Vec::new();
        for tick in 0..=(2 * per_second) {
            let decision = core.begin_tick(std::slice::from_ref(&moving));
            core.finish_tick();
            if sent_to(&decision, robot, &Interrupt::Pause) {
                pauses.push(tick);
            }
        }
        assert_eq!(
            pauses,
            vec![per_second, 2 * per_second],
            "a second after it disagrees, then once a second"
        );

        let mut holding = moving;
        holding.paused = true;
        for _ in 0..=(2 * HOLD_RESEND_EVERY_MS / DEFAULT_TICK_DT_MS) {
            let decision = core.begin_tick(std::slice::from_ref(&holding));
            core.finish_tick();
            assert!(!sent_to(&decision, robot, &Interrupt::Pause));
        }
    }

    /// A robot traffic let go that still holds still is resumed again, at the
    /// same pace.
    #[test]
    fn a_robot_traffic_let_go_that_still_holds_still_is_resumed_again() {
        let mut core = core_with_world();
        let robot = Uuid::new_v4();
        let mut holding = input(robot, 0.0, 0.0, false);
        holding.paused = true;
        let per_second = HOLD_RESEND_EVERY_MS / DEFAULT_TICK_DT_MS;
        let mut resumes = Vec::new();
        for tick in 0..=(2 * per_second) {
            let decision = core.begin_tick(std::slice::from_ref(&holding));
            core.finish_tick();
            if sent_to(&decision, robot, &Interrupt::Resume) {
                resumes.push(tick);
            }
            assert!(!sent_to(&decision, robot, &Interrupt::Pause));
        }
        assert_eq!(resumes, vec![per_second, 2 * per_second]);
    }

    /// A silent robot cannot hear the hold, and a robot that holds still as
    /// traffic holds it is sent nothing.
    #[test]
    fn a_silent_or_agreeing_robot_is_sent_nothing_again() {
        let mut core = core_with_world();
        let held = Uuid::new_v4();
        let free = Uuid::new_v4();
        core.paused.insert(held);
        let mut silent = input(held, 0.0, 0.0, false);
        silent.silent = true;
        let driving = input(free, 0.0, 0.0, false);
        for _ in 0..=(2 * HOLD_RESEND_EVERY_MS / DEFAULT_TICK_DT_MS) {
            let decision = core.begin_tick(&[silent.clone(), driving.clone()]);
            core.finish_tick();
            for robot in [held, free] {
                assert!(!sent_to(&decision, robot, &Interrupt::Pause));
                assert!(!sent_to(&decision, robot, &Interrupt::Resume));
            }
        }
    }

    /// `robot` announced on `contract` with `fitted` attachments, having taken
    /// the handover of its boot.
    fn handed_over(robot: RobotInput, contract: u32, fitted: &[&str]) -> RobotInput {
        let mut robot = announcing(on_boot(robot, "b1", Some("b1")), "b1");
        let announce = robot.handover.announce.as_mut().expect("announced");
        announce.contract_version = contract;
        announce.capabilities = fitted.iter().map(|c| (*c).to_owned()).collect();
        robot
    }

    fn standing<'a>(core: &'a FleetCore, alarm_code: &str, robot: Uuid) -> Option<&'a Alarm> {
        core.active_alarms()
            .find(|a| a.code.as_str() == alarm_code && a.source == robot.to_string())
    }

    /// A robot on a contract the fleet does not take is given no work, its
    /// handover says why and an alarm stands; the work goes to a robot that
    /// qualifies. Once it announces a contract the fleet takes, the alarm clears.
    #[test]
    fn a_robot_on_an_unsupported_contract_is_given_no_work() {
        use probe_fleet_interface::CONTRACT_VERSION;
        let mut core = core_with_world();
        let (mission, task) = nav_mission_to("M");
        core.submit_mission(mission).unwrap();
        let newer = Uuid::new_v4();
        let current = Uuid::new_v4();
        let robots = [
            handed_over(
                input(newer, 0.0, 0.0, true),
                probe_fleet_interface::ACCEPTED_CONTRACTS.end() + 1,
                &[],
            ),
            handed_over(input(current, 5.0, 0.0, true), CONTRACT_VERSION, &[]),
        ];
        let decision = core.begin_tick(&robots);
        core.finish_tick();
        assert_eq!(decision.dispatches.len(), 1);
        assert_eq!(decision.dispatches[0].robot_id, current);
        assert_eq!(decision.dispatches[0].task_uuid, task);
        let init = |robot| decision.inits.iter().find(|i| i.robot_id == robot).unwrap();
        assert_eq!(
            init(newer).not_ready,
            [crate::readiness::CONTRACT_UNSUPPORTED]
        );
        assert!(init(current).not_ready.is_empty());
        let alarm = standing(&core, CONTRACT_UNSUPPORTED_CODE, newer).expect("raised");
        assert_eq!(alarm.grade, AlarmGrade::Warning);
        assert_eq!(
            alarm.params["contract"],
            (probe_fleet_interface::ACCEPTED_CONTRACTS.end() + 1).to_string()
        );
        assert!(standing(&core, CONTRACT_UNSUPPORTED_CODE, current).is_none());

        let updated = handed_over(input(newer, 0.0, 0.0, true), CONTRACT_VERSION, &[]);
        core.begin_tick(&[updated]);
        assert!(standing(&core, CONTRACT_UNSUPPORTED_CODE, newer).is_none());
    }

    /// A robot that has switched on another layout than the fleet's, or none,
    /// is given no work, as it would refuse a dispatch planned on the fleet's;
    /// once it switches the fleet's on, the work goes out.
    #[test]
    fn a_robot_on_another_layout_is_given_no_work_until_it_switches() {
        use probe_fleet_interface::{CONTRACT_VERSION, LAYOUT_MISMATCH, LayoutRef, LayoutSlot};
        let mut core = core_with_world();
        let (graph, zones) = line_world();
        core.install_world(WorldContext::new(graph, zones).on_map("F1"));
        let layout = core.layout().expect("the world has a layout").clone();
        let (mission, task) = nav_mission_to("M");
        core.submit_mission(mission).unwrap();
        let robot = Uuid::new_v4();
        let on = |hash: Option<&str>| {
            let mut r = handed_over(input(robot, 0.0, 0.0, true), CONTRACT_VERSION, &[]);
            r.handover.report.layout_active = Some(LayoutSlot {
                layout: hash.map(|hash| LayoutRef {
                    map: layout.map.clone(),
                    hash: hash.into(),
                }),
            });
            r
        };
        for active in [Some("an-older-hash"), None] {
            let decision = core.begin_tick(&[on(active)]);
            core.finish_tick();
            assert!(decision.dispatches.is_empty(), "{active:?}");
            if let Some(init) = decision.inits.first() {
                assert_eq!(init.not_ready, [LAYOUT_MISMATCH]);
            }
        }
        let decision = core.begin_tick(&[on(Some(&layout.hash))]);
        assert_eq!(decision.dispatches.len(), 1);
        assert_eq!(decision.dispatches[0].task_uuid, task);
    }

    /// `robot` whose frame heard at `heard` carries a clock `skew` ms off.
    fn clocked(robot: Uuid, heard: i64, skew: i64) -> RobotInput {
        let mut r = handed_over(
            input(robot, 0.0, 0.0, true),
            probe_fleet_interface::CONTRACT_VERSION,
            &[],
        );
        r.handover.heard_wall_ms = Some(heard);
        r.handover.report.wall_clock_ms = Some(heard + skew);
        r
    }

    /// A clock past the error tolerance is reported once a second frame agrees,
    /// at the level both reach, and clears with a frame inside the tolerance.
    /// It does not hold the robot back at once: a frame held up on its way reads
    /// as that far off, and Solution resyncs a host that is.
    #[test]
    fn a_robot_whose_clock_is_off_is_reported_and_keeps_taking_work_at_first() {
        let mut core = core_with_world();
        let (mission, task) = nav_mission_to("M");
        core.submit_mission(mission).unwrap();
        let robot = Uuid::new_v4();

        let first = core.begin_tick(&[clocked(robot, 10_000, 6_000)]);
        core.finish_tick();
        assert_eq!(first.dispatches.len(), 1, "not yet held back");
        assert_eq!(first.dispatches[0].task_uuid, task);
        assert!(
            standing(&core, CLOCK_OFF_CODE, robot).is_none(),
            "one frame"
        );

        core.begin_tick(&[clocked(robot, 11_000, 6_000)]);
        core.finish_tick();
        let alarm = standing(&core, CLOCK_OFF_CODE, robot).expect("two frames");
        assert_eq!(alarm.grade, AlarmGrade::Warning);
        assert_eq!(alarm.params["variant"], "error");
        assert_eq!(alarm.params["offset_ms"], "6000");

        core.begin_tick(&[clocked(robot, 12_000, -2_000)]);
        core.finish_tick();
        let alarm = standing(&core, CLOCK_OFF_CODE, robot).expect("still off");
        assert_eq!(alarm.grade, AlarmGrade::Caution);
        assert_eq!(alarm.params["variant"], "warn");

        core.begin_tick(&[clocked(robot, 13_000, 0)]);
        assert!(standing(&core, CLOCK_OFF_CODE, robot).is_none());
    }

    /// A clock past the error tolerance for the whole hold, which Solution's
    /// resync did not set right, holds the robot back from new work until a
    /// frame inside the tolerance comes.
    #[test]
    fn a_clock_off_past_the_hold_takes_no_new_work() {
        let mut core = core_with_world();
        let robot = Uuid::new_v4();
        let ticks = crate::readiness::CLOCK_ERROR_HOLDS_AFTER_MS / DEFAULT_TICK_DT_MS + 1;
        let mut heard = 10_000;
        for _ in 0..ticks {
            heard += 200;
            core.begin_tick(&[clocked(robot, heard, 6_000)]);
            core.finish_tick();
        }
        let (mission, task) = nav_mission_to("M");
        core.submit_mission(mission).unwrap();
        heard += 200;
        let held = core.begin_tick(&[clocked(robot, heard, 6_000)]);
        core.finish_tick();
        assert!(held.dispatches.is_empty(), "off past the hold");

        heard += 200;
        let set_right = core.begin_tick(&[clocked(robot, heard, 0)]);
        core.finish_tick();
        assert_eq!(set_right.dispatches.len(), 1, "inside the tolerance");
        assert_eq!(set_right.dispatches[0].task_uuid, task);
    }

    /// One frame that waited on its way raises nothing: the next one, on time,
    /// says the clock is right.
    #[test]
    fn one_late_frame_raises_no_clock_alarm() {
        let mut core = core_with_world();
        let robot = Uuid::new_v4();
        core.begin_tick(&[clocked(robot, 10_000, -1_500)]);
        core.finish_tick();
        core.begin_tick(&[clocked(robot, 11_000, 20)]);
        core.finish_tick();
        assert!(standing(&core, CLOCK_OFF_CODE, robot).is_none());
        core.begin_tick(&[clocked(robot, 12_000, -1_500)]);
        core.finish_tick();
        assert!(
            standing(&core, CLOCK_OFF_CODE, robot).is_none(),
            "a late frame after one on time"
        );
    }

    /// A robot keeping local time at another offset than the fleet host is
    /// reported and still given work.
    #[test]
    fn another_local_offset_is_reported_and_holds_nothing_back() {
        let mut core = core_with_world();
        let (mission, _) = nav_mission_to("M");
        core.submit_mission(mission).unwrap();
        let robot = Uuid::new_v4();
        let mut r = clocked(robot, 10_000, 0);
        r.handover.report.utc_offset_s = Some(3_600);
        r.handover.heard_utc_offset_s = Some(32_400);
        let decision = core.begin_tick(&[r]);
        assert_eq!(decision.dispatches.len(), 1);
        let alarm = standing(&core, UTC_OFFSET_MISMATCH_CODE, robot).expect("raised");
        assert_eq!(alarm.grade, AlarmGrade::Caution);
        assert_eq!(alarm.params["robot"], "+01:00");
        assert_eq!(alarm.params["fleet"], "+09:00");
    }

    /// A PIO module on the roster that the robot does not announce keeps the
    /// work that needs it away from the robot, under an alarm; fitted, the work
    /// goes out and the alarm clears.
    #[test]
    fn a_fitted_capability_the_robot_lacks_keeps_the_work_that_needs_it_away() {
        use probe_fleet_interface::CONTRACT_VERSION;
        use probe_host_interface::HostStepKind::Pick;
        let mut core = core_at_port(equipment_port(ProtocolExecutor::Robot), vec![pinned("p-1")]);
        steps_order(&mut core, "MES-FIT", vec![(Pick, "P-RACK")]);
        let robot = Uuid::new_v4();
        let unfitted = handed_over(
            rf_loader(robot, 0.0),
            CONTRACT_VERSION,
            &[capability::LOAD_HANDLING],
        );
        let decision = core.begin_tick(&[unfitted]);
        core.finish_tick();
        assert!(decision.dispatches.is_empty());
        let alarm = standing(&core, CAPABILITY_MISSING_CODE, robot).expect("raised");
        assert_eq!(alarm.params["capabilities"], capability::PIO_RF);

        let fitted = handed_over(
            rf_loader(robot, 0.0),
            CONTRACT_VERSION,
            &[capability::LOAD_HANDLING, capability::PIO_RF],
        );
        let decision = core.begin_tick(&[fitted]);
        assert_eq!(decision.dispatches.len(), 1);
        assert!(standing(&core, CAPABILITY_MISSING_CODE, robot).is_none());
    }

    /// The line world with a dock off `B`: contact node `D` 1.5 m on, driven
    /// into forwards and backed out of, and an equipment port there.
    fn core_at_dock() -> FleetCore {
        let mut port = labelled_port("P-DOCK", "Dock");
        port.equip_id = Some("EQ-1".to_owned());
        core_at_dock_with(port, Vec::new(), 0.0)
    }

    /// [`core_at_dock`] with `port` at the contact node `D`, carrying `protocols`,
    /// the robot keeping `posture` (rad off the direction of travel) on the way in
    /// and leaving with the heading it came in with.
    fn core_at_dock_with(
        mut port: probe_world::Port,
        protocols: Vec<PinnedProtocol>,
        posture: f64,
    ) -> FleetCore {
        let mut core = core_with_world();
        let (graph, zones) = line_world();
        let mut nodes: Vec<RouteNode> = graph.nodes().cloned().collect();
        let mut contact = node("D", 21.5, 0.0);
        contact.constraints = vec![
            probe_world::node_constraint::DOCK.to_owned(),
            probe_world::node_constraint::NO_ROTATION.to_owned(),
        ];
        nodes.push(contact);
        let mut links = graph.links().to_vec();
        let precise = |orientation| probe_world::LinkDrive {
            orientation,
            precise: true,
            ..probe_world::LinkDrive::default()
        };
        let mut into = link("BD", "B", "D");
        into.drive = Some(precise(posture));
        let mut back = link("BD~r", "D", "B");
        back.drive = Some(precise(posture - std::f64::consts::PI));
        links.extend([into, back]);
        port.node_id = "D".to_owned();
        let graph = RouteGraph::from_nodes_and_links(nodes, &links);
        core.set_planner(Box::new(AstarRouter::new(graph.clone())));
        core.install_world(
            WorldContext::with_ports(graph, zones, &[port]).with_protocols(protocols),
        );
        core
    }

    /// A robot fitted for a charger it works itself is still not sent to one whose
    /// dock its model cannot drive, and the alarm says it is the dock, not the
    /// fitting. Where its charge contacts sit is the robot's own business: a robot
    /// whose transfer face points away from the dock is sent like any other.
    #[test]
    fn a_charger_in_a_dock_the_robot_cannot_drive_is_passed_over() {
        use probe_fleet_interface::{AnnouncedDrive, CONTRACT_VERSION, Kinematics};
        let charging = |robot: Uuid, kinematics: Kinematics, sides: &[i32]| {
            let mut input = handed_over(
                fitted_input(robot, 0.0, 0.0, true, 0.2, vec![]),
                CONTRACT_VERSION,
                &[capability::PIO_RF, capability::CHARGE_CONTACTOR],
            );
            input.handover.announce.as_mut().expect("announced").drive = Some(AnnouncedDrive {
                follows_curves: false,
                joins_links: false,
                kinematics,
                transfer_sides_mrad: sides.to_vec(),
                depart_mrad: 87,
            });
            input
        };
        let core_at_docked_charger = |posture: f64| {
            core_at_dock_with(
                equipment_port(ProtocolExecutor::Robot),
                vec![pinned("p-1")],
                posture,
            )
            .with_charger(Box::new(StubCharger::new("EQ-1", (21.5, 0.0), 7_000.0)))
            .with_energy_policy(0.3, 0.9)
        };
        let sideways = std::f64::consts::FRAC_PI_2;

        let mut core = core_at_docked_charger(sideways);
        let robot = Uuid::new_v4();
        let d = core.begin_tick(&[charging(robot, Kinematics::Differential, &[])]);
        assert!(d.dispatches.is_empty(), "{:?}", d.dispatches);
        assert_eq!(dock_status(&core), ChargerStatus::Available);
        let alarm = standing(&core, CHARGE_HELD_UNFIT_CODE, robot).expect("raised");
        assert_eq!(alarm.params["variant"], "dock");

        for (posture, kinematics, sides) in [
            (sideways, Kinematics::Mecanum, &[][..]),
            (0.0, Kinematics::Differential, &[3142][..]),
        ] {
            let mut core = core_at_docked_charger(posture);
            let robot = Uuid::new_v4();
            let d = core.begin_tick(&[charging(robot, kinematics, sides)]);
            assert_eq!(d.dispatches.len(), 1, "{kinematics:?} {sides:?}");
            assert_eq!(dock_status(&core), ChargerStatus::Reserved);
            assert!(standing(&core, CHARGE_HELD_UNFIT_CODE, robot).is_none());
        }
    }

    /// A robot low on charge at the contact node of a charger it works over its
    /// own PIO charges there: the charge carries the port's step and no drive goes
    /// out, so the robot runs the protocol from the start without docking again.
    /// See ADR-095 and ADR-094 D12-a.
    #[test]
    fn a_robot_low_in_a_charger_dock_charges_there_over_its_pio() {
        let mut core = core_at_dock_with(
            equipment_port(ProtocolExecutor::Robot),
            vec![pinned("p-1")],
            0.0,
        )
        .with_charger(Box::new(StubCharger::new("EQ-1", (21.5, 0.0), 7_000.0)))
        .with_energy_policy(0.3, 0.9);
        let robot = Uuid::new_v4();
        let input = handed_over(
            fitted_input(robot, 21.5, 0.0, true, 0.2, vec![]),
            probe_fleet_interface::CONTRACT_VERSION,
            &[capability::PIO_RF, capability::CHARGE_CONTACTOR],
        );
        let d = core.begin_tick(&[input]);
        assert_eq!(d.dispatches.len(), 1, "{:?}", d.dispatches);
        let charge = &d.dispatches[0].spec;
        assert_eq!(charge.task_type, "charge");
        assert!(charge.equipment.is_some(), "the port's step rides along");
    }

    /// A differential loader that announced its transfer faces at `sides`
    /// (mrad).
    fn docking_loader(robot: Uuid, x: f64, sides: &[i32]) -> RobotInput {
        use probe_fleet_interface::{AnnouncedDrive, CONTRACT_VERSION, Kinematics};
        let mut robot = handed_over(
            loader(robot, x),
            CONTRACT_VERSION,
            &[capability::LOAD_HANDLING],
        );
        robot.handover.announce.as_mut().expect("announced").drive = Some(AnnouncedDrive {
            follows_curves: false,
            joins_links: false,
            kinematics: Kinematics::Differential,
            transfer_sides_mrad: sides.to_vec(),
            depart_mrad: 87,
        });
        robot
    }

    /// An order into a dock no robot's model can drive is refused as having no
    /// capable robot; a robot that does not say how it drives is not judged.
    #[test]
    fn an_order_into_a_dock_no_robot_can_drive_is_refused() {
        use probe_host_interface::HostStepKind::Pick;
        let mut core = core_at_dock();
        let host = steps_order(&mut core, "MES-REAR", vec![(Pick, "P-DOCK")]);
        core.begin_tick(&[docking_loader(Uuid::new_v4(), 0.0, &[3142])]);
        assert_eq!(
            refusal(&host, "MES-REAR"),
            HostRejectionReason::NoCapableRobot
        );

        let mut core = core_at_dock();
        let host = steps_order(&mut core, "MES-FRONT", vec![(Pick, "P-DOCK")]);
        core.begin_tick(&[docking_loader(Uuid::new_v4(), 0.0, &[])]);
        assert!(
            host.status_of("MES-FRONT")
                .is_some_and(|r| r.state != HostOrderState::Rejected)
        );

        let mut core = core_at_dock();
        let host = steps_order(&mut core, "MES-SILENT", vec![(Pick, "P-DOCK")]);
        core.begin_tick(&[loader(Uuid::new_v4(), 0.0)]);
        assert!(
            host.status_of("MES-SILENT")
                .is_some_and(|r| r.state != HostOrderState::Rejected)
        );
    }

    /// Work into a dock goes to a robot whose model can drive it, passing over a
    /// nearer one that cannot.
    #[test]
    fn work_into_a_dock_passes_over_a_robot_that_cannot_drive_it() {
        use probe_host_interface::HostStepKind::Pick;
        let mut core = core_at_dock();
        steps_order(&mut core, "MES-DOCK", vec![(Pick, "P-DOCK")]);
        let (rear, front) = (Uuid::new_v4(), Uuid::new_v4());
        let robots = [
            docking_loader(rear, 19.0, &[3142]),
            docking_loader(front, 0.0, &[]),
        ];
        let mut decision = core.begin_tick(&robots);
        for _ in 0..3 {
            if !decision.dispatches.is_empty() {
                break;
            }
            core.finish_tick();
            decision = core.begin_tick(&robots);
        }
        assert!(!decision.dispatches.is_empty(), "the work went out");
        assert!(decision.dispatches.iter().all(|d| d.robot_id == front));
    }

    /// Payload facts: `pallet` (500 kg) and `roll` declared, robot `R-ROLL`
    /// taking rolls only and `R-ANY` any payload.
    fn payload_facts() -> crate::payload_fit::PayloadFacts {
        use crate::payload_fit::{Carrier, PayloadFacts};
        PayloadFacts {
            declared: Some(BTreeMap::from([
                ("pallet".to_owned(), Some(500.0)),
                ("roll".to_owned(), Some(800.0)),
            ])),
            carriers: HashMap::from([
                (
                    "R-ROLL".to_owned(),
                    Carrier {
                        accepts: Some(BTreeSet::from(["roll".to_owned()])),
                        max_payload_kg: Some(1500.0),
                    },
                ),
                ("R-ANY".to_owned(), Carrier::default()),
            ]),
        }
    }

    /// A robot at `x` known by `serial`.
    fn named(serial: &str, x: f64) -> RobotInput {
        RobotInput {
            serial_number: Some(serial.to_owned()),
            ..input(Uuid::new_v4(), x, 0.0, true)
        }
    }

    /// A transport naming a type the solution does not declare is refused; with
    /// no declaration sent, payload types are not judged and it is taken.
    #[test]
    fn a_transport_of_an_undeclared_payload_type_is_refused() {
        let mut core = core_with_world();
        core.set_payload_facts(payload_facts());
        let host = with_upstream(&mut core, "MES-DRUM");
        host.submit(probe_host_interface::HostOrder::new(
            "MES-DRUM2",
            "M",
            "B",
            "drum",
        ));
        core.begin_tick(&[named("R-ANY", 0.0)]);
        assert_eq!(
            refusal(&host, "MES-DRUM2"),
            HostRejectionReason::UnknownPayloadType
        );

        let mut core = core_with_world();
        let host = with_upstream(&mut core, "MES-UNJUDGED");
        core.begin_tick(&[named("R-ROLL", 0.0)]);
        assert!(
            host.status_of("MES-UNJUDGED")
                .is_some_and(|r| r.state != HostOrderState::Rejected)
        );
    }

    /// A transport is taken only when a robot carries its payload, and its work
    /// goes to that robot, passing over a nearer one whose slot does not take it.
    #[test]
    fn a_transport_goes_only_to_a_robot_that_carries_its_payload() {
        let mut core = core_with_world();
        core.set_payload_facts(payload_facts());
        let host = with_upstream(&mut core, "MES-PALLET");
        core.begin_tick(&[named("R-ROLL", 0.0)]);
        assert_eq!(
            refusal(&host, "MES-PALLET"),
            HostRejectionReason::NoCapableRobot
        );

        let mut core = core_with_world();
        core.set_payload_facts(payload_facts());
        let _host = with_upstream(&mut core, "MES-PALLET");
        let (near, far) = (named("R-ROLL", 0.0), named("R-ANY", 19.0));
        let carrier = far.robot_id;
        let robots = [near, far];
        let mut decision = core.begin_tick(&robots);
        for _ in 0..3 {
            if !decision.dispatches.is_empty() {
                break;
            }
            core.finish_tick();
            decision = core.begin_tick(&robots);
        }
        assert!(!decision.dispatches.is_empty(), "the work went out");
        assert!(decision.dispatches.iter().all(|d| d.robot_id == carrier));
    }

    /// A move straight into a dock, by its port or its contact node, as the
    /// order's destination or as a step, is refused: it would put the robot in
    /// the dock with no handshake. A move to the dock's entry node is taken.
    #[test]
    fn a_move_into_a_dock_is_refused() {
        use probe_host_interface::{HostOrder, HostOrderStep, HostStepKind};
        let submit = |core: &mut FleetCore, order: HostOrder| {
            let host = crate::host_queue::QueuedHost::new("order-sim", HostSystem::Simulator);
            core.set_host(Box::new(host.clone()));
            host.submit(order);
            host
        };
        let mut stepped = HostOrder::new("MES-STEP", "M", "B", "pallet");
        stepped.steps = vec![HostOrderStep::new(HostStepKind::Move, "P-DOCK")];
        for order in [
            HostOrder::moving("MES-PORT", "P-DOCK"),
            HostOrder::moving("MES-NODE", "D"),
            stepped,
        ] {
            let id = order.external_id.clone();
            let mut core = core_at_dock();
            let host = submit(&mut core, order);
            core.begin_tick(&[loader(Uuid::new_v4(), 0.0)]);
            assert_eq!(
                refusal(&host, &id),
                HostRejectionReason::MoveIntoDock,
                "{id}"
            );
        }

        let mut core = core_at_dock();
        let host = submit(&mut core, HostOrder::moving("MES-ENTRY", "B"));
        core.begin_tick(&[loader(Uuid::new_v4(), 0.0)]);
        assert!(
            host.status_of("MES-ENTRY")
                .is_some_and(|r| r.state != HostOrderState::Rejected)
        );
    }

    /// A work instruction at a dock's port, with no pick or drop at that stand, is
    /// done at the entry node: nothing there calls for the robot inside the dock.
    #[test]
    fn a_work_instruction_at_a_dock_port_is_done_at_the_entry_node() {
        use probe_host_interface::HostStepKind::WorkInstruction;
        let mut core = core_at_dock();
        steps_order(&mut core, "MES-WI-DOCK", vec![(WorkInstruction, "P-DOCK")]);
        let mut robot = loader(Uuid::new_v4(), 0.0);
        robot
            .capabilities
            .add(capability::WORK_INSTRUCTION_EXECUTION);
        core.begin_tick(&[robot]);

        let drive = task_spec(&core, 0);
        assert_eq!(drive.target.as_ref().map(TaskBinding::place), Some("B"));
        assert!(drive.equipment.is_none());
    }

    /// A robot whose model cannot work a dock still takes a work instruction at
    /// its port, done at the entry node: only a pick or a drop goes into a dock,
    /// so only those ask the robot to drive it, at intake and at allocation.
    #[test]
    fn a_work_instruction_at_a_dock_asks_nothing_of_how_the_robot_docks() {
        use probe_host_interface::HostStepKind::{Pick, WorkInstruction};
        let rear = |robot: Uuid| {
            let mut input = docking_loader(robot, 0.0, &[3142]);
            input
                .capabilities
                .add(capability::WORK_INSTRUCTION_EXECUTION);
            input
        };

        let mut core = core_at_dock();
        let host = steps_order(&mut core, "MES-WI-REAR", vec![(WorkInstruction, "P-DOCK")]);
        let robot = Uuid::new_v4();
        let decision = core.begin_tick(&[rear(robot)]);
        assert!(
            host.status_of("MES-WI-REAR")
                .is_some_and(|r| r.state != HostOrderState::Rejected),
            "taken"
        );
        let drive = decision
            .dispatches
            .iter()
            .find(|d| d.robot_id == robot)
            .expect("given to the robot");
        assert_eq!(
            drive.spec.target.as_ref().map(TaskBinding::place),
            Some("B")
        );

        // A pick at the same port still drives into the dock and is refused.
        let mut core = core_at_dock();
        let host = steps_order(&mut core, "MES-PICK-REAR", vec![(Pick, "P-DOCK")]);
        core.begin_tick(&[rear(Uuid::new_v4())]);
        assert_eq!(
            refusal(&host, "MES-PICK-REAR"),
            HostRejectionReason::NoCapableRobot
        );
    }

    /// The drive to a dock's entry node for work done outside it keeps its route
    /// on the task, so a restart takes back the route the robot was sent rather
    /// than one into the dock.
    #[test]
    fn a_drive_sent_to_the_entry_node_keeps_its_route() {
        use probe_host_interface::HostStepKind::WorkInstruction;
        let mut core = core_at_dock();
        steps_order(&mut core, "MES-WI-ROUTE", vec![(WorkInstruction, "P-DOCK")]);
        let mut robot = loader(Uuid::new_v4(), 0.0);
        robot
            .capabilities
            .add(capability::WORK_INSTRUCTION_EXECUTION);
        let decision = core.begin_tick(std::slice::from_ref(&robot));
        let drive = decision
            .dispatches
            .iter()
            .find(|d| d.robot_id == robot.robot_id)
            .expect("dispatched");
        core.confirm_dispatch(drive.task_uuid, robot.robot_id);

        let task = core
            .find_task_mut(drive.task_uuid)
            .expect("the drive's task");
        assert_eq!(task.route().last().map(String::as_str), Some("B"));
    }

    /// An order that names a robot is judged by that robot alone: naming a
    /// rear-faced robot for a dock driven into forwards is refused, though a
    /// front-faced one stands by, and nothing goes out; naming the front-faced
    /// one goes out to it.
    #[test]
    fn an_order_naming_a_robot_is_judged_by_that_robot_alone() {
        use probe_host_interface::HostStepKind::Pick;
        let named = |core: &mut FleetCore, external_id: &str, serial: &str| {
            let host = crate::host_queue::QueuedHost::new("order-sim", HostSystem::Simulator);
            core.set_host(Box::new(host.clone()));
            let mut order = probe_host_interface::HostOrder::new(external_id, "M", "B", "pallet");
            order.steps = vec![probe_host_interface::HostOrderStep::new(Pick, "P-DOCK")];
            order.robot = Some(serial.to_owned());
            host.submit(order);
            host
        };
        let (rear, front) = (Uuid::new_v4(), Uuid::new_v4());
        let robots = [
            with_serial(docking_loader(rear, 19.0, &[3142]), "AMR-REAR"),
            with_serial(docking_loader(front, 0.0, &[]), "AMR-FRONT"),
        ];

        let mut core = core_at_dock();
        let host = named(&mut core, "MES-PIN-REAR", "AMR-REAR");
        let decision = core.begin_tick(&robots);
        assert_eq!(
            refusal(&host, "MES-PIN-REAR"),
            HostRejectionReason::NoCapableRobot
        );
        assert!(decision.dispatches.is_empty());

        let mut core = core_at_dock();
        let host = named(&mut core, "MES-PIN-FRONT", "AMR-FRONT");
        let decision = core.begin_tick(&robots);
        assert!(
            host.status_of("MES-PIN-FRONT")
                .is_some_and(|r| r.state != HostOrderState::Rejected)
        );
        assert!(decision.dispatches.iter().all(|d| d.robot_id == front));
    }

    /// `+09:00` for nine hours east, `-03:30` for three and a half west.
    #[test]
    fn utc_offsets_read_as_a_person_writes_them() {
        assert_eq!(utc_offset_text(32_400), "+09:00");
        assert_eq!(utc_offset_text(-12_600), "-03:30");
        assert_eq!(utc_offset_text(0), "+00:00");
    }

    /// A copy of the failure that ended a robot's earlier task, landing while the
    /// robot drives another, leaves the work under way, its route and its traffic
    /// state as they are.
    #[test]
    fn a_late_copy_of_an_ended_tasks_failure_leaves_the_next_task_alone() {
        let mut core = core_with_world();
        let robot = Uuid::new_v4();
        let idle = input(robot, 0.0, 0.0, true);
        let failed = |task| RobotTaskEvent::TaskFailed {
            door: None,
            robot_id: robot,
            task_id: task,
            error: "navigation_failed".into(),
            handshake: None,
            attempt: 0,
        };
        let (first, t1) = nav_mission_to("B");
        core.submit_mission(first).unwrap();
        let decision = core.begin_tick(std::slice::from_ref(&idle));
        assert!(decision.dispatches.iter().any(|d| d.task_uuid == t1));
        core.confirm_dispatch(t1, robot);
        core.finish_tick();
        let mut end = input(robot, 0.0, 0.0, true);
        end.task_events = vec![failed(t1)];
        core.begin_tick(&[end]);
        core.finish_tick();

        let (second, t2) = nav_mission_to("M");
        core.submit_mission(second).unwrap();
        let decision = core.begin_tick(std::slice::from_ref(&idle));
        assert!(decision.dispatches.iter().any(|d| d.task_uuid == t2));
        core.confirm_dispatch(t2, robot);
        core.finish_tick();
        let before = core
            .route_of(robot)
            .expect("the second task drives")
            .to_vec();

        let mut replay = input(robot, 0.0, 0.0, false);
        replay.task_events = vec![failed(t1)];
        let decision = core.begin_tick(&[replay]);
        assert_eq!(core.robot_of_task(t2), Some(robot));
        assert_eq!(core.route_of(robot), Some(before.as_slice()));
        assert!(
            !decision
                .interrupts
                .iter()
                .any(|i| i.robot_id == robot && matches!(i.interrupt, Interrupt::Resume)),
            "no release of a hold the route still needs"
        );
    }

    /// Unbound work that the robot listed first cannot reach goes to one that
    /// can, rather than waiting on the first for good; bound work keeps its
    /// robot, and with no robot able to reach it the work waits under its alarm.
    #[test]
    fn unbound_work_the_first_robot_cannot_reach_goes_to_one_that_can() {
        use probe_host_interface::{HostOrder, OrderIntent};
        let (graph, zones) = line_world();
        let mut nodes: Vec<_> = graph.nodes().cloned().collect();
        nodes.push(node("I", 100.0, 0.0));
        let graph = RouteGraph::from_nodes_and_links(nodes, graph.links());
        let mut core = FleetCore::new(
            Box::new(GreedyScheduler::new()),
            Box::new(AstarRouter::new(graph.clone())),
            Box::new(BasicTrafficManager::new()),
        )
        .with_world(graph, zones);
        let host = crate::host_queue::QueuedHost::new("order-sim", HostSystem::Simulator);
        core.set_host(Box::new(host.clone()));
        host.submit(HostOrder::from_intent(
            "MOVE-ROUTABLE",
            OrderIntent::Move {
                destination: "B".into(),
                robot: None,
            },
        ));
        let (stranded, reachable) = (Uuid::new_v4(), Uuid::new_v4());
        let inputs = [
            input(stranded, 100.0, 0.0, true),
            input(reachable, 0.0, 0.0, true),
        ];
        let decision = core.begin_tick(&inputs);
        assert_eq!(decision.dispatches.len(), 1);
        assert_eq!(decision.dispatches[0].robot_id, reachable);
        assert!(
            !core
                .active_alarms()
                .any(|a| a.code.as_str() == ROUTE_UNAVAILABLE_CODE),
            "the work found a robot: nothing is held"
        );

        let decision = core.begin_tick(&[input(stranded, 100.0, 0.0, true)]);
        assert!(decision.dispatches.is_empty(), "the other robot has it");
    }

    /// With no robot that reaches it, unbound work waits under the route alarm.
    #[test]
    fn unbound_work_no_robot_reaches_waits_under_its_alarm() {
        use probe_host_interface::{HostOrder, OrderIntent};
        let (graph, zones) = line_world();
        let mut nodes: Vec<_> = graph.nodes().cloned().collect();
        nodes.push(node("I", 100.0, 0.0));
        nodes.push(node("J", 200.0, 0.0));
        let graph = RouteGraph::from_nodes_and_links(nodes, graph.links());
        let mut core = FleetCore::new(
            Box::new(GreedyScheduler::new()),
            Box::new(AstarRouter::new(graph.clone())),
            Box::new(BasicTrafficManager::new()),
        )
        .with_world(graph, zones);
        let host = crate::host_queue::QueuedHost::new("order-sim", HostSystem::Simulator);
        core.set_host(Box::new(host.clone()));
        host.submit(HostOrder::from_intent(
            "MOVE-NOWHERE",
            OrderIntent::Move {
                destination: "B".into(),
                robot: None,
            },
        ));
        let inputs = [
            input(Uuid::new_v4(), 100.0, 0.0, true),
            input(Uuid::new_v4(), 200.0, 0.0, true),
        ];
        for _ in 0..2 {
            assert!(core.begin_tick(&inputs).dispatches.is_empty());
            core.finish_tick();
        }
        assert!(
            core.active_alarms()
                .any(|a| a.code.as_str() == ROUTE_UNAVAILABLE_CODE)
        );
    }

    /// Two pieces of unbound work their first robots cannot reach do not both go
    /// to the one robot that can: it takes one, and the other waits.
    #[test]
    fn a_robot_given_unreached_work_is_not_given_more_in_the_same_tick() {
        use probe_host_interface::{HostOrder, OrderIntent};
        let (graph, zones) = line_world();
        let mut nodes: Vec<_> = graph.nodes().cloned().collect();
        nodes.push(node("I", 100.0, 0.0));
        nodes.push(node("J", 200.0, 0.0));
        let graph = RouteGraph::from_nodes_and_links(nodes, graph.links());
        let mut core = FleetCore::new(
            Box::new(GreedyScheduler::new()),
            Box::new(AstarRouter::new(graph.clone())),
            Box::new(BasicTrafficManager::new()),
        )
        .with_world(graph, zones);
        let host = crate::host_queue::QueuedHost::new("order-sim", HostSystem::Simulator);
        core.set_host(Box::new(host.clone()));
        for (id, to) in [("MOVE-1", "B"), ("MOVE-2", "M")] {
            host.submit(HostOrder::from_intent(
                id,
                OrderIntent::Move {
                    destination: to.into(),
                    robot: None,
                },
            ));
        }
        let reachable = Uuid::new_v4();
        let inputs = [
            input(Uuid::new_v4(), 100.0, 0.0, true),
            input(Uuid::new_v4(), 200.0, 0.0, true),
            input(reachable, 0.0, 0.0, true),
        ];
        let decision = core.begin_tick(&inputs);
        assert_eq!(decision.dispatches.len(), 1, "{:?}", decision.dispatches);
        assert_eq!(decision.dispatches[0].robot_id, reachable);
    }

    /// A zone a link runs through stands in the way even with neither end in
    /// it: a robot about to cross it waits while another robot holds it, goes
    /// when it is free, and once past it is not held for it.
    #[test]
    fn a_zone_a_link_runs_through_is_asked_for_before_entering() {
        let graph = RouteGraph::from_nodes_and_links(
            vec![node("A", 0.0, 0.0), node("B", 10.0, 0.0)],
            &[link("AB", "A", "B")],
        );
        let core_on = || {
            FleetCore::new(
                Box::new(GreedyScheduler::new()),
                Box::new(AstarRouter::new(graph.clone())),
                Box::new(BasicTrafficManager::new()),
            )
            .with_world(graph.clone(), vec![square_zone("Z", 4.0, 6.0)])
        };
        let (robot, holder) = (Uuid::new_v4(), Uuid::new_v4());
        let paused = |verdicts: &[InterruptIntent]| {
            verdicts
                .iter()
                .any(|v| v.robot_id == robot && matches!(v.interrupt, Interrupt::Pause))
        };

        let mut core = core_on();
        core.routes.insert(robot, vec!["A".into(), "B".into()]);
        let verdicts = core.gate_traffic(&[
            input(robot, 0.0, 0.0, false),
            input(holder, 5.0, 0.0, false),
        ]);
        assert!(
            paused(&verdicts),
            "held out of the zone it is about to cross"
        );

        let mut core = core_on();
        core.routes.insert(robot, vec!["A".into(), "B".into()]);
        let verdicts = core.gate_traffic(&[input(robot, 0.0, 0.0, false)]);
        assert!(!paused(&verdicts), "a free zone is granted");

        let mut core = core_on();
        core.routes.insert(robot, vec!["A".into(), "B".into()]);
        let verdicts = core.gate_traffic(&[
            input(robot, 8.0, 0.0, false),
            input(holder, 5.0, 0.0, false),
        ]);
        assert!(!paused(&verdicts), "a zone behind it is not in its way");

        // Past A toward B, a zone between A and the robot is behind it too.
        let mut core = FleetCore::new(
            Box::new(GreedyScheduler::new()),
            Box::new(AstarRouter::new(graph.clone())),
            Box::new(BasicTrafficManager::new()),
        )
        .with_world(graph.clone(), vec![square_zone("W", 1.0, 2.0)]);
        core.routes.insert(robot, vec!["A".into(), "B".into()]);
        let verdicts = core.gate_traffic(&[
            input(robot, 3.0, 0.0, false),
            input(holder, 1.5, 0.0, false),
        ]);
        assert!(!paused(&verdicts), "a zone it has driven past");
    }

    /// A robot drives to its route's first node first, from wherever it stands:
    /// the zone around that node is asked for on the way there, whether the
    /// robot says it heads for that node or does not say and has not been seen
    /// past it. Past the node, by its word or by its position, the zone is
    /// behind it.
    #[test]
    fn the_zone_around_the_first_node_is_asked_for_on_the_way_to_it() {
        let mut a = node("A", 0.0, 0.0);
        a.arrival_radius = Some(0.05);
        let graph = RouteGraph::from_nodes_and_links(
            vec![a, node("B", 10.0, 0.0)],
            &[link("AB", "A", "B")],
        );
        let around_a = Zone {
            polygon: Polygon::new(vec![[-0.2, -0.2], [0.2, -0.2], [0.2, 0.2], [-0.2, 0.2]]),
            ..square_zone("Z", -0.2, 0.2)
        };
        let core_on = || {
            FleetCore::new(
                Box::new(GreedyScheduler::new()),
                Box::new(AstarRouter::new(graph.clone())),
                Box::new(BasicTrafficManager::new()),
            )
            .with_world(graph.clone(), vec![around_a.clone()])
        };
        let route = vec!["A".to_owned(), "B".to_owned()];
        let (robot, holder, task) = (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());
        let at = |x: f64, y: f64, next: Option<usize>, executing: Uuid| RobotInput {
            route_next: next,
            reported_executing: Some(executing),
            ..input(robot, x, y, false)
        };
        let paused = |core: &mut FleetCore, robot_at: RobotInput| {
            core.gate_traffic(&[robot_at, input(holder, 0.0, 0.0, false)])
                .iter()
                .any(|v| v.robot_id == robot && matches!(v.interrupt, Interrupt::Pause))
        };

        {
            let core = core_on();
            let world = core.world.as_ref().expect("a world");
            for y in [0.6, 0.21] {
                for progress in [
                    RouteProgress::Next(0),
                    RouteProgress::Unsaid { approaching: true },
                ] {
                    assert_eq!(
                        world.next_hop_zones(&route, 0.0, y, &[], progress),
                        ["Z"],
                        "{y} {progress:?}"
                    );
                }
            }
        }

        // It says it heads for A.
        let mut core = core_on();
        core.take_route(robot, task, route.clone(), (0.0, 0.6));
        assert!(
            paused(&mut core, at(0.0, 0.6, Some(0), task)),
            "says it heads for A"
        );
        // It says it is past A, on its way to B.
        let mut core = core_on();
        core.take_route(robot, task, route.clone(), (0.0, 0.6));
        assert!(
            !paused(&mut core, at(1.0, 0.0, Some(1), task)),
            "says it is past A"
        );
        // Its word on another task does not count; not seen past A, it may be
        // heading there.
        let mut core = core_on();
        core.take_route(robot, task, route.clone(), (0.0, 0.6));
        assert!(
            paused(&mut core, at(0.0, 0.21, Some(1), Uuid::new_v4())),
            "a late frame"
        );
        // It does not say: on the straight way to A, it is taken to head there.
        let mut core = core_on();
        core.take_route(robot, task, route.clone(), (0.0, 0.6));
        assert!(
            paused(&mut core, at(0.0, 0.21, None, task)),
            "unsaid, on the way to A"
        );
        // Off that way by more than the slack, it has left A behind for good.
        let mut core = core_on();
        core.take_route(robot, task, route.clone(), (0.0, 0.6));
        assert!(
            !paused(&mut core, at(1.0, 0.0, None, task)),
            "unsaid, past A"
        );
        assert!(
            !paused(&mut core, at(0.5, 0.0, None, task)),
            "seen past A stays past A"
        );
    }

    /// A core holding route A → B for `robot` on a task, with a drive-stall
    /// limit of one second and zone Z over x 4 – 6.
    fn stall_core() -> (FleetCore, Uuid) {
        let graph = RouteGraph::from_nodes_and_links(
            vec![node("A", 0.0, 0.0), node("B", 10.0, 0.0)],
            &[link("AB", "A", "B")],
        );
        let mut core = FleetCore::new(
            Box::new(GreedyScheduler::new()),
            Box::new(AstarRouter::new(graph.clone())),
            Box::new(BasicTrafficManager::new()),
        )
        .with_world(graph, vec![square_zone("Z", 4.0, 6.0)]);
        core.set_drive_stall_timeout_ms(1_000);
        let robot = Uuid::new_v4();
        core.take_route(
            robot,
            Uuid::new_v4(),
            vec!["A".into(), "B".into()],
            (0.0, 0.0),
        );
        (core, robot)
    }

    /// Runs `n` ticks of traffic with `inputs`, the sim clock moving one tick
    /// each.
    fn stall_ticks(core: &mut FleetCore, inputs: &[RobotInput], n: usize) {
        for _ in 0..n {
            core.clock.tick().expect("a tick");
            core.traffic(inputs);
        }
    }

    /// Ticks in the one-second limit of [`stall_core`].
    fn ticks_in_limit() -> usize {
        usize::try_from(1_000 / DEFAULT_TICK_DT_MS).expect("a small count")
    }

    /// A robot holding a move that stands past the limit raises the stall alarm,
    /// and lowers it once it moves. Jitter is no progress; a turn on the spot is.
    #[test]
    fn a_robot_holding_a_move_that_stands_past_the_limit_is_alarmed() {
        let (mut core, robot) = stall_core();
        let limit = ticks_in_limit();
        let standing = input(robot, 1.0, 0.0, false);

        stall_ticks(&mut core, std::slice::from_ref(&standing), limit - 1);
        assert!(
            !alarm_on(&core, DRIVE_STALLED_CODE, robot),
            "inside the limit"
        );
        stall_ticks(&mut core, std::slice::from_ref(&standing), 2);
        assert!(alarm_on(&core, DRIVE_STALLED_CODE, robot), "past the limit");
        let alarm = core
            .active_alarms()
            .find(|a| a.code.as_str() == DRIVE_STALLED_CODE)
            .expect("the alarm");
        assert_eq!(alarm.grade, AlarmGrade::Warning);
        assert_eq!(alarm.params.get("limit_s").map(String::as_str), Some("1"));
        assert!(!alarm.params.contains_key("variant"), "{:?}", alarm.params);

        let jitter = input(robot, 1.01, 0.0, false);
        stall_ticks(&mut core, std::slice::from_ref(&jitter), 1);
        assert!(
            alarm_on(&core, DRIVE_STALLED_CODE, robot),
            "a centimetre is jitter"
        );
        let moved = input(robot, 1.05, 0.0, false);
        stall_ticks(&mut core, std::slice::from_ref(&moved), 1);
        assert!(!alarm_on(&core, DRIVE_STALLED_CODE, robot), "it moved");

        stall_ticks(&mut core, std::slice::from_ref(&moved), limit + 1);
        assert!(alarm_on(&core, DRIVE_STALLED_CODE, robot), "stands again");
        let turned = RobotInput {
            theta: 0.05,
            ..moved
        };
        stall_ticks(&mut core, &[turned], 1);
        assert!(
            !alarm_on(&core, DRIVE_STALLED_CODE, robot),
            "turning is driving"
        );
    }

    /// No stall is counted while the robot works at a place, is faulted, raises
    /// an alarm that refuses work or is silent; once that ends, the count starts
    /// afresh. A route that ends lowers the alarm.
    #[test]
    fn a_stop_something_else_names_is_not_counted() {
        let limit = ticks_in_limit();
        let refusing = ReportedAlarm {
            code: "brake_fault".to_owned(),
            grade: WireAlarmGrade::Critical,
            message: String::new(),
            recovery: WireAlarmRecovery::Manual,
            blocks_work: Some(true),
            category: None,
        };
        let excluded: [fn(RobotInput, &ReportedAlarm) -> RobotInput; 4] = [
            |i, _| RobotInput {
                run_state: RobotRunState::Working,
                ..i
            },
            |i, _| RobotInput {
                reported_fault: RobotFaultState::Fault,
                ..i
            },
            |i, alarm| RobotInput {
                reported_alarms: vec![alarm.clone()],
                ..i
            },
            |i, _| RobotInput { silent: true, ..i },
        ];
        for (k, exclude) in excluded.into_iter().enumerate() {
            let (mut core, robot) = stall_core();
            let standing = input(robot, 1.0, 0.0, false);
            let held = exclude(standing.clone(), &refusing);
            stall_ticks(&mut core, &[held], limit * 3);
            assert!(!alarm_on(&core, DRIVE_STALLED_CODE, robot), "case {k}");
            stall_ticks(&mut core, std::slice::from_ref(&standing), limit - 1);
            assert!(
                !alarm_on(&core, DRIVE_STALLED_CODE, robot),
                "case {k} counts afresh"
            );
        }

        let (mut core, robot) = stall_core();
        let standing = input(robot, 1.0, 0.0, false);
        stall_ticks(&mut core, std::slice::from_ref(&standing), limit + 1);
        assert!(alarm_on(&core, DRIVE_STALLED_CODE, robot));
        core.clear_route(robot);
        stall_ticks(&mut core, std::slice::from_ref(&standing), 1);
        assert!(
            !alarm_on(&core, DRIVE_STALLED_CODE, robot),
            "the move ended"
        );
    }

    /// A wait traffic holds a robot in is counted, and the alarm names the zone
    /// it waits for and the robot standing in it.
    #[test]
    fn a_robot_traffic_holds_past_the_limit_is_alarmed_with_what_holds_it() {
        let (mut core, robot) = stall_core();
        let holder = Uuid::new_v4();
        let inputs = [
            input(robot, 3.0, 0.0, false),
            with_serial(input(holder, 5.0, 0.0, true), "AMR-2"),
        ];
        stall_ticks(&mut core, &inputs, ticks_in_limit() + 1);
        assert!(core.paused.contains(&robot), "traffic holds it");
        let alarm = core
            .active_alarms()
            .find(|a| a.code.as_str() == DRIVE_STALLED_CODE)
            .expect("the alarm");
        assert_eq!(alarm.source, robot.to_string());
        assert_eq!(
            alarm.params.get("variant").map(String::as_str),
            Some("traffic")
        );
        assert_eq!(alarm.params.get("zones").map(String::as_str), Some("Z"));
        assert_eq!(
            alarm.params.get("holders").map(String::as_str),
            Some("AMR-2")
        );
    }

    /// The limit set is the one judged by, and a new task starts the count
    /// again.
    #[test]
    fn the_stall_limit_set_is_judged_by_and_a_new_task_counts_afresh() {
        let (mut core, robot) = stall_core();
        let limit = ticks_in_limit();
        core.set_drive_stall_timeout_ms(2_000);
        let standing = input(robot, 1.0, 0.0, false);
        stall_ticks(&mut core, std::slice::from_ref(&standing), limit + 1);
        assert!(
            !alarm_on(&core, DRIVE_STALLED_CODE, robot),
            "under two seconds"
        );
        stall_ticks(&mut core, std::slice::from_ref(&standing), limit);
        assert!(
            alarm_on(&core, DRIVE_STALLED_CODE, robot),
            "past two seconds"
        );

        core.take_route(
            robot,
            Uuid::new_v4(),
            vec!["A".into(), "B".into()],
            (1.0, 0.0),
        );
        stall_ticks(&mut core, std::slice::from_ref(&standing), 1);
        assert!(!alarm_on(&core, DRIVE_STALLED_CODE, robot), "a new task");
    }

    /// A robot that finishes its task lets go of the task's route, whether it
    /// says so by a `TaskCompleted` event or, as a robot on the state stream
    /// does, by listing the task among those it completed: it then stands with no
    /// move held, and the drive-stall watch leaves it be.
    #[test]
    fn a_finished_task_lets_go_of_its_route_however_the_robot_reports_it() {
        for by_state in [true, false] {
            let mut core = core_with_world();
            core.set_drive_stall_timeout_ms(1_000);
            let (mission, task) = nav_mission_to("B");
            core.submit_mission(mission).unwrap();
            let robot = Uuid::new_v4();
            let decision = core.begin_tick(&[input(robot, 0.0, 0.0, true)]);
            assert_eq!(decision.dispatches.len(), 1, "{decision:?}");
            core.confirm_dispatch(task, robot);
            core.finish_tick();
            assert!(core.route_of(robot).is_some(), "routed while driving");

            let mut done = input(robot, 20.0, 0.0, true);
            if by_state {
                done.reported_completed = vec![task];
            } else {
                done.task_events = vec![RobotTaskEvent::TaskCompleted {
                    robot_id: robot,
                    task_id: task,
                }];
            }
            core.begin_tick(std::slice::from_ref(&done));
            core.finish_tick();
            assert_eq!(
                core.find_task_mut(task).map(|t| t.state()),
                Some(TaskState::Completed),
                "by state {by_state}"
            );
            assert_eq!(core.route_of(robot), None, "by state {by_state}");

            let idle = RobotInput {
                task_events: Vec::new(),
                ..done
            };
            for _ in 0..20 {
                core.begin_tick(std::slice::from_ref(&idle));
                core.finish_tick();
            }
            assert!(
                !alarm_on(&core, DRIVE_STALLED_CODE, robot),
                "an idle robot is no stalled drive, by state {by_state}"
            );
        }
    }

    /// A robot on the state stream keeps listing a task it finished; by the time
    /// that is taken, the fleet may already have given it the next task and its
    /// route. The ending lets go of the finished task's route only, never of the
    /// next one's.
    #[test]
    fn a_finished_task_reported_late_leaves_the_next_tasks_route() {
        let mut core = core_with_world();
        let first = Task::new("navigate")
            .with_capability(capability::NAVIGATION)
            .with_target("M");
        let first_id = first.id();
        let next = Task::new("navigate")
            .with_capability(capability::NAVIGATION)
            .with_target("B")
            .with_dependency(first_id);
        let next_id = next.id().as_uuid();
        let dag = TaskDag::new(vec![first, next]).unwrap();
        core.submit_mission(Mission::new(MissionSpec::new("m"), dag))
            .unwrap();
        let robot = Uuid::new_v4();

        core.begin_tick(&[input(robot, 0.0, 0.0, true)]);
        core.confirm_dispatch(first_id.as_uuid(), robot);
        core.finish_tick();

        let mut at_m = input(robot, 10.0, 0.0, true);
        at_m.reported_completed = vec![first_id.as_uuid()];
        for _ in 0..3 {
            let decision = core.begin_tick(std::slice::from_ref(&at_m));
            if decision.dispatches.iter().any(|d| d.task_uuid == next_id) {
                core.confirm_dispatch(next_id, robot);
            }
            core.finish_tick();
        }
        assert_eq!(
            core.route_of(robot),
            Some(&["M".to_owned(), "B".to_owned()][..]),
            "the next task's route stands"
        );
    }

    /// A world of a two-way link A (0, 0) – B (10, 0), a node C (4, 2) beside it
    /// that both ends reach, and a goal G (20, 0) past B.
    fn beside_the_link() -> FleetCore {
        let graph = RouteGraph::from_nodes_and_links(
            vec![
                node("A", 0.0, 0.0),
                node("B", 10.0, 0.0),
                node("C", 4.0, 2.0),
                node("G", 20.0, 0.0),
            ],
            &[
                two_way("AB", "A", "B"),
                two_way("AC", "A", "C"),
                two_way("CB", "C", "B"),
                two_way("BG", "B", "G"),
            ]
            .concat(),
        );
        FleetCore::new(
            Box::new(GreedyScheduler::new()),
            Box::new(AstarRouter::new(graph.clone())),
            Box::new(BasicTrafficManager::new()),
        )
        .with_world(graph, Vec::new())
    }

    /// A robot standing on a link sets off along it, for the end it faces, not
    /// for the node nearest it in a straight line: that one would take it across
    /// ground no link covers. Facing back along a two-way link it sets off for
    /// the other end.
    #[test]
    fn a_robot_on_a_link_sets_off_for_the_end_it_faces_not_the_nearest_node() {
        for (theta, first) in [(0.0, "B"), (std::f64::consts::PI, "A")] {
            let mut core = beside_the_link();
            let (mission, task) = nav_mission_to("G");
            core.submit_mission(mission).unwrap();
            let robot = Uuid::new_v4();
            let on_link = RobotInput {
                theta,
                ..input(robot, 5.0, 0.05, true)
            };
            let decision = core.begin_tick(&[on_link]);
            assert_eq!(decision.dispatches.len(), 1, "{decision:?}");
            core.confirm_dispatch(task, robot);
            core.finish_tick();
            let route = core.route_of(robot).expect("routed").to_vec();
            assert_eq!(
                route.first().map(String::as_str),
                Some(first),
                "facing {theta}: {route:?}"
            );
            assert!(
                !route.contains(&"C".to_owned()),
                "facing {theta}: {route:?}"
            );
        }
    }

    /// A start toward a port is chosen by the way to the node the port stands at,
    /// from a node the robot stands at or from along the link it stands on; a
    /// route taken back for work at a port, such as a pick the robot drives into
    /// its dock itself, ends at that node.
    #[test]
    fn a_start_toward_a_port_is_chosen_by_the_way_to_its_node() {
        let mut core = core_with_ports(&[labelled_port("P-B", "dock B")]);
        let robot = Uuid::new_v4();
        assert_eq!(
            core.plan_from(&input(robot, 0.0, 0.0, true), Uuid::new_v4(), "P-B"),
            Ok(vec!["A".to_owned(), "M".to_owned(), "B".to_owned()]),
            "a route taken back to a port"
        );
        let world = core.world.as_ref().expect("a world");
        assert_eq!(
            world.start_toward(&input(robot, 0.0, 0.0, true), "P-B"),
            Some(("A".to_owned(), None)),
            "at a node"
        );
        assert_eq!(
            world.start_toward(&input(robot, 4.0, 0.0, true), "P-B"),
            Some(("M".to_owned(), Some("A".to_owned()))),
            "on the link A-M, facing M"
        );
    }

    /// A link counts as stood on within the network's node arrival radius, as the
    /// robot judges it: half a metre beside the link, facing along it, a robot
    /// would have to cross open ground to join it, so it waits under the alarm.
    #[test]
    fn a_robot_beside_a_link_beyond_the_arrival_radius_is_not_on_it() {
        let mut core = beside_the_link();
        let (mission, _) = nav_mission_to("G");
        core.submit_mission(mission).unwrap();
        let robot = Uuid::new_v4();
        let decision = core.begin_tick(&[input(robot, 5.0, -0.5, true)]);
        core.finish_tick();
        assert!(decision.dispatches.is_empty(), "{decision:?}");
        assert!(alarm_on(&core, STRANDED_ON_LINK_CODE, robot));
    }

    /// A robot that joins links sets off along the link it stands on and is told
    /// so: its route starts at that link's start node, behind it. Here the way
    /// back to A along a link driven backwards is the cheaper, so it backs there
    /// without turning. A robot that does not join links drives straight for its
    /// first node, facing it, so it is never sent back along a link driven
    /// backwards from mid-way: it goes on to B.
    #[test]
    fn a_robot_that_joins_links_is_routed_from_the_link_it_stands_on() {
        use probe_world::LinkDrive;
        let mut backing = link("BA", "B", "A");
        backing.drive = Some(LinkDrive {
            orientation: std::f64::consts::PI,
            ..LinkDrive::default()
        });
        let graph = RouteGraph::from_nodes_and_links(
            vec![node("A", 0.0, 0.0), node("B", 10.0, 0.0)],
            &[link("AB", "A", "B"), backing],
        );
        for (joins, route, starts_on_link) in
            [(true, vec!["B", "A"], true), (false, vec!["B", "A"], false)]
        {
            let mut core = FleetCore::new(
                Box::new(GreedyScheduler::new()),
                Box::new(AstarRouter::new(graph.clone())),
                Box::new(BasicTrafficManager::new()),
            )
            .with_world(graph.clone(), Vec::new());
            let (mission, task) = nav_mission_to("A");
            core.submit_mission(mission).unwrap();
            let robot = Uuid::new_v4();
            let mut on_link = announcing_drive(input(robot, 3.0, 0.0, true), false);
            if let Some(drive) = on_link
                .handover
                .announce
                .as_mut()
                .and_then(|a| a.drive.as_mut())
            {
                drive.joins_links = joins;
            }
            let decision = core.begin_tick(&[on_link]);
            let [dispatch] = decision.dispatches.as_slice() else {
                panic!("joins {joins}: {decision:?}");
            };
            assert_eq!(dispatch.spec.route, route, "joins {joins}");
            assert_eq!(
                dispatch.spec.starts_on_link, starts_on_link,
                "joins {joins}"
            );
            core.confirm_dispatch(task, robot);
            core.finish_tick();
        }
    }

    /// `robot` as it says whether it joins links and follows curves.
    fn with_drive_said(robot: RobotInput, joins: bool, follows_curves: bool) -> RobotInput {
        let mut robot = announcing_drive(robot, follows_curves);
        if let Some(drive) = robot
            .handover
            .announce
            .as_mut()
            .and_then(|a| a.drive.as_mut())
        {
            drive.joins_links = joins;
        }
        robot
    }

    /// Whether a robot at `at`, facing along A → B, is sent to B past `zone`.
    fn sent_to_b_past(zone: &Zone, at: (f64, f64), joins: bool) -> bool {
        let graph = RouteGraph::from_nodes_and_links(
            vec![node("A", 0.0, 0.0), node("B", 10.0, 0.0)],
            &[link("AB", "A", "B")],
        );
        let mut core = FleetCore::new(
            Box::new(GreedyScheduler::new()),
            Box::new(AstarRouter::new(graph.clone())),
            Box::new(BasicTrafficManager::new()),
        )
        .with_world(graph, vec![zone.clone()]);
        let (mission, _) = nav_mission_to("B");
        core.submit_mission(mission).unwrap();
        let robot = with_drive_said(input(Uuid::new_v4(), at.0, at.1, true), joins, false);
        !core.begin_tick(&[robot]).dispatches.is_empty()
    }

    /// The rest of the link a robot sets off along is part of its route: a
    /// safety zone ahead on it keeps the robot back as it keeps a route off the
    /// link, whether the robot joins links or drives straight for the node. A
    /// zone already behind it, or one it stands in and drives out of, does not.
    #[test]
    fn the_rest_of_the_link_a_robot_sets_off_along_keeps_out_of_a_safety_zone() {
        let safety = |x0: f64, x1: f64| Zone {
            polygon: Polygon::new(vec![[x0, -1.0], [x1, -1.0], [x1, 1.0], [x0, 1.0]]),
            tags: vec![ZoneTaxonomy::Safety],
            ..square_zone("S", 0.0, 0.0)
        };
        for joins in [false, true] {
            assert!(
                !sent_to_b_past(&safety(6.0, 7.0), (4.0, 0.0), joins),
                "ahead, joins {joins}"
            );
            assert!(
                sent_to_b_past(&safety(1.0, 2.0), (4.0, 0.0), joins),
                "behind, joins {joins}"
            );
            assert!(
                sent_to_b_past(&safety(3.0, 5.0), (4.0, 0.0), joins),
                "standing in it, joins {joins}"
            );
        }
    }

    /// A restricted zone ahead on the link keeps a robot back unless the move's
    /// work lies inside it, as for a route.
    #[test]
    fn the_rest_of_the_link_enters_a_restricted_zone_only_for_work_inside() {
        let restricted = |x1: f64| Zone {
            polygon: Polygon::new(vec![[6.0, -1.0], [x1, -1.0], [x1, 1.0], [6.0, 1.0]]),
            tags: vec![ZoneTaxonomy::Restricted],
            ..square_zone("R", 0.0, 0.0)
        };
        for joins in [false, true] {
            assert!(
                !sent_to_b_past(&restricted(7.0), (4.0, 0.0), joins),
                "passing through, joins {joins}"
            );
            assert!(
                sent_to_b_past(&restricted(11.0), (4.0, 0.0), joins),
                "B inside, joins {joins}"
            );
        }
    }

    /// A robot that does not follow curves is not sent on along the curve it
    /// stands on, as a route is planned around a curved link for it; one that
    /// follows curves is.
    #[test]
    fn a_robot_that_follows_no_curves_is_not_sent_on_along_a_curve() {
        for follows_curves in [false, true] {
            let mut core = core_with_a_bowed_link(Vec::new());
            let (mission, _) = nav_mission_to("B");
            core.submit_mission(mission).unwrap();
            let robot = with_drive_said(
                input(Uuid::new_v4(), 10.0, -6.0, true),
                true,
                follows_curves,
            );
            let decision = core.begin_tick(&[robot]);
            let along_the_curve = decision
                .dispatches
                .iter()
                .any(|d| d.spec.route == ["A", "B"] && d.spec.starts_on_link);
            assert_eq!(along_the_curve, follows_curves, "{decision:?}");
        }
    }

    /// A link counts as stood on within the arrival radius of its far node, the
    /// one the robot's first waypoint ends at and judges the join by; the
    /// network's radius stands in for a node without its own.
    #[test]
    fn a_link_is_stood_on_within_its_far_nodes_arrival_radius() {
        for (radius, aside, on) in [(0.05, 0.1, false), (0.4, 0.3, true), (0.4, 0.1, true)] {
            let mut b = node("B", 10.0, 0.0);
            b.arrival_radius = Some(radius);
            let graph = RouteGraph::from_nodes_and_links(
                vec![node("A", 0.0, 0.0), b],
                &[link("AB", "A", "B")],
            )
            .with_node_arrival_radius(Some(0.2));
            let world = WorldContext::new(graph, Vec::new());
            let robot = with_drive_said(input(Uuid::new_v4(), 5.0, aside, true), true, false);
            assert_eq!(
                !world.starts(&robot).is_empty(),
                on,
                "radius {radius}, {aside} m aside"
            );
        }
    }

    /// A robot facing back on a one-way link can leave it by no way without
    /// turning: it is given no work and stands under an alarm, until it stands at
    /// a node, where it may turn and set off.
    #[test]
    fn a_robot_that_cannot_leave_its_link_without_turning_waits_under_an_alarm() {
        let graph = RouteGraph::from_nodes_and_links(
            vec![node("A", 0.0, 0.0), node("B", 10.0, 0.0)],
            &[link("AB", "A", "B")],
        );
        let mut core = FleetCore::new(
            Box::new(GreedyScheduler::new()),
            Box::new(AstarRouter::new(graph.clone())),
            Box::new(BasicTrafficManager::new()),
        )
        .with_world(graph, Vec::new());
        let (mission, task) = nav_mission_to("B");
        core.submit_mission(mission).unwrap();
        let robot = Uuid::new_v4();
        let facing_back = RobotInput {
            theta: std::f64::consts::PI,
            ..input(robot, 5.0, 0.0, true)
        };

        let decision = core.begin_tick(std::slice::from_ref(&facing_back));
        core.finish_tick();
        assert!(decision.dispatches.is_empty(), "{decision:?}");
        assert!(alarm_on(&core, STRANDED_ON_LINK_CODE, robot));

        let at_a = RobotInput {
            position: (0.0, 0.0),
            ..facing_back
        };
        let decision = core.begin_tick(&[at_a]);
        assert!(!alarm_on(&core, STRANDED_ON_LINK_CODE, robot));
        assert_eq!(decision.dispatches.len(), 1, "{decision:?}");
        core.confirm_dispatch(task, robot);
        core.finish_tick();
        assert_eq!(
            core.route_of(robot),
            Some(&["A".to_owned(), "B".to_owned()][..])
        );
    }

    /// Where zones overlap, a robot standing in both holds both: another robot
    /// is not let into the second, and the robot itself asks for the zone ahead,
    /// not for one it already stands in.
    #[test]
    fn a_robot_where_zones_overlap_holds_them_all() {
        let graph = RouteGraph::from_nodes_and_links(
            vec![node("A", 0.0, 0.0), node("B", 10.0, 0.0)],
            &two_way("AB", "A", "B"),
        );
        let core_on = |zones: Vec<Zone>| {
            FleetCore::new(
                Box::new(GreedyScheduler::new()),
                Box::new(AstarRouter::new(graph.clone())),
                Box::new(BasicTrafficManager::new()),
            )
            .with_world(graph.clone(), zones)
        };
        let (holder, robot) = (Uuid::new_v4(), Uuid::new_v4());
        let paused = |verdicts: &[InterruptIntent], who: Uuid| {
            verdicts
                .iter()
                .any(|v| v.robot_id == who && matches!(v.interrupt, Interrupt::Pause))
        };

        // Z1 4 – 6 and Z2 5 – 7 overlap at 5 – 6, where the holder stands. A robot
        // coming from B meets Z2 first.
        let mut core = core_on(vec![
            square_zone("Z1", 4.0, 6.0),
            square_zone("Z2", 5.0, 7.0),
        ]);
        core.routes.insert(robot, vec!["B".into(), "A".into()]);
        let verdicts = core.gate_traffic(&[
            input(holder, 5.5, 0.0, false),
            input(robot, 10.0, 0.0, false),
        ]);
        assert!(
            paused(&verdicts, robot),
            "the second zone the holder stands in is held too"
        );
        let states = core.zone_states(&[(holder, 5.5, 0.0)]);
        assert_eq!(states.len(), 2, "{states:?}");
        assert!(states.iter().all(|s| s.occupants == vec![holder]));

        // The robot in Z1 ∩ Z2 heading to B asks for Z3 ahead, which another holds.
        let mut core = core_on(vec![
            square_zone("Z1", 4.0, 6.0),
            square_zone("Z2", 5.0, 7.0),
            square_zone("Z3", 8.0, 9.0),
        ]);
        core.routes.insert(robot, vec!["A".into(), "B".into()]);
        let verdicts = core.gate_traffic(&[
            input(robot, 5.5, 0.0, false),
            input(holder, 8.5, 0.0, false),
        ]);
        assert!(
            paused(&verdicts, robot),
            "held out of the zone ahead, not let on for one it stands in"
        );
    }

    /// Zones whose edges meet where a robot crosses are entered together: it
    /// asks for each and goes only once all are granted.
    #[test]
    fn zones_entered_at_one_point_are_all_asked_for() {
        let graph = RouteGraph::from_nodes_and_links(
            vec![node("A", 0.0, 0.0), node("B", 10.0, 0.0)],
            &[link("AB", "A", "B")],
        );
        let core = || {
            FleetCore::new(
                Box::new(GreedyScheduler::new()),
                Box::new(AstarRouter::new(graph.clone())),
                Box::new(BasicTrafficManager::new()),
            )
            .with_world(
                graph.clone(),
                vec![square_zone("Za", 4.0, 6.0), square_zone("Zb", 4.0, 8.0)],
            )
        };
        let (robot, holder) = (Uuid::new_v4(), Uuid::new_v4());
        let paused = |verdicts: &[InterruptIntent]| {
            verdicts
                .iter()
                .any(|v| v.robot_id == robot && matches!(v.interrupt, Interrupt::Pause))
        };

        let mut held = core();
        held.routes.insert(robot, vec!["A".into(), "B".into()]);
        let verdicts = held.gate_traffic(&[
            input(robot, 0.0, 0.0, false),
            input(holder, 7.0, 0.0, false),
        ]);
        assert!(paused(&verdicts), "Zb, entered with Za, is held");

        let mut free = core();
        free.routes.insert(robot, vec!["A".into(), "B".into()]);
        let verdicts = free.gate_traffic(&[input(robot, 0.0, 0.0, false)]);
        assert!(!paused(&verdicts), "both free: it goes");
        let granted: Vec<&str> = event_names(&free)
            .into_iter()
            .filter(|name| *name == "ZoneEntryGranted")
            .collect();
        assert_eq!(granted.len(), 2, "one grant recorded per zone");
    }

    /// A robot held back keeps none of the zones it was granted with the rest:
    /// left reserved, one would stop the robot standing in the other zone from
    /// leaving through it, every tick alike.
    #[test]
    fn a_robot_held_back_does_not_keep_the_zones_it_was_granted() {
        let rect = |id: &str, y0: f64, y1: f64| Zone {
            polygon: Polygon::new(vec![[2.0, y0], [8.0, y0], [8.0, y1], [2.0, y1]]),
            ..square_zone(id, 0.0, 0.0)
        };
        // U = [2, 8] × [-2, 2] and V = [2, 8] × [0, 4] overlap along y ∈ [0, 2].
        let graph = RouteGraph::from_nodes_and_links(
            vec![
                node("A0", 0.0, 1.0),
                node("X", 4.0, 1.0),
                node("A2", 6.0, 1.0),
                node("B0", 4.0, -1.0),
                node("B2", 4.0, 3.0),
            ],
            &[
                link("A0X", "A0", "X"),
                link("XA2", "X", "A2"),
                link("B0X", "B0", "X"),
                link("XB2", "X", "B2"),
            ],
        );
        let mut core = FleetCore::new(
            Box::new(GreedyScheduler::new()),
            Box::new(AstarRouter::new(graph.clone())),
            Box::new(BasicTrafficManager::new()),
        )
        .with_world(graph, vec![rect("U", -2.0, 2.0), rect("V", 0.0, 4.0)]);
        // A, outside both, enters U and V at once at x = 2; B stands in U and
        // leaves up through V. A comes first.
        let (a, b) = (Uuid::new_v4(), Uuid::new_v4());
        core.routes
            .insert(a, vec!["A0".into(), "X".into(), "A2".into()]);
        core.routes
            .insert(b, vec!["B0".into(), "X".into(), "B2".into()]);
        let inputs = [input(a, 0.0, 1.0, false), input(b, 4.0, -1.0, false)];
        let paused = |verdicts: &[InterruptIntent], robot: Uuid| {
            verdicts
                .iter()
                .any(|v| v.robot_id == robot && matches!(v.interrupt, Interrupt::Pause))
        };

        let first = core.gate_traffic(&inputs);
        assert!(paused(&first, a), "U is B's: A waits");
        assert!(!paused(&first, b), "V is free once A keeps none of it");
        core.gate_traffic(&inputs);
        assert!(!core.paused.contains(&b), "and so on every tick");
        assert!(core.paused.contains(&a));
    }

    /// Ticks with `robots` as they stand, taking every dispatch and reporting
    /// it done on the next tick, until a tick sends nothing. Returns what was
    /// sent, in order.
    fn run_dispatches(core: &mut FleetCore, robots: &[RobotInput]) -> Vec<DispatchIntent> {
        let mut sent = Vec::new();
        let mut done: Vec<RobotTaskEvent> = Vec::new();
        for _ in 0..20 {
            let inputs: Vec<RobotInput> = robots
                .iter()
                .map(|r| {
                    let mut r = r.clone();
                    r.task_events = done
                        .iter()
                        .filter(|e| e.robot_id() == r.robot_id)
                        .cloned()
                        .collect();
                    r
                })
                .collect();
            let reported = !done.is_empty();
            done.clear();
            let decision = core.begin_tick(&inputs);
            for d in &decision.dispatches {
                core.confirm_dispatch(d.task_uuid, d.robot_id);
                done.push(RobotTaskEvent::TaskStarted {
                    robot_id: d.robot_id,
                    task_id: d.task_uuid,
                });
                done.push(RobotTaskEvent::TaskCompleted {
                    robot_id: d.robot_id,
                    task_id: d.task_uuid,
                });
            }
            core.finish_tick();
            if decision.dispatches.is_empty() && !reported {
                break;
            }
            sent.extend(decision.dispatches);
        }
        sent
    }

    /// An order of `steps` pinned to the robot named `serial`.
    fn pinned_steps_order(
        core: &mut FleetCore,
        external_id: &str,
        serial: &str,
        steps: Vec<(probe_host_interface::HostStepKind, &str)>,
    ) -> crate::host_queue::QueuedHost {
        use probe_host_interface::{HostOrder, HostOrderStep, OrderIntent};
        let host = crate::host_queue::QueuedHost::new("order-sim", HostSystem::Simulator);
        core.set_host(Box::new(host.clone()));
        let destination = steps
            .last()
            .map(|(_, t)| (*t).to_owned())
            .unwrap_or_default();
        let mut order = HostOrder::from_intent(
            external_id,
            OrderIntent::Move {
                destination,
                robot: Some(serial.to_owned()),
            },
        );
        order.steps = steps
            .into_iter()
            .map(|(kind, target)| HostOrderStep::new(kind, target))
            .collect();
        host.submit(order);
        host
    }

    /// `robot`, named `R-1`, having run an order that only picks up at M.
    fn laden_core(robot: Uuid) -> (FleetCore, crate::host_queue::QueuedHost) {
        use probe_host_interface::HostStepKind::Pick;
        let mut core = core_with_world();
        let host = steps_order(&mut core, "MES-PICK", vec![(Pick, "M")]);
        let sent = run_dispatches(&mut core, &[with_serial(loader(robot, 0.0), "R-1")]);
        assert!(sent.iter().any(|d| d.spec.task_type == "pick"), "{sent:?}");
        (core, host)
    }

    /// An order that only picks up ends with its payload on the robot, and the
    /// fleet keeps that: the robot does not leave for a charger with it, and
    /// work no one pinned to it goes to an empty robot.
    #[test]
    fn a_pick_only_order_leaves_its_payload_on_the_robot() {
        use probe_host_interface::HostStepKind::Pick;
        let robot = Uuid::new_v4();
        let (mut core, host) = laden_core(robot);
        let report = host.status_of("MES-PICK").expect("a report");
        assert_eq!(report.state, HostOrderState::Completed);
        assert_eq!(
            report.payload_location,
            Some(HostPayloadLocation::OnRobot { robot_id: robot })
        );
        assert!(core.carrying_robots().contains(&robot));

        let empty = Uuid::new_v4();
        steps_order(&mut core, "MES-NEXT", vec![(Pick, "B")]);
        let decision =
            core.begin_tick(&[with_serial(loader(robot, 10.0), "R-1"), loader(empty, 0.0)]);
        assert_eq!(decision.dispatches.len(), 1);
        assert_eq!(decision.dispatches[0].robot_id, empty);
    }

    /// A drop pinned to the laden robot takes its payload off: the order ends
    /// with the payload at the drop, and the robot takes any work again.
    #[test]
    fn a_drop_order_pinned_to_the_laden_robot_takes_the_payload_off() {
        use probe_host_interface::HostStepKind::{Drop, Pick};
        let robot = Uuid::new_v4();
        let (mut core, _) = laden_core(robot);
        let host = pinned_steps_order(&mut core, "MES-DROP", "R-1", vec![(Drop, "B")]);
        let sent = run_dispatches(&mut core, &[with_serial(loader(robot, 10.0), "R-1")]);
        assert!(sent.iter().any(|d| d.spec.task_type == "drop"), "{sent:?}");
        let report = host.status_of("MES-DROP").expect("a report");
        assert_eq!(report.state, HostOrderState::Completed);
        assert_eq!(
            report.payload_location,
            Some(HostPayloadLocation::Destination {
                target: Some("B".into())
            })
        );
        assert!(!core.carrying_robots().contains(&robot));

        steps_order(&mut core, "MES-AGAIN", vec![(Pick, "M")]);
        let decision = core.begin_tick(&[with_serial(loader(robot, 20.0), "R-1")]);
        assert_eq!(
            decision.dispatches.len(),
            1,
            "empty again, it takes any work"
        );
    }

    /// A robot carrying a payload goes where the order pinned to it says,
    /// payload aboard: moving does not take the payload off.
    #[test]
    fn a_laden_robot_moves_with_its_payload_when_pinned() {
        use probe_host_interface::HostStepKind::Move;
        let robot = Uuid::new_v4();
        let (mut core, _) = laden_core(robot);
        pinned_steps_order(&mut core, "MES-MOVE", "R-1", vec![(Move, "B")]);
        let sent = run_dispatches(&mut core, &[with_serial(loader(robot, 10.0), "R-1")]);
        assert_eq!(sent.len(), 1);
        assert!(core.carrying_robots().contains(&robot), "still aboard");
    }

    /// A drop that fails on its way holds the payload on the robot for a
    /// person, rather than ending as if nothing was aboard; once a person
    /// settles it the robot is empty.
    #[test]
    fn a_drop_failing_on_its_way_is_held_with_the_payload_aboard() {
        use probe_host_interface::HostStepKind::Drop;
        let robot = Uuid::new_v4();
        let (mut core, _) = laden_core(robot);
        pinned_steps_order(&mut core, "MES-DROP", "R-1", vec![(Drop, "B")]);
        let decision = core.begin_tick(&[with_serial(loader(robot, 10.0), "R-1")]);
        let leg = decision.dispatches[0].task_uuid;
        core.confirm_dispatch(leg, robot);
        core.finish_tick();
        let mut failed = with_serial(loader(robot, 12.0), "R-1");
        failed.task_events = vec![RobotTaskEvent::TaskFailed {
            door: None,
            robot_id: robot,
            task_id: leg,
            error: "blocked".into(),
            handshake: None,
            attempt: 0,
        }];
        core.begin_tick(&[failed]);
        core.finish_tick();
        let (mission, hold) = core.held().iter().next().expect("held");
        assert_eq!(hold.place, PayloadPlace::OnRobot { robot });
        let mission = mission.as_uuid();

        core.settle_held(mission, &Settlement::ReturnedToOrigin)
            .expect("settled");
        assert!(!core.carrying_robots().contains(&robot));
    }

    /// A robot a finished order left carrying its payload does not leave for a
    /// charger with it; once its charge falls to where it would, an alarm calls
    /// a person, rising as the charge falls, and clears when the robot is
    /// charged or empty again.
    #[test]
    fn a_laden_robot_low_on_charge_raises_an_alarm_instead_of_charging() {
        use probe_host_interface::HostStepKind::Drop;
        let robot = Uuid::new_v4();
        let (mut core, _) = laden_core(robot);
        let at = |battery: f64| {
            let mut r = with_serial(loader(robot, 10.0), "R-1");
            r.battery = battery;
            r
        };
        let decision = core.begin_tick(&[at(0.2)]);
        core.finish_tick();
        assert!(
            decision.dispatches.is_empty(),
            "no charge with the payload aboard"
        );
        let alarm = standing(&core, CHARGE_HELD_LADEN_CODE, robot).expect("raised");
        assert_eq!(alarm.grade, AlarmGrade::Warning);
        for (battery, grade) in [
            (0.15, AlarmGrade::Danger),
            (0.16, AlarmGrade::Danger),
            (0.02, AlarmGrade::Danger),
        ] {
            core.begin_tick(&[at(battery)]);
            core.finish_tick();
            let alarm = standing(&core, CHARGE_HELD_LADEN_CODE, robot).expect("raised");
            assert_eq!(
                alarm.grade, grade,
                "at {battery}: it rises to a Danger, never further, never back"
            );
        }

        core.begin_tick(&[at(0.8)]);
        core.finish_tick();
        assert!(standing(&core, CHARGE_HELD_LADEN_CODE, robot).is_none());

        core.begin_tick(&[at(0.2)]);
        core.finish_tick();
        assert!(standing(&core, CHARGE_HELD_LADEN_CODE, robot).is_some());
        pinned_steps_order(&mut core, "MES-DROP", "R-1", vec![(Drop, "B")]);
        run_dispatches(&mut core, &[at(0.2)]);
        assert!(
            standing(&core, CHARGE_HELD_LADEN_CODE, robot).is_none(),
            "empty again: it charges as any robot"
        );
    }

    // ── Held-order alarms ──────────────────────────────────────────────────────

    fn order_alarm_on<'a>(core: &'a FleetCore, alarm: &str, mission: Uuid) -> Option<&'a Alarm> {
        let order = core
            .order_of_mission(mission)
            .expect("an order")
            .to_string();
        core.active_alarms()
            .find(|a| a.code.as_str() == alarm && a.source == order)
    }

    fn cleared(core: &FleetCore, alarm: &str) -> bool {
        core.event_log().events().iter().any(
            |e| matches!(e, ProbeEvent::AlarmCleared { alarm_code, .. } if alarm_code == alarm),
        )
    }

    /// A held order stands as a `Manual` Warning on the order, not the robot,
    /// for as long as it is held, and clears once it resumes.
    #[test]
    fn a_held_order_stands_as_an_alarm_until_it_resumes() {
        let (mut core, _host, carrier, mission) = held_transport();
        let alarm = order_alarm_on(&core, order_alarm::HELD_CODE, mission).expect("stands");
        assert_eq!(alarm.grade, AlarmGrade::Warning);
        assert_eq!(alarm.recovery, AlarmRecovery::Auto);
        assert_eq!(alarm.origin, AlarmOrigin::Control);
        assert_eq!(alarm.params.get("order").map(String::as_str), Some("MES-H"));
        assert!(core.event_log().events().iter().any(|e| matches!(e,
            ProbeEvent::AlarmRaised { alarm_code, standing: true, .. }
                if alarm_code == order_alarm::HELD_CODE)));

        core.begin_tick(&[input(carrier, 20.0, 0.0, true)]);
        assert!(
            order_alarm_on(&core, order_alarm::HELD_CODE, mission).is_some(),
            "held still: it stays"
        );

        assert_eq!(core.resume_held(mission), Ok(carrier));
        core.begin_tick(&[input(carrier, 20.0, 0.0, true)]);
        assert!(order_alarm_on(&core, order_alarm::HELD_CODE, mission).is_none());
        assert!(cleared(&core, order_alarm::HELD_CODE));
    }

    /// Settled by a person, the order ends and its alarm clears.
    #[test]
    fn a_settled_held_order_clears_its_alarm() {
        let (mut core, _host, carrier, mission) = held_transport();
        let order = core
            .order_of_mission(mission)
            .expect("an order")
            .to_string();
        core.settle_held(mission, &Settlement::Delivered).unwrap();
        core.begin_tick(&[input(carrier, 20.0, 0.0, true)]);
        assert!(
            !core.active_alarms().any(|a| a.source == order),
            "nothing stands on a settled order"
        );
        assert!(cleared(&core, order_alarm::HELD_CODE));
    }

    /// A restart reads the hold back from the ledger, and its alarm stands again.
    #[test]
    fn a_held_order_stands_again_after_a_restart() {
        let (core1, _host, carrier, mission) = held_transport();
        let mut core2 = core_with_world();
        core2.restore(through_the_ledger(&core1, &[]));
        core2.begin_tick(&[input(carrier, 20.0, 0.0, true)]);
        assert!(order_alarm_on(&core2, order_alarm::HELD_CODE, mission).is_some());
    }

    /// An order held because it overran its deadline stands as a Danger deadline
    /// alarm beside the hold; both clear once it is settled.
    #[test]
    fn an_order_held_over_its_deadline_stands_until_it_is_settled() {
        let mut core = core_with_world();
        core.set_payload_deadlines(PayloadDeadlines::from_pairs([("pallet".to_owned(), 1)]));
        let host = crate::host_queue::QueuedHost::new("order-sim", HostSystem::Simulator);
        core.set_host(Box::new(host));
        core.submit_order(transport_order(), "MES-HD").unwrap();
        let carrier = Uuid::new_v4();
        let d1 = core.begin_tick(&[input(carrier, 0.0, 0.0, true)]);
        let pickup = d1.dispatches[0].task_uuid;
        core.confirm_dispatch(pickup, carrier);
        core.finish_tick();
        let mut done = input(carrier, 10.0, 0.0, true);
        done.task_events.push(RobotTaskEvent::TaskStarted {
            robot_id: carrier,
            task_id: pickup,
        });
        done.task_events.push(RobotTaskEvent::TaskCompleted {
            robot_id: carrier,
            task_id: pickup,
        });
        let d2 = core.begin_tick(&[done]);
        let delivery = d2.dispatches[0].task_uuid;
        core.confirm_dispatch(delivery, carrier);
        core.finish_tick();
        for _ in 0..8 {
            core.begin_tick(&[input(carrier, 15.0, 0.0, false)]);
            if !core.held().is_empty() {
                break;
            }
        }
        let mission = core
            .held()
            .keys()
            .next()
            .expect("held over its deadline")
            .as_uuid();
        let deadline =
            order_alarm_on(&core, order_alarm::DEADLINE_CODE, mission).expect("deadline stands");
        assert_eq!(deadline.grade, AlarmGrade::Danger);
        assert_eq!(deadline.recovery, AlarmRecovery::Auto);
        assert!(order_alarm_on(&core, order_alarm::HELD_CODE, mission).is_some());

        core.settle_held(mission, &Settlement::Delivered).unwrap();
        core.begin_tick(&[input(carrier, 15.0, 0.0, true)]);
        assert!(order_alarm_on(&core, order_alarm::DEADLINE_CODE, mission).is_none());
        assert!(cleared(&core, order_alarm::DEADLINE_CODE));
    }

    /// Unreadable orders stand as one alarm that counts what is left, and clear
    /// once a person settled the last.
    #[test]
    fn unreadable_orders_stand_until_the_last_is_settled() {
        let mut core = core_with_world();
        let host = crate::host_queue::QueuedHost::new("order-sim", HostSystem::Simulator);
        core.set_host(Box::new(host));
        let (a, b) = (Uuid::new_v4(), Uuid::new_v4());
        core.note_unreadable_orders(vec![a, b]);
        let count = |core: &FleetCore| {
            core.active_alarms()
                .find(|x| x.code.as_str() == UNREADABLE_ORDERS_CODE && x.source == "fleet")
                .and_then(|x| x.params.get("count").cloned())
        };
        assert_eq!(count(&core).as_deref(), Some("2"));
        core.settle_unreadable(a, "MES-A", &Settlement::Unknown)
            .unwrap();
        assert_eq!(count(&core).as_deref(), Some("1"));
        core.settle_unreadable(b, "MES-B", &Settlement::Delivered)
            .unwrap();
        assert_eq!(count(&core), None);
        assert!(cleared(&core, UNREADABLE_ORDERS_CODE));
    }

    /// A fleet condition stands until it is cleared; a one-off fleet fact is
    /// noted and stands as nothing.
    #[test]
    fn a_fleet_condition_stands_and_a_fleet_fact_is_only_noted() {
        let mut core = core_with_world();
        core.stand_fleet_alarm(
            "fleet_standby_lost",
            Some(("m".to_owned(), BTreeMap::new())),
        );
        assert!(
            core.active_alarms()
                .any(|a| a.code.as_str() == "fleet_standby_lost")
        );
        core.stand_fleet_alarm("fleet_standby_lost", None);
        assert_eq!(core.active_alarms().count(), 0);
        assert!(cleared(&core, "fleet_standby_lost"));

        core.note_fleet_event("fleet_unclean_stop", "m".to_owned(), BTreeMap::new());
        assert_eq!(core.active_alarms().count(), 0);
        assert!(core.event_log().events().iter().any(|e| matches!(e,
            ProbeEvent::AlarmRaised { alarm_code, standing: false, .. }
                if alarm_code == "fleet_unclean_stop")));
    }
}
