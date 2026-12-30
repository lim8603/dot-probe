//! Fleet decision core: the I/O-free heart of the Dual-Loop tick. See ADR-015.
//!
//! [`FleetCore`] owns the orchestration brain (missions, the three plugins, the
//! event log, and the sim clock) and performs the *decision* half of a tick:
//! fold in robot events, allocate ready tasks to available robots, and decide
//! what to dispatch. It deliberately owns **no** robot sessions and touches
//! **no** channels — the caller gathers [`RobotInput`]s from wherever the
//! sessions live and applies the resulting [`TickDecision`].
//!
//! The caller is [`FleetRuntime`](crate::runtime::FleetRuntime): asynchronous, one
//! tokio actor per robot feeding the core over channels. Tests that script their
//! robots by hand drive the core directly.

use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::Arc;

use crate::overrides::{OverrideKind, Overrides};
use probe_alarm::{
    Alarm, AlarmCode, AlarmGrade, AlarmManager, AlarmOrigin, AlarmRecovery, AlarmTransition,
};
use probe_charger::{ChargeCommand, ChargerId, ChargerPort};
use probe_clock::{DeterminismLevel, SimClock};
use probe_event::types::{EventEnvelope, SimTime};
use probe_event::{EventLog, ProbeEvent};
#[cfg(test)]
use probe_fleet_interface::CONTRACT_VERSION;
use probe_fleet_interface::equipment::{HandshakeCause, HandshakeFailure};
use probe_fleet_interface::{
    AboardPayload, AlarmCategory as WireAlarmCategory, AlarmGrade as WireAlarmGrade,
    AlarmRecovery as WireAlarmRecovery, Capabilities, CapabilityId, ContactOffset, DoorPass,
    EquipmentStep, HeldRoute, HeldRouteReport, Interrupt, Kinematics, LinkMedium, LoadAboard,
    REJOIN_MAX_OFF_AXIS_RAD, REJOIN_REACH_M, ReclaimAction, ReclaimVerdict, ReleaseHeld,
    ReportedAlarm, RobotAnnounce, RobotFaultState, RobotRunState, RobotTaskEvent, TaskBinding,
    TaskSpec, TransferDirection, capability,
};
use probe_host_interface::{
    HostEndReason, HostEquipmentFailure, HostInterfacePort, HostOrder, HostOrderState,
    HostWithdrawal, OrderStatusReport,
};
use probe_orchestration::{
    Allocation, AllocationContext, Busy, DriveTimes, ExecutionPlan, PlaceEstimates, PlanError,
    PlanRequest, PlannerPort, RobotView, SchedulerPort, TaskView, TrafficContext, TrafficDecision,
    TrafficPort, ZoneOccupancy, ZoneRequest,
};
use probe_world::{
    BundleRef, Departure, Equipment, LayoutBundle, LegTimes, LinkShape, PathResult, PinnedProtocol,
    Port, ProtocolExecutor, RouteGraph, RouteNode, TravelTime, WorldError, Zone, ZoneTaxonomy,
    node_constraint,
};
use uuid::Uuid;

use crate::comms_config::LinkNotes;
use crate::dock_fit::{self, Dock};
use crate::drive_shadow::{
    Along, LinkBy, LinkKey, ON_LINK_M, Place, index_places, links_by_near, on_the_way, places,
    standing_off_route, standing_on, touching, whole_link,
};
use crate::ids::{MissionId, OrderId, TaskId};
use crate::mission::{Mission, MissionSpec, MissionState};
use crate::mission_book::MissionBook;
use crate::order::{
    CancelKind, Order, OrderIntent, OrderSource, OrderSpec, OrderState, OrderStep, RejectionReason,
    StepKind,
};
use crate::order_manager::{
    ClockReading, NAVIGATE, OrderManager, OrderOutcome, OrderRecord, PortMap, SOFTWARE_UPDATE,
    plan_missions,
};
use crate::payload_fit::{self, PayloadFacts};
use crate::payload_hold::{
    EndReason, EvidenceGrade, Grounds, HeldOutcome, Hold, HoldError, Judged, Located,
    PayloadEvidence, PayloadJudgement, PayloadPlace, Redirect, Settlement,
};
use crate::persist::{FleetPersistSnapshot, RecoveryPolicy, recovery_policy_for};
use crate::place_check::PlaceDoubt;
use crate::readiness::{ClockFrame, ClockLevel, ClockTolerance, Readiness, Unready};
use crate::robot_handover::{HandoverInput, HandoverTracker, InitIntent};
use crate::site_policy::{
    ChargeDone, ExceptionReport, GiveWayTo, HeldOnStop, LadenCancel, LadenYield, SitePolicy,
    TargetNaming, WorkDone,
};
use crate::task::{RouteSent, Task, TaskDag, TaskState};
use crate::template::{TemplateError, TemplateRegistry};
use crate::tick_times::{Lap, Phase, TickTimes};

/// Default Fleet tick period: 5 Hz. See ADR-015.
pub const DEFAULT_TICK_DT_MS: u64 = 200;

pub use probe_fleet_interface::policy::{DEFAULT_LOW_SOC, DEFAULT_TARGET_SOC};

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

/// How long (sim time) a restored mission waits for its robot to reclaim it, a robot not
/// heard since a restart keeps a way or work held for it before an alarm names it, and a
/// robot heard on none of its work is given. See [`FleetCore::set_claim_window_ms`].
pub const DEFAULT_CLAIM_WINDOW_MS: u64 = 120_000;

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
    /// Derived: where the nodes of the graph above lie, to snap a point to the
    /// nearest of them without reading them all. Shared, not held inline: the
    /// world rides in the fleet loop's future, which stays small.
    nearest: Arc<crate::node_grid::NodeGrid>,
    /// Derived: where the links of the graph above pass, to tell a point near
    /// one of them without reading them all. Shared for the same reason.
    links_near: Arc<crate::link_grid::LinkGrid>,
    /// Derived: where the links of the design pass, those switched off among them, to
    /// tell which a robot stands by. Shared for the same reason.
    drawn_links_near: Arc<crate::link_grid::LinkGrid>,
    /// What a route costs in time, here and in a plan request alike: how a
    /// robot of each drive grade spends time, and what stands in the way.
    costing: congestion::Costing,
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
    /// Derived: the doors on the route network, by placement id. See ADR-102.
    doors: Vec<DoorSpan>,
    /// Derived: one traffic zone per door, around its two sides and the way
    /// between, so one robot at a time works it: two asking it open from both
    /// sides at once would each wait on the other. Traffic only; the site's
    /// own zones are `zones`. See ADR-102.
    door_zones: Vec<Zone>,
    /// Derived: the box around each zone traffic arbitrates, in the order of
    /// [`Self::traffic_zones`]. A path that keeps out of a zone's box neither
    /// enters nor touches the zone, so it is not measured against it.
    traffic_boxes: Vec<ZoneBox>,
    /// Derived: where the zones of [`Self::traffic_zones`] lie, to tell the
    /// zones holding a point without reading them all. Shared, as
    /// [`Self::nearest`] is.
    zones_near: Arc<crate::zone_grid::ZoneGrid>,
    /// Derived: the zones in force no route crosses, with the nodes and links
    /// of the graph above they cover.
    keep_outs: Vec<KeepOut>,
    /// Derived: by the node they start from, the indices in `keep_outs` of the zones
    /// a link lies in. A route's every hop is judged each tick, so it is not to be
    /// looked up zone by zone.
    kept_from: HashMap<String, Vec<usize>>,
    /// Derived: the two-way lanes of the graph above, which traffic lets be
    /// driven one way at a time.
    lanes: Lanes,
    /// Derived: the ids of the wait nodes ([`Self::wait_nodes`]), sorted. Each
    /// idle robot asks every tick whether it stands on one, so they are not
    /// sifted out of the whole graph each time.
    wait_nodes: Vec<String>,
    /// Derived: the ids of the plain nodes a robot may step aside to
    /// ([`Self::yield_nodes`]), sorted, kept for the same reason.
    yield_nodes: Vec<String>,
    /// Derived: the links that start or end at each node of the design, for a robot
    /// standing short of a node to be read on the link it stands on
    /// ([`Self::standing_short_of`]) without a pass over every link.
    node_links: HashMap<String, Vec<crate::drive_shadow::LinkKey>>,
    /// Derived: the links of the graph above, by their `from` node and then their
    /// `to` node, for what goes by two nodes, as a release window over a route
    /// does, to read them without a pass over every link.
    hops: HashMap<String, HashMap<String, Hop>>,
    /// Derived from the design and the robots that drive it: the nodes traffic
    /// holds together. Worked out again for a new design or new robots, not for
    /// what is switched on: a robot on a link switched off under it is there still.
    node_pairs: crate::node_pairs::NodePairs,
    /// Derived the same way, off the tick: the stretches of links where robots
    /// on two of them interfere, for the drive shadow. See ADR-103.
    shadow: crate::drive_shadow::ShadowTable,
}

/// How a robot gets round a corner between two links, which sets what a route
/// costs it in time. See ADR-109.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DriveGrade {
    /// It stops on the node and turns on the spot. A robot that has not said
    /// how it drives is taken to.
    Pivots,
    /// It steers round the corner without turning on the spot.
    Steers,
}

/// How a robot of each drive grade spends time on a route. The fleet does not
/// hear a model's own figures, so one set stands for every robot of a grade.
/// See ADR-109.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GradeTimes {
    pub pivots: DriveTimes,
    pub steers: DriveTimes,
    /// Whether routes are costed by these times. Off, a route is the shortest
    /// in metres, and how soon a robot reaches its work is its route's metres
    /// read at the cruise speed.
    pub by_time: bool,
}

/// What of the network a robot's routes may take beyond what every robot may,
/// and how it drives them: curved links driven along their curve, the doors it
/// can pass, and its drive grade. See ADR-096, ADR-102 and ADR-109.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Reach {
    pub follows_curves: bool,
    pub grade: DriveGrade,
    /// The PIO modules the robot passes a door over. Empty for one that does
    /// not read the doors on its route: given one, it would drive into the
    /// door shut.
    pub door_pios: Vec<&'static str>,
}

/// The nodes and links closed to a route, by id and sorted (see
/// [`WorldContext::closed_for`]).
type Closed = (Vec<String>, Vec<String>);

/// A node a robot can set off for, the metres it drives to reach it, and the
/// start of the link it reaches it along when it stands on one (see
/// [`WorldContext::exits`]).
type Exit = (String, f64, Option<String>);

/// The costs of routes to one goal from every node, with what was closed to
/// them and the reading of what stood in the way: worked out again only once
/// either changes (see [`WorldContext::costs_back`]).
#[derive(Debug, Clone)]
struct RouteCosts {
    closed: Closed,
    busy: Arc<congestion::Busyness>,
    costs: Arc<HashMap<String, f64>>,
    /// The same search by link, for a robot standing on one; empty with
    /// routes costed by metres, where the turn at the node ahead is not costed.
    legs: Arc<LegTimes>,
}

/// How a wait node stands to a robot's model, in the order a robot is sent to
/// one: a node set aside for its model before one any model may use. See
/// ADR-104.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum WaitTier {
    /// The node's model list names the robot's model.
    Own,
    /// No model list limits the node.
    Open,
}

/// A door on the route network: an equipment placement whose ports have the
/// robot run a protocol that passes a door, one on each side, and the links
/// between the two sides' nodes the robot drives through holding its lines up.
/// See ADR-102.
#[derive(Debug, Clone)]
struct DoorSpan {
    equipment_id: String,
    sides: [DoorSide; 2],
    /// The links between the two sides' nodes, each with the side it is
    /// entered from.
    links: Vec<(String, usize)>,
    /// Whether both sides' ports can be worked now. A door that cannot is
    /// closed to every robot: driven into without its handshake, it stays shut.
    usable: bool,
}

/// One side of a [`DoorSpan`].
#[derive(Debug, Clone)]
struct DoorSide {
    port: String,
    node: String,
    /// The PIO module the side's protocol speaks over; `None` for a medium no
    /// robot carries a module for, which no robot passes.
    pio: Option<&'static str>,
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
    /// `links` by the nodes they run from and to, each with whether it is one of
    /// `entering`.
    ways: HashMap<String, HashMap<String, bool>>,
    /// The zone's id.
    zone: String,
}

/// A hop of a robot's route ahead that it may no longer drive (see
/// [`FleetCore::switched_off_ahead`]).
#[derive(Debug)]
struct ClosedHop {
    /// The route index of the node it starts at.
    start: usize,
    /// How far (m) the robot is from that node along its route.
    way: f64,
    /// Whether the robot is on the hop already.
    on_it: bool,
    /// The zone that closes it; `None` for a link switched off.
    zone: Option<String>,
}

/// Where a robot standing mid-link is to go, for the zones the rest of the link
/// may take it into ([`WorldContext::exits`]).
#[derive(Debug, Clone, Copy)]
enum Bound<'a> {
    /// To this node, or to work at this port: a restricted zone holding it lets the robot in.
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
    /// The robot models each charger's type lists, by placement id; a placement
    /// that lists none has no entry.
    charge_models: HashMap<String, Vec<String>>,
    /// The protocol versions the solution pinned, by protocol id: the bodies a
    /// robot runs at the ports that name them. See ADR-085.
    protocols: HashMap<String, PinnedProtocol>,
    /// What the robots on this world must have switched on: the layout bundle
    /// of `graph`, worked out once when the world is built. The bytes are not
    /// kept; [`WorldContext::layout_bundle`] makes them again. See ADR-087.
    layout: Option<BundleRef>,
}

impl WorldContext {}

/// How much wider than its zone a [`ZoneBox`] is on every side (m): far beyond
/// the rounding of where a path meets a zone's edge on a site's coordinates,
/// so a path outside the box is outside the zone however that is worked out.
const ZONE_BOX_SLACK_M: f64 = 1e-6;

/// The box around a zone's polygon, [`ZONE_BOX_SLACK_M`] wider on every side:
/// a path that keeps out of it neither enters nor touches the zone, so the
/// path need not be measured against the zone's edges.
#[derive(Debug, Clone, Copy)]
struct ZoneBox {
    min: [f64; 2],
    max: [f64; 2],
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

/// What the fleet has let a robot that drives by releases drive of its route:
/// the try of the task it is for, the furthest route index let go, the number
/// of the release that last moved it, the least it may hold, the door passes
/// it must not stop inside, since when (sim ms) the robot has said it holds
/// less, and the name of the route the indices count in, as the route's head
/// holds it. It only ever grows. See ADR-103 and ADR-113.
#[derive(Debug, Clone)]
struct RouteRelease {
    task: Uuid,
    attempt: u32,
    until: usize,
    revision: u32,
    floor: usize,
    doors: Vec<(usize, usize)>,
    short_since: Option<u64>,
    route_hash: String,
}

impl RouteRelease {
    /// The interrupt that lets the robot drive as far as this release says. The
    /// fleet lets a robot drive up to a node, never between two: no robot says it
    /// stops on a link yet. See ADR-113.
    fn interrupt(&self) -> Interrupt {
        Interrupt::Release {
            task_id: self.task,
            attempt: self.attempt,
            revision: self.revision,
            released_until: u32::try_from(self.until).unwrap_or(u32::MAX),
            released_beyond_mm: 0,
            route_hash: self.route_hash.clone(),
        }
    }
}

/// The way a robot may be driving with no route held for it: the route, the task it is
/// for and the furthest index let go. Its task ended while it was not heard, while
/// it last said it was on it, or before it said whether it took it, and it may not have
/// heard it end and drives on to the end of what it was let drive; or it did not say where
/// it is, having stopped anywhere on that way; or the fleet was restarted, and what the
/// robot was let drive is read back before the robot is heard. Node holds keep that way
/// until the robot is heard to say where it is and no longer runs the task. See ADR-103.
///
/// The try and what the route was sent with name it: a restart takes it back for the
/// robot that still drives it. A row written without them names no try of an order's
/// work.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
struct UnheardWay {
    task: Uuid,
    /// See [`RouteHead::behind`]. A row written without it says nothing of that link.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    behind: Option<String>,
    route: Vec<String>,
    until: usize,
    #[serde(default)]
    attempt: u32,
    #[serde(default)]
    sent: RouteSent,
}

impl UnheardWay {
    /// The nodes the robot was let drive to, in order.
    fn driven(&self) -> &[String] {
        self.route.get(..=self.until).unwrap_or(&self.route)
    }
}

/// Work decided for a robot and not sent, for want of the ledger's record of it.
#[derive(Debug)]
struct HeldForLedger {
    task: Uuid,
    /// The way decided for it, as a sent one is kept.
    way: Option<UnheardWay>,
}

/// One robot's way ahead this tick, for growing its release once traffic has
/// judged: the zones it holds by its release, the window it may have where
/// nothing stops it, the first zones ahead it asked for and the node short of
/// them, the first node past those zones it leaves them by (the route's last
/// where it ends in them; 0 with no zones ahead), and the node short of the
/// zones after those.
#[derive(Debug)]
struct ReleaseStep {
    robot: Uuid,
    /// The robot is let no further than it was, and asks for nothing: it is called back or
    /// its drive is called off ([`FleetCore::cancel_out`]), it is not believed where it says
    /// it is, or nothing tells yet what it would meet on its way (see
    /// [`FleetCore::shadow_judges`]).
    stays: bool,
    held: Vec<String>,
    window: usize,
    /// Whether the window reaches past a row of nodes the robot may not stand
    /// on: it is let on to the window's end or not at all.
    row: bool,
    first: Option<(usize, Vec<String>)>,
    exit: usize,
    beyond: Option<usize>,
}

/// What a robot waits for in traffic, which [`FleetCore::by_wait`] orders the
/// robots' turns by.
#[derive(Debug, Clone, PartialEq, Eq)]
enum WaitedFor {
    /// The first zones ahead it asks for.
    Zones(Vec<String>),
    /// The node it was held short of.
    Node(String),
}

/// One robot's turn in this tick's traffic, taken in the order
/// [`FleetCore::by_wait`] puts them: one that drives by releases, with its
/// way ahead; one stopped and let go by Pause and Resume, with the zones its
/// next hop asks for; or one off every node with no route yet, with the zones on
/// its way onto its first node, whose move goes out later in the tick.
#[derive(Debug)]
enum TrafficTurn {
    Release(ReleaseStep),
    Hop(Uuid, Vec<String>),
    SetOff(Uuid, Vec<String>),
}

/// A link by its ends, `(from, to)`.
type LinkEnds = (String, String);

/// Where a robot at `position` stands on the network: the node it is at, or,
/// at none, the links it stands by, as far off as traffic holds or the drive
/// shadow read a robot on a link. Read once a tick, and read again for a robot
/// that has moved since. The links are read with it only for a robot that has
/// no route, whose holds need them every time, and for any other only when it
/// is asked (`None` until then): a robot driving its route is read along its
/// route instead.
#[derive(Debug, Clone)]
struct Spot {
    position: (f64, f64),
    node: Option<String>,
    by: Option<Vec<LinkBy>>,
}

/// What each robot holds of the route network this tick.
///
/// Nodes, by id: the node it stands at, the two ends of the link it drives,
/// and for a robot that drives by releases every route node from the one it
/// last left up to the end of its release. A release is let go only up to the
/// node short of another robot's, so no two robots are ever let drive to one
/// node; the links between held nodes are held with them. A node held is held
/// with the nodes that interfere with it ([`partners`](Self::partners)), so no
/// other robot is let drive to those either, and a link held with the nodes
/// off it its way reaches ([`link_partners`](Self::link_partners)): a curve
/// bulges out past its ends. A robot on such a node is not let onto the link.
/// See ADR-105.
///
/// Lanes, by [`Lanes`] index, each with the way it is held: by every robot
/// that drives it next, its held nodes taking in a link onto the lane or the
/// lane next past the end of its release, the way that link runs; both ways by
/// a robot standing inside it or at one of its ends with no way on to read (at
/// the end of its route, or with no route), which may come back through it,
/// and by one let drive to the end of its route there, from when it is. A
/// robot passing a lane's end by another way does not hold the lane. A lane
/// held one way is let go the same way only, so robots follow one another
/// through it and none meets another head-on where neither can pass, nor
/// waits at one end for the node of a robot at the other that comes back
/// through it. See ADR-103.
#[derive(Debug, Default)]
struct NodeHolds {
    nodes: HashMap<String, Vec<Uuid>>,
    /// Node id → the robots that hold it beside a node they hold, each with
    /// that node: they hold it only against the robots they would interfere
    /// with there.
    beside: HashMap<String, Vec<(Uuid, String)>>,
    /// Node id → the robots that hold it beside a link they drive, each with
    /// that link: they hold it only against the robots they would interfere
    /// with there.
    beside_links: HashMap<String, Vec<(Uuid, LinkEnds)>>,
    lanes: HashMap<usize, Vec<(Uuid, Option<bool>)>>,
    /// Link → the robots that have stopped on it, each with where along it. Any other on a
    /// link holds the nodes at its ends, which keeps the rest off the link; these do not (see
    /// [`Self::take_where_it_stopped`]).
    stopped_on: HashMap<LinkKey, Vec<(Uuid, Place)>>,
    /// The links each robot stands on with no route, for which alone it holds their lanes both
    /// ways: it sets off by a node at an end of such a link, and only once nobody holds that.
    stood_on: HashMap<Uuid, Vec<LinkKey>>,
    /// The robots on their way aside, out of the way of others. See [`Self::leads_away`].
    giving_way: HashSet<Uuid>,
    /// The lane each robot waits at the start of, let drive no way into it. See
    /// [`Self::comes_after`].
    at_start_of: HashMap<Uuid, usize>,
    /// The place of each robot that waits in the order they began to. See
    /// [`FleetCore::by_wait`].
    turns: HashMap<Uuid, u64>,
    /// Node id → the nodes it interferes with, and for which robots.
    partners: Arc<HashMap<String, Vec<crate::node_pairs::Partner>>>,
    /// Link → the nodes off it a robot driving it interferes with, and for
    /// which robots, one driving the link and the other on the node.
    link_partners: Arc<crate::node_pairs::LinkPartners>,
    /// Robot → its outline in `partners`; a robot not here has none known.
    outlines: HashMap<Uuid, usize>,
    /// Node id → the robots charging in the dock it is the entry node of:
    /// other robots may drive through it, but no release of theirs ends on it,
    /// as a robot stood there would keep the charging one from backing out.
    kept_clear: HashMap<String, Vec<Uuid>>,
}

/// Where a route is first held by another robot: the index to stop short of,
/// those robots, and whether it is a lane they hold the other way rather than
/// the node itself.
#[derive(Debug)]
struct Held {
    index: usize,
    holders: Vec<Uuid>,
    kind: WaitKind,
}

/// The links of a route graph from one node to another: mostly one.
#[derive(Debug, Clone)]
struct Hop {
    /// The top speed (m/s) of the first as authored, [`UNLIMITED_LINK_SPEED_MPS`] with none.
    speed_mps: f64,
    ids: Vec<String>,
}

/// The two-way lanes of a route graph: each run of links driven both ways
/// whose inner nodes join no other way. Two robots meeting head-on in one
/// could pass neither each other nor back. See ADR-103.
#[derive(Debug, Clone, Default)]
struct Lanes {
    /// Per directed link on a lane, by its end nodes: the lane and whether the
    /// link runs the lane's own way, from its first node to its last.
    links: HashMap<String, HashMap<String, (usize, bool)>>,
    /// Per inner node of a lane, that lane.
    inner: HashMap<String, usize>,
    /// Per node a lane ends at, those lanes, each with whether the lane's own
    /// way runs toward that end.
    ends: HashMap<String, Vec<(usize, bool)>>,
}

/// Where a robot holding a move last made progress, and since when (sim ms).
/// A new route's task starts the count again.
#[derive(Debug, Clone, Copy)]
struct DriveWatch {
    task: Option<Uuid>,
    at: Option<(f64, f64)>,
    theta: f64,
    since_ms: u64,
    /// `None` while the robot gets on.
    blocked: Option<Blocked>,
}

/// How near the end of its way for work of an order a robot came that the fleet called off it,
/// to send it aside or round, and for how long it has come no nearer. Driving aside and back, or
/// round and round, a robot moves all the time and its work does not.
#[derive(Debug, Clone)]
struct SentOff {
    task: Uuid,
    /// Where that work goes: sent elsewhere, it has another way.
    to: Option<String>,
    /// The least of that way it has had left to drive, m.
    left_m: f64,
    /// For how long it has come no nearer, ms, but for the time it stood for a reason of its own.
    /// Of no meaning before it is called off again, with [`times`](Self::times) at none.
    no_nearer_ms: u64,
    /// Up to when that is counted, sim ms.
    counted_to: u64,
    /// How often the fleet has called the work off for other robots in that time.
    times: u32,
    /// The robots it was last sent off for, as people read them.
    holders: String,
}

/// Where a robot stopped that has not got [`stalls::STALL_CLEAR_M`] from there
/// since, and when (sim ms).
#[derive(Debug, Clone, Copy)]
struct Blocked {
    at: Option<(f64, f64)>,
    since_ms: u64,
}

impl Blocked {
    /// Whether a robot at `here` has got on from where it stopped.
    fn left_by(self, here: Option<(f64, f64)>) -> bool {
        self.at
            .zip(here)
            .is_some_and(|(at, here)| (here.0 - at.0).hypot(here.1 - at.1) > stalls::STALL_CLEAR_M)
    }
}

/// Whose a robot's route is, what it was sent with and where the robot stood
/// when given it, beside the route itself.
#[derive(Debug, Clone)]
struct RouteHead {
    /// The task the route was planned for: a robot's word on how far it has got
    /// counts only for that task, not for one it reports a frame late.
    task: Uuid,
    /// Where the robot stood when given the route, or where it first said it did
    /// after it. A robot that does not say how far it has got drives from here
    /// straight to the route's first node.
    from: Option<[f64; 2]>,
    /// Whether the robot has been seen past the route's first node: at it, or
    /// off the straight way to it by more than [`APPROACH_SLACK_M`]. Once seen, it
    /// stays so for the route.
    past_first: bool,
    /// Whether this is the route the robot was sent. One the fleet planned
    /// afresh for a restored drive the ledger kept no route of is not: the
    /// robot drives the route it was sent, and the index and release it
    /// reports point into that one, so they are not read into this. A robot
    /// that says what route it holds is read by that instead (see
    /// [`Self::is_the_robots`]).
    heard: bool,
    /// The start node of the link the robot stood on as it was sent, where it drives that
    /// link to the route's first node and the route does not hold it: what the robot is
    /// sent names no link it did not come along whole. Its place shows that link as long
    /// as the fleet knows it, and this does once the fleet does not.
    behind: Option<String>,
    /// The try of the task the route was sent on.
    attempt: u32,
    /// What the route was sent with beside its nodes.
    sent: RouteSent,
    /// The route's name ([`route_hash`](probe_fleet_interface::route_hash)): every release of the route carries
    /// it, and a robot that holds the route gives it back. See ADR-113.
    hash: String,
}

impl RouteHead {
    /// Whether this is the route `input`'s robot drives, so that the index and
    /// release it reports count in it. A robot that says what route it holds
    /// holds this one when it names the same try and route; one that does not
    /// say is taken to hold what it was sent. See ADR-113.
    fn is_the_robots(&self, input: &RobotInput) -> bool {
        match input.held_route.as_ref() {
            None => self.heard,
            Some(said) => said
                .route
                .as_ref()
                .is_some_and(|held| held.attempt == self.attempt && held.hash == self.hash),
        }
    }
}

/// How far past a node's arrival radius a robot still stands at the node, in
/// metres. A robot halts as it comes within the radius, so a robot that has
/// arrived stands on the circle's edge, its reported pose a hair either side
/// of it: judged on the radius alone, a robot stopped at a node may stand at
/// none, and what it holds or blocks goes unread.
pub(crate) const NODE_AT_SLACK_M: f64 = 0.05;

fn distance(a: &[f64; 2], b: &[f64; 2]) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

/// One zone's live occupancy and reservation, as [`FleetCore::zone_states`]
/// reports it for the fanout. Domain-side shape; [`crate::wire::ZoneLive`] is the
/// client-facing mirror assembled in `serve`.
///
/// No `Eq`: a door zone carries its outline in metres.
#[derive(Debug, Clone, PartialEq)]
pub struct ZoneState {
    /// World/overlay zone id.
    pub zone_id: String,
    /// Robots physically inside the polygon.
    pub occupants: Vec<Uuid>,
    /// Robots granted entry that have not crossed in yet.
    pub reserved: Vec<Uuid>,
    /// The outline of a zone the fleet draws itself (a door's), which no
    /// overlay holds for the console to draw; `None` for the site's own zones.
    pub polygon: Option<Vec<[f64; 2]>>,
}

/// Producer label for emitted events.
const PRODUCER: &str = "fleet";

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
/// the robot keeps after being told to stop (`ended_kept`). Or it moves on automatic with
/// no order of the fleet's, whichever of these it says of its work, and `no_task` where
/// it says it has none: `moved_m` and the parameters beside it are there then. See
/// ADR-051.
const TASK_MISMATCH_CODE: &str = "robot_task_mismatch";

/// Ended tasks remembered after their work leaves memory.
const ENDED_TASK_RETENTION: usize = 4096;

/// How long a robot may still report a task it was told to stop before it is
/// for a person (sim ms).
pub const ENDED_TASK_GRACE_MS: u64 = 5_000;

/// A stop the fleet told a robot for an ended task the robot reported.
///
/// The grace runs from the first report heard after the stop, not from the
/// stop: a robot whose link dropped as it was told has not heard it, and
/// until it is heard again its report is the one it sent before.
#[derive(Debug, Clone, Copy)]
struct EndedStop {
    /// The robot's last-heard mark (`HandoverInput::heard_wall_ms`) when it
    /// was told. Only compared: a newer report changes it.
    heard: Option<i64>,
    /// When (sim ms) the first report newer than the stop came, if one has;
    /// the stop itself where the robot has no mark.
    since: Option<u64>,
}

/// How long a robot that would otherwise stand for good, held in a ring of
/// waits or idle in a held robot's way, stands at the node where the fleet
/// already changed its course before it is changed there again (sim ms). A
/// second change at one node risks a second turn in a row and the robot's
/// place with it (ADR-106 D2), but a robot left to stand for good holds the
/// robots behind it; a minute is long enough for another robot of a ring to
/// be sent round first.
const SAME_NODE_CHANGE_AFTER_MS: u64 = 60_000;

/// How long (sim ms) a robot on its way reports a protective field breached
/// before the idle robot nearest ahead of it is moved aside. The robot moves
/// on by itself once the field has stayed clear a few seconds, and a person
/// walking past clears it in about as long; an idle robot never does.
const FIELD_STOP_PUSH_AFTER_MS: u64 = 10_000;

/// How long (sim ms) a robot that cannot drive on by itself stands before those
/// behind it go round it: a stop released at once, or a link that drops for a
/// moment, is over by then, and turning robots off their way for it would cost
/// them more than the wait.
const STOPPED_AFTER_MS: u64 = 10_000;

/// How long (sim ms) a robot's key must have been on automatic before the
/// fleet moves it back onto the network: the person who drove it by hand has
/// time to step away. A robot first heard on automatic waits as long, as one
/// just put on the network by hand would. See ADR-107.
const REJOIN_AFTER_AUTO_MS: u64 = 10_000;

/// How long a robot may report holding still otherwise than traffic holds it
/// before it is sent the hold again, and how often after that (sim ms): past
/// the frame that may still precede a Pause or Resume just sent, sparse enough
/// not to flood the log. See ADR-088 D5.
const HOLD_RESEND_EVERY_MS: u64 = 1_000;

/// How long an idle robot that found no free wait node it may use stays where
/// it is before it looks again: a site short of wait nodes would otherwise
/// cost a route search to every wait node, per such robot, every tick.
const WAIT_RETRY_MS: u64 = 5_000;

/// The braking a release window allows for (m/s²): the fleet does not hear
/// a robot's own, so it takes a gentle one.
const RELEASE_DECEL_MPS2: f64 = 0.5;

/// How late a release may reach a robot (ms): two fleet ticks and the radio.
const RELEASE_LATENCY_MS: u64 = 2 * DEFAULT_TICK_DT_MS + 200;

/// The top speed a release window allows for on a link that names none (m/s).
const UNLIMITED_LINK_SPEED_MPS: f64 = 2.0;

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
///
/// It stands too, `variant` `not_localized`, on a robot that has not been localized
/// for the drive-stall limit: the fleet cannot tell where on the network it is, its
/// work waits, and no protocol makes the robot say so with an alarm of its own.
const OFF_GRAPH_CODE: &str = "off_graph";

/// What a robot says of where it is does not add up: a place farther from the last than
/// it can drive in the time (`jumped`), or one that goes on while it says it stands
/// (`speed_disagrees`). Its place is not taken meanwhile, so it is sent nowhere and
/// both places are kept from others. A `Warning` that goes once its place holds; where
/// it comes again and again, a `Danger` until a person has seen to the robot and
/// released it as they do its circuit breaker. See ADR-103.
pub const POSITION_IMPLAUSIBLE_CODE: &str = "robot_position_implausible";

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

/// A robot's wireless signal has been weak for a while, by the site's threshold for
/// its kind of link. It only tells where the coverage is thin: nothing the fleet
/// decides reads the signal. It clears once the signal is above the threshold by
/// [`WEAK_LINK_MARGIN_DB`], or the robot is out of contact, which its comms alarm
/// says. See ADR-110.
pub const LINK_WEAK_CODE: &str = "robot_link_weak";

/// How far above its threshold a signal must be before [`LINK_WEAK_CODE`] clears, dB,
/// so one at the threshold does not raise and clear it again and again.
pub const WEAK_LINK_MARGIN_DB: i32 = 5;

/// What the reports of one robot say of its signal, as [`LINK_WEAK_CODE`] is judged.
#[derive(Debug, Clone, Copy)]
struct SignalWatch {
    /// How many reports were read by now: a report is judged once.
    heard: u64,
    medium: LinkMedium,
    /// Since when (sim ms) each report said a signal below the threshold.
    weak_since: Option<u64>,
    /// Since when (sim ms) no report said a signal.
    unsaid_since: Option<u64>,
}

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

/// A robot lists the loads it handles, and a payload its model takes by the roster is
/// not among them. Work with that payload is not given to it, other work is, until its
/// list or the model's slots are put right.
pub const LOAD_TYPE_UNLISTED_CODE: &str = "robot_load_type_unlisted";

/// A robot says it works its slots by name, and does not name those its model has by the
/// roster. It is taken for a robot of one slot and told none, until its own model file or
/// the robot model is put right.
pub const DECK_MISMATCH_CODE: &str = "robot_deck_mismatch";

/// A robot that names its boot has not announced that boot within
/// [`ANNOUNCE_GRACE_MS`](crate::readiness::ANNOUNCE_GRACE_MS). It clears once
/// the announcement comes. A robot out of contact stands the comms alarm
/// instead.
pub const ROBOT_NOT_ANNOUNCED_CODE: &str = "robot_not_announced";

/// Alarm code standing on a robot that reports a task of the fleet's and whose
/// word on the route it holds for it the fleet could not settle within the
/// grace. Its `variant` says how: `no_answer` (asked, no fitting answer came),
/// `mismatch` (its answer did not hash to the name it gives, named a node the
/// layout lacks, or was for another try than the fleet's) or
/// `none_while_executing` (it says it holds no route), for work of a mission,
/// which is called off to go out again. On a move of the fleet's own it says
/// what becomes of the move: `own_move_resent` (the fleet sends it again once
/// the robot stands) or `own_move_left` (it does not: a person sees to the
/// robot). Its `cause` says how in either case:
/// `no_answer`, `mismatch` or `none`. It clears once the robot holds the route
/// the fleet does, or is off the task. See ADR-113.
pub const ROUTE_UNCONFIRMED_CODE: &str = "robot_route_unconfirmed";

/// A robot drove through a door and could not get it closed behind it. Raised
/// against the door, not the robot, which drives on: the door is out of order,
/// and the next robot through it still uses it, an open door answering as one
/// opened. It clears once a robot gets the door closed behind it, or a person
/// says they saw it closed ([`FleetCore::confirm_door_closed`]). See ADR-102.
pub const DOOR_LEFT_OPEN_CODE: &str = "door_left_open";

/// A person said a door is closed, and no [`DOOR_LEFT_OPEN_CODE`] stands
/// against it: there is nothing to confirm.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("no door_left_open alarm stands against this door")]
pub struct DoorNotLeftOpen;

/// How many doors left open the fleet remembers having taken, so a report a
/// robot's frames repeat is taken once. A robot repeats one only for
/// [`crate::snapshot::BRIEF_ALARM_HOLD`], so a short memory is enough.
const DOORS_LEFT_SEEN_CAP: usize = 256;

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

/// A person held the reset button on the robot's panel for a system reset and
/// the robot refused it, for the reason its `variant` names. Noted on the
/// timeline so the operator sees why the robot did not restart. Nothing later
/// would clear it, so it stands as no alarm. See ADR-090.
pub const SYSTEM_RESET_REFUSED_CODE: &str = "robot_system_reset_refused";

/// The robot took a system reset a person asked for at its panel: its process
/// ends for its agent to start it again. Noted on the timeline once per boot, so
/// the silence and the start-up check that follow read as asked for. Nothing
/// later would clear it, so it stands as no alarm. See ADR-090.
pub const SYSTEM_RESET_CODE: &str = "robot_system_reset";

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

/// A charging robot's `SoC` rose faster than any charger delivers: by
/// [`SOC_JUMP`] within [`SOC_JUMP_WINDOW_MS`]. The reading cannot be trusted,
/// so a person checks the robot's battery management. The charge goes on: the
/// value may be wrong, but no harm has shown. It clears once the robot next
/// charges to its target. See ADR-085.
pub const CHARGE_SOC_JUMP_CODE: &str = "robot_charge_soc_jump";

/// A robot on its way to charge is late: at the rate it drains it would reach
/// its charger below [`TRIP_ARRIVE_FLOOR_SOC`] (`short`), or it has gone
/// [`TRIP_STALL_MS`] without getting closer (`stalled`), and no free charger
/// is reached sooner. It keeps its charger: let go, it would stand at the end
/// of the queue again. It clears once the robot reaches the charger or its
/// cycle ends. Its grade rises with the charge as
/// [`CHARGE_HELD_LADEN_CODE`]'s does. See ADR-085.
pub const CHARGE_TRIP_LATE_CODE: &str = "robot_charge_trip_late";

/// A robot on its way to charge gave its charger up to one that needs it
/// more, and queues again (see [`FleetCore::hand_over_charger`]). Noted on the
/// timeline; it stands as no alarm, as nothing is wrong. See ADR-085.
pub const CHARGE_HANDED_OVER_CODE: &str = "robot_charge_handed_over";

/// A robot drove on over a link switched off under it, or one whose end node
/// was, or into a zone switched on that routes keep out of (`variant` = `zone`):
/// it was on it, or too near to stop short of it, when that was switched
/// (see [`FleetCore::steer_off_switched`]). Noted on the timeline for the
/// person who switched it; it stands as no alarm. See ADR-068.
pub const SWITCHED_OFF_PASSED_CODE: &str = "robot_passed_switched_off";

/// A robot let its drive go because the fleet changed its route on the way.
/// `variant` says why: `robots` stand in its way, or have `stopped` there
/// (`holders`), a `link` ahead was switched off (`from`, `to`), a `zone`
/// switched on closes it (`zone` too), a `door` would not open (`door`), or it
/// `gives_way` to `holders` at `node`. A change that ends a wait on traffic
/// also says where the wait was (`nodes`, `link`, `zones`) and, where it can
/// be told, the traffic case it was the shape of (`case`). Noted on the
/// timeline once the robot answers, so a change that never reached it leaves
/// nothing; it stands as no alarm. See ADR-103.
pub const ROUTE_CHANGED_CODE: &str = "robot_route_changed";

/// A robot's `SoC` fell off the charger faster than any battery drains: by
/// [`SOC_JUMP`] within [`SOC_JUMP_WINDOW_MS`], as a battery swap, a correction
/// of its battery management or a reset of its state makes. Its drain reading
/// starts again from the new level (see [`FleetCore::read_drain`]). Noted on
/// the timeline for a person to tell which it was; it stands as no alarm.
pub const SOC_FELL_CODE: &str = "robot_soc_fell";

/// A heard robot has not said its charge for [`SOC_UNKNOWN_AFTER_MS`], at a site
/// with a charger. It takes no new work while this stands, and one that never said
/// its charge takes none from the start (see [`FleetCore::charge_unknown`]). It
/// clears with the next charge reported. See ADR-114.
pub const SOC_UNKNOWN_CODE: &str = "robot_soc_unknown";

/// A robot needs charging and has had no charge cycle for
/// [`CHARGE_WAITING_AFTER_MS`], for none of the reasons the other charge alarms
/// name (a payload aboard, no charger it fits, a stopped or failed charge, a
/// fault): every charger it fits is taken (`no_free_charger`), it waits for a
/// charger handed to it (`handed`), it is moving aside or to a wait node
/// (`moving_aside`), or the solution is stopped and none is sent (`stopped`). It is not wrong in itself, as chargers are fewer than
/// robots, but a robot whose battery runs down unseen stops the line it
/// stands in. It clears once the robot starts a charge cycle or no longer
/// needs one. Its grade rises with the charge as [`CHARGE_HELD_LADEN_CODE`]'s
/// does. See ADR-085.
pub const CHARGE_WAITING_CODE: &str = "robot_charge_waiting";

/// The `SoC` (12 %) below which a robot on its way to charge is taken to reach
/// its charger too late: about five minutes of drain above the band a robot
/// stops in for its battery by default (8 %). See [`CHARGE_TRIP_LATE_CODE`].
pub const TRIP_ARRIVE_FLOOR_SOC: f64 = 0.12;

/// The `SoC` a robot standing [`CHARGE_TRIP_LATE_CODE`] for a short trip must
/// be taken to reach its charger with before the alarm clears: two hundredths
/// above [`TRIP_ARRIVE_FLOOR_SOC`], so an estimate hovering at the floor as the
/// robot drives on does not raise and clear it judgement after judgement.
pub const TRIP_ARRIVE_CLEAR_SOC: f64 = TRIP_ARRIVE_FLOOR_SOC + 0.02;

/// The first wait before a robot whose charge its safety policy stopped is sent
/// to charge again. See [`CHARGE_STOPPED_CODE`].
const CHARGE_RETRY_FIRST_MS: u64 = 5 * 60 * 1000;

/// The first wait before a robot whose charge cycle failed is sent to charge
/// again. Shorter than a stop's: what failed is more often passing, such as a
/// blocked aisle or a busy charger, and the robot still needs the charge. See
/// [`CHARGE_FAILED_CODE`].
const CHARGE_FAILED_RETRY_FIRST_MS: u64 = 30 * 1000;

/// A robot's load sensor reads the opposite of the payload the fleet expects
/// aboard it, while it has no work under way: a payload the fleet does not know
/// of (`unexpected`), or none where it remembers one (`missing`). It is given no
/// new work, pinned or not, and clears once the two agree. See ADR-035
/// Amendment 2.
pub const PAYLOAD_MISMATCH_CODE: &str = "robot_payload_mismatch";

/// The charge (0.0–1.0) at which [`CHARGE_HELD_LADEN_CODE`] becomes a `Danger`:
/// where a robot by default starts driving at half speed for its battery.
pub const CHARGE_HELD_DANGER_SOC: f64 = 0.15;

/// Alarm code standing on a robot held where it stands because its software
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
/// for the drive-stall limit: a stop nothing else names. Over a wait on traffic
/// it says where (`nodes`, `link`, `zones`) and, where it can be told, the
/// traffic case the wait is the shape of (`case`). See ADR-085.
pub const DRIVE_STALLED_CODE: &str = "robot_drive_stalled";

/// Alarm code standing, as a warning, on each of two robots the drive shadow
/// paused for each other: each stands on the way the other was let on, which
/// traffic was to keep apart. Cleared once either is resumed. See ADR-103.
pub const SHADOW_HEAD_ON_CODE: &str = "traffic_shadow_head_on";

/// Alarm code standing, as a warning, on a robot that does not heed the speed
/// caps traffic sends it: it does not say it holds one, or drives over the one
/// it says it holds. Traffic caps it no more for as long as it stands. See
/// ADR-103.
pub const SPEED_CAP_UNHEEDED_CODE: &str = "traffic_speed_cap_unheeded";

/// How long a robot holding a move may make no progress before
/// [`DRIVE_STALLED_CODE`] stands, unless the site sets another.
pub const DEFAULT_DRIVE_STALL_TIMEOUT_MS: u64 = crate::drive_stall_config::DEFAULT_TIMEOUT_S * 1000;

/// How long (sim ms) a robot may stay blocked before its [`DRIVE_STALLED_CODE`]
/// rises to `Danger`, unless the site sets another.
pub const DEFAULT_DRIVE_STALL_DANGER_AFTER_MS: u64 =
    crate::drive_stall_config::DEFAULT_DANGER_AFTER_S * 1000;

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

/// Alarm code of robots whose counters rows wait untaken in the ledger in the
/// thousands: the Solution is not reading them. See ADR-091.
pub const COUNTERS_UNTAKEN_CODE: &str = "fleet_counters_untaken";

/// How many counters rows the Solution has not taken robots hold, as far as
/// [`COUNTERS_UNTAKEN_CODE`] is concerned. The keeper of the rows counts it;
/// it lives here so the tick judges it in a build without the ledger.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CountersBacklog {
    /// Robots holding at least the alarm's threshold of untaken rows.
    pub robots: usize,
    /// The most untaken rows one robot holds, when any is at the threshold.
    pub most: usize,
    /// Robots at the cap, whose oldest rows are being dropped.
    pub at_cap: usize,
    /// The counts are not of now: the ledger's count failed (it may hold rows
    /// no count saw), or the ledger is gone and the counts are carried over
    /// from its last count.
    pub stale: bool,
}

/// Alarm code of a stored emergency stop latch the fleet has not read past its
/// grace: nothing is dispatched or resumed until it is. See ADR-088.
pub const ESTOP_LATCH_UNREAD_CODE: &str = "fleet_estop_latch_unread";

/// Alarm code of an emergency stop engage or release the fleet database did not
/// take: a restart now would not see it. See ADR-088.
pub const ESTOP_LATCH_NOT_SAVED_CODE: &str = "fleet_estop_latch_not_saved";

/// Alarm code of a stop for the solution still waiting, past
/// [`LONG_WAIT_AFTER_MS`], on work under way, charging or robots being moved.
/// A `Caution`: the stop ends on its own once they do; the counts say what a
/// person may end sooner.
pub const STOP_WAITING_CODE: &str = "fleet_stop_waiting";

/// Alarm code of a reserved world still waiting, past [`LONG_WAIT_AFTER_MS`],
/// on what runs on the current one. A `Caution`, as [`STOP_WAITING_CODE`].
pub const WORLD_SWAP_WAITING_CODE: &str = "fleet_world_swap_waiting";

/// How long a stop or a reserved world may wait on what still runs before it
/// stands as an alarm: longer than a mission or a charge usually takes to
/// end, so a wait past it is one a person should see.
pub const LONG_WAIT_AFTER_MS: u64 = 10 * 60 * 1000;

/// A history sink the tick writes every pass to, apart from the order ledger.
/// Each is best-effort for the control loop, so it never stalls a tick, but a
/// sink that stops taking writes stands as an alarm rather than a log line: the
/// span it misses is gone for good.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HistorySink {
    /// The Redis live tail of rewind (ADR-003 layer 2).
    RewindTail,
    /// The MCAP segment recording, the seekable history (ADR-042).
    Recording,
    /// The ops-history index behind the daily counts and lists (ADR-056).
    OpsIndex,
}

/// Alarm code standing while a drive is held back because no route reaches its
/// target from where its robot is. Admission found a route, so the world has
/// changed since (a node or link switched off) or the robot starts where none
/// begins; the drive is planned again every tick rather than failed, so the
/// order is not lost to something that may pass. One whose payload may be aboard
/// is held for a person where no way at all leads there for [`REFUSAL_HOLD_AFTER_MS`].
pub const ROUTE_UNAVAILABLE_CODE: &str = "fleet_route_unavailable";

/// Alarm code standing once a drive has been held back longer than the
/// drive-stall limit because every route to its target runs through idle
/// robots with no wait node to be moved aside to. The drive waits rather than
/// drive up to them and stand in the way of others; it goes once one of them
/// takes work or a wait node frees. See ADR-104.
pub const ORDER_BEHIND_IDLE_CODE: &str = "fleet_order_behind_idle";

/// Alarm code standing while a task at an equipment port is held back because
/// the port has the robot run a protocol the world carries no body for. Sending
/// it would put the robot into the equipment without its handshake, so it waits
/// for a world that carries the body.
pub const PORT_PROTOCOL_MISSING_CODE: &str = "fleet_port_protocol_missing";

/// Alarm code standing while a pick or drop is held back because the robot its
/// mission is bound to lacks the PIO module the port's protocol medium asks
/// for. A world swapped in after the robot was bound can bring a protocol it
/// cannot run. The work is not handed to another robot: the payload may be
/// aboard this one, and then the work is held for a person after
/// [`REFUSAL_HOLD_AFTER_MS`].
pub const ROBOT_PIO_MISSING_CODE: &str = "fleet_robot_pio_missing";

/// Raised for a robot that has kept refusing work sent to it for
/// [`REFUSAL_ALARM_AFTER_MS`]: the work goes to another robot that can do it, and
/// otherwise waits, its order open, until the robot takes it or the upstream withdraws the
/// order. Work whose payload the robot has, or may have, the upstream may not withdraw: that
/// is held for a person once the robot has refused it for [`REFUSAL_HOLD_AFTER_MS`], and the
/// hold's alarm takes this one's place. Clears once nothing it refused is still offered to it.
pub const DISPATCH_REFUSED_CODE: &str = "fleet_dispatch_refused";

/// A restore left unfinished orders in the ledger that this fleet version could
/// not read; it stands until a person settles each.
pub const UNREADABLE_ORDERS_CODE: &str = "fleet_unreadable_orders";

/// Alarm code standing on a robot whose circuit breaker has tripped: it failed
/// its work enough times in a row that the fleet gives it none, pinned work to
/// it included. Clears when the breaker does, by a success, a resumed hold or a
/// person releasing it.
pub const BREAKER_TRIPPED_CODE: &str = "robot_circuit_breaker_tripped";

/// How long a robot may keep refusing work before [`DISPATCH_REFUSED_CODE`]
/// stands: a robot taking its handover or fetching its layout refuses for a
/// moment and then takes the work, which is not a person's matter.
const REFUSAL_ALARM_AFTER_MS: u64 = 10_000;

/// How long a robot may keep refusing work whose payload it has, or may have, before
/// the work is held for a person, whatever its reason; and how long such work may lack what
/// does not come by itself ([`BlockedWork`]). Longer than
/// [`REFUSAL_ALARM_AFTER_MS`]: held, the work does not go on by itself once the robot
/// would take it, so what passes by itself is given the time to.
const REFUSAL_HOLD_AFTER_MS: u64 = 60_000;

/// How long a person could have had work held before it is said that they may
/// ([`FleetCore::can_hold`]): work passes through that for a moment between any two steps.
const HOLD_OFFERED_AFTER_MS: u64 = 3_000;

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
/// a site's setting ([`crate::intake_config`]) because a fixed value that suits a
/// small fleet is a guard smaller than a large fleet it guards. See ADR-043.
pub const DEFAULT_MAX_LIVE_ORDERS: usize = 200;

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

/// Why work its robot came back without failed.
const LOST: &str = "the robot came back without this work";

/// The work a tick's allocation left waiting that a robot on its way to a wait
/// node may be called back for.
struct LeftWaiting {
    /// The tasks naming no robot that no robot took.
    free: Vec<TaskView>,
    /// The robots on their way to a wait node that work names.
    named: Vec<Uuid>,
}

/// The tasks a tick held back instead of dispatching, by why.
#[derive(Default)]
struct HeldBack {
    /// Drives no route reaches.
    unroutable: Vec<(Uuid, PlanError)>,
    /// Tasks at a port whose protocol body the world lacks.
    unworkable: Vec<(Uuid, MissingProtocol)>,
    /// Picks and drops whose robot lacks the port's PIO module.
    unequipped: Vec<(Uuid, &'static str)>,
    /// Those of `unroutable` no way leads to however the floor clears (see
    /// [`FleetCore::has_no_way`]).
    wayless: Vec<Uuid>,
    /// The nodes idle robots with no wait node to go to stand on, each with
    /// its robot (see [`FleetCore::idle_with_nowhere`]): drives keep off them,
    /// or wait.
    idle: BTreeMap<String, Uuid>,
    /// Drives every route of which runs through `idle`, with the robots there.
    behind_idle: Vec<(Uuid, Vec<Uuid>)>,
    /// Drives whose robot may not be sent now: it stands off every node with the
    /// way to its first node held (see [`FleetCore::first_leg_held`]), or has not
    /// announced its boot (see [`may_be_sent`]).
    not_yet: Vec<Uuid>,
}

/// What a robot off every node waits for before it is sent on its way: the node
/// it would drive to first, with the robots there, and the zones on the way.
/// See [`FleetCore::first_leg_held`].
#[derive(Debug, Clone)]
struct FirstLeg {
    node: Option<NodeWait>,
    zones: Vec<ZoneWait>,
}

/// A drive held back because every route to its target runs through idle
/// robots with no wait node to go to (see [`FleetCore::idle_with_nowhere`]).
#[derive(Debug, Clone)]
struct BehindIdle {
    /// Since when (sim ms) it has been held.
    since_ms: u64,
    /// The idle robots its route ran through.
    robots: Vec<Uuid>,
    /// When (sim ms) it is offered again while they all still stand so.
    retry_ms: u64,
}

/// A world waiting to replace the current one (ADR-039 Amendment 4).
struct ReservedWorld {
    world: WorldContext,
    planner: Box<dyn PlannerPort>,
    chargers: Vec<Box<dyn ChargerPort>>,
    /// Whether the connected robots hold its layout, or the wait for them is
    /// over: until then it waits. Judged by the runtime, which hears the
    /// robots' layouts; ready until it says otherwise. See ADR-087 D4.
    layouts_ready: bool,
}

/// Restored missions under way that no robot has reclaimed by reporting them
/// yet (ADR-051).
#[derive(Debug)]
struct UnclaimedWork {
    /// Sim time from which the claim window runs; `None` until the handover.
    since_ms: Option<u64>,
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
    /// Robots being moved onto the new route network before the swap, and those that may be
    /// driving a way it does not draw the same with no word from them, sorted.
    pub parking: Vec<Uuid>,
}

pub use probe_fleet_interface::policy::UnstartedOnStop;

/// An idle robot the fleet sends to a node outside any mission: before a
/// reserved swap, to a node that stands on the new route network (ADR-039
/// Amendment 4), or once charged, off its charger to a wait node (ADR-095).
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
struct ParkMove {
    /// The synthetic navigate task's id.
    task: Uuid,
    /// The node it drives to.
    node: String,
    /// Whether the robot accepted the dispatch (until then it is re-emitted).
    accepted: bool,
    /// Whether the node was chosen as one reached without passing another
    /// robot's route end ([`OthersEnds::KeepOff`]): re-emitted, the move keeps
    /// off the ends held then as well. A robot moved out of the way may have
    /// had its place chosen past such an end, and keeps to its own nodes.
    keeps_off_ends: bool,
    /// Whether the robot moves to give way to robots it faced (see
    /// [`FleetCore::give_way`]), whatever work it let go for it. It is called to
    /// nothing else until it has: stopped at the end of its release, it may still
    /// stand in their way. A move sent again under another id is still one.
    #[serde(default)]
    aside: bool,
}

/// Where a robot that gives way moves: a wait node, reached keeping off what
/// the robots it faced hold.
#[derive(Debug, Clone, PartialEq)]
struct GiveWay {
    node: String,
    off: KeepOff,
}

/// The order in which the robots of a ring are asked to give way, first
/// first: the least urgent order, then a robot that carries nothing, then the
/// one that has waited less, then the lowest id. See ADR-103.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct YieldRank {
    /// The order's priority.
    priority: crate::order::OrderPriority,
    laden: bool,
    /// How long it has waited at the node it stands short of.
    waited_ms: u64,
    robot: Uuid,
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
    /// Whether the robot was heard again after going `silent` but not yet
    /// steadily. Its report is current and read as such; it is not `available`,
    /// and its comms alarm stands until this clears.
    pub settling: bool,
    /// People took the robot off the roster, it is not heard any more or says that it is on
    /// another map, and the fleet holds nothing for it (see [`FleetCore::holds_nothing_for`]):
    /// it stands nowhere here, and nobody is to look for it. Heard again on this map, it is
    /// where it says.
    pub carried_off: bool,
    /// Whether the robot has reported since the fleet registered it. Until it
    /// has, it is neither silent nor settling, and everything else here that a
    /// report brings is a placeholder: it says nothing of what the robot runs,
    /// holds or has dropped.
    pub heard: bool,
    /// Doubts on the robot's link and how far it was heard steadily since,
    /// readable however long ago the doubt was.
    pub link: crate::session::LinkMarks,
    /// The kind of link the latest report came over and its signal (dBm), as the robot
    /// read them; `None` when it said either of them not. Only alarms are read from it.
    /// See ADR-110.
    pub signal: Option<(LinkMedium, i32)>,
    /// Whether the circuit breaker has tripped this robot (excluded from dispatch).
    pub tripped: bool,
    /// The last state of charge the robot said (0.0–1.0), `NaN` before it ever
    /// did — drives the fleet energy policy's low-`SoC` detection.
    pub battery: f64,
    /// Whether the latest report says it. While it does not, the last one said
    /// stands and [`SOC_UNKNOWN_CODE`] counts.
    pub battery_said: bool,
    /// The 2D position (metres) in the robot's latest report, which means nothing
    /// while the robot is not [`localized`](Self::localized). Read
    /// [`place`](Self::place) or [`place_now`](Self::place_now) instead.
    pub position: (f64, f64),
    /// Whether `position` means anything now (`agvPosition.localized`).
    /// A robot that is not localized is nowhere the fleet can route from, which is
    /// why order admission checks it (ADR-034 `PositionUnknown`).
    pub localized: bool,
    /// Where the robot stood by its last localized report, or by what a restart
    /// read back of it; `None` for one that never said. Read [`place`](Self::place).
    pub last_place: Option<(f64, f64)>,
    /// What the fleet makes of the place the latest report gave. One it does not
    /// believe leaves the robot not [`localized`](Self::localized), and is kept from
    /// other robots beside the place it is known at.
    pub placing: crate::place_check::Placing,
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
    /// The task the robot answered it takes, while no report it made after that answer is
    /// in. Read with the report by [`said_on`](Self::said_on).
    pub answered: Option<Uuid>,
    /// How far along the route of [`reported_executing`](Self::reported_executing)
    /// the robot says it has got: the index of the route node it drives to next.
    /// `None` when it does not say. See ADR-051.
    pub route_next: Option<usize>,
    /// How the robot drives now: its speed and the limits it reports it
    /// drives by. The drive shadow reads how far it covers before it stands.
    pub drive: crate::drive_shadow::DriveNow,
    /// The release the robot says it holds for that route: its number and how
    /// far it lets the robot drive, the node and the distance past it. `None`
    /// when it does not say. See ADR-103 and ADR-113.
    pub release: Option<ReleaseHeld>,
    /// What the robot says of the route it holds. `None` when it does not say:
    /// such a robot is read by where it stands and is never asked for its
    /// route. See ADR-113.
    pub held_route: Option<HeldRouteReport>,
    /// The robot's answers, come since the last tick, to the fleet's questions
    /// about the route it holds. Not task events: they are about no task's
    /// progress, and are checked against [`held_route`](Self::held_route)
    /// before they are used. See ADR-113.
    pub route_answers: Vec<RouteAnswer>,
    /// The flow cap the robot says it holds for that task. `None` when it
    /// holds none or does not say. See ADR-103.
    pub speed_cap: Option<probe_fleet_interface::SpeedCapHeld>,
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
    /// The alarms the robot's latest report carried, without the ones
    /// [`reported_alarms`](Self::reported_alarms) holds on after a later report
    /// dropped them. A held alarm is not what the robot said with the fault of
    /// that report, so the fault is checked against these.
    pub frame_alarms: Vec<ReportedAlarm>,
    /// The robot's reported fault axis (`RobotStateUpdated::fault`), paired with
    /// [`frame_alarms`](Self::frame_alarms) so the fleet can check the
    /// invariant the contract only *declares* — alarms non-empty ⟺ fault ≠ None
    /// (ADR-055). A report that breaks it (healthy yet alarming, or faulted
    /// with no alarm) is a `robot_state_mismatch` the control plane raises.
    pub reported_fault: RobotFaultState,
    /// The robot's load sensor as its latest report gives it: `Some(true)` a
    /// payload on board, `Some(false)` none, `None` not reported.
    pub reported_load: Option<bool>,
    /// What each slot's own sensor reads as the robot's latest report gives it; empty from a
    /// robot that does not work its slots by name.
    pub reported_slot_loads: Vec<probe_fleet_interface::SlotLoad>,
    /// The robot's last reading of a payload's identifier, as its latest report to
    /// carry one gives it: the same reading comes on every tick. See ADR-115.
    pub last_scan: Option<probe_fleet_interface::ScanReport>,
    /// The doors the robot reported it drove through and could not get closed,
    /// in recent frames: the same report may come on more than one tick. See
    /// ADR-102.
    pub doors_left_open: Vec<probe_fleet_interface::DoorLeftOpen>,
    /// The system resets the robot reported it refused, in recent frames, each
    /// with the boot of the frame that carried it: the same report may come on
    /// more than one tick. See ADR-090.
    pub system_reset_refusals: Vec<crate::snapshot::BootRefusal>,
    /// Whether the robot's latest report said it took a system reset and its
    /// process is ending. Kept while it is silent: it is what the silence means.
    pub ending_for_system_reset: bool,
    /// Whether the robot says that it holds its task and does not stand on the task's
    /// route, as a person moved it, and waits for another. Its own word alone: the fleet
    /// does not judge it by where the robot stands. See ADR-018.
    pub awaits_route: bool,
    /// Whether the robot says that it has work left which
    /// [`reported_executing`](Self::reported_executing) may not name: free to go again, it may
    /// drive on for that by itself.
    pub work_left: bool,
    /// Whether the robot reports a protective field breached: it stands until
    /// the field stays clear. An observation, not a fault. See ADR-097.
    pub field_violation: bool,
    /// Whether the robot's key is on automatic. A robot just turned back to it
    /// is not moved until a person has had time to step away. See ADR-107.
    pub automatic: bool,
    /// The robot does not say which way its key is, as one that no longer hears its mode
    /// switch: not on automatic, and no word that a person has it either.
    pub mode_unsaid: bool,
    /// The robot model's longer footprint side (m), from the declaration; `None`
    /// when not entered. Sets the off-graph tolerance.
    pub longer_side_m: Option<f64>,
    /// The robot model's body and field margin, from the declaration; `None`
    /// when a side is not entered. Sets which nodes traffic holds together.
    /// See ADR-105.
    pub footprint: Option<crate::node_pairs::Footprint>,
    /// The robot's model (Solution `robot_models.id`), from the declaration;
    /// `None` when the Solution did not send it. Says where the robot may wait.
    /// See ADR-104.
    pub model_id: Option<String>,
    /// The robot's side of the handover. See ADR-088.
    pub handover: HandoverInput,
}

/// A robot's answer to a question about the route it holds
/// ([`RobotTaskEvent::RouteReport`]): the task the route is held for, what its
/// state frame says of the route, and the route's nodes. All empty when it
/// holds none.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RouteAnswer {
    pub task: Option<Uuid>,
    pub route: Option<HeldRoute>,
    pub nodes: Vec<String>,
}

impl RouteAnswer {
    /// The answer `event` carries, or the event back when it is about a task.
    ///
    /// # Errors
    /// Hands back an event that is no [`RobotTaskEvent::RouteReport`].
    pub fn of(event: RobotTaskEvent) -> Result<Self, RobotTaskEvent> {
        match event {
            RobotTaskEvent::RouteReport {
                task_id,
                route,
                nodes,
                ..
            } => Ok(Self {
                task: task_id,
                route: route.map(|route| *route),
                nodes,
            }),
            event => Err(event),
        }
    }
}

impl RobotInput {
    /// Where the fleet knows the robot to stand: where it last said it did while
    /// localized. `None` for one that never did, which stands nowhere the fleet
    /// knows, least of all at the origin.
    ///
    /// Whatever is kept from other robots for where this one stands is read from
    /// here. A robot that lost its pose, starts up or is not heard has not moved for
    /// that, and letting its place go would send another robot into it. See ADR-103.
    #[must_use]
    pub fn place(&self) -> Option<(f64, f64)> {
        self.place_now().or(self.last_place)
    }

    /// Where the robot says it stands now; `None` while it is not localized.
    ///
    /// Whatever sets the robot itself off is read from here: a move from a place it
    /// is no longer sure of could lead anywhere. See ADR-103.
    #[must_use]
    pub fn place_now(&self) -> Option<(f64, f64)> {
        self.localized.then_some(self.position)
    }

    /// The task the robot last said it is on: the one it answered it takes, until a report
    /// it made after that answer is in, else the one its latest report names.
    ///
    /// Whether a robot is off a task is read from here. A report from before its answer
    /// names no task either, and the robot may have set off since.
    #[must_use]
    pub fn said_on(&self) -> Option<Uuid> {
        self.answered.or(self.reported_executing)
    }

    /// The index of the last route node the robot says it holds a release up to,
    /// whatever distance it holds past it; `None` when it does not say. See
    /// ADR-103.
    #[must_use]
    pub fn released_until(&self) -> Option<usize> {
        self.release
            .and_then(|held| usize::try_from(held.until).ok())
    }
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

/// A change to what the fleet remembers aboard a robot that no person made, for the robot
/// payload ledger. See ADR-035 Amendment 2.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PayloadMark {
    /// The robot.
    pub robot: Uuid,
    /// Whether it carries a payload from here on, in whichever slot.
    pub aboard: bool,
    /// The order whose ending made the change; `None` for one a slot's sensor made.
    pub order: Option<Uuid>,
    /// What the slots it changed hold from here on; none for a robot of one slot.
    pub slots: Vec<SlotMark>,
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

/// A robot the fleet parked for a software update is ready, for the I/O layer to
/// hand to Solution. See ADR-048.
///
/// Emitted when the fleet takes the robot's `software-update` hold — the robot
/// has driven to its service point, stands with no task, there or at the
/// charger where a charge it needed first ended, and is out of the pool — and
/// again while no outcome comes. It goes out once the ledger holds the hold.
/// Carries only what the fleet knows and Solution needs: the robot's id and the
/// release the order asked for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateReadySignal {
    /// The robot's instance id (`robot_instances.id`).
    pub robot_id: Uuid,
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
    /// Tasks a robot no longer holds that its session still remembers, as
    /// `(robot, task)`: work the fleet ended this tick, or a task that is not
    /// the robot's live work. The robot's session forgets each, or the robot
    /// would read as busy with work it does not have.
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
    /// that cannot recover a binding on their own (ADR-052), `"named":
    /// {mission: robot}` for every robot an order named, and the order's
    /// `"ending"` once a mission of it ended with others still going.
    pub bindings: serde_json::Value,
    /// Every line the order's work has made so far for the record of payload instances,
    /// oldest first of each mission. They follow from the rest of the row and are written
    /// with it, so no ledger holds the work without its lines.
    pub moves: Vec<crate::payload_moves::PayloadMove>,
}

/// What tells whether an order's [`OrderLedgerRow`] may have changed since it
/// was last shaped, with no row shaped: the revisions of its record and of its
/// missions, and what its bindings hash to. A row that changed has a stamp that
/// changed; a stamp can change over a row that did not.
///
/// Records and missions change only where their revisions move (see
/// [`Stamped`](crate::stamped::Stamped)). Bindings change with the robots that
/// report, which no revision follows, so they are read each time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LedgerStamp {
    record: u64,
    missions: u64,
    bindings: u64,
}

/// What a tick hands the order ledger: every order the core holds with its
/// stamp, and the rows of those the ledger asked for by their stamps.
#[derive(Debug, Clone, Default)]
pub struct LedgerOffer {
    /// Every order held, oldest first.
    pub stamps: Vec<(Uuid, LedgerStamp)>,
    /// The rows of the orders asked for, oldest first.
    pub rows: Vec<OrderLedgerRow>,
    /// Every row of what the fleet decided about its robots that no report
    /// brings back (see [`FleetCore::fleet_state_rows`]); `None` where the
    /// offer leaves those rows as they were.
    pub fleet_state: Option<Vec<crate::persist::FleetStateRow>>,
    /// The changes ending orders made to the robots' payload memory since the
    /// last offer, oldest first. They go with the rows they belong to: a fleet
    /// that dies between two commits would leave an order ended and its payload
    /// forgotten.
    pub payload_marks: Vec<PayloadMark>,
    /// The orders waiting raised since the last offer, oldest first.
    pub priority_raises: Vec<PriorityChange>,
    /// The payloads set off to the site's put-away port since the last offer, oldest first.
    pub put_aways: Vec<SentToPutAway>,
}

/// A payload that is not its order's, on its way to the site's put-away port.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SentToPutAway {
    /// The order whose robot took it on.
    pub order: Uuid,
    /// Its mission.
    pub mission: Uuid,
    /// The robot that has it.
    pub robot: Uuid,
    /// The port it goes to.
    pub place: String,
    /// What the robot waited with it for.
    pub cause: EndReason,
}

/// Stage of one robot's fleet-managed charge cycle. The fleet pins charging to
/// the specific low-`SoC` robot by driving it directly here, outside the
/// operator-mission scheduler path.
///
/// ```text
/// Dispatching → EnRoute → Docking → Charging → Releasing → (done)
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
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
    /// Sim time of the first refusal in this run of them. It and the two below move on with
    /// the clock while the robot is not asked, so what lies between them is time it refused.
    since_ms: u64,
    /// The same of the first refusal in the run from which on it gave [`reason`](Self::reason)
    /// each time.
    reason_since_ms: u64,
    /// The same of the last refusal heard.
    last_ms: u64,
    /// The wait after the last refusal.
    wait_ms: u64,
    /// Sim time the work may go out again.
    next_ms: u64,
    /// Sim time as of which it is judged whether the robot was asked.
    seen_ms: u64,
    /// The robot could take no work since: whether it still refuses this is not known.
    unasked: bool,
}

impl Refusal {
    /// For how long (ms) the robot is heard to have refused the work. What it would say now
    /// is not known, so the time since its last refusal is none of that.
    fn lasted_ms(&self) -> u64 {
        self.last_ms.saturating_sub(self.since_ms)
    }

    /// [`Self::lasted_ms`] for the reason it gives now.
    fn reason_lasted_ms(&self) -> u64 {
        self.last_ms.saturating_sub(self.reason_since_ms)
    }

    /// Whether the work may go out again at `now_ms`: once the wait is over, and where the
    /// refusal `may_hold` it, once out of its turn as each limit is reached that it is judged
    /// by. A robot that would take the work by then does, and one that still refuses is a
    /// person's matter with no wait more.
    fn is_due(&self, now_ms: u64, may_hold: bool) -> bool {
        let limits = [
            (self.since_ms, REFUSAL_ALARM_AFTER_MS),
            (self.reason_since_ms, REFUSAL_ALARM_AFTER_MS),
            (self.since_ms, REFUSAL_HOLD_AFTER_MS),
        ];
        let mut limits = limits.iter().map(|(since, limit)| since + limit);
        self.unasked
            || self.next_ms <= now_ms
            || may_hold && limits.any(|at| self.last_ms < at && at <= now_ms)
    }

    /// Leaves the time up to `now_ms`, in which the robot was not asked, out of how long it
    /// has refused.
    fn pass_over(&mut self, now_ms: u64) {
        let ms = now_ms.saturating_sub(self.seen_ms);
        self.since_ms += ms;
        self.reason_since_ms += ms;
        self.last_ms += ms;
    }
}

/// Work that does not go out for want of what does not come by waiting: its robot lacks the
/// PIO module the port asks for, or no way at all leads to where it is to go.
#[derive(Debug, Clone, Copy)]
struct BlockedWork {
    /// The alarm that stands for it.
    code: &'static str,
    /// Sim time since which each decision found it so. It moves on with the clock over the
    /// ticks that decided nothing of it, as while its robot could not have gone either.
    since_ms: u64,
    /// Sim time of the last decision, or of the last tick passed over.
    seen_ms: u64,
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
    /// Where the robot stood as the fleet first asked it to charge, or last said it did.
    docked_at: Option<(f64, f64)>,
    /// Sim time (ms) and `SoC` when the fleet first saw it charging, the rate
    /// it charges at is read from.
    charging_from: Option<(u64, f64)>,
    /// Let go short of its target for work no other robot could take
    /// (see [`FleetCore::release_charging_for_work`]): while it frees
    /// itself, it counts for that work.
    for_work: bool,
    /// Sim time (ms) and `SoC` the charge last rose by
    /// [`CHARGE_RISE_MIN`] from (see [`FleetCore::watch_charge_progress`]).
    rise_from: Option<(u64, f64)>,
    /// Sim time (ms) and `SoC` the current jump window began at.
    jump_from: Option<(u64, f64)>,
    /// A jump was read in this charge: it is no normal charge, so its end does
    /// not clear [`CHARGE_SOC_JUMP_CODE`]. See ADR-085.
    jumped: bool,
    /// The watch on its way to the charger.
    trip: TripWatch,
}

/// A jump in a charging robot's `SoC` (see [`CHARGE_SOC_JUMP_CODE`]).
#[derive(Debug, Clone)]
struct SocJump {
    charger: ChargerId,
    from: f64,
    to: f64,
    /// How long the rise took, sim ms.
    within_ms: u64,
}

/// The least `SoC` a charging robot is let go at for work no other robot can
/// take, unless the site's policy says otherwise: well above where it is sent
/// to charge, so a robot let go works a while before it needs a charger again
/// rather than coming straight back. The drive to a charger on a busy site
/// takes longer than charging the last fifth, so a short charge costs more
/// trips than it saves.
pub use probe_fleet_interface::policy::DEFAULT_RELEASE_FOR_WORK_SOC as WORK_FROM_CHARGE_SOC;

/// How long (sim ms) a charge may go without its `SoC` rising by
/// [`CHARGE_RISE_MIN`] before the fleet ends it as failed. Longer than the
/// robot's own watch, which is to judge first; the fleet's is for a robot whose
/// own watch is missing or has stopped. See ADR-085.
const CHARGE_NOT_RISING_MS: u64 = 10 * 60 * 1000;

/// The `reason` of a charge the fleet ended as failed for not rising.
const CHARGE_NOT_RISING: &str = "soc_not_rising";

/// A rise in `SoC` past which a charge has risen faster than a charger
/// delivers, within [`SOC_JUMP_WINDOW_MS`]. See [`CHARGE_SOC_JUMP_CODE`].
const SOC_JUMP: f64 = 0.10;

/// The window (sim ms) a rise of [`SOC_JUMP`] is judged in.
const SOC_JUMP_WINDOW_MS: u64 = 60_000;

/// How long (sim ms) a robot is watched off the charger before its drain
/// rate is read: sooner, one reading of `SoC` moves the rate by more than the
/// drain does.
const DRAIN_READ_AFTER_MS: u64 = 60_000;

/// A drain reading under way for one robot. See [`FleetCore::read_drain`].
#[derive(Debug, Clone, Copy)]
struct DrainReading {
    /// Sim time (ms) and `SoC` the reading began at.
    at: u64,
    from: f64,
    /// Sim time (ms) the robot was last heard at and where it then stood.
    last_ms: u64,
    last_xy: Option<(f64, f64)>,
    /// The fleet's arrival mark of the report that was
    /// ([`HandoverInput::heard_wall_ms`](crate::robot_handover::HandoverInput::heard_wall_ms)).
    last_heard: Option<i64>,
    /// How long (sim ms) of the reading the robot moved.
    moving_ms: u64,
}

/// How often (sim ms) a robot on its way to charge is judged: each judgement
/// routes it to its charger.
const TRIP_CHECK_MS: u64 = 5_000;

/// How much longer than its route a trip to the charger is taken to last, for
/// the waits traffic adds on the way.
const TRIP_SLACK: f64 = 1.5;

/// How long (sim ms) a robot on its way to charge may go without getting
/// [`TRIP_STALL_GAIN_S`] closer before its trip counts as stalled: past an
/// ordinary wait for traffic, well short of the drain to the floor.
const TRIP_STALL_MS: u64 = 3 * 60_000;

/// A late robot is sent to another free charger only when that one is reached
/// in at most this share of the time left to its own…
const TRIP_SWITCH_SHARE: f64 = 0.75;

/// …and at least this many seconds sooner: a switch costs a stop and a new
/// route, worth it only for a clear gain.
const TRIP_SWITCH_GAIN_S: f64 = 60.0;

/// How long (sim ms) a heard robot may leave its charge unsaid before
/// [`SOC_UNKNOWN_CODE`] stands: well past the seconds a robot takes at start to
/// first read its battery management.
pub(crate) const SOC_UNKNOWN_AFTER_MS: u64 = 60_000;

/// How long (sim ms) a robot may need charging with no charge cycle before
/// [`CHARGE_WAITING_CODE`] stands: past the ticks between one cycle ending and
/// the next starting.
const CHARGE_WAITING_AFTER_MS: u64 = 60_000;

/// Why a robot on its way to charge is late. See [`CHARGE_TRIP_LATE_CODE`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TripLate {
    /// It would reach its charger below [`TRIP_ARRIVE_FLOOR_SOC`].
    Short,
    /// It has gone [`TRIP_STALL_MS`] without getting closer.
    Stalled,
}

/// The watch on a robot's way to its charger. See
/// [`FleetCore::watch_charge_trip`].
#[derive(Debug, Clone, Default)]
struct TripWatch {
    /// Sim ms the trip was last judged.
    checked_ms: Option<u64>,
    /// The fewest seconds to the charger read since it last got closer, and
    /// when (sim ms) that was read.
    best: Option<(u64, f64)>,
    /// What the last judgement found: why it is late, the seconds left and the
    /// `SoC` it would arrive with.
    late: Option<(TripLate, f64, f64)>,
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

/// A zone a robot traffic holds waits for, and the robots it waits on there.
#[derive(Debug, Clone)]
struct ZoneWait {
    zone: String,
    /// The other robots standing in the zone.
    standing: Vec<Uuid>,
    /// The other robots let into the zone this tick that have not entered it.
    /// A robot let in asks again every tick until it crosses, so this tick's
    /// grants name every one still on its way.
    granted: Vec<Uuid>,
}

/// The node a robot that drives by releases is held short of, the other
/// robots it waits for, and what of theirs it waits for. See ADR-103.
#[derive(Debug, Clone)]
struct NodeWait {
    node: String,
    holders: Vec<Uuid>,
    kind: WaitKind,
}

/// What a robot held short of a node waits for there.
#[derive(Debug, Clone, PartialEq, Eq)]
enum WaitKind {
    /// The node, which the others hold: standing at it, driving the link to
    /// it, or let drive to it.
    Node,
    /// The node a two-way lane starts at, which they hold the other way.
    Lane,
    /// The link on from the node, alongside or across which their bodies
    /// would pass too close: they stand by it or were let drive by it. See
    /// [`crate::drive_shadow`].
    Shadow(crate::drive_shadow::LinkKey),
}

/// How a robot that does not drive on closes a node or a link to another (see
/// [`FleetCore::closed_yet`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Closes {
    /// Until the other goes, or it is moved aside.
    ForNow,
    /// Until a person sees to it.
    ForGood,
}

/// The nodes robots hold and the links they shut, by robot.
type KeptBy = BTreeMap<Uuid, KeepOff>;

/// Whether a robot that bars a way could be moved out of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Aside {
    /// Not one to move: it has work, or takes none.
    NotIdle,
    /// Idle, and no node clears it out of the way.
    Nowhere,
    /// Idle, and there is a node to move it to.
    Somewhere,
}

/// How a robot barred a way when another was last held by it there, or went back to it.
#[derive(Debug, Clone)]
struct BarredThen {
    aside: Aside,
    /// What the other was held by it for, as the fleet looked for a node to move it to: asked
    /// so again, the answer changes only as such a node comes free. `None` where the other has
    /// not been held by it there, and any node counts.
    held: Option<Arc<InTheWay>>,
}

/// The robots that bar a node or a link, each with how it did.
type HeldFrom = BTreeMap<Uuid, BarredThen>;

/// What a robot sent round others was held by on the ways it has tried.
#[derive(Debug, Clone, Default)]
struct WaysTried {
    /// The task it tried them for.
    task: Uuid,
    /// The links it was held short of.
    held_on: BTreeSet<LinkKey>,
    /// What it was sent back to though a robot barred it, and what an idle robot bars that
    /// could not be moved, each with the robots that barred it then. It goes back
    /// to none of them while one of those bars it still and has nowhere to be moved to, or is
    /// as it was then (see [`BarredThen`]): barred by another, by one there is a place for now,
    /// or by one that has work since, it is worth a try.
    in_vain: BTreeMap<Barred, HeldFrom>,
}

/// The drive of a robot that may be sent round others (see [`FleetCore::closed_yet`]).
#[derive(Clone, Copy)]
struct DriveRound<'a> {
    task: Uuid,
    /// Where it leads.
    target: &'a str,
    /// What it is kept off by now, whatever it has tried: what bars it where it stands, and
    /// what the robots that have stopped hold and shut.
    off: &'a KeepOff,
}

/// What closes nodes and links to robots in a tick (see [`FleetCore::closed_yet`]).
struct Closers {
    holds: NodeHolds,
    occupancy: Vec<ZoneOccupancy>,
    /// The robots that are not to be moved aside.
    busy: HashSet<Uuid>,
    /// The idle robots with nowhere to be moved to.
    nowhere: HashSet<Uuid>,
    /// The robots whose bodies stand on each link.
    bodies: HashMap<LinkKey, Vec<Uuid>>,
    /// Whether each robot asked about could be moved aside at all (see
    /// [`FleetCore::aside_now`]).
    aside: RefCell<HashMap<Uuid, Aside>>,
}

/// What shuts ways round this tick (see [`FleetCore::reroute_blocked`]).
struct Shut {
    /// The nodes robots stand on.
    stood_on: HashSet<String>,
    /// What the robots that have stopped hold and shut.
    stopped: KeptBy,
    /// What a robot keeps off for `stopped` (see [`FleetCore::off_with_beside`]), by its
    /// outline: read once for all of one size.
    off_stopped: Vec<(Option<crate::node_pairs::RobotOutline>, KeepOff)>,
    /// The nodes the idle robots with nowhere to go stand on, read once it is asked for.
    idle: Option<BTreeMap<String, Uuid>>,
    /// Read for the first robot that may be sent round.
    closers: Option<Closers>,
}

/// Where and when the fleet last changed a robot's course of its own accord.
/// See ADR-106.
#[derive(Debug, Clone)]
struct CourseChange {
    node: String,
    /// Sim time (ms) of the change.
    since: u64,
    /// The heading (rad) the robot faced then.
    theta: f64,
    /// The task whose cancel made the change, while that cancel is unanswered:
    /// only it going undelivered undoes the change. Cleared once the task's try
    /// ends (see [`FleetCore::settle_course_change`]).
    by: Option<Uuid>,
    /// Why the cancel changes the robot's route, as [`ROUTE_CHANGED_CODE`] is
    /// noted with once the robot answers it; `None` for a change that is none
    /// of its route.
    why: Option<BTreeMap<String, String>>,
}

/// A robot held this tick and the robots in its way that may be idle: by
/// traffic, waiting for `zones` or a node, or by its protective field, with
/// the strip ahead of it (`field`). See ADR-097.
#[derive(Debug, Clone)]
struct HeldInTheWay {
    waiting: Uuid,
    zones: Vec<String>,
    blockers: Vec<Uuid>,
    field: Option<FieldAhead>,
}

/// One hold an idle robot in the way stands in: the node it is moved to
/// keeps off the held robot's `route`, out of its `zones` and out of the
/// strip ahead of its `field`.
#[derive(Debug, Clone)]
struct HeldBy {
    waiting: Uuid,
    route: Vec<String>,
    zones: Vec<String>,
    field: Option<FieldAhead>,
}

/// Every hold an idle robot in the way stands in, and what its move
/// keeps off: what the held robots hold ahead of them.
#[derive(Debug, Clone, Default)]
struct InTheWay {
    holds: Vec<HeldBy>,
    off: KeepOff,
}

/// The strip ahead of a robot standing on a breached protective field, the
/// way it drives: as wide as its body and the side margin of its fields, and
/// [`FIELD_REACH_M`] long. The fleet does not know the fields a robot draws,
/// only that one is breached; the strip holds whatever of them reaches ahead.
#[derive(Debug, Clone, Copy)]
struct FieldAhead {
    from: (f64, f64),
    /// Unit vector of the way the robot drives.
    way: (f64, f64),
    /// m, either side of the way.
    half_width: f64,
}

/// Why an order ended and where its payload is. No reason on a
/// plain completion.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
struct Ending {
    reason: Option<EndReason>,
    #[serde(flatten)]
    at: Located,
    /// The failed equipment handshake it ended on, if one ended it.
    equipment: Option<HostEquipmentFailure>,
}

impl Ending {
    /// The code of why, for the event that says the order ended.
    fn code(&self) -> Option<String> {
        self.reason.map(EndReason::code)
    }
}

/// The Fleet decision core: orchestration plugins + missions + event log.
pub struct FleetCore {
    scheduler: Box<dyn SchedulerPort>,
    planner: Box<dyn PlannerPort>,
    traffic: Box<dyn TrafficPort>,
    missions: MissionBook,
    /// Each order's stamp and ledger row as the tick before read them (see
    /// [`Self::witness_ledger`]); `None` where a test that times its ticks has
    /// switched the reading off.
    #[cfg(test)]
    ledger_witness: Option<HashMap<Uuid, (LedgerStamp, OrderLedgerRow)>>,
    event_log: EventLog,
    /// Charge stations the fleet energy policy can reserve and command.
    chargers: Vec<Box<dyn ChargerPort>>,
    /// Where a robot stands on each of [`Self::chargers`], in their order, as
    /// [`Self::charger_stand`] reads it on the world in force.
    ///
    /// Worked out again whenever the world or the chargers change rather than
    /// each time it is read: every idle robot is asked each tick whether it
    /// stands on a charger, and working a stand out reads the world's ports
    /// or every node of it.
    charger_stands: Vec<(Option<String>, (f64, f64))>,
    /// A world waiting for the current one to empty (ADR-039 Amendment 4).
    reserved_world: Option<ReservedWorld>,
    /// Restored missions whose robot has not reclaimed them yet (ADR-051).
    unclaimed: Option<UnclaimedWork>,
    /// Orders of restored work no robot reclaimed: held for a person, or failed.
    reclaim_held: HashSet<Uuid>,
    reclaim_failed: HashSet<Uuid>,
    /// See [`set_restart_claim_window_ms`](Self::set_restart_claim_window_ms).
    claim_window_ms: u64,
    /// How long a robot heard on none of its work or move is given. See
    /// [`set_claim_window_ms`](Self::set_claim_window_ms).
    lost_work_window_ms: u64,
    /// Robots standing off the route network this tick, held out of assignment.
    off_graph: HashSet<Uuid>,
    /// Robots standing on a link they can leave by no way without turning this
    /// tick, held out of assignment. See [`STRANDED_ON_LINK_CODE`].
    stranded: HashSet<Uuid>,
    /// Since when (sim ms) each robot heard has not been localized.
    not_localized_since: HashMap<Uuid, u64>,
    /// Robots off the network the fleet brings back onto it this tick, or once
    /// [`REJOIN_AFTER_AUTO_MS`] has passed: no stranded or off-graph alarm
    /// stands for them while it does. See ADR-107.
    rejoining: HashSet<Uuid>,
    /// Rejoin moves under way, by robot: the node each drives onto.
    rejoin_moves: HashMap<Uuid, ParkMove>,
    /// Robots whose rejoin was refused or failed: not tried again until they
    /// stand where they can set off, and the alarm names them meanwhile.
    rejoin_refused: HashSet<Uuid>,
    /// Since when (sim ms) each robot's key has been on automatic, as the fleet
    /// has seen it.
    automatic_since: HashMap<Uuid, u64>,
    /// When (sim ms) a person last let go of each robot at the console, while that is short
    /// of [`REJOIN_AFTER_AUTO_MS`] ago.
    released_at: HashMap<Uuid, u64>,
    /// See [`set_off_graph_tolerance`](Self::set_off_graph_tolerance).
    off_graph_default_m: f64,
    /// See [`set_off_graph_tolerance`](Self::set_off_graph_tolerance).
    off_graph_factor: f64,
    /// Idle robots being moved onto the new route network before a swap, by robot.
    park_moves: HashMap<Uuid, ParkMove>,
    /// Robots being moved to a wait node, by robot: charged robots off their
    /// chargers (ADR-095), idle robots out of a held robot's way (ADR-097) and
    /// robots done with their work (ADR-104).
    wait_moves: HashMap<Uuid, ParkMove>,
    /// Idle robots found no free wait node, by robot, with the sim time at
    /// which they are tried again. See [`WAIT_RETRY_MS`].
    wait_retry: HashMap<Uuid, u64>,
    /// Those of [`Self::wait_retry`] that a held robot would still have moved
    /// aside, to a plain node (see [`GiveWayTo::FreeNode`]).
    may_step_aside: HashSet<Uuid>,
    /// See [`set_park_limit_m`](Self::set_park_limit_m).
    park_limit_m: f64,
    /// See [`set_drive_times`](Self::set_drive_times).
    drive_times: GradeTimes,
    /// What each thing in the way of a route adds to it, and when it was last
    /// read. See [`set_busy_weights`](Self::set_busy_weights).
    busy: congestion::BusyReader,
    /// Stopping for the solution it serves: no order is taken and
    /// no new work starts until [`resume_service`](Self::resume_service).
    stopping: bool,
    /// Fleet sim time (ms) a stop and a reserved world began waiting on what
    /// still runs, while they wait. See [`Self::judge_long_waits`].
    waits_since_ms: (Option<u64>, Option<u64>),
    /// Booted and waiting for its solution's handover: robots
    /// report, nothing is taken in or assigned, and the claim window waits.
    awaiting_handover: bool,
    /// See [`set_unstarted_on_stop`](Self::set_unstarted_on_stop).
    unstarted_on_stop: UnstartedOnStop,
    /// Active fleet-managed charge cycles, keyed by robot id.
    charge_assignments: HashMap<Uuid, ChargeAssignment>,
    /// The rate (`SoC` per sim ms) each robot charged at, as last read: what
    /// a charge just begun is taken to go at until its own rate reads.
    charge_rates: HashMap<Uuid, f64>,
    /// The rate (`SoC` per sim ms) each robot drained at off the charger, as
    /// last read, standing or driving. See [`read_drain`](Self::read_drain).
    drain_rates: HashMap<Uuid, f64>,
    /// The rate (`SoC` per sim ms) each robot drained at standing, as last
    /// read from a window it stood through.
    stand_drains: HashMap<Uuid, f64>,
    /// The rate (`SoC` per sim ms) each robot drained at driving, as last read
    /// from a window it drove through: what a trip to the charger costs, which
    /// a robot that stood long before it would understate by the other rates.
    drive_drains: HashMap<Uuid, f64>,
    /// The top speed each robot was last heard to drive by that lasts its
    /// way, as its battery or its load holds it: what its trip to a charger
    /// is paced by. See [`read_trip_tops`](Self::read_trip_tops).
    trip_tops: HashMap<Uuid, f64>,
    /// Each robot's drain reading under way.
    drain_from: HashMap<Uuid, DrainReading>,
    /// The charger each robot last gave up on its way to it, passed over while
    /// another is free.
    trip_left: HashMap<Uuid, ChargerId>,
    /// Chargers given up to a robot that needs one more, keyed by that robot:
    /// held for it, from the sim time (ms) it was handed, until it starts a
    /// cycle, no longer needs one or [`HANDED_HOLD_MS`] pass. See
    /// [`hand_over_charger`](Self::hand_over_charger).
    handed: BTreeMap<Uuid, (ChargerId, u64)>,
    /// Sim time (ms) each robot last looked for a charger to be handed, so
    /// one waiting routes to the others' chargers every [`TRIP_CHECK_MS`]
    /// rather than every tick.
    handover_checked: HashMap<Uuid, u64>,
    /// Sim time (ms) each robot last said its charge, or was first heard if it
    /// never has, with how many of its reports had said it by then
    /// ([`HandoverInput::charge_said_count`]). It stands through a silence, so what
    /// was said before one is as old as it is. See [`SOC_UNKNOWN_CODE`].
    ///
    /// [`HandoverInput::charge_said_count`]: crate::robot_handover::HandoverInput::charge_said_count
    soc_said_at: HashMap<Uuid, (u64, u64)>,
    /// Sim time (ms) each robot that needs charging has gone without a charge
    /// cycle since. See [`CHARGE_WAITING_CODE`].
    charge_waiting_since: HashMap<Uuid, u64>,
    /// Sim time (ms) since each charging robot's charge was due to end but was
    /// held, as another robot held the entry node it backs out onto. See
    /// [`Self::may_back_out`].
    back_out_held_since: HashMap<Uuid, u64>,
    /// The jump each robot's `SoC` made while charging, until it next charges
    /// to its target. See [`CHARGE_SOC_JUMP_CODE`].
    soc_jumps: HashMap<Uuid, SocJump>,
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
    /// The least `SoC` a charging robot is let go at for work no other robot
    /// can take. See [`WORK_FROM_CHARGE_SOC`].
    release_for_work_soc: f64,
    /// The orders that let a charging robot go at
    /// [`release_for_urgent_soc`](Self::release_for_urgent_soc): this priority
    /// and up. `None` = none does.
    release_for_urgent: Option<crate::order::OrderPriority>,
    /// The least `SoC` a charging robot is let go at for such an order.
    release_for_urgent_soc: f64,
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
    /// Whether the world's graph holds every node of each route in
    /// [`Self::routes`]: judged as the route is stored and again for every
    /// route whenever the world or its live layer changes, as a node switched
    /// off leaves the graph. Traffic reads each route every tick and does not
    /// look its nodes up again to tell. A route with no entry is judged where
    /// it is read.
    route_known: HashMap<Uuid, bool>,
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
    /// What each robot waits for, the first zones ahead or the node it was
    /// held short of, and where it began to wait for it in the order robots
    /// began to: traffic takes the robots that have waited longest first (see
    /// [`Self::by_wait`]). Kept while the robot waits for the same, granted or
    /// not, so a robot let in keeps its turn until it is in, and a node until
    /// the robot is let drive past it. An order, not a time, so robots that
    /// began in one tick keep the order they came in.
    turn_wait_since: HashMap<Uuid, (WaitedFor, u64)>,
    /// The next place in that order.
    turn_wait_next: u64,
    /// What each robot that drives by releases has been let drive of its
    /// route: set with the route, grown by traffic, dropped with the route.
    releases: HashMap<Uuid, RouteRelease>,
    /// The robots not heard from as the latest tick began.
    unheard: HashSet<Uuid>,
    /// The robots heard by then that do not say where they stand, or are not believed.
    unplaced: HashSet<Uuid>,
    /// The robots not believed where they say they are until a person has seen to them,
    /// with why.
    place_doubts: HashMap<Uuid, PlaceDoubt>,
    /// Those of them read back whose own check has not been heard to hold it yet.
    place_doubts_untold: HashSet<Uuid>,
    /// Whom the fleet's emergency stops keep standing.
    kept_stopped: estops::KeptStopped,
    /// The place last sent to each robot, and what became of it (see [`pose_requests`]).
    pose_requests: HashMap<Uuid, PoseRequest>,
    /// The task each robot last said it is on ([`RobotInput::said_on`]): as the latest tick
    /// began, or in an answer that has come since.
    said_on: HashMap<Uuid, Uuid>,
    /// The way each robot was let drive of a route that ended with no word from it that it
    /// is off the route's task: it was not heard, was still on it, or had yet to answer
    /// for it. Held until it is heard and says so (see [`Self::keep_unheard_ways`]).
    unheard_ways: HashMap<Uuid, UnheardWay>,
    /// The robots not heard since a restart read back a way or [`unanswered`](Self::unanswered)
    /// work of theirs, each with the sim time (ms) it has been waited for since; `None`
    /// until the hand-over is in.
    unheard_since_restart: HashMap<Uuid, Option<u64>>,
    /// The robots people took off the roster, each with the count of the reports it had made
    /// by then. Unheard since, a robot holds no way and no work any more (see
    /// [`Self::robot_taken_off`]).
    taken_off: HashMap<Uuid, u64>,
    /// Where each robot is known to stand, for the next run of the fleet to read
    /// back (see [`FleetCore::keep_places`]).
    places_kept: HashMap<Uuid, (f64, f64)>,
    /// Those of them that are the robot's own word, not believed yet: nothing else is known
    /// of where it is.
    places_unsure: HashSet<Uuid>,
    /// The map each robot named with the place it was believed at, of those that name one.
    places_on: HashMap<Uuid, String>,
    /// Where each robot that is not believed, and is known elsewhere, says it is: it may be
    /// at either, and the next run is to keep the others from both.
    places_said: HashMap<Uuid, (f64, f64)>,
    /// Where each robot says it stands as of this tick's reports: none for one not
    /// localized, or not heard any more.
    places_now: HashMap<Uuid, (f64, f64)>,
    /// See [`set_new_place_after`](Self::set_new_place_after).
    new_place_after: std::time::Duration,
    /// The robots heard driving along a way as the latest tick began: the way is kept for the
    /// next run, and no place, which would be behind them by the time it is read.
    driving_on: HashSet<Uuid>,
    /// The robots a restart read back the fleet's own moves of (see
    /// [`FleetCore::settle_restored_own_moves`]) that have not been heard
    /// since, each with the sim time (ms) it has been waited for since;
    /// `None` until the hand-over is in.
    own_moves_restored: HashMap<Uuid, Option<u64>>,
    /// The tasks that were out at a robot when a restart read them back, each with its
    /// try. The run before may have called one off and left no note of it.
    read_back: HashMap<Uuid, u32>,
    /// Work whose dispatch had no answer, each with the robot it went to: held
    /// for that robot, and the robot for it, until the robot is heard.
    unanswered: HashMap<Uuid, Uuid>,
    /// Dispatches sent whose answer the runtime still awaits, each with the robot it
    /// went to: no work to offer meanwhile, as the robot may have it already. See
    /// [`set_awaited_answers`](Self::set_awaited_answers).
    awaited_answers: HashMap<Uuid, Uuid>,
    /// By robot: the work decided for it that did not go out because the ledger does not
    /// hold yet that the robot may have it. Its rows stand until the next decision, so a
    /// ledger that writes late has them by a later tick that decides the same. It counts as
    /// sent nowhere else. See [`hold_for_ledger`](Self::hold_for_ledger).
    held_for_ledger: HashMap<Uuid, HeldForLedger>,
    /// The [`unanswered`](Self::unanswered) work whose robot has been seen
    /// silent or settling since: only a steady report after that settles it.
    unanswered_doubted: HashSet<Uuid>,
    /// The doubt on its robot's link each [`unanswered`](Self::unanswered)
    /// work waits for the robot to be heard steadily after
    /// ([`RobotInput::link`]), noted from the first report read after the
    /// hold. 0 for work a restart read back: any steady report of the robot
    /// postdates that dispatch.
    unanswered_marks: HashMap<Uuid, u64>,
    /// Where each robot is on the network this tick, for the drive shadow:
    /// empty until the world's link stretch table is in. See ADR-103.
    robot_places: HashMap<Uuid, crate::drive_shadow::RobotPlaces>,
    /// Where each robot stood on the network as this tick began (see
    /// [`Spot`]).
    spots: HashMap<Uuid, Spot>,
    /// The same robots' bodies and the ways they were let on, by link: what a
    /// release that grows may not pass beside. Grown with each release this
    /// tick, so the robots judged later see it.
    shadow_held: crate::drive_shadow::LinkIndex<Uuid>,
    /// The robots the drive shadow paused, and the robots whose bodies they
    /// would reach. Apart from [`Self::paused`], which a release that grows
    /// resumes: a robot paused here waits for the way it was let on to be clear.
    shadow_paused: BTreeMap<Uuid, Vec<Uuid>>,
    /// The robots standing under [`SHADOW_HEAD_ON_CODE`].
    shadow_head_on: BTreeSet<Uuid>,
    /// Which robot each in-flight task was dispatched to (task uuid → robot
    /// uuid), so a hard cancel can interrupt the executing robot.
    task_robot: HashMap<Uuid, Uuid>,
    /// The robot a mission is bound to once its first task is dispatched.
    ///
    /// A transport's second leg carries what its first leg picked up, so the
    /// legs cannot be split across robots. Nothing in [`AllocationContext`] can
    /// say "this task, that robot", so the binding is honoured here — the same
    /// place and for the same reason the charge cycle pins its robot.
    /// Cleared when the mission reaches a terminal state, or is given out again.
    mission_robot: HashMap<MissionId, Uuid>,
    /// Robots that finish a transfer from midway, as they announce it; see
    /// [`features::TRANSFER_MIDWAY`](probe_fleet_interface::handover::features::TRANSFER_MIDWAY).
    finish_midway: HashSet<Uuid>,
    /// Missions that stay their robot's though it let their work go, because a person took it
    /// over or moved it. One with nothing done yet reads as not begun, and any other robot
    /// may do such work after a restart; the ledger keeps the binding of these all the same.
    /// Until the work goes out again. See ADR-018.
    kept_for_robot: HashSet<MissionId>,
    /// Robots that carried a mission to its end since the runtime last took
    /// them ([`Self::take_mission_successes`]): the work went well, so their
    /// circuit breakers start counting again. A task completed on the way is
    /// not this.
    mission_successes: Vec<Uuid>,
    /// Work that broke off before its payload was taken on and was given out again, or whose
    /// robot kept refusing it, until its mission leaves. See [`given_again`].
    given_again: BTreeMap<MissionId, given_again::GivenAgain>,
    /// By mission of [`Self::given_again`] that waits for a robot: those it is not given to
    /// this tick.
    kept_off: BTreeMap<MissionId, BTreeSet<Uuid>>,
    /// By robot of [`Self::kept_off`]: the capability all but that one have, named once a tick.
    all_but: BTreeMap<Uuid, CapabilityId>,
    /// Since when (sim ms) the robot each of these missions' orders name is neither on the
    /// roster nor heard.
    robot_absent_since: HashMap<MissionId, u64>,
    /// See [`Self::take_failures_forgiven`].
    failures_forgiven: Vec<(Uuid, Uuid)>,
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
    /// The robots whose work broke off with nothing of its own aboard, and why, until what else is
    /// aboard them is held for it (see [`Self::note_broke_off`]).
    broke_off: Vec<(Uuid, EndReason)>,
    /// The reading each robot last reported, as task and try: one of a task the
    /// fleet does not hold is logged the first time only, and not at all where it
    /// was taken before the task's mission left.
    scans_heard: HashMap<Uuid, (Uuid, u32)>,
    /// The doors each task out now drives through, by task id, from its
    /// dispatch until it ends. See ADR-102.
    task_doors: HashMap<Uuid, Vec<String>>,
    /// The doors a task's robot failed to open in front of, by task id: the
    /// task's next route keeps round them. See ADR-102.
    door_detours: HashMap<Uuid, BTreeSet<String>>,
    /// What a task was sent round, by task id: the nodes robots with no way on stood on, held
    /// from elsewhere or kept its robot out of the zone of, and the links they stood on or
    /// beside. Its robot let the task go for it, and its next route keeps off them. See
    /// ADR-103.
    reroutes: HashMap<Uuid, KeepOff>,
    /// What each robot sent round met on the ways it tried for its task, read for no other.
    ways_tried: HashMap<Uuid, WaysTried>,
    /// What [`Self::ways_tried`] becomes once the robot answers the cancel in
    /// [`Self::reroute_cancels`], by task id: a way the robot never heard it was to take is
    /// not one it has tried.
    ways_to_try: HashMap<Uuid, WaysTried>,
    /// The cancels out to send a task round, by task id, each with what
    /// the task is to keep off once its robot answers. One that did not reach
    /// the robot is dropped, so the next tick's judgement sends it again: kept,
    /// it would stand for a cancel the robot never got, and none would follow.
    reroute_cancels: HashMap<Uuid, KeepOff>,
    /// The cancels out to make a robot give way, by task id, each with where it
    /// is to move once it answers. One that did not reach the robot is dropped,
    /// as a reroute cancel is. See [`FleetCore::give_way`].
    yield_cancels: HashMap<Uuid, GiveWay>,
    /// Robots on their way to a wait node to give way, each with the task it
    /// let go: the task is offered again once the move has ended, so the robot
    /// sets off from the wait node. Offered while it moves, it would go back to
    /// the robot where it faced the other, and the two would face again.
    giving_way: HashMap<Uuid, Uuid>,
    /// The robots [`FleetCore::reroute_blocked`] found this tick held by
    /// robots in their way with no way round them.
    no_way_round: HashSet<Uuid>,
    /// Since when (sim ms) each robot has stood where it cannot drive on by
    /// itself. See [`FleetCore::cannot_drive_on`].
    stopped_since: HashMap<Uuid, u64>,
    /// The robots [`FleetCore::reroute_blocked`] found last held, with no way
    /// round, by a robot that has stopped or by one of these, each with what it and
    /// all it stands behind hold: to go round it is to keep off those nodes.
    stuck_behind_stopped: HashMap<Uuid, KeptBy>,
    /// The rings [`FleetCore::give_way`] found this tick with no robot that
    /// can give way: none moves first, so each robot's stall alarm stands at
    /// once, not once the drive-stall limit has passed.
    rings_with_no_way_aside: BTreeSet<Vec<Uuid>>,
    /// Drives being taken back from robots held behind idle robots with
    /// nowhere to go, by task, each with the robot it is taken from. See
    /// [`FleetCore::take_back_behind_idle`].
    take_backs: HashMap<Uuid, Uuid>,
    /// Idle robots a drive was taken back from behind, each with the node it
    /// stood on: they count as having nowhere to go (see
    /// [`FleetCore::idle_with_nowhere`]) until they leave it or take work.
    /// Moved aside by no one, they would no longer be tried once nobody waits
    /// behind them, and the drive would go back to the robot it was taken from.
    stood_in_the_way: HashMap<Uuid, String>,
    /// Missions whose order named the robot that does them: no other robot may
    /// take their work.
    named_missions: HashSet<MissionId>,
    /// The costs of routes to each goal work was estimated for, by the goal
    /// and what the robot may take, kept while what is closed to them stays
    /// as it was: an allocation reads them each tick. See ADR-109.
    route_costs: HashMap<(String, Reach), RouteCosts>,
    /// Robots on their way to a wait node being called back for work, each with
    /// its move: its release is grown no further, and its move is cancelled
    /// once it stands at the end of what it was let drive. See ADR-106 D3.
    calling_back: HashMap<Uuid, Uuid>,
    /// Charge trips cancelled to keep off a switched-off link: their end is no
    /// failed charge, and the robot is sent to charge again at once.
    switched_off_cancels: HashSet<Uuid>,
    /// The cancels out a restart took back, by task, with the robot each went
    /// to, still to go out once more (see [`Self::resend_restored_cancels`]).
    restored_cancels: HashMap<Uuid, Uuid>,
    /// The robots, by task, whose driving on over a switched-off link is noted,
    /// so it is noted once.
    passing_switched_off: HashSet<(Uuid, Uuid)>,
    /// Routes of the fleet's own moves a restart read back, by robot, each
    /// with its task: taken back once the robot reports that task, as
    /// [`Self::restore_routes`] takes back a mission's, since only then is it
    /// known where the robot stands on it.
    restored_own_routes: HashMap<Uuid, (Uuid, Vec<String>, RouteSent)>,
    /// The robots that say they hold a route the fleet does not: each is asked
    /// for it until its answer fits. See [`route_word`].
    route_asks: HashMap<Uuid, route_word::RouteAsk>,
    /// Where the fleet last changed each robot's course of its own accord:
    /// once the robot has turned there, the fleet changes its course there no
    /// more until it has reached another node, but for a robot that would
    /// stand for good, after [`SAME_NODE_CHANGE_AFTER_MS`]. See ADR-106.
    changed_at: HashMap<Uuid, CourseChange>,
    /// Since when (sim ms) each robot traffic holds has waited for what it waits
    /// for: another's node or lane, or, waiting for zones alone, the zones.
    node_wait_since: HashMap<Uuid, (WaitedFor, u64)>,
    /// How many cancels asking each robot of a ring to give way did not reach it
    /// since the ring stands. See [`FleetCore::give_way`].
    yields_undelivered: HashMap<Uuid, u32>,
    /// The flow cap the fleet holds each robot that takes one to, for the try
    /// of the task its release is for: dropped with that release. See
    /// [`speed_cap`].
    speed_caps: HashMap<Uuid, speed_cap::FlowCap>,
    /// The robots under [`SPEED_CAP_UNHEEDED_CODE`], past their tasks: for the
    /// connection each was found out on.
    cap_unheeded: HashMap<Uuid, speed_cap::Unheeded>,
    /// The doors left open the fleet has taken, as (task, door), oldest first.
    doors_left_seen: std::collections::VecDeque<(Uuid, String)>,
    /// The refused system resets the fleet has noted, as (robot, boot, seq),
    /// oldest first.
    refusals_seen: std::collections::VecDeque<(Uuid, Option<String>, u32)>,
    /// The system resets the fleet has noted, as (robot, boot), oldest first.
    resets_seen: std::collections::VecDeque<(Uuid, Option<String>)>,
    /// Failed tasks the robot failed before reporting it had started them: the
    /// leg did not move, which the payload judgement needs.
    failed_unstarted: HashSet<Uuid>,
    /// Why each order is ending and where its payload is, noted where its
    /// mission ends and read when the order's final report goes out.
    endings: HashMap<OrderId, Ending>,
    /// The missions taken away that wait for their robots to say what became of them. See
    /// [`withdrawals`].
    withdrawn: BTreeMap<MissionId, withdrawals::Withdrawn>,
    /// The site's payload-hold options (`InitFleet.policy_json`).
    site: SitePolicy,
    /// A graceful stop under [`HeldOnStop::Wait`] is under way: it has not
    /// drained while anything is held.
    stop_waits_on_held: bool,
    /// Software updates whose robot is held, by hold task.
    sw_updates: BTreeMap<Uuid, UpdateWatch>,
    /// How long (sim ms) a held update may go without an outcome before
    /// [`SW_UPDATE_OVERDUE_CODE`] stands.
    sw_update_timeout_ms: u64,
    /// Where each watched robot last made progress, and since when.
    drive_watch: HashMap<Uuid, DriveWatch>,
    /// How near the end of its way each robot came that was sent off it.
    sent_off: HashMap<Uuid, SentOff>,
    /// The robots traffic holds this tick, each with the zones it waits for.
    traffic_waits: HashMap<Uuid, Vec<ZoneWait>>,
    /// The robots whose release was held short of another robot's node this
    /// tick, each with that node.
    node_waits: HashMap<Uuid, NodeWait>,
    /// The robots a move was held back from this tick, each with what holds its
    /// first leg (see [`FleetCore::first_leg_held`]): waits of the next tick's
    /// traffic, which moves idle robots out of the way and names the rest in the
    /// stall alarm.
    first_legs: HashMap<Uuid, FirstLeg>,
    /// The robots off every node that would set off for a free node this tick, each
    /// with the zones on its way there it takes a turn for (see
    /// [`TrafficTurn::SetOff`]).
    set_off_asks: HashMap<Uuid, Vec<String>>,
    /// The zones this tick's traffic granted each robot of
    /// [`Self::set_off_asks`]: kept from every other robot sent off later in the
    /// tick, whether its own move has gone out yet or not.
    set_off_grants: HashMap<Uuid, Vec<String>>,
    /// What [`Self::node_waits`] held as the last tick ended: what each robot
    /// stood waiting for as this tick's traffic began.
    node_waits_before: HashMap<Uuid, NodeWait>,
    /// Each robot in a ring of this tick's waits, with the ring's robots in id
    /// order (see [`FleetCore::find_wait_rings`]).
    traffic_rings: HashMap<Uuid, Vec<Uuid>>,
    /// Each robot stood on its protective field past
    /// [`FIELD_STOP_PUSH_AFTER_MS`], with the robot nearest it that traffic
    /// holds waiting for it this tick (see [`FleetCore::find_wait_rings`]).
    field_waits: HashMap<Uuid, Uuid>,
    /// The idle robots in a held robot's way last tick that no wait node
    /// cleared it for, so each is logged once when it comes to stand so.
    unpushed: HashSet<Uuid>,
    /// The robots in the way of held ones as this tick looked for nodes to move the idle ones
    /// to, each with what it stands in the way of.
    in_the_way_now: BTreeMap<Uuid, InTheWay>,
    /// Since when (sim ms) each robot has reported a protective field
    /// breached, without a break.
    field_stopped_since: HashMap<Uuid, u64>,
    /// Each robot stopped on its field, with each that has given way to it since it stopped:
    /// its field stands breached all the same, so asking that one again frees nothing.
    gave_way_to_field: HashSet<(Uuid, Uuid)>,
    /// The robots stopped on their fields last tick behind an idle robot that
    /// no wait node cleared them of, each with the link it drives.
    field_held_unmovable: HashMap<Uuid, Option<(String, String)>>,
    /// How long (sim ms) a robot holding a move may make no progress before
    /// [`DRIVE_STALLED_CODE`] stands.
    drive_stall_timeout_ms: u64,
    /// How long (sim ms) a robot may get no [`stalls::STALL_CLEAR_M`] on before
    /// its [`DRIVE_STALLED_CODE`] rises to `Danger`.
    drive_stall_danger_after_ms: u64,
    /// How long (sim ms) a robot may stay silent holding work before its
    /// [`COMMS_LOST_CODE`] alarm turns Danger.
    comms_danger_after_ms: u64,
    /// What the fleet notes of a robot's wireless link.
    link_notes: LinkNotes,
    /// The signal of each robot heard steadily that said one lately.
    signals: HashMap<Uuid, SignalWatch>,
    /// When (sim ms) each robot went silent, until it is heard steadily again.
    silent_since: HashMap<Uuid, u64>,
    /// Drives held back last tick for want of a route, so each is logged once
    /// when it starts waiting.
    unroutable: HashSet<Uuid>,
    /// Drives held back behind idle robots with no wait node to go to, by task.
    behind_idle: HashMap<Uuid, BehindIdle>,
    /// Tasks at an equipment port held back last tick because the world carries
    /// no body for the protocol the robot would run there.
    unworkable: HashSet<Uuid>,
    /// Chargers no charge cycle starts at this tick because the robot would run
    /// a protocol at their port this world carries no body for. They stand with
    /// the held tasks under the same alarm.
    unworkable_chargers: BTreeSet<String>,
    /// Work a robot refused, by task. See [`refuse_dispatch`](Self::refuse_dispatch).
    refusals: BTreeMap<Uuid, Refusal>,
    /// The work this tick offered to the robot that refused it lately, each with the robot:
    /// decided for it, and not to go out yet. See [`FleetCore::waits_out_refusal`].
    offered_refused: HashMap<Uuid, Uuid>,
    /// Robots [`DISPATCH_REFUSED_CODE`] stands for.
    refusing: BTreeSet<Uuid>,
    /// The work that waits for what does not come by itself, by task. See
    /// [`hold_blocked_work`](Self::hold_blocked_work).
    blocked_work: BTreeMap<Uuid, BlockedWork>,
    /// Since when (sim ms) a person could have each of these held, as of the last tick.
    /// See [`can_hold`](Self::can_hold).
    may_be_held_since: BTreeMap<MissionId, u64>,
    /// Picks and drops held back last tick because their robot lacks the PIO
    /// module the port asks for.
    unequipped: HashSet<Uuid>,
    /// Of those, the work no robot was given for want of a module a robot has
    /// not announced. See [`hold_for_unannounced_pio`](Self::hold_for_unannounced_pio).
    unannounced_pio: HashSet<Uuid>,
    /// Missions whose robot reports none of their work, with the sim time that
    /// was first seen. See [`watch_lost_work`](Self::watch_lost_work).
    lost_work: HashMap<MissionId, u64>,
    /// The robots that drive with no word of their work, or did lately. See
    /// [`note_unsaid_drives`](Self::note_unsaid_drives).
    unsaid_drives: HashMap<Uuid, withdrawals::UnsaidDrive>,
    /// Robots that took a move of the fleet's own and report none of it, with
    /// that move's id and the sim time that was first seen: each move gets a
    /// claim window of its own. See [`watch_lost_moves`](Self::watch_lost_moves).
    lost_moves: HashMap<Uuid, (Uuid, u64)>,
    /// Robots seen last tick driving a move of the fleet's own by releases
    /// with no route the fleet holds, with that move. Such a move is sent
    /// again only when the next tick still finds it so: the tick that reads a
    /// robot's first report after a restart takes its route back only after
    /// the lost moves are watched. See [`watch_lost_moves`](Self::watch_lost_moves).
    routeless_moves: HashMap<Uuid, Uuid>,
    /// Which announcement each robot was answered for. See ADR-088.
    handovers: HandoverTracker,
    /// The boot each robot last reported running.
    robot_boot: HashMap<Uuid, String>,
    /// Robots a finished mission left carrying its payload: its last pick or
    /// drop was a pick. They keep it between orders until a drop takes it off or
    /// a person settles it, and take only work pinned to them meanwhile. See
    /// ADR-035 Amendment 2.
    laden: HashSet<Uuid>,
    /// What each robot's load sensor reads this tick: whether something is aboard. A
    /// robot without a reading, or out of contact, is not in it.
    loads_read: HashMap<Uuid, bool>,
    /// The slots of each robot that works by slots, as of this tick. See
    /// [`slots_of`](Self::slots_of).
    decks: HashMap<Uuid, Vec<String>>,
    /// The robots that say, as of this tick, that they are of one slot. One that names other
    /// slots than its model has is not among them, nor one that has not announced itself.
    of_one_slot: HashSet<Uuid>,
    /// What the sensor of each of those slots reads this tick. A slot without a reading is
    /// not in it.
    slots_read: HashMap<Uuid, HashMap<String, bool>>,
    /// The robots of those that report a slot their model has not, and not that it is empty.
    read_beside_slots: HashSet<Uuid>,
    /// What work now over, or a person, left in each slot of the robots that work by slots,
    /// or did when it was left there. One of a slot not in it is not known.
    slots_left: HashMap<Uuid, BTreeMap<String, slots::SlotLeft>>,
    /// What this run has learned of the robots' payloads with no word of a slot, which a
    /// ledger reached after boot may hold older news of.
    learned_since: HashMap<Uuid, slots::LearnedSince>,
    /// Robots whose load sensor read something aboard in their last report, those out
    /// of contact since included.
    last_read_loaded: HashSet<Uuid>,
    /// Drops with nothing to put down: the fleet gave up the pick of their payload
    /// before any of it went to the robot. One leaves once the robot is sent any work,
    /// which may lead to where the payload is put on it. Not kept across a restart. See
    /// [`note_pick_given_up`](Self::note_pick_given_up).
    never_picked_up: HashSet<MissionId>,
    /// Changes an ending order made to [`laden`](Self::laden) since the last
    /// [`take_payload_marks`](Self::take_payload_marks), for the robot payload
    /// ledger a restart reads back.
    payload_marks: Vec<PayloadMark>,
    /// Orders waiting raised since the last
    /// [`take_priority_raises`](Self::take_priority_raises), for the order ledger.
    priority_raises: Vec<PriorityChange>,
    /// Payloads set off to the site's put-away port since the last
    /// [`take_put_aways`](Self::take_put_aways), for the order ledger.
    put_aways: Vec<SentToPutAway>,
    /// Robots known to be empty on evidence, not memory alone: their last drop
    /// ran the equipment's handshake, or a person said nothing is aboard. Only
    /// these start a task told they are empty. See ADR-099.
    confirmed_empty: HashSet<Uuid>,
    /// The identifiers of the payloads that work now over left on its robots, where they
    /// are known: an order that only puts a payload down does not say which it is. A robot sent
    /// elsewhere with its payload by a person keeps it here though the fleet does not remember
    /// it [`laden`](Self::laden), until it is read empty
    /// ([`forget_ids_taken_off`](Self::forget_ids_taken_off)).
    aboard_ids: HashMap<Uuid, String>,
    /// The solution served, or served last since the start: the last work of one that stops
    /// is written after it is let go, and is that solution's all the same.
    served: Option<String>,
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
    /// Per robot, the sim time it was first seen booted and not yet announced
    /// in the run of frames that still are (see
    /// [`ANNOUNCE_GRACE_MS`](crate::readiness::ANNOUNCE_GRACE_MS)).
    unannounced_since: HashMap<Uuid, u64>,
    /// The boot each dispatched task went out to: a robot that has booted since
    /// cannot hold it, so its loss is known without waiting out the claim
    /// window.
    task_boot: HashMap<Uuid, String>,
    /// Tasks a robot no longer holds that its session is to forget, handed out
    /// in [`TickDecision::released`].
    forgotten: Vec<(Uuid, Uuid)>,
    /// Orders accepted from the upstream system and their link to missions.
    orders: OrderManager,
    /// Job templates a `JobTemplate` order expands into.
    /// Delivered at `InitFleet` alongside the roster; empty until then, so a
    /// `JobTemplate` order arriving before delivery is refused, not misplanned.
    templates: TemplateRegistry,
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
    /// Since when (sim time) they wait for robots yet to report, with none heard that says
    /// where it is.
    restored_unplaced_since: Option<u64>,
    /// The orders a restart brought back, the first received first, until the last of
    /// [`Self::restored_intake`] is taken in.
    received_before_restart: Vec<Uuid>,
    /// Withdrawals asked of an order no tick has taken in yet. Each is judged
    /// once its order is in: dropping one would let an order the upstream was
    /// told is withdrawn run.
    waiting_withdrawals: Vec<HostWithdrawal>,
    /// The missions with a payload aboard whose withdrawal was refused and that are to stop
    /// and wait for where the payload is to go, until each is held for that. See
    /// [`hold_those_to_wait`](Self::hold_those_to_wait).
    to_wait: BTreeSet<MissionId>,
    /// The missions whose drive with the payload is out to another place than the payload is
    /// to go to now, until their robot lets go of it. See
    /// [`turn_to_new_destinations`](Self::turn_to_new_destinations).
    to_turn: BTreeSet<MissionId>,
    /// Those of [`Self::to_turn`] whose change the ledger is not known to hold, each with
    /// whether it was handed over: their robots are left to drive on. See
    /// [`turn_once_written`](Self::turn_once_written).
    turns_unwritten: HashMap<MissionId, bool>,
    /// Missions held with an order not wanted any more, withdrawn or overdue, that went on as
    /// the upstream gave the payload another destination, each with the hold it left: the
    /// order ends as that says.
    winding_up: BTreeMap<MissionId, Hold>,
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
    /// Each robot told to stop an ended task it reported, with what starts
    /// its grace.
    ended_stops: HashMap<(Uuid, Uuid), EndedStop>,
    /// The robots heard on automatic with no order of the fleet's, each with how it has
    /// moved since. See [`uncommanded`].
    uncommanded: HashMap<Uuid, uncommanded::Uncommanded>,
    /// Standing active-alarm store — the robot fault axis. See ADR-054.
    ///
    /// Each tick reconciles every robot's reported alarm set into it, so it always
    /// mirrors what is active across the fleet. Its raise/clear transitions become
    /// `AlarmRaised`/`AlarmCleared` events, and its active set feeds
    /// `FleetUpdate.alarms` and each robot's roster grade. Order alarms stay events
    /// (ADR-050); this holds only standing conditions.
    alarms: AlarmManager,
    /// Where the tick's steps are timed, when someone measures the fleet. The
    /// decisions never read it.
    tick_times: Option<Arc<TickTimes>>,
}

/// An alarm about the fleet itself: its code, the fallback sentence and the
/// values the console words it with.
pub type FleetAlarmText = (&'static str, String, BTreeMap<String, String>);

/// The values an alarm sentence is filled with, from `(name, value)` pairs.
#[must_use]
pub fn alarm_params<const N: usize>(pairs: [(&str, String); N]) -> BTreeMap<String, String> {
    pairs.into_iter().map(|(k, v)| (k.to_owned(), v)).collect()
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
    /// Simulated time so far (ms).
    #[must_use]
    pub fn sim_time_ms(&self) -> u64 {
        self.clock.sim_time_ms()
    }

    // ── Order axis ──────────────────────────────────────────────────────────

    // ── Tick (decision half) ────────────────────────────────────────────────

    // ── Energy policy ───────────────────────────────────────────────────────

    // ── Helpers ─────────────────────────────────────────────────────────────

    /// The mission a task belongs to, if any.
    fn mission_of_task(&self, task_uuid: Uuid) -> Option<MissionId> {
        self.missions
            .of_task(TaskId::from_uuid(task_uuid))
            .map(Mission::id)
    }

    /// The task of `task_uuid`, to read: its mission keeps its revision.
    fn find_task(&self, task_uuid: Uuid) -> Option<&Task> {
        let task = TaskId::from_uuid(task_uuid);
        self.missions.of_task(task)?.dag().task(task)
    }

    /// The task of `task_uuid`, to change: its mission is given a new revision,
    /// so its order's ledger row is shaped again. A task only read is asked of
    /// [`Self::find_task`].
    fn find_task_mut(&mut self, task_uuid: Uuid) -> Option<&mut Task> {
        self.missions.task_mut(TaskId::from_uuid(task_uuid))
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

mod world;
use world::{
    body_reach, clear_apart, has_size, hold_let_on, joins_links, robot_outline, stands_in,
};
mod doors;
use doors::{door_spans, keep_out_of_doors};
mod charging;
use charging::{arrival_soc, charge_rate, clearly_sooner, fell_faster_than_drains};
mod charge_watch;
mod traffic;
use traffic::{
    awaits_boot_announce, drives_by_release, may_be_sent, speaks_another_contract, stands_still,
};
mod shadow;
use shadow::{Shadows, stopping_way, stopping_way_by};
mod stalls;
use stalls::drive_ms;
mod allocation;
mod intake;
mod keep_off;
pub use intake::unreadable_orders_alarm;
use keep_off::{Barred, KeepOff};
mod alarms;
mod setup;
pub use setup::default_max_live_orders;
mod congestion;
pub(crate) use congestion::STANDING_MPS;
mod destination;
pub use destination::{DestinationChange, DestinationRefusal};
mod dispatch;
mod estops;
mod give_way;
mod given_again;
mod holds;
mod interrupts;
mod lifecycle;
mod node_holds;
mod order_end;
mod parking;
mod payload_moves;
pub use estops::PauseEnds;
pub(crate) mod pose_requests;
pub use pose_requests::{PoseRequest, PoseRequestState, PoseSender};
mod priority;
pub use priority::{OrderKey, PriorityChange, PriorityRefusal};
mod progress;
mod refused_cancels;
mod rejoin;
mod restart_state;
mod scans;
mod slots;
pub use restart_state::SENT_RECORDS;
#[cfg(test)]
pub(crate) use scans::core_with_a_use;
pub use scans::{IdEntered, PAYLOAD_ID_MISMATCH_CODE, PAYLOAD_ID_UNREAD_CODE};
use slots::{LearnedSince, SlotLeft};
pub use slots::{SlotAboard, SlotMark};
mod route_word;
mod speed_cap;
mod stands;
mod sw_update;
mod tick;
mod traffic_case;
mod uncommanded;
mod views;
mod wait_rings;
mod withdrawals;

pub use congestion::BusyWeights;

#[cfg(test)]
mod place_tests;

#[cfg(test)]
mod traffic_bench;

#[cfg(test)]
mod wait_bench;

#[cfg(test)]
mod set_off_tests;
#[cfg(test)]
mod stopped_on_link_tests;
#[cfg(test)]
pub(crate) mod tests;
